// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The `FlatBuffers` binary layout: root offset, tables and their vtables,
//! structures, vectors, strings and unions, as the internals document of
//! `google/flatbuffers` at `v25.2.10` (`docs/source/internals.md`) describes
//! them.
//!
//! [`Table`] is a borrowed view that checks each offset at the access that
//! follows it and allocates nothing. Every scalar lies at a multiple of its
//! size from the start of the buffer. A string is UTF-8 with its terminating
//! zero. The caller bounds offsets below the root. A field that a
//! vtable does not list is absent, and a field past those that the caller
//! names is never read. [`Builder`] writes each parent before its children,
//! so that every unsigned offset points forward.

// A batch reads these accessors a few times each, and passing their results
// out of a call costs more than their bodies do.
#![expect(
    clippy::inline_always,
    reason = "measured in retired instructions for each record batch"
)]

/// Why the bytes are not a readable buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// An offset, a vector or a string leaves the buffer.
    Bounds,
    /// A vtable leaves the buffer, is shorter than its header or has an odd
    /// size, or its table leaves the buffer.
    Vtable,
    /// A field lies outside its table.
    Field,
    /// A scalar, table, vtable or vector is not at a multiple of its alignment.
    Alignment,
    /// A string is not UTF-8.
    Utf8,
    /// A string has no terminating zero.
    Terminator,
    /// A union tag names no member, or a tag has no value.
    Union,
    /// An enumeration value names no member.
    Enumeration,
    /// A table lies too deep below the root.
    Depth,
}

/// A refused buffer: the fault and the offset in the buffer at which it lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    /// The fault.
    pub kind: Fault,
    /// Octets from the start of the buffer.
    pub at: usize,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let fault = match self.kind {
            Fault::Bounds => "offset or length outside the buffer",
            Fault::Vtable => "invalid vtable",
            Fault::Field => "field outside its table",
            Fault::Alignment => "misaligned value",
            Fault::Utf8 => "string is not UTF-8",
            Fault::Terminator => "unterminated string",
            Fault::Union => "invalid union",
            Fault::Enumeration => "unknown enumeration value",
            Fault::Depth => "tables nested too deep",
        };
        write!(f, "FlatBuffers {fault} at byte {}", self.at)
    }
}

impl std::error::Error for Refusal {}

type Result<T> = std::result::Result<T, Refusal>;

fn refuse<T>(kind: Fault, at: usize) -> Result<T> {
    Err(Refusal { kind, at })
}

/// The `N` octets of a scalar, whose alignment is its size.
fn scalar<const N: usize>(buf: &[u8], at: usize) -> Result<[u8; N]> {
    let Some(octets) = buf.get(at..).and_then(<[u8]>::first_chunk::<N>) else {
        return refuse(Fault::Bounds, at);
    };
    if !at.is_multiple_of(N) {
        return refuse(Fault::Alignment, at);
    }
    Ok(*octets)
}

fn length(buf: &[u8], at: usize) -> Result<usize> {
    let value = u32::from_le_bytes(scalar(buf, at)?);
    usize::try_from(value).or_else(|_range| refuse(Fault::Bounds, at))
}

/// The target of the unsigned offset at `at`.
fn follow(buf: &[u8], at: usize) -> Result<usize> {
    match at.checked_add(length(buf, at)?) {
        Some(target) if target < buf.len() => Ok(target),
        _ => refuse(Fault::Bounds, at),
    }
}

/// A table with its verified vtable.
#[derive(Clone, Copy, Debug)]
pub(super) struct Table<'a> {
    buf: &'a [u8],
    at: usize,
    slots: &'a [[u8; 2]],
    size: usize,
    remaining: usize,
}

impl<'a> Table<'a> {
    /// The root table of a buffer.
    #[cfg(test)]
    pub(super) fn root(buf: &'a [u8]) -> Result<Self> {
        Self::bounded(
            buf,
            isotrip_format::Amounts::PORTABLE[isotrip_format::Quantity::Depth],
        )
    }

    pub(super) fn bounded(buf: &'a [u8], depth: usize) -> Result<Self> {
        Self::new(buf, follow(buf, 0)?, depth)
    }

    fn new(buf: &'a [u8], at: usize, remaining: usize) -> Result<Self> {
        let back = i32::from_le_bytes(scalar(buf, at)?);
        let Some(start) = isize::try_from(back)
            .ok()
            .and_then(|back| at.checked_add_signed(back.checked_neg()?))
        else {
            return refuse(Fault::Vtable, at);
        };
        let Some(head) = buf.get(start..).and_then(<[u8]>::first_chunk::<4>) else {
            return refuse(Fault::Vtable, at);
        };
        if !start.is_multiple_of(2) {
            return refuse(Fault::Alignment, start);
        }
        let [a, b, c, d] = *head;
        let listed = usize::from(u16::from_le_bytes([a, b]));
        let size = usize::from(u16::from_le_bytes([c, d]));
        let entries = start
            .checked_add(listed)
            .and_then(|end| buf.get(start.checked_add(4)?..end));
        let Some(entries) = entries else {
            return refuse(Fault::Vtable, start);
        };
        let (slots, odd) = entries.as_chunks::<2>();
        let inside = at.checked_add(size).is_some_and(|end| end <= buf.len());
        if !odd.is_empty() || size < 4 || !inside {
            return refuse(Fault::Vtable, start);
        }
        Ok(Self {
            buf,
            at,
            slots,
            size,
            remaining,
        })
    }

    /// Where the field of `slot` lies, when the table holds it.
    fn field(&self, slot: usize, width: usize) -> Result<Option<usize>> {
        let offset = self
            .slots
            .get(slot)
            .map_or(0, |entry| usize::from(u16::from_le_bytes(*entry)));
        if offset == 0 {
            return Ok(None);
        }
        let end = offset.checked_add(width);
        match self.at.checked_add(offset) {
            Some(at) if offset >= 4 && end.is_some_and(|end| end <= self.size) => Ok(Some(at)),
            _ => refuse(Fault::Field, self.at),
        }
    }

    /// An inline scalar. The caller applies the default of an absent field.
    pub(super) fn scalar<const N: usize>(&self, slot: usize) -> Result<Option<[u8; N]>> {
        self.field(slot, N)?
            .map(|at| scalar(self.buf, at))
            .transpose()
    }

    /// A `short` enumeration whose members run from zero, its default, to one
    /// less than `members`.
    #[inline(always)]
    pub(super) fn member(&self, slot: usize, members: i16) -> Result<i16> {
        let Some(at) = self.field(slot, 2)? else {
            return Ok(0);
        };
        let value = i16::from_le_bytes(scalar(self.buf, at)?);
        if (0..members).contains(&value) {
            Ok(value)
        } else {
            refuse(Fault::Enumeration, at)
        }
    }

    /// Check a byte enumeration whose default is zero.
    pub(super) fn byte_member(&self, slot: usize, members: u8) -> Result<()> {
        if let Some(at) = self.field(slot, 1)?
            && self.buf[at] >= members
        {
            return refuse(Fault::Enumeration, at);
        }
        Ok(())
    }

    fn offset(&self, slot: usize) -> Result<Option<usize>> {
        self.field(slot, 4)?
            .map(|at| follow(self.buf, at))
            .transpose()
    }

    fn child(&self, at: usize) -> Result<Self> {
        let Some(left) = self.remaining.checked_sub(1) else {
            return refuse(Fault::Depth, at);
        };
        Self::new(self.buf, at, left)
    }

    #[inline(always)]
    pub(super) fn table(&self, slot: usize) -> Result<Option<Self>> {
        self.offset(slot)?.map(|at| self.child(at)).transpose()
    }

    /// The union whose tag is at `slot` and whose value is at the next slot.
    /// Tags run from one to `members`; zero is an unset union.
    #[inline(always)]
    pub(super) fn union(&self, slot: usize, members: u8) -> Result<Option<(u8, Self)>> {
        let tag = self.scalar::<1>(slot)?.map_or(0, |[tag]| tag);
        if tag == 0 {
            return Ok(None);
        }
        if tag > members {
            return refuse(Fault::Union, self.at);
        }
        match self.table(slot.saturating_add(1))? {
            Some(value) => Ok(Some((tag, value))),
            None => refuse(Fault::Union, self.at),
        }
    }

    pub(super) fn string(&self, slot: usize) -> Result<Option<&'a str>> {
        let Some(at) = self.offset(slot)? else {
            return Ok(None);
        };
        let count = length(self.buf, at)?;
        let Some((text, rest)) = at
            .checked_add(4)
            .and_then(|start| self.buf.get(start..))
            .and_then(|bytes| bytes.split_at_checked(count))
        else {
            return refuse(Fault::Bounds, at);
        };
        match rest.first() {
            Some(0) => (),
            Some(_) => return refuse(Fault::Terminator, at),
            None => return refuse(Fault::Bounds, at),
        }
        match std::str::from_utf8(text) {
            Ok(text) => Ok(Some(text)),
            Err(error) => refuse(Fault::Utf8, at.saturating_add(4 + error.valid_up_to())),
        }
    }

    /// The position of the first element of a vector and the octets from that
    /// element to the last, all inside the buffer.
    fn vector(&self, slot: usize, width: usize, align: usize) -> Result<Option<(usize, &'a [u8])>> {
        let Some(at) = self.offset(slot)? else {
            return Ok(None);
        };
        let count = length(self.buf, at)?;
        let elements = at.checked_add(4).and_then(|start| {
            let end = start.checked_add(count.checked_mul(width)?)?;
            Some((start, self.buf.get(start..end)?))
        });
        let Some((start, elements)) = elements else {
            return refuse(Fault::Bounds, at);
        };
        if count != 0 && !start.is_multiple_of(align) {
            return refuse(Fault::Alignment, start);
        }
        Ok(Some((start, elements)))
    }

    /// A vector of structures or scalars of `N` octets each.
    #[inline(always)]
    pub(super) fn structs<const N: usize>(
        &self,
        slot: usize,
        align: usize,
    ) -> Result<Option<&'a [[u8; N]]>> {
        Ok(self
            .vector(slot, N, align)?
            .map(|(_, elements)| elements.as_chunks::<N>().0))
    }

    /// A vector of tables.
    pub(super) fn tables(&self, slot: usize) -> Result<Option<Tables<'a>>> {
        Ok(self.vector(slot, 4, 4)?.map(|(start, elements)| Tables {
            table: *self,
            start,
            count: elements.len() / 4,
        }))
    }
}

/// A vector of tables. Each element is checked when it is taken.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tables<'a> {
    table: Table<'a>,
    start: usize,
    count: usize,
}

impl<'a> Tables<'a> {
    pub(super) fn iter(self) -> impl ExactSizeIterator<Item = Result<Table<'a>>> {
        (0..self.count).map(move |i| {
            // `vector` has placed all elements inside the buffer.
            let at = follow(self.table.buf, self.start + 4 * i)?;
            self.table.child(at)
        })
    }
}

/// An offset that awaits its target.
#[derive(Clone, Copy, Debug)]
pub(super) struct At(usize);

/// The offset to the root table.
pub(super) const ROOT: At = At(0);

/// The element offsets of a written vector of tables, in order.
#[derive(Debug)]
pub(super) struct Elements {
    next: usize,
    end: usize,
}

impl Iterator for Elements {
    type Item = At;

    fn next(&mut self) -> Option<At> {
        (self.next < self.end).then(|| {
            let at = At(self.next);
            self.next += 4;
            at
        })
    }
}

/// The content of one slot of a written table.
#[derive(Clone, Copy, Debug)]
pub(super) enum Value {
    /// The field holds its default or nothing.
    Absent,
    U8(u8),
    I16(i16),
    I32(i32),
    I64(i64),
    /// An offset to a table, vector or string written afterwards.
    Offset,
}

impl Value {
    fn width(self) -> usize {
        match self {
            Self::Absent => 0,
            Self::U8(_) => 1,
            Self::I16(_) => 2,
            Self::I32(_) | Self::Offset => 4,
            Self::I64(_) => 8,
        }
    }
}

/// An offset or length of the buffer. A buffer that outgrows the format is
/// longer than any length that its caller can frame.
fn word(value: usize) -> [u8; 4] {
    u32::try_from(value).unwrap_or(u32::MAX).to_le_bytes()
}

/// The most slots of a written table.
const SLOTS: usize = 9;

/// The offset of each value within a table that starts at `at`, and the vtable
/// that lists them. Each value takes the first place after the vtable offset
/// that its width allows, the widest first.
fn layout<const N: usize>(
    at: usize,
    listed: usize,
    values: [Value; N],
) -> ([usize; N], [u8; 4 + 2 * SLOTS]) {
    let mut inside = [0; N];
    let mut size = 4;
    let mut left = values.iter().filter(|value| value.width() != 0).count();
    while left != 0 {
        let next = [8, 4, 2, 1]
            .into_iter()
            .filter(|&width| (at + size).is_multiple_of(width))
            .find_map(|width| {
                let slot = (0..N).find(|&i| inside[i] == 0 && values[i].width() == width)?;
                Some((slot, width))
            });
        if let Some((slot, width)) = next {
            inside[slot] = size;
            size += width;
            left -= 1;
        } else {
            size += 1;
        }
    }
    let mut vtable = [0; 4 + 2 * SLOTS];
    let entries = [4 + 2 * listed, size]
        .into_iter()
        .chain(inside.into_iter().take(listed));
    for (target, entry) in vtable.as_chunks_mut::<2>().0.iter_mut().zip(entries) {
        // At most `SLOTS` slots of 8 octets each fit these numbers.
        *target = u16::try_from(entry).unwrap_or(u16::MAX).to_le_bytes();
    }
    (inside, vtable)
}

/// A buffer under construction.
#[derive(Debug)]
pub(super) struct Builder {
    bytes: Vec<u8>,
    /// Where the latest distinct vtables start; zero marks an unused place.
    vtables: [usize; 8],
    /// Offsets to the one empty table that ends the buffer.
    empty_tables: Vec<At>,
    /// Offsets to the one empty vector that ends the buffer.
    empty_vectors: Vec<At>,
}

impl Builder {
    pub(super) fn new(capacity: usize) -> Self {
        let mut bytes = Vec::with_capacity(capacity);
        bytes.extend([0; 4]);
        Self {
            bytes,
            vtables: [0; 8],
            empty_tables: Vec::new(),
            empty_vectors: Vec::new(),
        }
    }

    fn pad(&mut self, length: usize) {
        self.bytes.resize(length, 0);
    }

    /// Overwrite octets that this builder has already written.
    fn put(&mut self, at: usize, octets: &[u8]) {
        if let Some(target) = self.bytes.get_mut(at..at + octets.len()) {
            target.copy_from_slice(octets);
        }
    }

    fn point(&mut self, from: At, to: usize) {
        self.put(from.0, &word(to - from.0));
    }

    /// Write a table, one value for each slot from zero, and return where each
    /// value lies.
    ///
    /// A table shares the vtable of an earlier one that lists the same fields
    /// at the same places, when that vtable follows the offset to the table.
    /// Each table and its vtable then follow that offset, as a reader needs
    /// that takes the rest of the buffer at each offset.
    pub(super) fn table<const N: usize>(&mut self, from: At, values: [Value; N]) -> [At; N] {
        const { assert!(N <= SLOTS) }
        let listed = values
            .iter()
            .rposition(|value| value.width() != 0)
            .map_or(0, |last| last + 1);
        let length = 4 + 2 * listed;
        let mut at = self.bytes.len().next_multiple_of(4);
        let (mut inside, mut vtable) = layout(at, listed, values);
        // Sharing keeps the buffer small. An earlier vtable is shared only
        // behind `from`: a reader that takes the rest of the buffer at each
        // offset cannot reach one before it.
        let shared = self.vtables.iter().copied().find(|&start| {
            start > from.0 && self.bytes.get(start..start + length) == Some(&vtable[..length])
        });
        let start = if let Some(start) = shared {
            start
        } else {
            // A vtable has an even length, so it ends where its table starts.
            at = (self.bytes.len() + length).next_multiple_of(4);
            (inside, vtable) = layout(at, listed, values);
            let start = at - length;
            self.pad(start);
            self.bytes.extend_from_slice(&vtable[..length]);
            self.vtables.rotate_right(1);
            self.vtables[0] = start;
            start
        };
        self.point(from, at);
        self.pad(at);
        // The table lies after its vtable.
        self.bytes.extend(word(at - start));
        let size = u16::from_le_bytes([vtable[2], vtable[3]]);
        self.pad(at + usize::from(size));
        for (offset, value) in inside.iter().zip(values) {
            let target = at + offset;
            match value {
                Value::Absent | Value::Offset => (),
                Value::U8(v) => self.put(target, &[v]),
                Value::I16(v) => self.put(target, &v.to_le_bytes()),
                Value::I32(v) => self.put(target, &v.to_le_bytes()),
                Value::I64(v) => self.put(target, &v.to_le_bytes()),
            }
        }
        inside.map(|offset| At(at + offset))
    }

    /// Pad so that the count of a vector falls at a multiple of four and its
    /// first element at a multiple of `align`, then write the count.
    fn count(&mut self, from: At, count: usize, align: usize) {
        let start = (self.bytes.len() + 4).next_multiple_of(align.max(4));
        self.pad(start - 4);
        self.point(from, start - 4);
        self.bytes.extend(word(count));
    }

    pub(super) fn string(&mut self, from: At, text: &str) {
        self.count(from, text.len(), 4);
        self.bytes.extend_from_slice(text.as_bytes());
        self.bytes.push(0);
    }

    /// Write a vector of tables, each of which the caller writes afterwards.
    pub(super) fn tables(&mut self, from: At, count: usize) -> Elements {
        self.count(from, count, 4);
        let next = self.bytes.len();
        let end = next + 4 * count;
        self.pad(end);
        Elements { next, end }
    }

    /// Point `from` at a table without fields, which all such offsets share.
    pub(super) fn empty_table(&mut self, from: At) {
        self.empty_tables.push(from);
    }

    /// Point `from` at a vector without elements, which all such offsets share.
    pub(super) fn empty_vector(&mut self, from: At) {
        self.empty_vectors.push(from);
    }

    pub(super) fn structs<const N: usize>(
        &mut self,
        from: At,
        align: usize,
        items: impl ExactSizeIterator<Item = [u8; N]>,
    ) {
        self.count(from, items.len(), align);
        for item in items {
            self.bytes.extend(item);
        }
    }

    /// The buffer, padded to a multiple of eight octets.
    pub(super) fn finish(mut self) -> Vec<u8> {
        let empty = std::mem::take(&mut self.empty_tables);
        if let Some((&first, others)) = empty.split_first() {
            self.table(first, []);
            let target = self.bytes.len() - 4;
            for &from in others {
                self.point(from, target);
            }
        }
        let empty = std::mem::take(&mut self.empty_vectors);
        if let Some((&first, others)) = empty.split_first() {
            self.count(first, 0, 4);
            let target = self.bytes.len() - 4;
            for &from in others {
                self.point(from, target);
            }
        }
        self.pad(self.bytes.len().next_multiple_of(8));
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table with a string and a vector of one eight-octet element.
    const SAMPLE: [u8; 48] = [
        12, 0, 0, 0, // root
        8, 0, 12, 0, 4, 0, 8, 0, // vtable
        8, 0, 0, 0, 8, 0, 0, 0, 16, 0, 0, 0, // table
        2, 0, 0, 0, b'h', b'i', 0, 0, // string
        0, 0, 0, 0, // padding
        1, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, // vector
    ];

    fn sample(bytes: &[u8]) -> Result<(&str, u64)> {
        let table = Table::root(bytes)?;
        let text = table.string(0)?.unwrap_or_default();
        let items = table.structs::<8>(1, 8)?.unwrap_or_default();
        Ok((text, items.iter().copied().map(u64::from_le_bytes).sum()))
    }

    #[test]
    fn each_damaged_offset_or_length_is_refused() {
        assert_eq!(sample(&SAMPLE), Ok(("hi", 7)));
        for (changes, kind, at) in [
            (&[(0, 200)][..], Fault::Bounds, 0),
            (&[(0, 13)], Fault::Alignment, 13),
            // The vtable starts before the buffer, or ends after it.
            (&[(12, 100)], Fault::Vtable, 12),
            (&[(4, 200)], Fault::Vtable, 4),
            (&[(4, 2)], Fault::Vtable, 4),
            (&[(4, 7)], Fault::Vtable, 4),
            (&[(6, 200)], Fault::Vtable, 4),
            (&[(8, 12)], Fault::Field, 12),
            (&[(8, 2)], Fault::Field, 12),
            (&[(8, 5)], Fault::Alignment, 17),
            (&[(16, 9)], Fault::Alignment, 25),
            (&[(24, 200)], Fault::Bounds, 24),
            (&[(24, 1)], Fault::Terminator, 24),
            (&[(29, 0xff)], Fault::Utf8, 29),
            (&[(36, 2)], Fault::Bounds, 36),
            (
                &[(36, 255), (37, 255), (38, 255), (39, 255)],
                Fault::Bounds,
                36,
            ),
            // A count at 32 puts its eight-octet element at 36.
            (&[(20, 12), (32, 1)], Fault::Alignment, 36),
        ] {
            let mut bytes = SAMPLE;
            for &(index, value) in changes {
                bytes[index] = value;
            }
            assert_eq!(sample(&bytes), Err(Refusal { kind, at }), "{changes:?}");
        }
        for end in 0..SAMPLE.len() {
            assert!(sample(&SAMPLE[..end]).is_err(), "{end}");
        }
    }

    #[test]
    fn built_values_read_back_with_omitted_and_stored_defaults() {
        let mut builder = Builder::new(0);
        let [_, _, _, _, text, items, _, member, empty] = builder.table(
            ROOT,
            [
                Value::Absent,
                Value::I16(0),
                Value::I32(-3),
                Value::I64(i64::MIN),
                Value::Offset,
                Value::Offset,
                Value::U8(2),
                Value::Offset,
                Value::Offset,
            ],
        );
        builder.string(text, "\u{e9}");
        builder.structs(items, 8, [[1; 16], [2; 16]].into_iter());
        builder.table(member, [Value::U8(9)]);
        let mut elements = builder.tables(empty, 2);
        for (value, at) in [4, 5].into_iter().zip(&mut elements) {
            builder.table(at, [Value::I32(value)]);
        }
        let bytes = builder.finish();
        assert!(bytes.len().is_multiple_of(8));

        let table = Table::root(&bytes).expect("root");
        assert_eq!(table.scalar::<2>(0), Ok(None));
        assert_eq!(table.scalar(1), Ok(Some(0_i16.to_le_bytes())));
        assert_eq!(table.scalar(2), Ok(Some((-3_i32).to_le_bytes())));
        assert_eq!(table.scalar(3), Ok(Some(i64::MIN.to_le_bytes())));
        assert_eq!(table.string(4), Ok(Some("\u{e9}")));
        assert_eq!(table.structs::<16>(5, 8), Ok(Some(&[[1; 16], [2; 16]][..])));
        let (tag, value) = table.union(6, 2).expect("union").expect("set");
        assert_eq!((tag, value.scalar(0)), (2, Ok(Some([9]))));
        let values: Vec<_> = table
            .tables(8)
            .expect("vector")
            .expect("present")
            .iter()
            .map(|item| item.and_then(|t| t.scalar(0)))
            .collect();
        assert_eq!(
            values,
            [Ok(Some(4_i32.to_le_bytes())), Ok(Some(5_i32.to_le_bytes()))]
        );
        // A slot past the vtable is absent, as a later field is to this reader.
        assert_eq!(table.string(40), Ok(None));
    }

    #[test]
    fn a_shared_vtable_reads_before_and_after_the_offset_to_its_table() {
        // A root table with offsets to two tables that share one vtable.
        let before = [
            20, 0, 0, 0, // root
            6, 0, 8, 0, 4, 0, 0, 0, // shared vtable
            8, 0, 12, 0, 4, 0, 8, 0, // root vtable
            8, 0, 0, 0, 8, 0, 0, 0, 12, 0, 0, 0, // root table
            28, 0, 0, 0, 7, 0, 0, 0, // first
            36, 0, 0, 0, 9, 0, 0, 0, // second
        ];
        let after = [
            12, 0, 0, 0, // root
            8, 0, 12, 0, 4, 0, 8, 0, // root vtable
            8, 0, 0, 0, 8, 0, 0, 0, 12, 0, 0, 0, // root table
            0xf0, 0xff, 0xff, 0xff, 7, 0, 0, 0, // first
            0xf8, 0xff, 0xff, 0xff, 9, 0, 0, 0, // second
            6, 0, 8, 0, 4, 0, 0, 0, // shared vtable
        ];
        for bytes in [&before[..], &after[..]] {
            let root = Table::root(bytes).expect("root");
            let values = [0, 1].map(|slot| {
                let table = root.table(slot).expect("table").expect("present");
                table.scalar(0)
            });
            assert_eq!(
                values,
                [Ok(Some(7_u32.to_le_bytes())), Ok(Some(9_u32.to_le_bytes()))]
            );
        }
    }

    #[test]
    fn the_writer_shares_a_vtable_only_behind_the_offset_to_its_table() {
        let mut builder = Builder::new(0);
        let [first, second, third] = builder.table(ROOT, [Value::Offset; 3]);
        builder.table(first, [Value::I32(1)]);
        builder.table(second, [Value::I32(2)]);
        let [nested] = builder.table(third, [Value::Offset]);
        builder.table(nested, [Value::I32(3)]);
        let bytes = builder.finish();
        let root = Table::root(&bytes).expect("root");
        let [one, two, three] =
            [0, 1, 2].map(|slot| root.table(slot).expect("table").expect("present"));
        let nested = three.table(0).expect("table").expect("present");
        let vtable = |table: Table<'_>| table.slots.as_ptr();
        // Both offsets in the root lie before the vtable of the first table.
        // The offset in the third table lies behind it.
        assert_eq!(vtable(one), vtable(two));
        assert_ne!(vtable(nested), vtable(one));
    }

    #[test]
    fn empty_values_are_written_once_and_read_from_each_offset() {
        let mut builder = Builder::new(0);
        let [first, second, third, fourth] = builder.table(ROOT, [Value::Offset; 4]);
        builder.empty_table(first);
        builder.empty_vector(second);
        builder.empty_table(third);
        builder.empty_vector(fourth);
        let bytes = builder.finish();
        let table = Table::root(&bytes).expect("root");
        for slot in [0, 2] {
            let empty = table.table(slot).expect("table").expect("present");
            assert_eq!(empty.scalar::<1>(0), Ok(None));
        }
        for slot in [1, 3] {
            let empty = table.tables(slot).expect("vector").expect("present");
            assert_eq!(empty.iter().len(), 0);
        }
    }

    #[test]
    fn a_union_needs_a_known_tag_and_a_value() {
        let union = |tag, value| {
            let mut builder = Builder::new(0);
            let [_, at] = builder.table(ROOT, [Value::U8(tag), value]);
            if matches!(value, Value::Offset) {
                builder.table(at, []);
            }
            let bytes = builder.finish();
            Table::root(&bytes)
                .and_then(|table| Ok(table.union(0, 2)?.map(|(tag, _)| tag)))
                .map_err(|refusal| refusal.kind)
        };
        assert_eq!(union(2, Value::Offset), Ok(Some(2)));
        assert_eq!(union(0, Value::Absent), Ok(None));
        assert_eq!(union(3, Value::Offset), Err(Fault::Union));
        assert_eq!(union(2, Value::Absent), Err(Fault::Union));
    }

    #[test]
    fn an_enumeration_value_outside_its_members_is_refused() {
        let member = |value| {
            let mut builder = Builder::new(0);
            builder.table(ROOT, [Value::I16(value)]);
            let bytes = builder.finish();
            Table::root(&bytes)
                .and_then(|table| table.member(0, 2))
                .map_err(|refusal| refusal.kind)
        };
        assert_eq!(member(1), Ok(1));
        for outside in [2, -1] {
            assert_eq!(member(outside), Err(Fault::Enumeration));
        }
    }

    #[test]
    fn tables_are_followed_to_a_bounded_depth() {
        let limit = 3;
        let follow = |links: usize| {
            let mut builder = Builder::new(0);
            let mut at = ROOT;
            for _ in 0..links {
                [at] = builder.table(at, [Value::Offset]);
            }
            builder.table(at, []);
            let bytes = builder.finish();
            let mut table = Table::bounded(&bytes, limit)?;
            while let Some(next) = table.table(0)? {
                table = next;
            }
            Ok::<_, Refusal>(())
        };
        assert_eq!(follow(limit), Ok(()));
        assert_eq!(follow(limit + 1).map_err(|r| r.kind), Err(Fault::Depth));
    }
}
