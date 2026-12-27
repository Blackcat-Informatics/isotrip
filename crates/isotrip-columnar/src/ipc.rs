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
pub use flatbuffers::{Fault, Refusal};
pub(super) use writer::{write, write_matrix};

use super::{
    Cell, Columns, Error, Field, Kind, Meter, Quantity, Result, Row, Table, ensure, number, size,
    take, word,
};
use format::{Buffer, FieldNode, Header, KeyValue, Message, RecordBatch, Schema, Type};
use isotrip_format::{Epoch, Feature, Width};

const CONTINUE: [u8; 4] = [255; 4];

fn time_unit(epoch: Epoch) -> i16 {
    match epoch {
        Epoch::Milliseconds => format::MILLISECOND,
        Epoch::Microseconds => format::MICROSECOND,
    }
}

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
        if meter.plan.binding().metadata == isotrip_format::Disposition::Refuse {
            return Err(meter.excluded("undeclared metadata"));
        }
        if key.starts_with("ARROW:extension:") {
            return Err(meter.unavailable(Feature::Extension, "extension type"));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Framing {
    Stream,
    Embedded,
}

fn message<'a>(
    input: &mut &'a [u8],
    meter: &mut Meter<'_>,
    framing: Framing,
) -> Result<Option<(Header<'a>, &'a [u8])>> {
    meter.charge(Quantity::Work, 1)?;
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
            return Err(meter.unavailable(Feature::LegacyFrame, "legacy message framing"));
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
    let msg = Message::bounded(take(input, length)?, meter.left[Quantity::Depth])?;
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
        return Err(meter.unavailable(Feature::LegacyFrame, "legacy message framing"));
    }
    if version != format::V5 {
        return Err(meter.unavailable(Feature::EarlierVersion, "IPC version"));
    }
    metadata(msg.custom_metadata()?, meter)?;
    Ok(Some((header, body)))
}

/// Check the field references before the type can select a feature.
/// Both inferred and declared schemas visit the metadata once.
fn field<'a>(
    item: format::Field<'a>,
    meter: &mut Meter<'_>,
) -> Result<(Option<&'a str>, bool, Kind)> {
    let name = item.name()?;
    let nullable = item.nullable()?;
    let dictionary = item.has_dictionary()?;
    let values = item.custom_metadata()?;
    let kind = physical_kind(item, meter)?;
    if dictionary {
        return Err(meter.unavailable(Feature::Dictionary, "IPC dictionary"));
    }
    metadata(values, meter)?;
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

fn physical_kind(item: format::Field<'_>, meter: &mut Meter<'_>) -> Result<Kind> {
    let kind = match checked_type(item)? {
        Type::Utf8 => meter.scalar(isotrip_format::Scalar::Text, Kind::Text)?,
        Type::Timestamp {
            unit,
            timezone: Some(zone),
        } if zone == meter.plan.binding().zone.name() => meter.timestamp(match unit {
            format::MILLISECOND => Epoch::Milliseconds,
            format::MICROSECOND => Epoch::Microseconds,
            _ => return Err(meter.unavailable(Feature::TimeResolution, "timestamp resolution")),
        })?,
        Type::Timestamp {
            timezone: Some(zone),
            ..
        } if isotrip_format::Zone::ALL.iter().any(|z| z.name() == zone) => {
            return Err(meter.excluded("UTC spelling differs from the binding"));
        }
        Type::Timestamp { .. } => {
            return Err(meter.unavailable(Feature::TimeZone, "non-UTC timestamp"));
        }
        Type::List => {
            let child = item
                .children()?
                .and_then(|mut v| v.next())
                .ok_or(Error::Invalid("missing list child"))??;
            let physical = checked_type(child)?;
            let name = child.name()?;
            let nullable = child.nullable()?;
            let dictionary = child.has_dictionary()?;
            let values = child.custom_metadata()?;
            if physical != Type::Utf8 || !nullable {
                return Err(meter.unavailable(Feature::ListChild, "list element type"));
            }
            if name != Some(&meter.plan.binding().element) {
                return Err(meter.excluded("list element name differs from the binding"));
            }
            if dictionary {
                return Err(meter.unavailable(Feature::Dictionary, "IPC dictionary"));
            }
            metadata(values, meter)?;
            meter.scalar(isotrip_format::Scalar::TextList, Kind::List)?
        }
        Type::Decimal {
            precision,
            scale,
            bit_width,
        } => {
            let binding = meter.plan.binding();
            if binding.pages.is_some() {
                // An embedded schema describes the page coefficient already read.
                ensure(
                    precision == i32::from(binding.precision) && (0..=precision).contains(&scale),
                    "embedded decimal contradicts the page schema",
                )?;
            }
            meter.decimal(precision, scale, bit_width, binding.array_decimal)?
        }
        Type::Other(_) => {
            return Err(meter.unavailable(Feature::FieldType, "unsupported field type"));
        }
    };
    Ok(kind)
}

fn schema_options(actual: Schema<'_>, meter: &mut Meter<'_>) -> Result<()> {
    if actual.endianness()? != format::LITTLE {
        return Err(meter.unavailable(Feature::BigEndian, "IPC byte order"));
    }
    metadata(actual.custom_metadata()?, meter)?;
    if actual.features()?.is_some_and(|v| !v.is_empty()) {
        return Err(meter.unavailable(Feature::SchemaFeatures, "IPC schema features"));
    }
    Ok(())
}

fn schema(actual: Schema<'_>, columns: Columns<'_>, meter: &mut Meter<'_>) -> Result<()> {
    let fields = actual.fields()?.ok_or(Error::Invalid("missing fields"))?;
    ensure(fields.len() == columns.len(), "IPC field count")?;
    schema_options(actual, meter)?;
    for (i, (item, col)) in fields.zip(columns.iter()).enumerate() {
        meter.at.field = Some(i);
        let (name, nullable, kind) = field(item?, meter)?;
        ensure(
            name == Some(col.name.as_ref()) && nullable == col.nullable,
            "IPC field name or nullability",
        )?;
        let agrees = match (&kind, col.kind) {
            (Kind::Text, Kind::Enum(_)) => true,
            (
                Kind::Scaled { scale, .. },
                Kind::Scaled {
                    scale: expected, ..
                },
            ) => scale == expected,
            (physical, expected) => physical == expected,
        };
        ensure(agrees, "column contradicts the declared schema")?;
    }
    meter.at.field = None;
    Ok(())
}

pub(super) fn overlay(mut bytes: &[u8], columns: Columns<'_>, meter: &mut Meter<'_>) -> Result<()> {
    let Some((Header::Schema(s), [])) = message(&mut bytes, meter, Framing::Embedded)? else {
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
    let Some((Header::Schema(s), [])) = message(&mut input, meter, Framing::Stream)? else {
        return Err(Error::Invalid("expected IPC schema"));
    };
    let width = s.fields()?.map_or(0, |v| v.len());
    meter.columns(width)?;
    let columns = fields.map_or(Columns::Matrix(width), Columns::Profile);
    schema(s, columns, meter)?;
    batches(input, columns, meter)
}

pub(super) fn describe(mut input: &[u8], meter: &mut Meter<'_>) -> Result<(Vec<Field>, Table)> {
    let Some((Header::Schema(s), [])) = message(&mut input, meter, Framing::Stream)? else {
        return Err(Error::Invalid("expected IPC schema"));
    };
    let actual = s.fields()?.ok_or(Error::Invalid("missing fields"))?;
    meter.columns(actual.len())?;
    schema_options(s, meter)?;
    let mut fields = Vec::with_capacity(actual.len());
    let mut names = std::collections::BTreeSet::new();
    for (i, item) in actual.enumerate() {
        meter.at.field = Some(i);
        let (name, nullable, kind) = field(item?, meter)?;
        let name = name.unwrap_or_default();
        meter.string(name.len())?;
        if name.is_empty() || !names.insert(name) {
            return Err(
                meter.unavailable(Feature::FieldIdentity, "missing or ambiguous column name")
            );
        }
        fields.push(Field {
            name: name.to_owned(),
            nullable,
            kind,
        });
    }
    meter.at.field = None;
    meter.admit(&fields)?;
    let rows = batches(input, Columns::Profile(&fields), meter)?;
    Ok((fields, rows))
}

fn batches(mut input: &[u8], columns: Columns<'_>, meter: &mut Meter<'_>) -> Result<Table> {
    let width = columns.len();
    let mut rows = Vec::new();
    loop {
        if input.is_empty() {
            meter.charge(Quantity::Work, 1)?;
            match meter.feature(Feature::ImplicitEnd, "stream ends without a marker")? {
                isotrip_format::Algorithm::BoundaryEnd => break,
                _ => return Err(Error::Contract(isotrip_format::Code::Conflict)),
            }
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
            return Err(meter.unavailable(Feature::EmptyBatchSchema, "batch with empty schema"));
        }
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
        buffers.finish(meter)?;
    }
    ensure(input.is_empty(), "trailing IPC data")?;
    ensure(
        matches!(columns, Columns::Profile(_)) || !rows.is_empty() || width == 0,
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
    cell: impl Fn([u8; N], &Meter<'_>) -> Result<Cell>,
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
            cell(raw, meter)?
        } else {
            Cell::Null
        });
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
            gap: false,
            compressed: batch.has_compression()?,
        })
    }

    fn node(&mut self) -> Result<FieldNode> {
        let node = self
            .nodes
            .get(self.node)
            .map(|octets| FieldNode::from(*octets))
            .ok_or_else(|| Error::Invalid("missing node"))?;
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
            if !self.compressed {
                match *kind {
                    Kind::Text | Kind::Enum(_) | Kind::List => offset_length(primary, n)?,
                    Kind::Utc => whole(primary, 8, n, start, meter)?,
                    Kind::Scaled { .. } => whole(
                        primary,
                        usize::from(meter.plan.binding().array_decimal.bytes()),
                        n,
                        start,
                        meter,
                    )?,
                }
            }
            match *kind {
                Kind::Text | Kind::Enum(_) => {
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
        meter.at.field = None;
        if self.compressed {
            self.finish(meter)?;
            return Err(meter.unavailable(Feature::Compression, "IPC compression"));
        }
        Ok(())
    }

    fn finish(&self, meter: &Meter<'_>) -> Result<()> {
        ensure(
            self.node == self.nodes.len()
                && self.buffer == self.buffers.len()
                && self.end <= self.body.len(),
            "surplus IPC nodes, buffers or body",
        )?;
        if self.gap || self.end != self.body.len() {
            return Err(meter.unavailable(Feature::BufferGap, "noncontiguous IPC buffers"));
        }
        Ok(())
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
        ensure(start.is_multiple_of(8), "unaligned IPC buffer")?;
        ensure(start >= self.end, "overlapping buffers")?;
        self.gap |= start != self.end;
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
        if offsets[0] != 0 {
            return Err(meter.unavailable(Feature::OffsetBase, "nonzero first text offset"));
        }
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
                if offsets[0] != 0 {
                    return Err(meter.unavailable(Feature::OffsetBase, "nonzero first list offset"));
                }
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
            Kind::Utc => {
                fixed(self.buffer()?, bits, rows, start, meter, |raw, m| {
                    m.instant(raw)
                })?;
            }
            Kind::Scaled { .. } if meter.plan.binding().array_decimal == Width::I32 => {
                fixed(self.buffer()?, bits, rows, start, meter, |raw, _| {
                    Ok(Cell::Scaled(i32::from_le_bytes(raw)))
                })?;
            }
            Kind::Scaled { .. } if meter.plan.binding().array_decimal == Width::I64 => {
                fixed(self.buffer()?, bits, rows, start, meter, |raw, _| {
                    i32::try_from(i64::from_le_bytes(raw))
                        .map(Cell::Scaled)
                        .map_err(|_range| Error::Invalid("coefficient overflow"))
                })?;
            }
            Kind::Scaled { .. } => fixed(self.buffer()?, bits, rows, start, meter, |raw, _| {
                i32::try_from(i128::from_le_bytes(raw))
                    .map(Cell::Scaled)
                    .map_err(|_range| Error::Invalid("coefficient overflow"))
            })?,
        }
        Ok(())
    }
}
