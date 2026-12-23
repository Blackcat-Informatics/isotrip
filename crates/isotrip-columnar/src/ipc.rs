// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Little-endian Arrow IPC V5. A schema precedes every batch and one
//! explicit continuation marker with a zero length terminates the stream.

mod writer;
pub(super) use writer::{write, write_matrix};

use super::{
    Cell, Column, Columns, Error, Field, Kind, Meter, Quantity, Result, Row, Table, ensure, number,
    size, take, word,
};
use polars_arrow_format::ipc::{
    self, MessageHeaderRef, TypeRef,
    planus::{self, ReadAsRoot, Vector},
};

const CONTINUE: [u8; 4] = [255; 4];

fn metadata(
    values: Option<Vector<'_, planus::Result<ipc::KeyValueRef<'_>>>>,
    meter: &mut Meter<'_>,
) -> Result<()> {
    for item in values.into_iter().flatten() {
        meter.charge(Quantity::Work, 1)?;
        let item = item?;
        let key = item.key()?.ok_or(Error::Invalid("metadata key"))?;
        let value = item.value()?.unwrap_or_default();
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
) -> Result<Option<(MessageHeaderRef<'a>, &'a [u8])>> {
    meter.charge(Quantity::Work, 1)?;
    ensure(word(input)? == CONTINUE, "missing IPC continuation")?;
    let length = number(input)?;
    if length == 0 {
        return Ok(None);
    }
    ensure(length.is_multiple_of(8), "IPC metadata alignment")?;
    let msg = ipc::MessageRef::read_as_root(take(input, length)?)?;
    ensure(msg.version()? == ipc::MetadataVersion::V5, "IPC version")?;
    metadata(msg.custom_metadata()?, meter)?;
    let header = msg
        .header()?
        .ok_or(Error::Invalid("missing message header"))?;
    let length = size(msg.body_length()?)?;
    ensure(length.is_multiple_of(8), "IPC body alignment")?;
    Ok(Some((header, take(input, length)?)))
}

fn field(
    actual: ipc::FieldRef<'_>,
    name: &str,
    nullable: bool,
    meter: &mut Meter<'_>,
) -> Result<()> {
    ensure(
        actual.name()? == Some(name) && actual.nullable()? == nullable,
        "IPC field name or nullability",
    )?;
    if actual.dictionary()?.is_some() {
        return Err(Error::Unsupported("IPC dictionary"));
    }
    metadata(actual.custom_metadata()?, meter)
}

fn schema(actual: ipc::SchemaRef<'_>, columns: Columns<'_>, meter: &mut Meter<'_>) -> Result<()> {
    ensure(
        actual.endianness()? == ipc::Endianness::Little,
        "IPC byte order",
    )?;
    metadata(actual.custom_metadata()?, meter)?;
    if actual.features()?.is_some_and(|v| !v.is_empty()) {
        return Err(Error::Unsupported("IPC schema features"));
    }
    let fields = actual.fields()?.ok_or(Error::Invalid("missing fields"))?;
    ensure(fields.len() == columns.len(), "IPC field count")?;
    for (i, (item, col)) in fields.into_iter().zip(columns.iter()).enumerate() {
        meter.at.field = Some(i);
        let item = item?;
        field(item, &col.name, col.nullable, meter)?;
        let children = item.children()?;
        let count = children.map_or(0, Vector::len);
        ensure(
            count == usize::from(matches!(col.kind, Kind::List)),
            "IPC children",
        )?;
        match (item.type_()?, col.kind) {
            (Some(TypeRef::Utf8(_)), Kind::Text | Kind::Enum(_)) => (),
            (Some(TypeRef::Decimal(d)), Kind::Scaled { scale, .. }) => ensure(
                d.scale()? == i32::from(*scale) && d.precision()? == 8 && d.bit_width()? == 128,
                "decimal parameters",
            )?,
            (Some(TypeRef::Timestamp(t)), Kind::Utc) => ensure(
                t.unit()? == ipc::TimeUnit::Millisecond && t.timezone()? == Some("UTC"),
                "timestamp parameters",
            )?,
            (Some(TypeRef::List(_)), Kind::List) => {
                let child = children
                    .and_then(|v| v.get(0))
                    .ok_or(Error::Invalid("missing list child"))??;
                field(child, "element", true, meter)?;
                ensure(
                    matches!(child.type_()?, Some(TypeRef::Utf8(_)))
                        && child.children()?.is_none_or(Vector::is_empty),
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
    let Some((MessageHeaderRef::Schema(s), [])) = message(&mut bytes, meter)? else {
        return Err(Error::Invalid("Parquet Arrow schema"));
    };
    ensure(bytes.is_empty(), "surplus Arrow schema bytes")?;
    schema(s, columns, meter)
}

pub(super) fn read(
    mut input: &[u8],
    fields: Option<&[Field]>,
    meter: &mut Meter<'_>,
) -> Result<Table> {
    let Some((MessageHeaderRef::Schema(s), [])) = message(&mut input, meter)? else {
        return Err(Error::Invalid("expected IPC schema"));
    };
    let width = s.fields()?.map_or(0, Vector::len);
    meter.columns(width)?;
    let columns = fields.map_or(Columns::Matrix(width), Columns::Profile);
    schema(s, columns, meter)?;
    let mut rows = Vec::new();
    while let Some((header, body)) = message(&mut input, meter)? {
        let MessageHeaderRef::RecordBatch(batch) = header else {
            return Err(Error::Invalid("expected record batch"));
        };
        ensure(width != 0, "batch with empty schema")?;
        let n = size(batch.length()?)?;
        meter.rows(n, width)?;
        let start = rows.len();
        rows.extend((0..n).map(|_| Vec::with_capacity(width)));
        let mut buffers = Batch::new(batch, body)?;
        for (i, col) in columns.iter().enumerate() {
            meter.at.field = Some(i);
            buffers.column(&col, &mut rows[start..], start, meter)?;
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

struct Batch<'a> {
    nodes: Vector<'a, ipc::FieldNodeRef<'a>>,
    buffers: Vector<'a, ipc::BufferRef<'a>>,
    body: &'a [u8],
    node: usize,
    buffer: usize,
    end: usize,
}

fn valid(bits: &[u8], i: usize) -> bool {
    bits.is_empty() || bits[i / 8] & (1 << (i % 8)) != 0
}

impl<'a> Batch<'a> {
    fn new(batch: ipc::RecordBatchRef<'a>, body: &'a [u8]) -> Result<Self> {
        if batch.compression()?.is_some()
            || batch
                .variadic_buffer_counts()?
                .is_some_and(|v| !v.is_empty())
        {
            return Err(Error::Unsupported("IPC compression or variadic buffers"));
        }
        Ok(Self {
            nodes: batch.nodes()?.ok_or(Error::Invalid("missing nodes"))?,
            buffers: batch.buffers()?.ok_or(Error::Invalid("missing buffers"))?,
            body,
            node: 0,
            buffer: 0,
            end: 0,
        })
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
            .ok_or(Error::Invalid("missing buffer"))?;
        self.buffer += 1;
        let start = size(b.offset())?;
        let end = start
            .checked_add(size(b.length())?)
            .ok_or(Error::Limit(Quantity::Scratch))?;
        ensure(start == self.end, "noncontiguous IPC buffers")?;
        self.end = end
            .checked_next_multiple_of(8)
            .ok_or(Error::Limit(Quantity::Scratch))?;
        self.body
            .get(start..end)
            .ok_or(Error::Invalid("short IPC body"))
    }

    fn validity(&mut self, n: usize, nullable: bool, meter: &mut Meter<'_>) -> Result<&'a [u8]> {
        let node = self
            .nodes
            .get(self.node)
            .ok_or(Error::Invalid("missing node"))?;
        self.node += 1;
        ensure(size(node.length())? == n, "IPC node length")?;
        let count = size(node.null_count())?;
        let bits = self.buffer()?;
        ensure(
            (nullable || count == 0)
                && (bits.len() >= n.div_ceil(8) || (bits.is_empty() && count == 0)),
            "IPC validity bitmap",
        )?;
        if !bits.is_empty() {
            meter.charge(Quantity::Work, n)?;
            ensure(
                (0..n).filter(|&i| !valid(bits, i)).count() == count,
                "IPC null count",
            )?;
        }
        Ok(bits)
    }

    fn offsets(&mut self, n: usize) -> Result<Vec<usize>> {
        let mut bytes = self.buffer()?;
        // Sliced arrays can retain capacity beyond the last logical slot.
        ensure(
            bytes.len()
                >= (n + 1)
                    .checked_mul(4)
                    .ok_or(Error::Limit(Quantity::Scratch))?,
            "IPC offset buffer length",
        )?;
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
    ) -> Result<Vec<Option<String>>> {
        let offsets = self.offsets(n)?;
        let bytes = self.buffer()?;
        ensure(offsets[n] <= bytes.len(), "last IPC string offset")?;
        offsets
            .windows(2)
            .enumerate()
            .map(|(i, pair)| {
                meter.at.row = Some(row(i));
                meter.stop.check()?;
                valid(bits, i)
                    .then(|| meter.text(&bytes[pair[0]..pair[1]]))
                    .transpose()
            })
            .collect()
    }

    fn column(
        &mut self,
        col: &Column<'_>,
        rows: &mut [Row],
        start: usize,
        meter: &mut Meter<'_>,
    ) -> Result<()> {
        let n = rows.len();
        let bits = self.validity(n, col.nullable, meter)?;
        match col.kind {
            Kind::Text | Kind::Enum(_) => {
                let values = self.strings(bits, n, |i| start + i, meter)?;
                for (row, v) in rows.iter_mut().zip(values) {
                    row.push(v.map_or(Cell::Null, Cell::Text));
                }
            }
            Kind::List => {
                let offsets = self.offsets(n)?;
                let count = offsets[n];
                meter.cells(count)?;
                let child = self.validity(count, true, meter)?;
                let mut parent = 0;
                let mut elements = self
                    .strings(
                        child,
                        count,
                        |i| {
                            while offsets[parent + 1] <= i {
                                parent += 1;
                            }
                            start + parent
                        },
                        meter,
                    )?
                    .into_iter();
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
            Kind::Scaled { .. } | Kind::Utc => {
                let mut bytes = self.buffer()?;
                for (i, row) in rows.iter_mut().enumerate() {
                    meter.at.row = Some(start + i);
                    meter.stop.check()?;
                    let value = if matches!(col.kind, Kind::Utc) {
                        let ms = i64::from_le_bytes(word(&mut bytes)?);
                        if valid(bits, i) {
                            Cell::Utc(ms)
                        } else {
                            Cell::Null
                        }
                    } else {
                        let raw = i128::from_le_bytes(word(&mut bytes)?);
                        if valid(bits, i) {
                            Cell::Scaled(
                                i32::try_from(raw)
                                    .map_err(|_range| Error::Invalid("coefficient overflow"))?,
                            )
                        } else {
                            Cell::Null
                        }
                    };
                    row.push(value);
                }
            }
        }
        Ok(())
    }
}
