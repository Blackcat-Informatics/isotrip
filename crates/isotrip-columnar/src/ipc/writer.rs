// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One schema, bounded batches and an explicit end marker.

use super::{
    CONTINUE,
    format::{self, Buffer, FieldNode, FieldSpec, SchemaWriter, Type},
    shape,
};
use crate::{Cancellation, Cell, Columns, Error, Kind, Meter, Quantity, Result, Row, short};

fn field<'a>(
    name: &'a str,
    kind: &Kind,
    nullable: bool,
    binding: &isotrip_format::StorageBinding,
    child: &'a FieldSpec<'a>,
) -> FieldSpec<'a> {
    let physical = match kind {
        Kind::Text | Kind::Enum(_) => Type::Utf8,
        Kind::Scaled { scale, .. } => Type::Decimal {
            precision: i32::from(binding.precision),
            scale: i32::from(*scale),
            bit_width: 8 * i32::from(binding.array_decimal.bytes()),
        },
        Kind::Utc => Type::Timestamp {
            unit: super::time_unit(binding.epoch),
            timezone: Some(binding.zone.name()),
        },
        Kind::List => Type::List,
    };
    FieldSpec {
        name,
        nullable,
        physical,
        child: matches!(kind, Kind::List).then_some(child),
    }
}

fn frame(meter: &mut Meter<'_>, out: &mut Vec<u8>, metadata: &[u8], body: &[u8]) -> Result<()> {
    // The metadata is already padded to a multiple of eight.
    let n = metadata.len();
    meter.charge(
        Quantity::Product,
        n.saturating_add(8).saturating_add(body.len()),
    )?;
    // Another frame or the eight-octet end marker follows every frame.
    out.reserve(n + 16 + body.len());
    out.extend(CONTINUE);
    out.extend(short(n)?.to_le_bytes());
    out.extend_from_slice(metadata);
    out.extend_from_slice(body);
    Ok(())
}

#[derive(Default)]
struct Batch {
    buffers: Vec<Buffer>,
    nodes: Vec<FieldNode>,
    bytes: Vec<u8>,
    limit: usize,
}

impl Batch {
    /// Record the octets written since `start` as the next buffer, then pad
    /// the body to a multiple of eight.
    fn seal(&mut self, start: usize) -> Result<()> {
        if self.bytes.len() > self.limit {
            return Err(Error::Limit(Quantity::Product));
        }
        self.buffers.push(Buffer {
            offset: i64::from(short(start)?),
            length: i64::from(short(self.bytes.len() - start)?),
        });
        self.bytes.resize(
            self.bytes
                .len()
                .checked_next_multiple_of(8)
                .ok_or(Error::Limit(Quantity::Scratch))?,
            0,
        );
        Ok(())
    }

    fn validity(&mut self, n: usize, values: impl Iterator<Item = bool>) -> Result<()> {
        let start = self.bytes.len();
        self.bytes.resize(start + n.div_ceil(8), 0);
        let bits = &mut self.bytes[start..];
        let mut null_count = 0;
        for (i, present) in values.enumerate() {
            if present {
                bits[i / 8] |= 1 << (i % 8);
            } else {
                null_count += 1;
            }
        }
        if null_count == 0 {
            self.bytes.truncate(start);
        }
        self.nodes.push(FieldNode {
            length: i64::from(short(n)?),
            null_count,
        });
        self.seal(start)
    }

    fn strings<'a>(
        &mut self,
        n: usize,
        strings: impl Iterator<Item = Option<&'a str>> + Clone,
        stop: &Cancellation,
    ) -> Result<()> {
        self.validity(n, strings.clone().map(|item| item.is_some()))?;
        let start = self.bytes.len();
        self.bytes.extend([0; 4]);
        let mut end = 0;
        for value in strings.clone() {
            stop.check()?;
            end += value.map_or(0, str::len);
            self.bytes.extend(short(end)?.to_le_bytes());
        }
        self.seal(start)?;
        let start = self.bytes.len();
        for value in strings.flatten() {
            self.bytes.extend_from_slice(value.as_bytes());
        }
        self.seal(start)
    }

    fn column(
        &mut self,
        i: usize,
        kind: &Kind,
        rows: &[Row],
        binding: &isotrip_format::StorageBinding,
        stop: &Cancellation,
    ) -> Result<()> {
        if matches!(kind, Kind::Text | Kind::Enum(_)) {
            let strings = rows.iter().map(|row| match &row[i] {
                Cell::Text(s) => Some(s.as_str()),
                _ => None,
            });
            return self.strings(rows.len(), strings, stop);
        }
        self.validity(
            rows.len(),
            rows.iter().map(|row| !matches!(row[i], Cell::Null)),
        )?;
        if matches!(kind, Kind::List) {
            let lists = rows.iter().map(|row| match &row[i] {
                Cell::List(values) => values.as_slice(),
                _ => &[],
            });
            let start = self.bytes.len();
            self.bytes.extend([0; 4]);
            let mut count = 0;
            for values in lists.clone() {
                stop.check()?;
                count += values.len();
                self.bytes.extend(short(count)?.to_le_bytes());
            }
            self.seal(start)?;
            return self.strings(count, lists.flatten().map(Option::as_deref), stop);
        }
        let start = self.bytes.len();
        let width = if matches!(kind, Kind::Utc) {
            size_of::<i64>()
        } else {
            usize::from(binding.array_decimal.bytes())
        };
        let extent = rows
            .len()
            .checked_mul(width)
            .ok_or(Error::Limit(Quantity::Product))?;
        if extent > self.limit.saturating_sub(start) {
            return Err(Error::Limit(Quantity::Product));
        }
        self.bytes.reserve(extent);
        for row in rows {
            stop.check()?;
            match row[i] {
                Cell::Scaled(v) => self
                    .bytes
                    .extend_from_slice(&i128::from(v).to_le_bytes()[..width]),
                Cell::Utc(v) => self.bytes.extend(binding.epoch.write(v)?.to_le_bytes()),
                Cell::Null => self.bytes.extend_from_slice(&[0; 16][..width]),
                _ => return Err(Error::Invalid("numeric IPC value")),
            }
        }
        self.seal(start)
    }
}

pub(crate) fn write(columns: Columns<'_>, rows: &[Row], meter: &mut Meter<'_>) -> Result<Vec<u8>> {
    let binding = meter.plan.binding();
    write_batch(columns, rows, meter, |batch, i, kind, rows, stop| {
        batch.column(i, kind, rows, binding, stop)
    })
}

pub(crate) fn write_matrix(
    width: usize,
    rows: &[Vec<String>],
    meter: &mut Meter<'_>,
) -> Result<Vec<u8>> {
    write_batch(
        Columns::Matrix(width),
        rows,
        meter,
        |batch, i, _, rows, stop| {
            let strings = rows.iter().map(|row| Some(row[i].as_str()));
            batch.strings(rows.len(), strings, stop)
        },
    )
}

fn write_batch<T>(
    columns: Columns<'_>,
    rows: &[T],
    meter: &mut Meter<'_>,
    write_column: impl Fn(&mut Batch, usize, &Kind, &[T], &Cancellation) -> Result<()>,
) -> Result<Vec<u8>> {
    meter.charge(Quantity::Product, 8)?;
    let element = FieldSpec {
        name: &meter.plan.binding().element,
        nullable: true,
        physical: Type::Utf8,
        child: None,
    };
    let mut schema = SchemaWriter::new(columns.len());
    for col in columns.iter() {
        schema.field(&field(
            &col.name,
            col.kind,
            col.nullable,
            meter.plan.binding(),
            &element,
        ));
    }
    let mut out = Vec::new();
    frame(meter, &mut out, &schema.finish(), &[])?;
    for chunk in rows.chunks(meter.plan.chunk_size(rows.len())) {
        meter.charge(Quantity::Work, 1)?;
        let count = chunk.len();
        let mut batch = Batch {
            limit: meter.left[Quantity::Product],
            ..Batch::default()
        };
        for i in 0..columns.len() {
            meter.at.field = Some(i);
            write_column(&mut batch, i, shape(columns, i).0, chunk, meter.stop)?;
        }
        let length = i64::from(short(count)?);
        let body_length = i64::from(short(batch.bytes.len())?);
        let metadata = format::record_batch(length, &batch.nodes, &batch.buffers, body_length);
        frame(meter, &mut out, &metadata, &batch.bytes)?;
    }
    out.extend(CONTINUE);
    out.extend([0; 4]);
    Ok(out)
}
