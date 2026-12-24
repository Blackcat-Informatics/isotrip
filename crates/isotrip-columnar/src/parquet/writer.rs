// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Emit an uncompressed data page per column in physical order.

use super::{leaf, levels, maximum, path, schema};
use crate::{Cell, Column, Columns, Error, Kind, Meter, Quantity, Result, Row, short};
use parquet_format_safe::{
    ColumnChunk, ColumnMetaData, CompressionCodec, DataPageHeader, Encoding, FileMetaData,
    PageHeader, PageType, RowGroup, thrift::protocol::TCompactOutputProtocol,
};

fn string(values: &mut Vec<u8>, text: &str) -> Result<()> {
    values.extend(short(text.len())?.to_le_bytes());
    values.extend_from_slice(text.as_bytes());
    Ok(())
}

fn page(col: &Column<'_>, i: usize, rows: &[Row], meter: &mut Meter<'_>) -> Result<(i32, Vec<u8>)> {
    let list = matches!(col.kind, Kind::List);
    let max = maximum(col);
    let count = rows
        .iter()
        .map(|row| match &row[i] {
            Cell::List(elements) if !elements.is_empty() => elements.len(),
            _ => 1,
        })
        .sum::<usize>();
    let mut repeats = Vec::with_capacity(if list { count } else { 0 });
    let mut definitions = Vec::with_capacity(count);
    // The level streams lead the page and their size follows from the level
    // count, so the values are written after them in place.
    let span = 4 + count * 2;
    let mut body = vec![0; (usize::from(list) + usize::from(max != 0)) * span];
    for row in rows {
        meter.stop.check()?;
        let cell = &row[i];
        if let Cell::List(elements) = cell
            && !elements.is_empty()
        {
            for (k, v) in elements.iter().enumerate() {
                meter.stop.check()?;
                repeats.push(u8::from(k != 0));
                definitions.push(max - u8::from(v.is_none()));
                if let Some(s) = v {
                    meter.charge(Quantity::Product, 4 + s.len())?;
                    string(&mut body, s)?;
                }
            }
            continue;
        }
        if list {
            repeats.push(0);
        }
        match cell {
            Cell::Null => definitions.push(0),
            Cell::List(_) => definitions.push(max - 2),
            Cell::Text(s) => {
                definitions.push(max);
                meter.charge(Quantity::Product, 4 + s.len())?;
                string(&mut body, s)?;
            }
            Cell::Scaled(v) => {
                definitions.push(max);
                meter.charge(Quantity::Product, size_of_val(v))?;
                body.extend(v.to_le_bytes());
            }
            Cell::Utc(ms) => {
                definitions.push(max);
                meter.charge(Quantity::Product, size_of_val(ms))?;
                body.extend(ms.to_le_bytes());
            }
        }
    }
    let (repeated, defined) = body.split_at_mut(if list { span } else { 0 });
    if list {
        meter.charge(Quantity::Product, 4 + repeats.len() * 2)?;
        levels::write(&repeats, repeated)?;
    }
    if max != 0 {
        meter.charge(Quantity::Product, 4 + definitions.len() * 2)?;
        levels::write(&definitions, &mut defined[..span])?;
    }
    Ok((short(definitions.len())?, body))
}

fn group(
    out: &mut Vec<u8>,
    columns: Columns<'_>,
    rows: &[Row],
    meter: &mut Meter<'_>,
) -> Result<RowGroup> {
    let mut chunks = Vec::new();
    for (i, col) in columns.iter().enumerate() {
        meter.at.field = Some(i);
        let start = out.len();
        let (count, body) = page(&col, i, rows, meter)?;
        let len = short(body.len())?;
        let data = DataPageHeader::new(count, Encoding::PLAIN, Encoding::RLE, Encoding::RLE, None);
        let header = PageHeader::new(PageType::DATA_PAGE, len, len, None, data, None, None, None);
        header.write_to_out_protocol(&mut TCompactOutputProtocol::new(&mut *out))?;
        meter.charge(Quantity::Product, out.len() - start)?;
        out.extend_from_slice(&body);
        let n = i64::from(short(out.len() - start)?);
        let meta = ColumnMetaData::new(
            leaf(col.kind),
            vec![Encoding::PLAIN, Encoding::RLE],
            path(&col),
            CompressionCodec::UNCOMPRESSED,
            i64::from(count),
            n,
            n,
            None,
            i64::from(short(start)?),
            None,
            None,
            None,
            None,
            None,
        );
        chunks.push(ColumnChunk::new(
            None, 0, meta, None, None, None, None, None, None,
        ));
    }
    let n = i64::from(short(out.len() - 4)?);
    Ok(RowGroup::new(
        chunks,
        n,
        i64::from(short(rows.len())?),
        None,
        4,
        n,
        None,
    ))
}

pub(crate) fn write(columns: Columns<'_>, rows: &[Row], meter: &mut Meter<'_>) -> Result<Vec<u8>> {
    meter.charge(Quantity::Product, 12)?;
    let mut out = b"PAR1".to_vec();
    let groups = if rows.is_empty() {
        Vec::new()
    } else {
        vec![group(&mut out, columns, rows, meter)?]
    };
    let metadata = FileMetaData::new(
        2,
        schema(columns)?,
        i64::from(short(rows.len())?),
        groups,
        None,
        None,
        None,
        None,
        None,
    );
    let mut footer = Vec::new();
    metadata.write_to_out_protocol(&mut TCompactOutputProtocol::new(&mut footer))?;
    meter.charge(Quantity::Product, footer.len())?;
    out.reserve_exact(footer.len() + 8);
    out.extend_from_slice(&footer);
    let length = u32::try_from(footer.len()).map_err(|_range| Error::Limit(Quantity::Scratch))?;
    out.extend(length.to_le_bytes());
    out.extend(b"PAR1");
    Ok(out)
}
