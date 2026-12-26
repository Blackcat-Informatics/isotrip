// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Little-endian Arrow IPC V5. A schema precedes every batch and one
//! explicit continuation marker with a zero length terminates the stream.

mod flatbuffers;
mod format;
#[cfg(test)]
mod tests;
mod writer;
pub use flatbuffers::{Fault, Refusal};
pub(super) use writer::{write, write_matrix};

use super::{
    Cell, Columns, Error, Field, Kind, Meter, Quantity, Result, Row, Table, ensure, number, size,
    take, word,
};
use format::{Buffer, FieldNode, Header, KeyValue, Message, RecordBatch, Schema, Type};

const CONTINUE: [u8; 4] = [255; 4];

// Most tables have no metadata; they pay a test and no call.
#[expect(
    clippy::inline_always,
    reason = "measured in retired instructions for each record batch"
)]
#[inline(always)]
fn metadata<'a>(
    values: Option<impl Iterator<Item = std::result::Result<KeyValue<'a>, Refusal>>>,
    meter: &mut Meter<'_>,
) -> Result<()> {
    match values {
        Some(values) => entries(values, meter),
        None => Ok(()),
    }
}

fn entries<'a>(
    values: impl Iterator<Item = std::result::Result<KeyValue<'a>, Refusal>>,
    meter: &mut Meter<'_>,
) -> Result<()> {
    for item in values {
        meter.charge(Quantity::Work, 1)?;
        let (key, value) = item?.pair()?;
        let key = key.ok_or(Error::Invalid("metadata key"))?;
        let value = value.unwrap_or_default();
        meter.charge(Quantity::Work, key.len().saturating_add(value.len()))?;
        if key.starts_with("ARROW:extension:") {
            return Err(Error::Unsupported("extension type"));
        }
    }
    Ok(())
}

fn message<'a>(
    input: &mut &'a [u8],
    meter: &mut Meter<'_>,
) -> Result<Option<(Header<'a>, &'a [u8])>> {
    meter.charge(Quantity::Work, 1)?;
    ensure(word(input)? == CONTINUE, "missing IPC continuation")?;
    let length = number(input)?;
    if length == 0 {
        return Ok(None);
    }
    ensure(length.is_multiple_of(8), "IPC metadata alignment")?;
    let msg = Message::read(take(input, length)?)?;
    ensure(msg.version()? == format::V5, "IPC version")?;
    metadata(msg.custom_metadata()?, meter)?;
    let header = msg
        .header()?
        .ok_or_else(|| Error::Invalid("missing message header"))?;
    let length = size(msg.body_length()?)?;
    ensure(length.is_multiple_of(8), "IPC body alignment")?;
    Ok(Some((header, take(input, length)?)))
}

fn field(
    actual: format::Field<'_>,
    name: &str,
    nullable: bool,
    meter: &mut Meter<'_>,
) -> Result<()> {
    ensure(
        actual.name()? == Some(name) && actual.nullable()? == nullable,
        "IPC field name or nullability",
    )?;
    if actual.has_dictionary()? {
        return Err(Error::Unsupported("IPC dictionary"));
    }
    metadata(actual.custom_metadata()?, meter)
}

fn schema(actual: Schema<'_>, columns: Columns<'_>, meter: &mut Meter<'_>) -> Result<()> {
    ensure(actual.endianness()? == format::LITTLE, "IPC byte order")?;
    metadata(actual.custom_metadata()?, meter)?;
    if actual.features()?.is_some_and(|v| !v.is_empty()) {
        return Err(Error::Unsupported("IPC schema features"));
    }
    let fields = actual.fields()?.ok_or(Error::Invalid("missing fields"))?;
    ensure(fields.len() == columns.len(), "IPC field count")?;
    for (i, (item, col)) in fields.zip(columns.iter()).enumerate() {
        meter.at.field = Some(i);
        let item = item?;
        field(item, &col.name, col.nullable, meter)?;
        let children = item.children()?;
        let count = children.as_ref().map_or(0, ExactSizeIterator::len);
        ensure(
            count == usize::from(matches!(col.kind, Kind::List)),
            "IPC children",
        )?;
        match (item.physical()?, col.kind) {
            (Some(Type::Utf8), Kind::Text | Kind::Enum(_)) => (),
            (
                Some(Type::Decimal {
                    precision,
                    scale,
                    bit_width,
                }),
                Kind::Scaled {
                    scale: expected, ..
                },
            ) => ensure(
                scale == i32::from(*expected) && precision == 8 && bit_width == 128,
                "decimal parameters",
            )?,
            (Some(Type::Timestamp { unit, timezone }), Kind::Utc) => ensure(
                unit == format::MILLISECOND && timezone == Some("UTC"),
                "timestamp parameters",
            )?,
            (Some(Type::List), Kind::List) => {
                let child = children
                    .and_then(|mut v| v.next())
                    .ok_or(Error::Invalid("missing list child"))??;
                field(child, "element", true, meter)?;
                ensure(
                    matches!(child.physical()?, Some(Type::Utf8))
                        && child.children()?.is_none_or(|v| v.len() == 0),
                    "list child type",
                )?;
            }
            _ => return Err(Error::Invalid("IPC field type")),
        }
    }
    meter.at.field = None;
    Ok(())
}

pub(super) fn overlay(mut bytes: &[u8], columns: Columns<'_>, meter: &mut Meter<'_>) -> Result<()> {
    let Some((Header::Schema(s), [])) = message(&mut bytes, meter)? else {
        return Err(Error::Invalid("Parquet Arrow schema"));
    };
    ensure(bytes.is_empty(), "surplus Arrow schema bytes")?;
    schema(s, columns, meter)
}

/// The kind and nullability of column `i`. Not [`Columns::iter`], which
/// allocates each matrix column name; only the schema needs the names.
fn shape(columns: Columns<'_>, i: usize) -> (&Kind, bool) {
    match columns {
        Columns::Profile(fields) => (&fields[i].kind, fields[i].nullable),
        Columns::Matrix(_) => (&Kind::Text, false),
    }
}

pub(super) fn read(
    mut input: &[u8],
    fields: Option<&[Field]>,
    meter: &mut Meter<'_>,
) -> Result<Table> {
    let Some((Header::Schema(s), [])) = message(&mut input, meter)? else {
        return Err(Error::Invalid("expected IPC schema"));
    };
    let width = s.fields()?.map_or(0, |v| v.len());
    meter.columns(width)?;
    let columns = fields.map_or(Columns::Matrix(width), Columns::Profile);
    schema(s, columns, meter)?;
    let mut rows = Vec::new();
    while let Some((header, body)) = message(&mut input, meter)? {
        let Header::RecordBatch(batch) = header else {
            return Err(Error::Invalid("expected record batch"));
        };
        ensure(width != 0, "batch with empty schema")?;
        let n = size(batch.length()?)?;
        meter.rows(n, width)?;
        let start = rows.len();
        let mut buffers = Batch::new(batch, body)?;
        // Nothing is reserved for a row count that the stream does not hold.
        buffers.admit(columns, n, start, meter)?;
        rows.extend((0..n).map(|_| Vec::with_capacity(width)));
        for i in 0..columns.len() {
            meter.at.field = Some(i);
            let (kind, nullable) = shape(columns, i);
            buffers.column(kind, nullable, &mut rows[start..], start, meter)?;
            meter.at.field = None;
            meter.at.row = None;
        }
        buffers.finish()?;
    }
    ensure(input.is_empty(), "trailing IPC data")?;
    ensure(
        fields.is_some() || !rows.is_empty() || width == 0,
        "empty matrix schema",
    )?;
    Ok(rows)
}

#[derive(Clone, Copy)]
struct Batch<'a> {
    nodes: &'a [[u8; 16]],
    buffers: &'a [[u8; 16]],
    body: &'a [u8],
    node: usize,
    buffer: usize,
    end: usize,
}

fn valid(bits: &[u8], i: usize) -> bool {
    bits.is_empty() || bits[i / 8] & (1 << (i % 8)) != 0
}

/// Clear bits among the first `n` of a bitmap that holds at least `n` bits.
fn nulls(bits: &[u8], n: usize) -> usize {
    let (words, octets) = bits[..n / 8].as_chunks::<8>();
    let last = bits
        .get(n / 8)
        .map_or(0, |octet| octet & ((1 << (n % 8)) - 1));
    let set = words
        .iter()
        .map(|word| u64::from_le_bytes(*word).count_ones() as usize)
        .sum::<usize>()
        + octets
            .iter()
            .map(|octet| octet.count_ones() as usize)
            .sum::<usize>()
        + last.count_ones() as usize;
    n - set
}

/// The first `n + 1` offsets when they start at zero and never decrease.
/// `None` leaves the refusal to the checked reader in [`Batch::offsets`].
fn ascending(bytes: &[u8], n: usize) -> Option<Vec<usize>> {
    let words = bytes.as_chunks::<4>().0.get(..=n)?;
    let mut previous = 0;
    let mut ordered = true;
    let values = words
        .iter()
        .map(|word| {
            let next = i32::from_le_bytes(*word);
            ordered &= next >= previous;
            previous = next;
            next.unsigned_abs() as usize
        })
        .collect::<Vec<_>>();
    (ordered && values.first() == Some(&0)).then_some(values)
}

/// A buffer of `length` octets holds the `n + 1` offsets of `n` slots.
fn offset_length(length: usize, n: usize) -> Result<()> {
    let needed = n
        .checked_add(1)
        .and_then(|slots| slots.checked_mul(4))
        .ok_or_else(|| Error::Limit(Quantity::Scratch))?;
    ensure(length >= needed, "IPC offset buffer length")
}

/// A value buffer of `length` octets holds `n` values of `width` octets. The
/// refusal names the first row without its value, as [`fixed`] reads them.
fn whole(length: usize, width: usize, n: usize, start: usize, meter: &mut Meter<'_>) -> Result<()> {
    if length / width < n {
        meter.at.row = Some(start + length / width);
        return Err(Error::Invalid("truncated field"));
    }
    Ok(())
}

/// Decode one `N`-octet little-endian value per row. A buffer shorter than
/// the rows reports its first missing value through the octet reader.
fn fixed<const N: usize>(
    bytes: &[u8],
    bits: &[u8],
    rows: &mut [Row],
    start: usize,
    meter: &mut Meter<'_>,
    cell: impl Fn([u8; N]) -> Result<Cell>,
) -> Result<()> {
    let (words, mut rest) = bytes.as_chunks::<N>();
    for (i, row) in rows.iter_mut().enumerate() {
        meter.at.row = Some(start + i);
        meter.stop.check()?;
        let raw = match words.get(i) {
            Some(raw) => *raw,
            None => word(&mut rest)?,
        };
        row.push(if valid(bits, i) {
            cell(raw)?
        } else {
            Cell::Null
        });
    }
    Ok(())
}

impl<'a> Batch<'a> {
    fn new(batch: RecordBatch<'a>, body: &'a [u8]) -> Result<Self> {
        if batch.has_compression()?
            || batch
                .variadic_buffer_counts()?
                .is_some_and(|v| !v.is_empty())
        {
            return Err(Error::Unsupported("IPC compression or variadic buffers"));
        }
        Ok(Self {
            nodes: batch
                .nodes()?
                .ok_or_else(|| Error::Invalid("missing nodes"))?,
            buffers: batch
                .buffers()?
                .ok_or_else(|| Error::Invalid("missing buffers"))?,
            body,
            node: 0,
            buffer: 0,
            end: 0,
        })
    }

    fn node(&mut self) -> Result<FieldNode> {
        let node = self
            .nodes
            .get(self.node)
            .map(|octets| FieldNode::from(*octets))
            .ok_or_else(|| Error::Invalid("missing node"))?;
        self.node += 1;
        Ok(node)
    }

    /// Check that the nodes and buffers hold `n` rows: each column's node
    /// declares them, and its offsets or values reach that far. Values are
    /// left to [`Self::column`].
    fn admit(
        mut self,
        columns: Columns<'_>,
        n: usize,
        start: usize,
        meter: &mut Meter<'_>,
    ) -> Result<()> {
        for i in 0..columns.len() {
            let (kind, _) = shape(columns, i);
            meter.at.field = Some(i);
            meter.stop.check()?;
            ensure(size(self.node()?.length)? == n, "IPC node length")?;
            self.buffer()?;
            let primary = self.buffer()?.len();
            match *kind {
                Kind::Text | Kind::Enum(_) => {
                    offset_length(primary, n)?;
                    self.buffer()?;
                }
                Kind::List => {
                    offset_length(primary, n)?;
                    self.node()?;
                    for _ in 0..3 {
                        self.buffer()?;
                    }
                }
                Kind::Utc => whole(primary, 8, n, start, meter)?,
                Kind::Scaled { .. } => whole(primary, 16, n, start, meter)?,
            }
        }
        meter.at.field = None;
        Ok(())
    }

    fn finish(&self) -> Result<()> {
        ensure(
            self.node == self.nodes.len()
                && self.buffer == self.buffers.len()
                && self.end == self.body.len(),
            "surplus IPC nodes, buffers or body",
        )
    }

    fn buffer(&mut self) -> Result<&'a [u8]> {
        let b = self
            .buffers
            .get(self.buffer)
            .map(|octets| Buffer::from(*octets))
            .ok_or_else(|| Error::Invalid("missing buffer"))?;
        self.buffer += 1;
        let start = size(b.offset)?;
        let end = start
            .checked_add(size(b.length)?)
            .ok_or_else(|| Error::Limit(Quantity::Scratch))?;
        ensure(start == self.end, "noncontiguous IPC buffers")?;
        self.end = end
            .checked_next_multiple_of(8)
            .ok_or_else(|| Error::Limit(Quantity::Scratch))?;
        self.body
            .get(start..end)
            .ok_or_else(|| Error::Invalid("short IPC body"))
    }

    fn validity(&mut self, n: usize, nullable: bool, meter: &mut Meter<'_>) -> Result<&'a [u8]> {
        let node = self.node()?;
        ensure(size(node.length)? == n, "IPC node length")?;
        let count = size(node.null_count)?;
        let bits = self.buffer()?;
        ensure(
            (nullable || count == 0)
                && (bits.len() >= n.div_ceil(8) || (bits.is_empty() && count == 0)),
            "IPC validity bitmap",
        )?;
        if !bits.is_empty() {
            meter.charge(Quantity::Work, n)?;
            ensure(nulls(bits, n) == count, "IPC null count")?;
        }
        Ok(bits)
    }

    fn offsets(&mut self, n: usize) -> Result<Vec<usize>> {
        let mut bytes = self.buffer()?;
        // Sliced arrays can retain capacity beyond the last logical slot.
        offset_length(bytes.len(), n)?;
        if let Some(values) = ascending(bytes, n) {
            return Ok(values);
        }
        let mut values = Vec::with_capacity(n + 1);
        let mut prev = 0;
        for _ in 0..=n {
            let next = number(&mut bytes)?;
            ensure(next >= prev, "nonmonotonic IPC offsets")?;
            values.push(next);
            prev = next;
        }
        ensure(values[0] == 0, "first IPC offset")?;
        Ok(values)
    }

    fn strings(
        &mut self,
        bits: &[u8],
        n: usize,
        mut row: impl FnMut(usize) -> usize,
        meter: &mut Meter<'_>,
        mut sink: impl FnMut(usize, Option<String>),
    ) -> Result<()> {
        let offsets = self.offsets(n)?;
        let bytes = self.buffer()?;
        ensure(offsets[n] <= bytes.len(), "last IPC string offset")?;
        // One check of the used value octets admits each cell whose bounds
        // are character boundaries. Any other cell is checked alone, so it
        // reports its own UTF-8 error.
        let used = std::str::from_utf8(&bytes[..offsets[n]]).ok();
        for (i, pair) in offsets.windows(2).enumerate() {
            meter.at.row = Some(row(i));
            meter.stop.check()?;
            let value = if valid(bits, i) {
                Some(match used.and_then(|text| text.get(pair[0]..pair[1])) {
                    Some(text) => {
                        meter.string(text.len())?;
                        text.to_owned()
                    }
                    None => meter.text(&bytes[pair[0]..pair[1]])?,
                })
            } else {
                None
            };
            sink(i, value);
        }
        Ok(())
    }

    fn column(
        &mut self,
        kind: &Kind,
        nullable: bool,
        rows: &mut [Row],
        start: usize,
        meter: &mut Meter<'_>,
    ) -> Result<()> {
        let n = rows.len();
        let bits = self.validity(n, nullable, meter)?;
        match kind {
            Kind::Text | Kind::Enum(_) => {
                self.strings(
                    bits,
                    n,
                    |i| start + i,
                    meter,
                    |i, value| {
                        rows[i].push(value.map_or(Cell::Null, Cell::Text));
                    },
                )?;
            }
            Kind::List => {
                let offsets = self.offsets(n)?;
                let count = offsets[n];
                meter.cells(count)?;
                let child = self.validity(count, true, meter)?;
                let mut parent = 0;
                let mut elements = Vec::new();
                self.strings(
                    child,
                    count,
                    |i| {
                        while offsets[parent + 1] <= i {
                            parent += 1;
                        }
                        start + parent
                    },
                    meter,
                    |_, value| {
                        // The reader has proven `count` offsets by its first
                        // element.
                        if elements.capacity() == 0 {
                            elements.reserve_exact(count);
                        }
                        elements.push(value);
                    },
                )?;
                let mut elements = elements.into_iter();
                for (i, row) in rows.iter_mut().enumerate() {
                    meter.at.row = Some(start + i);
                    meter.stop.check()?;
                    let values = elements.by_ref().take(offsets[i + 1] - offsets[i]);
                    row.push(if valid(bits, i) {
                        Cell::List(values.collect())
                    } else {
                        values.for_each(drop);
                        Cell::Null
                    });
                }
            }
            Kind::Utc => fixed(self.buffer()?, bits, rows, start, meter, |raw| {
                Ok(Cell::Utc(i64::from_le_bytes(raw)))
            })?,
            Kind::Scaled { .. } => fixed(self.buffer()?, bits, rows, start, meter, |raw| {
                i32::try_from(i128::from_le_bytes(raw))
                    .map(Cell::Scaled)
                    .map_err(|_range| Error::Invalid("coefficient overflow"))
            })?,
        }
        Ok(())
    }
}
