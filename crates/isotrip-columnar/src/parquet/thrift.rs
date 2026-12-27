// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The compact protocol of Apache Thrift, written from the specification
//! `doc/specs/thrift-compact-protocol.md` of the Apache Thrift release
//! `v0.22.0`.
//!
//! The module knows nothing of Parquet and nothing of the crate that holds
//! it. [`Reader`] decodes a byte slice and [`Writer`] encodes into a byte
//! vector. A fault is a [`Refusal`]: a [`Kind`] and the byte offset, from
//! the start of the slice that was given to the reader, at which the fault
//! lies.
//!
//! The reader keeps these bounds on every input:
//!
//! - No index is unchecked and no arithmetic on a value that the input
//!   declares is unchecked.
//! - The allowance of a reader is a number of octets. Every length and
//!   every count that the input declares, read or skipped, is checked first
//!   against the allowance that the reader was given and then against the
//!   bytes that remain, before anything is consumed or reserved. Every element of a
//!   list, a set or a map occupies at least one byte, so a count never
//!   exceeds the bytes that remain.
//! - Storage for a list is reserved only through [`Reader::reserve`], which
//!   first takes the charge of the elements from the allowance. Each element
//!   type has one constant [`Charge`], equal on every target and at least
//!   the size of the type, so the storage that a reader reserves never
//!   exceeds its allowance and the inputs that it accepts are the same on
//!   every target. Strings and binary values borrow the input.
//! - [`Reader::skip`] follows containers to the caller’s depth ceiling, and
//!   each step consumes input, so the work is linear in the input.

use std::fmt;

/// The largest field identifier: the specification allows an `i16`.
const MAX_FIELD_ID: i32 = 32_767;

/// The largest short-form list size is 14; the long form starts at 15.
const LONG_LIST: u8 = 15;

/// The wire types of the compact protocol, numbered as the specification
/// numbers them. A boolean field carries its value in its type; a boolean
/// element of a list is one byte, `1` for true and `2` for false.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Wire {
    /// `BOOLEAN_TRUE`.
    True = 1,
    /// `BOOLEAN_FALSE`.
    False = 2,
    /// `I8`, one byte.
    I8 = 3,
    /// `I16`, a zigzag varint.
    I16 = 4,
    /// `I32`, a zigzag varint.
    I32 = 5,
    /// `I64`, a zigzag varint.
    I64 = 6,
    /// `DOUBLE`, eight bytes, little endian.
    Double = 7,
    /// `BINARY`, which also carries strings.
    Binary = 8,
    /// `LIST`.
    List = 9,
    /// `SET`, encoded as a list.
    Set = 10,
    /// `MAP`.
    Map = 11,
    /// `STRUCT`, which also carries unions.
    Struct = 12,
    /// `UUID`, sixteen bytes.
    Uuid = 13,
}

impl Wire {
    const fn from_nibble(nibble: u8) -> Option<Self> {
        Some(match nibble {
            1 => Self::True,
            2 => Self::False,
            3 => Self::I8,
            4 => Self::I16,
            5 => Self::I32,
            6 => Self::I64,
            7 => Self::Double,
            8 => Self::Binary,
            9 => Self::List,
            10 => Self::Set,
            11 => Self::Map,
            12 => Self::Struct,
            13 => Self::Uuid,
            _ => return None,
        })
    }

    const fn is_bool(self) -> bool {
        matches!(self, Self::True | Self::False)
    }
}

/// The reason for a [`Refusal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The input ends inside a value, or a declared length runs past the end.
    Truncated,
    /// A varint is longer than ten bytes or does not fit 64 bits.
    Varint,
    /// An integer does not fit the type that its field declares.
    Range,
    /// A declared length does not fit a signed 32-bit integer.
    Length,
    /// A list, set or map declares more elements than the input has bytes left.
    Count,
    /// A header carries a wire type outside the thirteen that the
    /// specification defines.
    UnknownType,
    /// A field identifier lies outside 1 to 32767.
    FieldId,
    /// Skipped containers nest deeper than 64 levels.
    Depth,
    /// A string is not valid UTF-8.
    Utf8,
    /// A declared length or count exceeds the allowance of the reader, or
    /// the charge of the elements of a list exceeds what remains of it.
    Allowance,
    /// The field with this identifier carries another wire type than its
    /// declaration.
    FieldType(i16),
    /// The field with this identifier occurs twice in one struct.
    Duplicate(i16),
    /// The required field with this identifier is absent.
    Missing(i16),
    /// A union holds no field or more than one.
    Union,
    /// The elements of a list have another wire type than its declaration.
    ElementType,
    /// A value has no encoding: the writer was given a variant that the
    /// module does not model.
    Unwritable,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("truncated value"),
            Self::Varint => f.write_str("varint longer than 64 bits"),
            Self::Range => f.write_str("integer out of range"),
            Self::Length => f.write_str("negative or oversized length"),
            Self::Count => f.write_str("element count beyond the remaining bytes"),
            Self::UnknownType => f.write_str("unknown wire type"),
            Self::FieldId => f.write_str("field identifier out of range"),
            Self::Depth => f.write_str("metadata nesting exceeds the depth limit"),
            Self::Utf8 => f.write_str("string is not UTF-8"),
            Self::Allowance => f.write_str("size beyond the allowance"),
            Self::FieldType(id) => write!(f, "wire type of field {id}"),
            Self::Duplicate(id) => write!(f, "field {id} repeats"),
            Self::Missing(id) => write!(f, "required field {id} is absent"),
            Self::Union => f.write_str("union without exactly one field"),
            Self::ElementType => f.write_str("wire type of list elements"),
            Self::Unwritable => f.write_str("value without an encoding"),
        }
    }
}

/// A typed refusal of compact-protocol input or output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The reason.
    pub kind: Kind,
    /// The byte offset of the fault, from the start of the Parquet footer or
    /// page header that was being read, or the number of bytes of it that
    /// the writer had produced.
    pub offset: usize,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Thrift compact protocol: {} at byte {}",
            self.kind, self.offset
        )
    }
}

impl std::error::Error for Refusal {}

type Result<T> = std::result::Result<T, Refusal>;

/// A field header: the identifier, the wire type, and the offset of the
/// header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Field {
    /// The field identifier, 1 to 32767.
    pub(crate) id: i16,
    /// The wire type; a boolean field holds its value here.
    pub(crate) wire: Wire,
    /// The offset of the header byte.
    pub(crate) at: usize,
}

impl Field {
    /// A refusal that names this field.
    pub(crate) const fn refuse(self, kind: Kind) -> Refusal {
        Refusal {
            kind,
            offset: self.at,
        }
    }

    /// Check that the field carries `wire`.
    ///
    /// # Errors
    /// Refuses with [`Kind::FieldType`] at the field otherwise.
    pub(crate) fn expect(self, wire: Wire) -> Result<()> {
        if self.wire == wire {
            Ok(())
        } else {
            Err(self.refuse(Kind::FieldType(self.id)))
        }
    }

    /// The value of a boolean field, which its wire type holds.
    ///
    /// # Errors
    /// Refuses a field of another wire type.
    pub(crate) fn bool(self) -> Result<bool> {
        match self.wire {
            Wire::True => Ok(true),
            Wire::False => Ok(false),
            _ => Err(self.refuse(Kind::FieldType(self.id))),
        }
    }
}

/// An element type that [`Reader::reserve`] stores.
///
/// One element takes [`Self::OCTETS`] octets of the allowance. The charge is
/// the same on every target, so a reader accepts the same inputs everywhere,
/// and each implementation asserts at compile time that it is at least the
/// size of the type, so the storage that a reader reserves never exceeds its
/// allowance.
pub(crate) trait Charge {
    /// The octets of the allowance that one element takes.
    const OCTETS: usize;
}

/// One open container while skipping metadata. Counts track only the
/// remaining values, so a declared run never allocates a list.
#[derive(Clone, Copy)]
enum Frame {
    Fields(i16),
    Sequence(usize, Wire),
    Pairs(usize, Wire, Wire, bool),
}

const FRAME_OCTETS: usize = 16;
const _: () = assert!(size_of::<Frame>() <= FRAME_OCTETS);

impl Frame {
    fn next(&mut self, r: &mut Reader<'_>) -> Result<Option<Wire>> {
        match self {
            Self::Fields(last) => {
                while let Some(field) = r.field(last)? {
                    if !field.wire.is_bool() {
                        return Ok(Some(field.wire));
                    }
                }
                Ok(None)
            }
            Self::Sequence(0, _) | Self::Pairs(0, ..) => Ok(None),
            Self::Sequence(n, element) => {
                *n -= 1;
                Ok(Some(*element))
            }
            Self::Pairs(n, key, value, pending) => {
                if *pending {
                    *pending = false;
                    *n -= 1;
                    Ok(Some(*value))
                } else {
                    *pending = true;
                    Ok(Some(*key))
                }
            }
        }
    }
}

/// A reader over a byte slice.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    rest: &'a [u8],
    depth: usize,
    total: usize,
    /// The allowance that the reader was given.
    limit: usize,
    /// What remains of it after the charges of the reserved lists.
    allowance: usize,
}

impl<'a> Reader<'a> {
    /// Read `data`. Over its whole life the reader reserves at most
    /// `allowance` octets of storage, and no length or count that `data`
    /// declares may exceed `allowance`.
    #[cfg(test)]
    pub(crate) const fn new(data: &'a [u8], allowance: usize) -> Self {
        Self::bounded(data, allowance, 64)
    }

    pub(crate) const fn bounded(data: &'a [u8], allowance: usize, depth: usize) -> Self {
        Self {
            rest: data,
            depth,
            total: data.len(),
            limit: allowance,
            allowance,
        }
    }

    /// The offset of the next byte, from the start of the slice.
    pub(crate) const fn position(&self) -> usize {
        self.total - self.rest.len()
    }

    /// A refusal at the next byte.
    pub(crate) const fn refuse(&self, kind: Kind) -> Refusal {
        Refusal {
            kind,
            offset: self.position(),
        }
    }

    fn byte(&mut self) -> Result<u8> {
        let Some((&byte, rest)) = self.rest.split_first() else {
            return Err(self.refuse(Kind::Truncated));
        };
        self.rest = rest;
        Ok(byte)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let Some((head, rest)) = self.rest.split_at_checked(count) else {
            return Err(self.refuse(Kind::Truncated));
        };
        self.rest = rest;
        Ok(head)
    }

    /// An unsigned varint of at most ten bytes, seven bits to a byte with the
    /// low bits first. The refusal lies at the first byte of the value.
    fn varint(&mut self) -> Result<u64> {
        let start = self.position();
        let mut value = 0_u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            // The tenth byte holds the single remaining bit.
            if shift == 63 && byte > 1 {
                return Err(Refusal {
                    kind: Kind::Varint,
                    offset: start,
                });
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(Refusal {
            kind: Kind::Varint,
            offset: start,
        })
    }

    fn zigzag(&mut self) -> Result<i64> {
        let value = self.varint()?;
        Ok((value >> 1).cast_signed() ^ -(value & 1).cast_signed())
    }

    /// A length that the input declares: an unsigned varint that fits an
    /// `i32` and does not exceed the allowance of the reader.
    fn length(&mut self) -> Result<usize> {
        let start = self.position();
        let value = self.varint()?;
        let length = i32::try_from(value)
            .ok()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(Refusal {
                kind: Kind::Length,
                offset: start,
            })?;
        self.admit(length, start)
    }

    /// Check a size that the input declares at `at` against the allowance
    /// that the reader was given.
    const fn admit(&self, size: usize, at: usize) -> Result<usize> {
        if size > self.limit {
            return Err(Refusal {
                kind: Kind::Allowance,
                offset: at,
            });
        }
        Ok(size)
    }

    /// Check an element count that the input declares at `at` against the
    /// remaining bytes, after [`Self::admit`].
    const fn fits(&self, count: usize, at: usize) -> Result<usize> {
        if count > self.rest.len() {
            return Err(Refusal {
                kind: Kind::Count,
                offset: at,
            });
        }
        Ok(count)
    }

    /// An element count: a length that the remaining bytes can hold.
    fn count(&mut self) -> Result<usize> {
        let start = self.position();
        let count = self.length()?;
        self.fits(count, start)
    }

    /// Read the next field header of a struct. `last` is the identifier of
    /// the previous field of the struct, `0` before the first. A stop
    /// ends the struct and yields `None`.
    ///
    /// # Errors
    /// Refuses a truncated header, an unknown wire type and an identifier
    /// outside 1 to 32767.
    pub(crate) fn field(&mut self, last: &mut i16) -> Result<Option<Field>> {
        let at = self.position();
        let header = self.byte()?;
        if header == 0 {
            return Ok(None);
        }
        let wire = Wire::from_nibble(header & 0x0f).ok_or(Refusal {
            kind: Kind::UnknownType,
            offset: at,
        })?;
        let delta = header >> 4;
        let id = if delta == 0 {
            self.zigzag()?
        } else {
            i64::from(*last) + i64::from(delta)
        };
        let id = i16::try_from(id)
            .ok()
            .filter(|id| (1..=MAX_FIELD_ID).contains(&i32::from(*id)))
            .ok_or(Refusal {
                kind: Kind::FieldId,
                offset: at,
            })?;
        *last = id;
        Ok(Some(Field { id, wire, at }))
    }

    /// The value of an `I32` field.
    ///
    /// # Errors
    /// Refuses another wire type, a truncated or overlong varint and a value
    /// outside the `i32` range.
    pub(crate) fn i32(&mut self, field: Field) -> Result<i32> {
        field.expect(Wire::I32)?;
        self.small()
    }

    fn small(&mut self) -> Result<i32> {
        let at = self.position();
        let value = self.zigzag()?;
        i32::try_from(value).map_err(|_range| Refusal {
            kind: Kind::Range,
            offset: at,
        })
    }

    /// The value of an `I64` field.
    ///
    /// # Errors
    /// Refuses another wire type and a truncated or overlong varint.
    pub(crate) fn i64(&mut self, field: Field) -> Result<i64> {
        field.expect(Wire::I64)?;
        self.zigzag()
    }

    fn text(&mut self) -> Result<&'a str> {
        let at = self.position();
        let count = self.length()?;
        let bytes = self.take(count)?;
        std::str::from_utf8(bytes).map_err(|_utf8| Refusal {
            kind: Kind::Utf8,
            offset: at,
        })
    }

    /// The value of a `BINARY` field that holds UTF-8, borrowed from the
    /// input.
    ///
    /// # Errors
    /// Refuses another wire type, a length that does not fit an `i32`, a
    /// length that runs past the end and bytes that are not UTF-8.
    pub(crate) fn string(&mut self, field: Field) -> Result<&'a str> {
        field.expect(Wire::Binary)?;
        self.text()
    }

    /// The header of a list field: the element count and the wire type of
    /// the elements.
    ///
    /// # Errors
    /// Refuses another wire type, an unknown element type and a count that
    /// the remaining bytes cannot hold.
    pub(crate) fn list(&mut self, field: Field) -> Result<(usize, Wire)> {
        field.expect(Wire::List)?;
        self.sequence()
    }

    /// The header of a list or set: short form `ssssTTTT`, or `1111TTTT`
    /// followed by the size as a varint.
    fn sequence(&mut self) -> Result<(usize, Wire)> {
        let at = self.position();
        let header = self.byte()?;
        if header == 0 {
            // Some writers omit the type on an empty list. As with an
            // empty map, the traversal never reads an element.
            return Ok((0, Wire::I8));
        }
        let element = Wire::from_nibble(header & 0x0f).ok_or(Refusal {
            kind: Kind::UnknownType,
            offset: at,
        })?;
        let size = header >> 4;
        let count = if size == LONG_LIST {
            self.count()?
        } else {
            let count = self.admit(usize::from(size), at)?;
            self.fits(count, at)?
        };
        Ok((count, element))
    }

    /// Reserve storage for `count` values, after their charge is taken from
    /// the allowance.
    ///
    /// # Errors
    /// Refuses with [`Kind::Allowance`] when the charge of `count` values
    /// exceeds what remains of the allowance or the storage cannot be had.
    pub(crate) fn reserve<T: Charge>(&mut self, count: usize) -> Result<Vec<T>> {
        let refusal = self.refuse(Kind::Allowance);
        let left = count
            .checked_mul(T::OCTETS)
            .and_then(|charge| self.allowance.checked_sub(charge))
            .ok_or(refusal)?;
        let mut values = Vec::new();
        values.try_reserve_exact(count).map_err(|_alloc| refusal)?;
        self.allowance = left;
        Ok(values)
    }

    /// The elements of a list field of `wire` elements, each decoded by
    /// `each`, which must consume exactly one element. Storage is reserved
    /// after the charge of the elements is taken from the allowance.
    ///
    /// # Errors
    /// Refuses a header that [`Self::list`] refuses, elements of another
    /// wire type, a count beyond the allowance and whatever `each` refuses.
    pub(crate) fn elements<T: Charge>(
        &mut self,
        field: Field,
        wire: Wire,
        mut each: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let (count, element) = self.list(field)?;
        if count != 0 && element != wire {
            return Err(field.refuse(Kind::ElementType));
        }
        let mut values = self.reserve(count)?;
        for _ in 0..count {
            values.push(each(self)?);
        }
        Ok(values)
    }

    /// One `I32` element of a list.
    ///
    /// # Errors
    /// Refuses a truncated or overlong varint and a value outside the `i32`
    /// range.
    pub(crate) fn element_i32(&mut self) -> Result<i32> {
        self.small()
    }

    /// One string element of a list, borrowed from the input.
    ///
    /// # Errors
    /// Refuses a length that is negative as an `i32`, a length that runs
    /// past the end and bytes that are not UTF-8.
    pub(crate) fn element_str(&mut self) -> Result<&'a str> {
        self.text()
    }

    /// Skip the value of `field` by its wire type.
    ///
    /// # Errors
    /// Refuses a truncated or malformed value or excess nesting.
    pub(crate) fn skip(&mut self, field: Field) -> Result<()> {
        if field.wire.is_bool() {
            return Ok(());
        }
        self.skip_value(field.wire, 0)
    }

    /// Skip the elements of a list with the given wire type and return their count.
    ///
    /// # Errors
    /// Refuses a different element type for a nonempty list and what
    /// [`Self::list`] and [`Self::skip`] refuse.
    pub(crate) fn skip_list(&mut self, field: Field, wire: Wire) -> Result<usize> {
        self.enter(0)?;
        let (count, element) = self.list(field)?;
        if count != 0 && element != wire {
            return Err(field.refuse(Kind::ElementType));
        }
        for _ in 0..count {
            self.skip_value(element, 1)?;
        }
        Ok(count)
    }

    /// Check the number of containers already open before entering one more.
    fn enter(&self, depth: usize) -> Result<()> {
        if depth < self.depth {
            Ok(())
        } else {
            Err(self.refuse(Kind::Depth))
        }
    }

    fn skip_value(&mut self, mut wire: Wire, depth: usize) -> Result<()> {
        // Keep ordinary walks on the stack. A larger caller allowance can
        // open more frames without growing the machine stack. Only entered
        // containers consume storage, independent of their declared counts.
        let mut local = [Frame::Fields(0); 32];
        let mut extra = Vec::new();
        let mut open = 0;
        loop {
            if matches!(wire, Wire::Struct | Wire::List | Wire::Set | Wire::Map) {
                self.enter(depth + open)?;
                let frame = self.container(wire)?;
                if let Some(slot) = local.get_mut(open) {
                    *slot = frame;
                } else {
                    if extra.len() == extra.capacity() {
                        let refused = self.refuse(Kind::Allowance);
                        let available = self.allowance / FRAME_OCTETS;
                        let add = available
                            .saturating_sub(extra.len())
                            .min(extra.len().max(1));
                        if add == 0 {
                            return Err(refused);
                        }
                        extra.try_reserve_exact(add).map_err(|_alloc| refused)?;
                    }
                    extra.push(frame);
                }
                open += 1;
            } else {
                self.skip_scalar(wire)?;
            }
            loop {
                if open == 0 {
                    return Ok(());
                }
                let top = if open > local.len() {
                    extra.last_mut().ok_or_else(|| self.refuse(Kind::Depth))?
                } else {
                    &mut local[open - 1]
                };
                if let Some(next) = top.next(self)? {
                    wire = next;
                    break;
                }
                if open > local.len() {
                    extra.pop();
                }
                open -= 1;
            }
        }
    }

    fn skip_scalar(&mut self, wire: Wire) -> Result<()> {
        match wire {
            Wire::True | Wire::False | Wire::I8 => {
                self.byte()?;
            }
            Wire::I16 | Wire::I32 | Wire::I64 => {
                self.varint()?;
            }
            Wire::Double => {
                self.take(8)?;
            }
            Wire::Uuid => {
                self.take(16)?;
            }
            Wire::Binary => {
                let count = self.length()?;
                self.take(count)?;
            }
            _ => return Err(self.refuse(Kind::UnknownType)),
        }
        Ok(())
    }

    fn container(&mut self, wire: Wire) -> Result<Frame> {
        match wire {
            Wire::Struct => return Ok(Frame::Fields(0)),
            Wire::List | Wire::Set => {
                let (count, element) = self.sequence()?;
                return Ok(Frame::Sequence(count, element));
            }
            Wire::Map => (),
            _ => return Err(self.refuse(Kind::UnknownType)),
        }
        let count = self.count()?;
        if count == 0 {
            return Ok(Frame::Sequence(0, Wire::I8));
        }
        let at = self.position();
        let types = self.byte()?;
        let unknown = Refusal {
            kind: Kind::UnknownType,
            offset: at,
        };
        let key = Wire::from_nibble(types >> 4).ok_or(unknown)?;
        let value = Wire::from_nibble(types & 0x0f).ok_or(unknown)?;
        Ok(Frame::Pairs(count, key, value, false))
    }
}

/// Where a [`Writer`] puts its bytes.
#[derive(Debug)]
enum Out<'o> {
    /// Append to the vector.
    Bytes(&'o mut Vec<u8>),
    /// Store nothing.
    Count,
}

/// A writer into a byte vector. [`measure`] runs one that stores nothing
/// and counts the bytes, so that a caller can reserve them exactly.
///
/// A struct is written between [`Self::begin`] and [`Self::end`]. Field
/// identifiers within it ascend, which keeps every header in the short form
/// where the specification asks for it; any other order is written in the
/// long form and read back the same.
#[derive(Debug)]
pub(crate) struct Writer<'o> {
    out: Out<'o>,
    written: usize,
    last: i16,
}

impl<'o> Writer<'o> {
    /// Append to `out`.
    pub(crate) const fn new(out: &'o mut Vec<u8>) -> Self {
        Self {
            out: Out::Bytes(out),
            written: 0,
            last: 0,
        }
    }

    fn put(&mut self, byte: u8) {
        if let Out::Bytes(out) = &mut self.out {
            out.push(byte);
        }
        self.written = self.written.saturating_add(1);
    }

    fn put_all(&mut self, bytes: &[u8]) {
        if let Out::Bytes(out) = &mut self.out {
            out.extend_from_slice(bytes);
        }
        self.written = self.written.saturating_add(bytes.len());
    }

    const fn refuse(&self, kind: Kind) -> Refusal {
        Refusal {
            kind,
            offset: self.written,
        }
    }

    /// Open a struct and return the identifier state of the enclosing one,
    /// which [`Self::end`] restores.
    pub(crate) fn begin(&mut self) -> i16 {
        std::mem::take(&mut self.last)
    }

    /// Close the struct with a stop field and restore `enclosing`.
    pub(crate) fn end(&mut self, enclosing: i16) {
        self.put(0);
        self.last = enclosing;
    }

    fn varint(&mut self, mut value: u64) {
        loop {
            let [low, ..] = value.to_le_bytes();
            value >>= 7;
            if value == 0 {
                self.put(low & 0x7f);
                return;
            }
            self.put(low | 0x80);
        }
    }

    fn zigzag(&mut self, value: i64) {
        self.varint(((value << 1) ^ (value >> 63)).cast_unsigned());
    }

    /// The header of field `id`: one byte when the identifier exceeds the
    /// previous one by 1 to 15, otherwise the type byte and the identifier
    /// as a zigzag varint.
    fn header(&mut self, id: i16, wire: Wire) {
        let delta = i32::from(id) - i32::from(self.last);
        if let Ok(delta @ 1..=15) = u8::try_from(delta) {
            self.put((delta << 4) | wire as u8);
        } else {
            self.put(wire as u8);
            self.zigzag(i64::from(id));
        }
        self.last = id;
    }

    /// Write a boolean field; the value is part of the header.
    pub(crate) fn bool(&mut self, id: i16, value: bool) {
        self.header(id, if value { Wire::True } else { Wire::False });
    }

    /// Write an `I32` field.
    pub(crate) fn i32(&mut self, id: i16, value: i32) {
        self.header(id, Wire::I32);
        self.zigzag(i64::from(value));
    }

    /// Write an `I64` field.
    pub(crate) fn i64(&mut self, id: i16, value: i64) {
        self.header(id, Wire::I64);
        self.zigzag(value);
    }

    fn binary_value(&mut self, bytes: &[u8]) -> Result<()> {
        let length = i32::try_from(bytes.len()).map_err(|_range| self.refuse(Kind::Length))?;
        self.varint(u64::from(length.cast_unsigned()));
        self.put_all(bytes);
        Ok(())
    }

    /// Write a `BINARY` field.
    ///
    /// # Errors
    /// Refuses a length that does not fit an `i32`.
    pub(crate) fn binary(&mut self, id: i16, bytes: &[u8]) -> Result<()> {
        self.header(id, Wire::Binary);
        self.binary_value(bytes)
    }

    /// Write a string field.
    ///
    /// # Errors
    /// Refuses a length that does not fit an `i32`.
    pub(crate) fn string(&mut self, id: i16, text: &str) -> Result<()> {
        self.binary(id, text.as_bytes())
    }

    /// Write the header of a struct field. The struct follows, between
    /// [`Self::begin`] and [`Self::end`].
    pub(crate) fn struct_field(&mut self, id: i16) {
        self.header(id, Wire::Struct);
    }

    /// Write a struct field that holds no field.
    pub(crate) fn empty_struct(&mut self, id: i16) {
        self.header(id, Wire::Struct);
        self.put(0);
    }

    /// Write the header of a list field. The elements follow, written by
    /// [`Self::begin`] and [`Self::end`] for structs, by
    /// [`Self::element_i32`] and [`Self::element_string`] otherwise.
    ///
    /// # Errors
    /// Refuses a size that does not fit an `i32`.
    pub(crate) fn list(&mut self, id: i16, element: Wire, count: usize) -> Result<()> {
        self.header(id, Wire::List);
        if let Ok(count @ 0..=14) = u8::try_from(count) {
            self.put((count << 4) | element as u8);
        } else {
            let size = i32::try_from(count).map_err(|_range| self.refuse(Kind::Length))?;
            self.put((LONG_LIST << 4) | element as u8);
            self.varint(u64::from(size.cast_unsigned()));
        }
        Ok(())
    }

    /// Write one element of a list of `I32`.
    pub(crate) fn element_i32(&mut self, value: i32) {
        self.zigzag(i64::from(value));
    }

    /// Write one element of a list of strings.
    ///
    /// # Errors
    /// Refuses a length that does not fit an `i32`.
    pub(crate) fn element_string(&mut self, text: &str) -> Result<()> {
        self.binary_value(text.as_bytes())
    }

    /// The refusal for a value that has no encoding.
    pub(crate) const fn unwritable(&self) -> Refusal {
        self.refuse(Kind::Unwritable)
    }
}

/// The number of bytes that `build` writes, counted without storing them.
///
/// # Errors
/// Refuses what `build` refuses.
pub(crate) fn measure(build: impl FnOnce(&mut Writer<'_>) -> Result<()>) -> Result<usize> {
    let mut counter = Writer {
        out: Out::Count,
        written: 0,
        last: 0,
    };
    build(&mut counter)?;
    Ok(counter.written)
}

/// The bytes that `build` writes into a new vector; the tests of this
/// module and of `format` build their inputs with it.
#[cfg(test)]
pub(crate) fn written(build: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    let mut out = Vec::new();
    build(&mut Writer::new(&mut out));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(wire: Wire) -> Field {
        Field { id: 1, wire, at: 0 }
    }

    fn reader(bytes: &[u8]) -> Reader<'_> {
        Reader::new(bytes, 1 << 12)
    }

    fn refused<T: fmt::Debug>(result: Result<T>, kind: Kind, offset: usize) {
        assert_eq!(result.expect_err("refusal"), Refusal { kind, offset });
    }

    /// The specification's example for varints, the zigzag table and the
    /// extreme values encode and decode as the document states.
    #[test]
    fn integers_follow_the_specification_examples() {
        assert_eq!(reader(&[0xdf, 0x89, 0x03]).varint(), Ok(50399));
        for (bytes, value) in [([0_u8], 0), ([1], -1), ([2], 1), ([3], -2)] {
            assert_eq!(reader(&bytes).i64(at(Wire::I64)), Ok(value));
        }
        let top = [0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01];
        let bottom = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01];
        assert_eq!(reader(&top).i64(at(Wire::I64)), Ok(i64::MAX));
        assert_eq!(reader(&bottom).i64(at(Wire::I64)), Ok(i64::MIN));
        for value in [i64::MIN, -1_234_567, -1, 0, 1, 50399, i64::MAX] {
            let bytes = written(|w| w.zigzag(value));
            assert_eq!(reader(&bytes).zigzag(), Ok(value));
        }
        assert_eq!(written(|w| w.zigzag(i64::MAX)), top);
        assert_eq!(written(|w| w.zigzag(i64::MIN)), bottom);
    }

    /// A varint of eleven bytes, a tenth byte beyond one bit and a cut value
    /// are refused where their valid neighbours read.
    #[test]
    fn varints_beyond_64_bits_and_cut_varints_are_refused() {
        let ten = [0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01];
        assert_eq!(reader(&ten).varint(), Ok(1 << 63));
        let mut wide = ten;
        wide[9] = 0x02;
        refused(reader(&wide).varint(), Kind::Varint, 0);
        let mut eleven = ten.to_vec();
        eleven[9] = 0x81;
        eleven.push(0);
        refused(reader(&eleven).varint(), Kind::Varint, 0);
        refused(reader(&[0x80]).varint(), Kind::Truncated, 1);
        refused(reader(&[]).varint(), Kind::Truncated, 0);
    }

    /// An `I32` field holds the whole `i32` range and no value beyond it.
    #[test]
    fn i32_fields_refuse_values_beyond_32_bits() {
        for value in [i32::MIN, -1, 0, i32::MAX] {
            let bytes = written(|w| w.zigzag(i64::from(value)));
            assert_eq!(reader(&bytes).i32(at(Wire::I32)), Ok(value));
        }
        for value in [i64::from(i32::MAX) + 1, i64::from(i32::MIN) - 1] {
            let bytes = written(|w| w.zigzag(value));
            refused(reader(&bytes).i32(at(Wire::I32)), Kind::Range, 0);
        }
        refused(reader(&[0]).i32(at(Wire::I64)), Kind::FieldType(1), 0);
    }

    /// The short header carries a delta of 1 to 15; a larger delta, the
    /// first field above 15 and a lower identifier use the long form, which
    /// reads back with the identifier of the long form.
    #[test]
    fn field_headers_use_the_short_and_the_long_form() {
        let bytes = written(|w| {
            let outer = w.begin();
            w.i32(1, 7); // delta 1 from 0: short
            w.i32(16, 7); // delta 15: short
            w.i32(32, 7); // delta 16: long
            w.i32(31, 7); // backwards: long
            w.bool(32_767, true); // largest identifier
            w.end(outer);
        });
        assert_eq!(
            bytes,
            [
                0x15, 0x0e, // field 1
                0xf5, 0x0e, // field 16
                0x05, 0x40, 0x0e, // field 32, identifier as a zigzag varint
                0x05, 0x3e, 0x0e, // field 31
                0x01, 0xfe, 0xff, 0x03, // field 32767, boolean true
                0x00,
            ]
        );
        let mut r = reader(&bytes);
        let mut last = 0;
        let mut seen = Vec::new();
        while let Some(f) = r.field(&mut last).expect("header") {
            seen.push((f.id, f.wire));
            if f.wire == Wire::I32 {
                assert_eq!(r.i32(f), Ok(7));
            }
        }
        assert_eq!(
            seen,
            [
                (1, Wire::I32),
                (16, Wire::I32),
                (32, Wire::I32),
                (31, Wire::I32),
                (32_767, Wire::True)
            ]
        );
        assert_eq!(r.position(), bytes.len());
    }

    /// An identifier outside 1 to 32767, a delta past the largest identifier
    /// and a type that the specification does not define are refused.
    #[test]
    fn field_headers_refuse_ids_and_types_outside_the_specification() {
        let next = |bytes: &[u8], last: i16| reader(bytes).field(&mut { last });
        refused(next(&[0x05, 0x00], 0), Kind::FieldId, 0); // identifier 0
        refused(next(&[0x05, 0x01], 0), Kind::FieldId, 0); // identifier -1
        refused(next(&[0x05, 0x80, 0x80, 0x04], 0), Kind::FieldId, 0); // 32768
        refused(next(&[0x15], 32_767), Kind::FieldId, 0); // delta past the end
        assert_eq!(
            next(&[0x15], 32_766).map(|f| f.map(|f| f.id)),
            Ok(Some(32_767))
        );
        for header in [0x10, 0x0e, 0x0f, 0x1e, 0x1f] {
            refused(next(&[header], 0), Kind::UnknownType, 0);
        }
        refused(next(&[], 0), Kind::Truncated, 0);
        refused(next(&[0x05], 0), Kind::Truncated, 1);
    }

    /// Binary and string values are a length and bytes; a length beyond the
    /// input, a length that is negative as an `i32` and bytes that are not
    /// UTF-8 are refused.
    #[test]
    fn binary_and_string_values_check_their_length_and_encoding() {
        let hello = [0x06, b'h', 0xc3, 0xa9, b'l', b'l', b'o'];
        assert_eq!(reader(&hello).string(at(Wire::Binary)), Ok("héllo"));
        assert_eq!(reader(&[0]).string(at(Wire::Binary)), Ok(""));
        refused(
            reader(&hello[..6]).string(at(Wire::Binary)),
            Kind::Truncated,
            1,
        );
        refused(
            reader(&[0x80, 0x80, 0x80, 0x80, 0x08, 0]).string(at(Wire::Binary)),
            Kind::Length,
            0,
        );
        refused(
            reader(&[0x02, 0xc3, 0x28]).string(at(Wire::Binary)),
            Kind::Utf8,
            0,
        );
        assert_eq!(reader(&[0x02, 0xc3, 0x28]).skip(at(Wire::Binary)), Ok(()));
        refused(reader(&hello).string(at(Wire::I32)), Kind::FieldType(1), 0);
    }

    /// A list header is one byte for up to 14 elements and a marker with a
    /// varint size from 15 on. A size beyond the remaining bytes, an unknown
    /// element type and an element type that the field does not declare are
    /// refused.
    #[test]
    fn list_headers_use_the_short_and_the_long_form() {
        for (count, header) in [(0, vec![0x05]), (14, vec![0xe5]), (15, vec![0xf5, 0x0f])] {
            let bytes = written(|w| {
                w.list(1, Wire::I32, count).expect("header");
                (0..count).for_each(|i| w.element_i32(i32::try_from(i).expect("small")));
            });
            assert_eq!(&bytes[1..=header.len()], &header[..]);
            let mut r = reader(&bytes);
            let f = r.field(&mut 0).expect("header").expect("field");
            let values = r.elements(f, Wire::I32, Reader::element_i32).expect("list");
            assert_eq!(values.len(), count);
            assert_eq!(r.position(), bytes.len());
        }
        let long = written(|w| {
            w.list(1, Wire::I32, 300).expect("header");
            (0..300).for_each(|_| w.element_i32(1));
        });
        assert_eq!(&long[1..4], [0xf5, 0xac, 0x02]);
        refused(reader(&[0x25, 0x00]).list(at(Wire::List)), Kind::Count, 0);
        refused(
            reader(&[0xf5, 0x03, 0, 0]).list(at(Wire::List)),
            Kind::Count,
            1,
        );
        assert_eq!(
            reader(&[0x25, 0, 0]).list(at(Wire::List)),
            Ok((2, Wire::I32))
        );
        for header in [0x10, 0x0e, 0x0f] {
            refused(reader(&[header]).list(at(Wire::List)), Kind::UnknownType, 0);
        }
        refused(
            reader(&[0xf5, 0x80, 0x80, 0x80, 0x80, 0x08]).list(at(Wire::List)),
            Kind::Length,
            1,
        );
        refused(
            reader(&[0x15, 0]).list(at(Wire::Set)),
            Kind::FieldType(1),
            0,
        );
        let mut r = reader(&[0x18, 0x00]);
        refused(
            r.elements(at(Wire::List), Wire::I32, Reader::element_i32),
            Kind::ElementType,
            0,
        );
    }

    /// A struct that holds every wire type is skipped to its stop, and each
    /// shorter prefix of it is refused.
    #[test]
    fn skip_follows_every_wire_type_and_refuses_each_cut() {
        let bytes = [
            0x13, 0x7f, // i8
            0x14, 0x02, // i16
            0x15, 0xfe, 0x01, // i32
            0x16, 0x80, 0x80, 0x04, // i64
            0x17, 1, 2, 3, 4, 5, 6, 7, 8, // double
            0x18, 0x02, b'o', b'k', // binary
            0x19, 0x38, 0x01, b'a', 0x00, 0x02, b'b', b'c', // list of three binary
            0x1a, 0x23, 0x02, 0x03, // set of two i8
            0x1b, 0x02, 0x58, 0x02, 0x01, b'x', 0x04, 0x01, b'y', // map of two pairs
            0x1b, 0x00, // empty map
            0x1c, 0x11, 0x00, // struct that holds a boolean field
            0x12, // boolean field, false
            0x19, 0x31, 0x01, 0x02, 0x01, // list of three booleans
            0x1d, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, // uuid
            0x00,
        ];
        let mut r = reader(&bytes);
        r.skip(at(Wire::Struct)).expect("complete value");
        assert_eq!(r.position(), bytes.len());
        for cut in 0..bytes.len() {
            let mut r = reader(&bytes[..cut]);
            let refusal = r.skip(at(Wire::Struct)).expect_err("cut value");
            assert!(refusal.offset <= cut, "{cut}: {refusal}");
        }
    }

    /// A receiver can raise or lower the depth for skipped containers.
    #[test]
    fn skip_obeys_the_declared_depth() {
        let lists = |n: usize| {
            let mut bytes = vec![0x19; n - 1];
            bytes.push(0x09);
            bytes
        };
        assert_eq!(reader(&lists(64)).skip(at(Wire::List)), Ok(()));
        refused(reader(&lists(65)).skip(at(Wire::List)), Kind::Depth, 64);
        assert_eq!(
            Reader::bounded(&lists(100), 4096, 100).skip(at(Wire::List)),
            Ok(())
        );
        refused(
            Reader::bounded(&lists(4), 4096, 3).skip(at(Wire::List)),
            Kind::Depth,
            3,
        );
        let structs = |n: usize| {
            let mut bytes = vec![0x1c; n - 1];
            bytes.extend(vec![0; n]);
            bytes
        };
        assert_eq!(reader(&structs(64)).skip(at(Wire::Struct)), Ok(()));
        refused(reader(&structs(65)).skip(at(Wire::Struct)), Kind::Depth, 64);
    }

    /// A map that declares more pairs than it has bytes, and a map whose key
    /// or value type is unknown, are refused.
    #[test]
    fn skip_refuses_maps_that_cannot_hold_their_pairs() {
        refused(reader(&[0x05, 0x55]).skip(at(Wire::Map)), Kind::Count, 0);
        refused(
            reader(&[0x01, 0x05]).skip(at(Wire::Map)),
            Kind::UnknownType,
            1,
        );
        refused(
            reader(&[0x01, 0x50]).skip(at(Wire::Map)),
            Kind::UnknownType,
            1,
        );
        assert_eq!(
            reader(&[0x01, 0x55, 0x02, 0x04]).skip(at(Wire::Map)),
            Ok(())
        );
    }

    impl Charge for u8 {
        const OCTETS: usize = 1;
    }

    impl Charge for i32 {
        const OCTETS: usize = 4;
    }

    impl Charge for u64 {
        const OCTETS: usize = 8;
    }

    impl Charge for &str {
        const OCTETS: usize = 16;
    }

    /// The charge of a list is taken from the allowance before its storage
    /// is reserved. The allowance falls with each list, and a refused list
    /// takes nothing from it.
    #[test]
    fn list_storage_is_charged_against_the_allowance() {
        let mut r = Reader::new(&[], 16);
        assert!(r.reserve::<i32>(4).is_ok());
        refused(r.reserve::<u8>(1), Kind::Allowance, 0);
        let mut r = Reader::new(&[], 16);
        refused(r.reserve::<u64>(3), Kind::Allowance, 0);
        refused(r.reserve::<u64>(usize::MAX), Kind::Allowance, 0);
        assert!(r.reserve::<u64>(2).is_ok());
        // A list of 4 `i32` elements is refused at its first element when 15
        // octets remain of the allowance, and reads when 16 remain.
        let bytes = [0x45, 0, 0, 0, 0];
        let mut r = Reader::new(&bytes, 15);
        refused(
            r.elements(at(Wire::List), Wire::I32, Reader::element_i32),
            Kind::Allowance,
            1,
        );
        let mut r = Reader::new(&bytes, 16);
        let read = r.elements(at(Wire::List), Wire::I32, Reader::element_i32);
        assert_eq!(read, Ok(vec![0; 4]));
    }

    /// A declared length or count beyond the allowance of the reader is
    /// refused before the bytes are counted, whether it is read or skipped;
    /// one within the allowance and beyond the bytes is refused as cut.
    #[test]
    fn declared_sizes_beyond_the_allowance_are_refused_first() {
        let hello = [0x06, b'h', 0xc3, 0xa9, b'l', b'l', b'o'];
        assert_eq!(Reader::new(&hello, 6).string(at(Wire::Binary)), Ok("héllo"));
        refused(
            Reader::new(&hello, 5).string(at(Wire::Binary)),
            Kind::Allowance,
            0,
        );
        refused(
            Reader::new(&hello, 5).skip(at(Wire::Binary)),
            Kind::Allowance,
            0,
        );
        let huge = [0xff, 0xff, 0xff, 0xff, 0x07];
        refused(reader(&huge).string(at(Wire::Binary)), Kind::Allowance, 0);
        refused(
            Reader::new(&huge, 1 << 31).string(at(Wire::Binary)),
            Kind::Truncated,
            5,
        );
        let skipped = [0xf5, 0xff, 0xff, 0xff, 0xff, 0x07];
        refused(reader(&skipped).skip(at(Wire::List)), Kind::Allowance, 1);
        let four = [0x45, 0, 0, 0, 0];
        assert_eq!(
            Reader::new(&four, 4).list(at(Wire::List)),
            Ok((4, Wire::I32))
        );
        refused(
            Reader::new(&four, 3).list(at(Wire::List)),
            Kind::Allowance,
            0,
        );
        refused(
            Reader::new(&[0x03, 0x55], 2).skip(at(Wire::Map)),
            Kind::Allowance,
            0,
        );
    }

    /// Booleans in lists are skipped as one byte whichever value they carry,
    /// as the specification requires of a reader.
    #[test]
    fn list_booleans_are_one_byte_and_both_element_types_read() {
        for header in [0x31, 0x32] {
            let bytes = [header, 1, 2, 1];
            let mut r = reader(&bytes);
            assert_eq!(r.skip(at(Wire::List)), Ok(()));
            assert_eq!(r.position(), 4);
        }
    }

    /// [`measure`] reports the length that a writer into a vector produces,
    /// and a list that an `i32` cannot count is refused where the largest
    /// list that it can count is written.
    #[test]
    fn the_writer_counts_its_bytes_and_refuses_lists_beyond_an_i32() {
        let build = |w: &mut Writer<'_>| -> Result<()> {
            let outer = w.begin();
            w.i64(1, -3);
            w.string(2, "héllo")?;
            w.bool(40, false);
            w.end(outer);
            Ok(())
        };
        let mut bytes = Vec::new();
        build(&mut Writer::new(&mut bytes)).expect("written");
        assert_eq!(measure(build), Ok(bytes.len()));

        let most = usize::try_from(i32::MAX).expect("pointer width");
        // The field header, the long list header and a size of five bytes.
        assert_eq!(measure(|w| w.list(1, Wire::I32, most)), Ok(7));
        let beyond = measure(|w| {
            w.list(1, Wire::I32, most)?;
            w.list(2, Wire::I32, most + 1)
        });
        refused(beyond, Kind::Length, 8);
    }

    /// A struct of nested structs and lists written by the writer reads
    /// back field by field.
    #[test]
    fn written_structs_read_back_field_by_field() {
        let bytes = written(|w| {
            let outer = w.begin();
            w.struct_field(1);
            let inner = w.begin();
            w.i64(2, -5);
            w.list(3, Wire::Binary, 2).expect("list");
            w.element_string("a").expect("string");
            w.element_string("é").expect("string");
            w.end(inner);
            w.string(2, "tail").expect("string");
            w.end(outer);
        });
        let mut r = reader(&bytes);
        let mut last = 0;
        let f = r.field(&mut last).expect("field").expect("some");
        f.expect(Wire::Struct).expect("struct");
        let mut inner = 0;
        let g = r.field(&mut inner).expect("field").expect("some");
        assert_eq!((g.id, r.i64(g)), (2, Ok(-5)));
        let g = r.field(&mut inner).expect("field").expect("some");
        let names = r.elements(g, Wire::Binary, Reader::element_str);
        assert_eq!(names, Ok(vec!["a", "é"]));
        assert_eq!(r.field(&mut inner), Ok(None));
        let f = r.field(&mut last).expect("field").expect("some");
        assert_eq!(r.string(f), Ok("tail"));
        assert_eq!(r.field(&mut last), Ok(None));
        assert_eq!(r.position(), bytes.len());
    }
}
