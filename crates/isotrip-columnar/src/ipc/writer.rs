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
    fn buffer(&mut self, data: &[u8]) -> Result<()> {
        if self.bytes.len().saturating_add(data.len()) > self.limit {
            return Err(Error::Limit(Quantity::Product));
        }
        self.buffers.push(ipc::Buffer {
            offset: i64::from(short(self.bytes.len())?),
            length: i64::from(short(data.len())?),
        });
        self.bytes.extend_from_slice(data);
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
        let mut bits = vec![0; n.div_ceil(8)];
        let mut null_count = 0;
        for (i, present) in values.enumerate() {
            if present {
                bits[i / 8] |= 1 << (i % 8);
            } else {
                null_count += 1;
            }
        }
        self.nodes.push(ipc::FieldNode {
            length: i64::from(short(n)?),
            null_count,
        });
        self.buffer(if null_count == 0 { &[] } else { &bits })
    }

    fn strings<'a>(
        &mut self,
        strings: impl ExactSizeIterator<Item = Option<&'a str>> + Clone,
        stop: &Cancellation,
    ) -> Result<()> {
        self.validity(strings.len(), strings.clone().map(|item| item.is_some()))?;
        let mut offsets = vec![0; 4];
        let mut bytes = Vec::new();
        for value in strings {
            stop.check()?;
            if let Some(s) = value {
                bytes.extend_from_slice(s.as_bytes());
            }
            offsets.extend(short(bytes.len())?.to_le_bytes());
        }
        self.buffer(&offsets)?;
        self.buffer(&bytes)
    }

    fn column(&mut self, i: usize, kind: &Kind, rows: &[Row], stop: &Cancellation) -> Result<()> {
        if matches!(kind, Kind::Text | Kind::Enum(_)) {
            let strings = rows.iter().map(|row| match &row[i] {
                Cell::Text(s) => Some(s.as_str()),
                _ => None,
            });
            return self.strings(strings, stop);
        }
        self.validity(
            rows.len(),
            rows.iter().map(|row| !matches!(row[i], Cell::Null)),
        )?;
        if matches!(kind, Kind::List) {
            let mut elements = Vec::new();
            let mut offsets = vec![0; 4];
            for row in rows {
                stop.check()?;
                if let Cell::List(values) = &row[i] {
                    elements.extend(values.iter().map(Option::as_deref));
                }
                offsets.extend(short(elements.len())?.to_le_bytes());
            }
            self.buffer(&offsets)?;
            return self.strings(elements.iter().copied(), stop);
        }
        let mut values = Vec::new();
        for row in rows {
            stop.check()?;
            match row[i] {
                Cell::Scaled(v) => values.extend(i128::from(v).to_le_bytes()),
                Cell::Utc(v) => values.extend(v.to_le_bytes()),
                Cell::Null if matches!(kind, Kind::Utc) => values.extend([0; 8]),
                Cell::Null => values.extend([0; 16]),
                _ => return Err(Error::Invalid("numeric IPC value")),
            }
        }
        self.buffer(&values)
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
        |batch, i, _, stop| batch.strings(rows.iter().map(|row| Some(row[i].as_str())), stop),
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
