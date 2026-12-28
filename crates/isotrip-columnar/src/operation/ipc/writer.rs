// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One schema, bounded batches and an explicit end marker.

use super::super::{
    Budget, Columns, Cost, EncodeTime, Error, Kind, Quantity, Result, Source, Value, short,
};
use super::{
    CONTINUE, Layout,
    format::{self, Buffer, FieldNode, FieldSpec, SchemaWriter, Type},
};

fn field<'a>(
    name: &'a str,
    kind: Kind,
    nullable: bool,
    binding: Layout<'a>,
    child: &'a FieldSpec<'a>,
) -> FieldSpec<'a> {
    let physical = match kind {
        Kind::Text => Type::Utf8,
        Kind::Scaled { scale, .. } => Type::Decimal {
            precision: i32::from(binding.precision),
            scale: i32::from(scale),
            bit_width: 8 * i32::from(binding.decimal_bytes),
        },
        Kind::Utc => Type::Timestamp {
            unit: super::time_unit(binding.epoch),
            timezone: Some(binding.zone),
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

fn frame(meter: &mut impl Budget, out: &mut Vec<u8>, metadata: &[u8], body: &[u8]) -> Result<()> {
    // The metadata is already padded to a multiple of eight.
    let n = metadata.len();
    meter.spend(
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
            return Err(Error::Cost(Cost::Limit(Quantity::Product)));
        }
        self.buffers.push(Buffer {
            offset: i64::from(short(start)?),
            length: i64::from(short(self.bytes.len() - start)?),
        });
        self.bytes.resize(
            self.bytes
                .len()
                .checked_next_multiple_of(8)
                .ok_or(Error::Cost(Cost::Limit(Quantity::Scratch)))?,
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
        stop: &impl EncodeTime,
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
        kind: Kind,
        rows: &[impl Source],
        binding: Layout<'_>,
        stop: &impl EncodeTime,
    ) -> Result<()> {
        if matches!(kind, Kind::Text) {
            let strings = rows.iter().map(|row| match row.value(i) {
                Value::Text(s) => Some(s),
                _ => None,
            });
            return self.strings(rows.len(), strings, stop);
        }
        self.validity(
            rows.len(),
            rows.iter().map(|row| !matches!(row.value(i), Value::Null)),
        )?;
        if matches!(kind, Kind::List) {
            let lists = rows.iter().map(|row| match row.value(i) {
                Value::List(values) => values,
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
            usize::from(binding.decimal_bytes)
        };
        let extent = rows
            .len()
            .checked_mul(width)
            .ok_or(Error::Cost(Cost::Limit(Quantity::Product)))?;
        if extent > self.limit.saturating_sub(start) {
            return Err(Error::Cost(Cost::Limit(Quantity::Product)));
        }
        self.bytes.reserve(extent);
        for row in rows {
            stop.check()?;
            match row.value(i) {
                Value::Scaled(v) => self
                    .bytes
                    .extend_from_slice(&i128::from(v).to_le_bytes()[..width]),
                Value::Instant(v) => self.bytes.extend(stop.ticks(v)?.to_le_bytes()),
                Value::Null => self.bytes.extend_from_slice(&[0; 16][..width]),
                _ => return Err(Error::Invalid("numeric IPC value")),
            }
        }
        self.seal(start)
    }
}

pub(crate) fn write(
    columns: &impl Columns,
    rows: &[impl Source],
    layout: Layout<'_>,
    meter: &mut impl EncodeTime,
) -> Result<Vec<u8>> {
    meter.spend(Quantity::Product, 8)?;
    let element = FieldSpec {
        name: layout.element,
        nullable: true,
        physical: Type::Utf8,
        child: None,
    };
    let mut schema = SchemaWriter::new(columns.len());
    for col in columns.iter() {
        schema.field(&field(&col.name, col.kind, col.nullable, layout, &element));
    }
    let mut out = Vec::new();
    frame(meter, &mut out, &schema.finish(), &[])?;
    for chunk in rows.chunks(layout.chunk_size) {
        meter.spend(Quantity::Work, 1)?;
        let count = chunk.len();
        let mut batch = Batch {
            limit: meter.left(Quantity::Product),
            ..Batch::default()
        };
        for i in 0..columns.len() {
            meter.field(Some(i));
            batch.column(i, columns.shape(i).0, chunk, layout, meter)?;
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
