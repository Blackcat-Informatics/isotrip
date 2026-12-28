// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Little-endian Arrow IPC V5. A schema precedes every batch and one
//! explicit continuation marker with a zero length terminates the stream.
//! A receiver may also admit clean EOF between complete messages.

mod flatbuffers;
mod format;
#[cfg(test)]
mod tests;
mod writer;
use super::{
    Budget, Columns, Cost, Epoch, Error, Feature, Kind, Physical, Quantity, Result, Sink, Value,
    Visitor, Zone, ensure, number, size, take, word,
};
pub use flatbuffers::{Fault, Refusal};
use format::{Buffer, FieldNode, Header, KeyValue, Message, RecordBatch, Schema, Type};
pub(crate) use writer::write;

#[derive(Clone, Copy)]
pub(crate) struct Layout<'a> {
    pub(crate) precision: u8,
    pub(crate) decimal_bytes: u8,
    pub(crate) epoch: Epoch,
    pub(crate) zone: &'a str,
    pub(crate) element: &'a str,
    pub(crate) chunk_size: usize,
}

const CONTINUE: [u8; 4] = [255; 4];

fn time_unit(epoch: Epoch) -> i16 {
    match epoch {
        Epoch::Milliseconds => format::MILLISECOND,
        Epoch::Microseconds => format::MICROSECOND,
    }
}

/// Check all entries once, retaining only the decision needed after type
/// and dictionary admission. An extension in one entry cannot hide damage
/// in a later entry.
enum Metadata {
    Empty,
    Ordinary,
    Extension,
}

impl Metadata {
    fn admit(self, meter: &impl Visitor) -> Result<()> {
        if matches!(self, Self::Empty) {
            return Ok(());
        }
        meter.metadata()?;
        if matches!(self, Self::Extension) {
            return Err(Error::Unsupported(Feature::Extension, "extension type"));
        }
        Ok(())
    }
}

// Most tables have no metadata and pay only a test.
#[expect(
    clippy::inline_always,
    reason = "measured in retired instructions for each record batch"
)]
#[inline(always)]
fn metadata<'a>(
    values: Option<impl Iterator<Item = std::result::Result<KeyValue<'a>, Refusal>>>,
    meter: &mut impl Budget,
) -> Result<Metadata> {
    match values {
        Some(values) => entries(values, meter),
        None => Ok(Metadata::Empty),
    }
}

fn entries<'a>(
    values: impl Iterator<Item = std::result::Result<KeyValue<'a>, Refusal>>,
    meter: &mut impl Budget,
) -> Result<Metadata> {
    let mut found = Metadata::Empty;
    for item in values {
        meter.spend(Quantity::Work, 1)?;
        let (key, value) = item?.pair()?;
        let key = key.ok_or(Error::Invalid("metadata key"))?;
        let value = value.unwrap_or_default();
        meter.spend(Quantity::Work, key.len().saturating_add(value.len()))?;
        if key.starts_with("ARROW:extension:") {
            found = Metadata::Extension;
        } else if matches!(found, Metadata::Empty) {
            found = Metadata::Ordinary;
        }
    }
    Ok(found)
}

#[derive(Clone, Copy)]
enum Framing {
    Stream,
    Embedded,
}

fn message<'a>(
    input: &mut &'a [u8],
    meter: &mut impl Visitor,
    framing: Framing,
) -> Result<Option<(Header<'a>, &'a [u8])>> {
    meter.spend(Quantity::Work, 1)?;
    let first = word(input)?;
    let legacy = first != CONTINUE;
    let length = if legacy {
        size(i32::from_le_bytes(first))?
    } else {
        number(input)?
    };
    if length == 0 {
        if legacy {
            ensure(input.is_empty(), "trailing legacy frame bytes")?;
            return Err(Error::Unsupported(
                Feature::LegacyFrame,
                "legacy message framing",
            ));
        }
        return Ok(None);
    }
    let prefix = if legacy { 4 } else { 8 };
    if matches!(framing, Framing::Stream) {
        ensure(
            (length + prefix).is_multiple_of(8),
            "IPC metadata alignment",
        )?;
    }
    let msg = Message::bounded(take(input, length)?, meter.left(Quantity::Depth))?;
    let version = msg.version()?;
    let header = msg
        .header()?
        .ok_or(Error::Invalid("missing message header"))?;
    let length = size(msg.body_length()?)?;
    ensure(length.is_multiple_of(8), "IPC body alignment")?;
    let body = take(input, length)?;
    if matches!(header, Header::Schema(_)) {
        ensure(body.is_empty(), "schema message body")?;
    }
    if legacy {
        return Err(Error::Unsupported(
            Feature::LegacyFrame,
            "legacy message framing",
        ));
    }
    if version != format::V5 {
        return Err(Error::Unsupported(Feature::EarlierVersion, "IPC version"));
    }
    metadata(msg.custom_metadata()?, meter)?.admit(meter)?;
    Ok(Some((header, body)))
}

/// Check the field references before the type can select a feature.
/// Both inferred and declared schemas visit the metadata once.
fn field<'a, V: Visitor>(
    item: format::Field<'a>,
    meter: &mut V,
) -> Result<(Option<&'a str>, bool, V::Type)> {
    let name = item.name()?;
    let nullable = item.nullable()?;
    let dictionary = item.has_dictionary()?;
    let values = item.custom_metadata()?;
    let physical = checked_type(item)?;
    let metadata = metadata(values, meter)?;
    let kind = physical_kind(item, physical, meter)?;
    if dictionary {
        return Err(Error::Unsupported(Feature::Dictionary, "IPC dictionary"));
    }
    metadata.admit(meter)?;
    Ok((name, nullable, kind))
}

/// Check the shape of each interpreted field before feature selection.
fn checked_type(item: format::Field<'_>) -> Result<Type<'_>> {
    let physical = item
        .physical()?
        .ok_or(Error::Invalid("missing field type"))?;
    if let Type::Decimal {
        precision,
        bit_width,
        ..
    } = physical
    {
        super::check_precision(precision, bit_width)?;
    }
    let count = item.children()?.map_or(0, |v| v.len());
    if !matches!(physical, Type::Other(_)) {
        ensure(count == usize::from(physical == Type::List), "IPC children")?;
    }
    Ok(physical)
}

fn physical_kind<V: Visitor>(
    item: format::Field<'_>,
    physical: Type<'_>,
    meter: &mut V,
) -> Result<V::Type> {
    match physical {
        Type::Utf8 => meter.interpret(Physical::Text),
        Type::Timestamp { unit, timezone } => meter.interpret(Physical::Timestamp {
            epoch: match unit {
                format::MILLISECOND => Some(Epoch::Milliseconds),
                format::MICROSECOND => Some(Epoch::Microseconds),
                _ => None,
            },
            zone: Zone::Named(timezone),
        }),
        Type::List => {
            let child = item
                .children()?
                .and_then(|mut v| v.next())
                .ok_or(Error::Invalid("missing list child"))??;
            let physical = checked_type(child)?;
            let name = child.name()?;
            let nullable = child.nullable()?;
            let dictionary = child.has_dictionary()?;
            let metadata = metadata(child.custom_metadata()?, meter)?;
            if physical != Type::Utf8 || !nullable {
                return Err(Error::Unsupported(Feature::ListChild, "list element type"));
            }
            meter.list_names(None, name)?;
            if dictionary {
                return Err(Error::Unsupported(Feature::Dictionary, "IPC dictionary"));
            }
            metadata.admit(meter)?;
            meter.interpret(Physical::List)
        }
        Type::Decimal {
            precision,
            scale,
            bit_width,
        } => meter.interpret(Physical::Decimal {
            precision,
            scale,
            bits: bit_width,
            array: true,
        }),
        Type::Other(_) => Err(Error::Unsupported(
            Feature::FieldType,
            "unsupported field type",
        )),
    }
}

fn schema_options(actual: Schema<'_>, meter: &mut impl Visitor) -> Result<()> {
    let order = actual.endianness()?;
    let values = actual.custom_metadata()?;
    let features = actual.features()?;
    let metadata = metadata(values, meter)?;
    if order != format::LITTLE {
        return Err(Error::Unsupported(Feature::BigEndian, "IPC byte order"));
    }
    metadata.admit(meter)?;
    if features.is_some_and(|v| !v.is_empty()) {
        return Err(Error::Unsupported(
            Feature::SchemaFeatures,
            "IPC schema features",
        ));
    }
    Ok(())
}

/// A field lends its name for the lifetime of the metadata buffer. The
/// checked width lets a receiver reserve the complete schema on the first field.
pub(crate) struct Field<'a, T> {
    pub(crate) width: usize,
    pub(crate) index: usize,
    pub(crate) name: Option<&'a str>,
    pub(crate) nullable: bool,
    pub(crate) kind: T,
}

/// Visit a schema exactly once, leaving the stream positioned at its batches.
/// An embedded schema occupies the complete supplied extent.
pub(crate) fn read<'a, V: Visitor>(
    input: &mut &'a [u8],
    expected: Option<usize>,
    meter: &mut V,
    accept: impl FnMut(&mut V, Field<'a, V::Type>) -> Result<()>,
) -> Result<usize> {
    let Some((Header::Schema(s), [])) = message(input, meter, Framing::Stream)? else {
        return Err(Error::Invalid("expected IPC schema"));
    };
    visit(s, expected, false, meter, accept)
}

pub(crate) fn overlay<'a, V: Visitor>(
    mut bytes: &'a [u8],
    width: usize,
    meter: &mut V,
    accept: impl FnMut(&mut V, Field<'a, V::Type>) -> Result<()>,
) -> Result<()> {
    let Some((Header::Schema(s), [])) = message(&mut bytes, meter, Framing::Embedded)? else {
        return Err(Error::Invalid("Parquet Arrow schema"));
    };
    ensure(bytes.is_empty(), "surplus Arrow schema bytes")?;
    visit(s, Some(width), true, meter, accept)?;
    Ok(())
}

fn visit<'a, V: Visitor>(
    actual: Schema<'a>,
    expected: Option<usize>,
    embedded: bool,
    meter: &mut V,
    mut accept: impl FnMut(&mut V, Field<'a, V::Type>) -> Result<()>,
) -> Result<usize> {
    let fields = actual.fields()?.ok_or(Error::Invalid("missing fields"))?;
    let width = fields.len();
    if !embedded {
        meter.columns(width)?;
    }
    ensure(expected.is_none_or(|n| n == width), "IPC field count")?;
    schema_options(actual, meter)?;
    for (i, item) in fields.enumerate() {
        meter.field(Some(i));
        let (name, nullable, kind) = field(item?, meter)?;
        accept(
            meter,
            Field {
                width,
                index: i,
                name,
                nullable,
                kind,
            },
        )?;
    }
    meter.field(None);
    Ok(width)
}

pub(crate) fn batches(
    mut input: &[u8],
    columns: &impl Columns,
    decimal_bytes: u8,
    rows: &mut impl Sink,
    meter: &mut impl Visitor,
) -> Result<usize> {
    let width = columns.len();
    let mut start = 0;
    loop {
        if input.is_empty() {
            meter.spend(Quantity::Work, 1)?;
            meter.implicit_end()?;
            break;
        }
        let Some((header, body)) = message(&mut input, meter, Framing::Stream)? else {
            break;
        };
        let Header::RecordBatch(batch) = header else {
            return Err(Error::Invalid("expected record batch"));
        };
        let n = size(batch.length()?)?;
        if width == 0 {
            ensure(
                body.is_empty()
                    && batch.nodes()?.is_none_or(<[_]>::is_empty)
                    && batch.buffers()?.is_none_or(<[_]>::is_empty)
                    && batch.variadic_buffer_counts()?.is_none_or(<[_]>::is_empty),
                "storage for empty schema",
            )?;
            return Err(Error::Unsupported(
                Feature::EmptyBatchSchema,
                "batch with empty schema",
            ));
        }
        meter.rows(n, width)?;

        let mut buffers = Batch::new(batch, body)?;
        // No row is reserved until its buffers prove the declared extent.
        buffers.admit(columns, decimal_bytes, n, start, meter)?;
        rows.grow(start + n, width);
        for i in 0..width {
            meter.field(Some(i));
            buffers.column(
                ColumnSpan {
                    index: i,
                    start,
                    n,
                    shape: columns.shape(i),
                    decimal_bytes,
                },
                rows,
                meter,
            )?;
            meter.field(None);
            meter.row(None);
        }
        buffers.finish()?;
        start += n;
    }
    ensure(input.is_empty(), "trailing IPC data")?;
    Ok(start)
}

#[derive(Clone, Copy)]
struct ColumnSpan {
    index: usize,
    start: usize,
    n: usize,
    shape: (Kind, bool),
    decimal_bytes: u8,
}

#[derive(Clone, Copy)]
struct Batch<'a> {
    nodes: &'a [[u8; 16]],
    buffers: &'a [[u8; 16]],
    body: &'a [u8],
    node: usize,
    buffer: usize,
    end: usize,
    gap: bool,
    compressed: bool,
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

/// The first `n + 1` offsets when they are nonnegative and never decrease.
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
    ordered.then_some(values)
}

/// A buffer of `length` octets holds the `n + 1` offsets of `n` slots.
fn offset_length(length: usize, n: usize) -> Result<()> {
    let needed = n
        .checked_add(1)
        .and_then(|slots| slots.checked_mul(4))
        .ok_or(Error::Cost(Cost::Limit(Quantity::Scratch)))?;
    ensure(length >= needed, "IPC offset buffer length")
}

/// A value buffer of `length` octets holds `n` values of `width` octets. The
/// refusal names the first row without its value, as [`fixed`] reads them.
fn whole(
    length: usize,
    width: usize,
    n: usize,
    start: usize,
    meter: &mut impl Visitor,
) -> Result<()> {
    if length / width < n {
        meter.row(Some(start + length / width));
        return Err(Error::Invalid("truncated field"));
    }
    Ok(())
}

/// Admit the value extent before delivering any slot in this column.
fn fixed<const N: usize>(
    bytes: &[u8],
    bits: &[u8],
    rows: &mut impl Sink,
    span: ColumnSpan,
    meter: &mut impl Budget,
    cell: impl Fn([u8; N]) -> Result<Value<'static, usize>>,
) -> Result<()> {
    let words = bytes.as_chunks::<N>().0;
    for i in 0..span.n {
        let row = span.start + i;
        meter.row(Some(row));
        meter.check()?;
        let raw = words.get(i).ok_or(Error::Invalid("truncated field"))?;
        let value = if valid(bits, i) {
            cell(*raw)?
        } else {
            Value::Null
        };
        rows.push(row, span.index, value)?;
    }
    Ok(())
}

impl<'a> Batch<'a> {
    fn new(batch: RecordBatch<'a>, body: &'a [u8]) -> Result<Self> {
        // Every type admitted by this traversal has a fixed number of buffers.
        ensure(
            batch.variadic_buffer_counts()?.is_none_or(<[_]>::is_empty),
            "unexpected variadic buffers",
        )?;
        Ok(Self {
            nodes: batch.nodes()?.ok_or(Error::Invalid("missing nodes"))?,
            buffers: batch.buffers()?.ok_or(Error::Invalid("missing buffers"))?,
            body,
            node: 0,
            buffer: 0,
            end: 0,
            gap: false,
            compressed: batch.has_compression()?,
        })
    }

    fn node(&mut self) -> Result<FieldNode> {
        let node = self
            .nodes
            .get(self.node)
            .map(|octets| FieldNode::from(*octets))
            .ok_or(Error::Invalid("missing node"))?;
        ensure(
            (0..=node.length).contains(&node.null_count),
            "IPC null count",
        )?;
        self.node += 1;
        Ok(node)
    }

    /// Check that the nodes and buffers hold `n` rows: each column's node
    /// declares them, and its offsets or values reach that far. Values are
    /// left to [`Self::column`].
    fn admit(
        mut self,
        columns: &impl Columns,
        decimal_bytes: u8,
        n: usize,
        start: usize,
        meter: &mut impl Visitor,
    ) -> Result<()> {
        for i in 0..columns.len() {
            let (kind, _) = columns.shape(i);
            meter.field(Some(i));
            meter.check()?;
            ensure(size(self.node()?.length)? == n, "IPC node length")?;
            self.buffer()?;
            let primary = self.buffer()?.len();
            if !self.compressed {
                match kind {
                    Kind::Text | Kind::List => offset_length(primary, n)?,
                    Kind::Utc => whole(primary, 8, n, start, meter)?,
                    Kind::Scaled { .. } => {
                        whole(primary, usize::from(decimal_bytes), n, start, meter)?;
                    }
                }
            }
            match kind {
                Kind::Text => {
                    self.buffer()?;
                }
                Kind::List => {
                    self.node()?;
                    for _ in 0..3 {
                        self.buffer()?;
                    }
                }
                _ => (),
            }
        }
        meter.field(None);
        if self.compressed {
            self.finish()?;
            return Err(Error::Unsupported(Feature::Compression, "IPC compression"));
        }
        Ok(())
    }

    fn finish(&self) -> Result<()> {
        ensure(
            self.node == self.nodes.len()
                && self.buffer == self.buffers.len()
                && self.end <= self.body.len(),
            "surplus IPC nodes, buffers or body",
        )?;
        if self.gap || self.end != self.body.len() {
            return Err(Error::Unsupported(
                Feature::BufferGap,
                "noncontiguous IPC buffers",
            ));
        }
        Ok(())
    }

    fn buffer(&mut self) -> Result<&'a [u8]> {
        let b = self
            .buffers
            .get(self.buffer)
            .map(|octets| Buffer::from(*octets))
            .ok_or(Error::Invalid("missing buffer"))?;
        self.buffer += 1;
        let start = size(b.offset)?;
        let end = start
            .checked_add(size(b.length)?)
            .ok_or(Error::Cost(Cost::Limit(Quantity::Scratch)))?;
        ensure(start.is_multiple_of(8), "unaligned IPC buffer")?;
        ensure(start >= self.end, "overlapping buffers")?;
        self.gap |= start != self.end;
        self.end = end
            .checked_next_multiple_of(8)
            .ok_or(Error::Cost(Cost::Limit(Quantity::Scratch)))?;
        self.body
            .get(start..end)
            .ok_or(Error::Invalid("short IPC body"))
    }

    fn validity(&mut self, n: usize, nullable: bool, meter: &mut impl Budget) -> Result<&'a [u8]> {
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
            meter.spend(Quantity::Work, n)?;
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
        Ok(values)
    }

    fn strings(&mut self, n: usize) -> Result<Strings<'a>> {
        let offsets = self.offsets(n)?;
        let bytes = self.buffer()?;
        ensure(offsets[n] <= bytes.len(), "last IPC string offset")?;
        if offsets[0] != 0 {
            return Err(Error::Unsupported(
                Feature::OffsetBase,
                "nonzero first text offset",
            ));
        }
        let used = std::str::from_utf8(&bytes[..offsets[n]]).ok();
        Ok(Strings {
            offsets,
            bytes,
            used,
        })
    }

    fn column(
        &mut self,
        span: ColumnSpan,
        rows: &mut impl Sink,
        meter: &mut impl Budget,
    ) -> Result<()> {
        let ColumnSpan {
            index,
            n,
            start,
            shape: (kind, nullable),
            decimal_bytes,
        } = span;
        let bits = self.validity(n, nullable, meter)?;
        match kind {
            Kind::Text => {
                let strings = self.strings(n)?;
                for i in 0..n {
                    meter.row(Some(start + i));
                    let value = strings.get(i, bits, meter)?;
                    rows.push(start + i, index, value.map_or(Value::Null, Value::Text))?;
                }
            }
            Kind::List => {
                let offsets = self.offsets(n)?;
                let count = offsets[n];
                meter.cells(count)?;
                let child = self.validity(count, true, meter)?;
                if offsets[0] != 0 {
                    return Err(Error::Unsupported(
                        Feature::OffsetBase,
                        "nonzero first list offset",
                    ));
                }
                let strings = self.strings(count)?;
                for (i, pair) in offsets.windows(2).enumerate() {
                    let row = start + i;
                    meter.row(Some(row));
                    meter.check()?;
                    let present = valid(bits, i);
                    let value = if present {
                        Value::List(pair[1] - pair[0])
                    } else {
                        Value::Null
                    };
                    rows.push(row, index, value)?;
                    // A null parent can still span physical children. Check
                    // and charge each one, but lend none of them to the sink.
                    for j in pair[0]..pair[1] {
                        let text = strings.get(j, child, meter)?;
                        if present {
                            rows.element(row, index, text)?;
                        }
                    }
                }
            }
            Kind::Utc => fixed(self.buffer()?, bits, rows, span, meter, |raw| {
                Ok(Value::Instant(i64::from_le_bytes(raw)))
            })?,
            Kind::Scaled { .. } if decimal_bytes == 4 => {
                fixed(self.buffer()?, bits, rows, span, meter, |raw| {
                    Ok(Value::Scaled(i32::from_le_bytes(raw)))
                })?;
            }
            Kind::Scaled { .. } if decimal_bytes == 8 => {
                fixed(self.buffer()?, bits, rows, span, meter, |raw| {
                    i32::try_from(i64::from_le_bytes(raw))
                        .map(Value::Scaled)
                        .map_err(|_range| Error::Invalid("coefficient overflow"))
                })?;
            }
            Kind::Scaled { .. } => fixed(self.buffer()?, bits, rows, span, meter, |raw| {
                i32::try_from(i128::from_le_bytes(raw))
                    .map(Value::Scaled)
                    .map_err(|_range| Error::Invalid("coefficient overflow"))
            })?,
        }
        Ok(())
    }
}

/// Decode a whole buffer once where possible. A range that crosses a
/// character boundary or a malformed buffer uses the slot's own UTF-8 check.
struct Strings<'a> {
    offsets: Vec<usize>,
    bytes: &'a [u8],
    used: Option<&'a str>,
}
impl<'a> Strings<'a> {
    fn get(&self, i: usize, bits: &[u8], meter: &mut impl Budget) -> Result<Option<&'a str>> {
        meter.check()?;
        if !valid(bits, i) {
            return Ok(None);
        }
        let range = self.offsets[i]..self.offsets[i + 1];
        meter.string(range.len())?;
        let text = match self.used.and_then(|s| s.get(range.clone())) {
            Some(text) => text,
            None => std::str::from_utf8(&self.bytes[range])?,
        };
        Ok(Some(text))
    }
}
