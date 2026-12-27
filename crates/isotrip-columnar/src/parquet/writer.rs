// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Emit an uncompressed data page per column in physical order.

use super::format::{
    ColumnChunk, ColumnMetaData, CompressionCodec, DataPageHeader, Encoding, FileMetaData, Noted,
    PageHeader, PageType, RowGroup,
};
use super::{coefficient_width, leaf, levels, maximum, path, schema};
use crate::{Cell, Column, Columns, Error, Kind, Meter, Quantity, Result, Row, short};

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
                let width = usize::from(coefficient_width(meter.pages()?)?.bytes());
                meter.charge(Quantity::Product, width)?;
                body.extend_from_slice(&i64::from(*v).to_le_bytes()[..width]);
            }
            Cell::Utc(ms) => {
                definitions.push(max);
                meter.charge(Quantity::Product, size_of_val(ms))?;
                body.extend(meter.plan.binding().epoch.write(*ms)?.to_le_bytes());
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

fn group<'a, 'p: 'a>(
    out: &mut Vec<u8>,
    columns: Columns<'a>,
    rows: &[Row],
    meter: &mut Meter<'p>,
) -> Result<RowGroup<'a>> {
    let first = out.len();
    let mut chunks = Vec::new();
    for (i, col) in columns.iter().enumerate() {
        meter.at.field = Some(i);
        let start = out.len();
        let (count, body) = page(&col, i, rows, meter)?;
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
        meter.charge(Quantity::Product, out.len() - start)?;
        out.extend_from_slice(&body);
        let n = i64::from(short(out.len() - start)?);
        let meta = ColumnMetaData {
            type_: leaf(col.kind, meter.pages()?),
            encodings: vec![Encoding::PLAIN, Encoding::RLE],
            path_in_schema: path(&col, meter)?,
            codec: CompressionCodec::UNCOMPRESSED,
            num_values: i64::from(count),
            total_uncompressed_size: n,
            total_compressed_size: n,
            data_page_offset: i64::from(short(
                start
                    .checked_add(meter.origin)
                    .ok_or(Error::Limit(Quantity::Product))?,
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
                .checked_add(meter.origin)
                .ok_or(Error::Limit(Quantity::Product))?,
        )?)),
        total_compressed_size: Some(n),
    })
}

pub(crate) fn write(columns: Columns<'_>, rows: &[Row], meter: &mut Meter<'_>) -> Result<Vec<u8>> {
    meter.charge(Quantity::Product, 4)?;
    let mut out = Vec::new();
    let mut groups = Vec::new();
    for chunk in rows.chunks(meter.plan.chunk_size(rows.len())) {
        meter.charge(Quantity::Work, 1)?;
        meter.reserve(columns.len(), size_of::<ColumnChunk<'_>>())?;
        groups.push(group(&mut out, columns, chunk, meter)?);
    }
    let pages = meter.pages()?;
    let mut schema = schema(columns, meter)?;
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
    meter.charge(Quantity::Product, footer)?;
    out.reserve_exact(footer.saturating_add(8));
    metadata.write(&mut out)?;
    let length = u32::try_from(footer).map_err(|_range| Error::Limit(Quantity::Scratch))?;
    out.extend(length.to_le_bytes());
    Ok(out)
}
