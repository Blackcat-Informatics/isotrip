// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One schema, at most one batch, explicit end marker.

use super::{CONTINUE, ipc, planus};
use crate::{Cancellation, Cell, Columns, Error, Kind, Meter, Quantity, Result, Row, short};

fn field(name: String, kind: &Kind, nullable: bool) -> ipc::Field {
    let mut children = Vec::new();
    let physical = match kind {
        Kind::Text | Kind::Enum(_) => ipc::Type::Utf8(Box::new(ipc::Utf8 {})),
        Kind::Scaled { scale, .. } => ipc::Type::Decimal(Box::new(ipc::Decimal {
            precision: 8,
            scale: i32::from(*scale),
            bit_width: 128,
        })),
        Kind::Utc => ipc::Type::Timestamp(Box::new(ipc::Timestamp {
            unit: ipc::TimeUnit::Millisecond,
            timezone: Some("UTC".to_owned()),
        })),
        Kind::List => {
            children.push(field("element".to_owned(), &Kind::Text, true));
            ipc::Type::List(Box::new(ipc::List {}))
        }
    };
    ipc::Field {
        name: Some(name),
        nullable,
        type_: Some(physical),
        dictionary: None,
        children: Some(children),
        custom_metadata: None,
    }
}

fn frame(
    meter: &mut Meter<'_>,
    out: &mut Vec<u8>,
    header: ipc::MessageHeader,
    body: &[u8],
) -> Result<()> {
    let message = ipc::Message {
        version: ipc::MetadataVersion::V5,
        header: Some(header),
        body_length: i64::from(short(body.len())?),
        custom_metadata: None,
    };
    let mut builder = planus::Builder::new();
    let bytes = builder.finish(&message, None);
    let n = bytes
        .len()
        .checked_next_multiple_of(8)
        .ok_or(Error::Limit(Quantity::Scratch))?;
    meter.charge(
        Quantity::Product,
        n.saturating_add(8).saturating_add(body.len()),
    )?;
    // Another frame or the eight-octet end marker follows every frame.
    out.reserve(n + 16 + body.len());
    out.extend(CONTINUE);
    out.extend(short(n)?.to_le_bytes());
    out.extend_from_slice(bytes);
    out.resize(out.len() + n - bytes.len(), 0);
    out.extend_from_slice(body);
    Ok(())
}

#[derive(Default)]
struct Batch {
    buffers: Vec<ipc::Buffer>,
    nodes: Vec<ipc::FieldNode>,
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
        self.buffers.push(ipc::Buffer {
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
        self.nodes.push(ipc::FieldNode {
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

    fn column(&mut self, i: usize, kind: &Kind, rows: &[Row], stop: &Cancellation) -> Result<()> {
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
        let width = if matches!(kind, Kind::Utc) { 8 } else { 16 };
        self.bytes.reserve(rows.len() * width);
        for row in rows {
            stop.check()?;
            match row[i] {
                Cell::Scaled(v) => self.bytes.extend(i128::from(v).to_le_bytes()),
                Cell::Utc(v) => self.bytes.extend(v.to_le_bytes()),
                Cell::Null if matches!(kind, Kind::Utc) => self.bytes.extend([0; 8]),
                Cell::Null => self.bytes.extend([0; 16]),
                _ => return Err(Error::Invalid("numeric IPC value")),
            }
        }
        self.seal(start)
    }
}

pub(crate) fn write(columns: Columns<'_>, rows: &[Row], meter: &mut Meter<'_>) -> Result<Vec<u8>> {
    write_batch(columns, rows.len(), meter, |batch, i, kind, stop| {
        batch.column(i, kind, rows, stop)
    })
}

pub(crate) fn write_matrix(
    width: usize,
    rows: &[Vec<String>],
    meter: &mut Meter<'_>,
) -> Result<Vec<u8>> {
    write_batch(
        Columns::Matrix(width),
        rows.len(),
        meter,
        |batch, i, _, stop| {
            let strings = rows.iter().map(|row| Some(row[i].as_str()));
            batch.strings(rows.len(), strings, stop)
        },
    )
}

fn write_batch(
    columns: Columns<'_>,
    count: usize,
    meter: &mut Meter<'_>,
    write_column: impl Fn(&mut Batch, usize, &Kind, &Cancellation) -> Result<()>,
) -> Result<Vec<u8>> {
    meter.charge(Quantity::Product, 8)?;
    let fields = columns
        .iter()
        .map(|col| field(col.name.into_owned(), col.kind, col.nullable))
        .collect();
    let schema = ipc::Schema {
        endianness: ipc::Endianness::Little,
        fields: Some(fields),
        custom_metadata: None,
        features: None,
    };
    let mut out = Vec::new();
    frame(
        meter,
        &mut out,
        ipc::MessageHeader::Schema(Box::new(schema)),
        &[],
    )?;
    if count > 0 {
        let mut batch = Batch {
            limit: meter.left[Quantity::Product],
            ..Batch::default()
        };
        for (i, col) in columns.iter().enumerate() {
            meter.at.field = Some(i);
            write_column(&mut batch, i, col.kind, meter.stop)?;
        }
        let header = ipc::RecordBatch {
            length: i64::from(short(count)?),
            nodes: Some(batch.nodes),
            buffers: Some(batch.buffers),
            compression: None,
            variadic_buffer_counts: None,
        };
        frame(
            meter,
            &mut out,
            ipc::MessageHeader::RecordBatch(Box::new(header)),
            &batch.bytes,
        )?;
    }
    out.extend(CONTINUE);
    out.extend([0; 4]);
    Ok(out)
}
