// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Emit an uncompressed data page per column in physical order.

use super::super::{
    Column, Columns, Cost, EncodeTime, Error, Kind, Quantity, Result, Source, Value, short,
};
use super::format::{
    ColumnChunk, ColumnMetaData, CompressionCodec, DataPageHeader, Encoding, FileMetaData, Noted,
    PageHeader, PageType, RowGroup,
};
use super::{Coefficient, Layout, leaf, levels, maximum, path, schema};

fn string(values: &mut Vec<u8>, text: &str) -> Result<()> {
    values.extend(short(text.len())?.to_le_bytes());
    values.extend_from_slice(text.as_bytes());
    Ok(())
}

fn page(
    col: &Column<'_>,
    i: usize,
    rows: &[impl Source],
    layout: Layout<'_>,
    meter: &mut impl EncodeTime,
) -> Result<(i32, Vec<u8>)> {
    let list = matches!(col.kind, Kind::List);
    let max = maximum(col);
    let count = rows
        .iter()
        .map(|row| match row.value(i) {
            Value::List(elements) if !elements.is_empty() => elements.len(),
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
        meter.check()?;
        let cell = row.value(i);
        if let Value::List(elements) = cell
            && !elements.is_empty()
        {
            for (k, v) in elements.iter().enumerate() {
                meter.check()?;
                repeats.push(u8::from(k != 0));
                definitions.push(max - u8::from(v.is_none()));
                if let Some(s) = v {
                    meter.spend(Quantity::Product, 4 + s.len())?;
                    string(&mut body, s)?;
                }
            }
            continue;
        }
        if list {
            repeats.push(0);
        }
        match cell {
            Value::Null => definitions.push(0),
            Value::List(_) => definitions.push(max - 2),
            Value::Text(s) => {
                definitions.push(max);
                meter.spend(Quantity::Product, 4 + s.len())?;
                string(&mut body, s)?;
            }
            Value::Scaled(v) => {
                definitions.push(max);
                let width = if layout.decimal == Coefficient::I32 {
                    4
                } else {
                    8
                };
                meter.spend(Quantity::Product, width)?;
                body.extend_from_slice(&i64::from(v).to_le_bytes()[..width]);
            }
            Value::Instant(ms) => {
                definitions.push(max);
                meter.spend(Quantity::Product, size_of_val(&ms))?;
                body.extend(meter.ticks(ms)?.to_le_bytes());
            }
        }
    }
    let (repeated, defined) = body.split_at_mut(if list { span } else { 0 });
    if list {
        meter.spend(Quantity::Product, 4 + repeats.len() * 2)?;
        levels::write(&repeats, repeated)?;
    }
    if max != 0 {
        meter.spend(Quantity::Product, 4 + definitions.len() * 2)?;
        levels::write(&definitions, &mut defined[..span])?;
    }
    Ok((short(definitions.len())?, body))
}

fn group<'a>(
    out: &mut Vec<u8>,
    columns: &'a impl Columns,
    rows: &[impl Source],
    layout: Layout<'a>,
    meter: &mut impl EncodeTime,
) -> Result<RowGroup<'a>> {
    let first = out.len();
    let mut chunks = Vec::new();
    for (i, col) in columns.iter().enumerate() {
        meter.field(Some(i));
        let start = out.len();
        let (count, body) = page(&col, i, rows, layout, meter)?;
        let len = short(body.len())?;
        let header = PageHeader {
            type_: PageType::DATA_PAGE,
            uncompressed_page_size: len,
            compressed_page_size: len,
            data_page_header: Some(DataPageHeader {
                num_values: count,
                encoding: Encoding::PLAIN,
                definition_level_encoding: Encoding::RLE,
                repetition_level_encoding: Encoding::RLE,
            }),
            data_page_header_v2: None,
            noted: Noted::default(),
        };
        header.write(out)?;
        meter.spend(Quantity::Product, out.len() - start)?;
        out.extend_from_slice(&body);
        let n = i64::from(short(out.len() - start)?);
        let meta = ColumnMetaData {
            type_: leaf(col.kind, layout),
            encodings: vec![Encoding::PLAIN, Encoding::RLE],
            path_in_schema: path(&col, layout),
            codec: CompressionCodec::UNCOMPRESSED,
            num_values: i64::from(count),
            total_uncompressed_size: n,
            total_compressed_size: n,
            data_page_offset: i64::from(short(
                start
                    .checked_add(layout.origin)
                    .ok_or(Error::Cost(Cost::Limit(Quantity::Product)))?,
            )?),
            encoding_stats: None,
            noted: Noted::default(),
        };
        chunks.push(ColumnChunk {
            file_path: None,
            file_offset: 0,
            meta_data: Some(meta),
            noted: Noted::default(),
        });
    }
    let n = i64::from(short(out.len() - first)?);
    Ok(RowGroup {
        columns: chunks,
        total_byte_size: n,
        num_rows: i64::from(short(rows.len())?),
        file_offset: Some(i64::from(short(
            first
                .checked_add(layout.origin)
                .ok_or(Error::Cost(Cost::Limit(Quantity::Product)))?,
        )?)),
        total_compressed_size: Some(n),
    })
}

pub(crate) fn write(
    columns: &impl Columns,
    rows: &[impl Source],
    layout: Layout<'_>,
    meter: &mut impl EncodeTime,
) -> Result<Vec<u8>> {
    meter.spend(Quantity::Product, 4)?;
    let mut out = Vec::new();
    let mut groups = Vec::new();
    for chunk in rows.chunks(layout.chunk_size) {
        meter.spend(Quantity::Work, 1)?;
        meter.reserve(columns.len(), size_of::<ColumnChunk<'_>>())?;
        groups.push(group(&mut out, columns, chunk, layout, meter)?);
    }
    let pages = layout;
    let mut schema = schema(columns, layout)?;
    if !pages.annotate {
        for entry in &mut schema {
            entry.converted_type = None;
            entry.scale = None;
            entry.precision = None;
        }
    }
    let metadata = FileMetaData {
        version: i32::from(pages.version),
        schema,
        num_rows: i64::from(short(rows.len())?),
        row_groups: groups,
        key_value_metadata: Vec::new(),
        noted: Noted::default(),
    };
    // The footer is measured and charged first, so the output grows once
    // and by exactly the footer and its trailer.
    let footer = metadata.encoded_len()?;
    meter.spend(Quantity::Product, footer)?;
    out.reserve_exact(footer.saturating_add(8));
    metadata.write(&mut out)?;
    let length =
        u32::try_from(footer).map_err(|_range| Error::Cost(Cost::Limit(Quantity::Scratch)))?;
    out.extend(length.to_le_bytes());
    Ok(out)
}
