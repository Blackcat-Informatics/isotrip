// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Decode column chunks in file order. A page never owns a new row group.

use super::{leaf, levels, maximum, path, schema};
use crate::{
    Cell, Column, Columns, Error, Field, Kind, Meter, Quantity, Result, Row, Table, ensure, ipc,
    number, size, take, word,
};
use parquet_format_safe::{
    ColumnChunk, CompressionCodec, Encoding, FieldRepetitionType, FileMetaData, KeyValue,
    PageHeader, PageType, thrift::protocol::TCompactInputProtocol,
};

fn metadata(values: &[KeyValue], columns: Columns<'_>, meter: &mut Meter<'_>) -> Result<()> {
    let mut seen = false;
    for entry in values {
        if entry.key.starts_with("ARROW:extension:") {
            return Err(Error::Unsupported("Parquet extension metadata"));
        }
        if entry.key == "ARROW:schema" {
            ensure(!seen, "duplicate embedded Arrow schema")?;
            seen = true;
            let encoded = entry
                .value
                .as_deref()
                .ok_or(Error::Invalid("missing embedded schema"))?;
            meter.charge(Quantity::Scratch, encoded.len())?;
            let bytes = purrdf_xsd::parse_base64(encoded)
                .map_err(|_lexical| Error::Invalid("invalid schema Base64"))?;
            ipc::overlay(&bytes, columns, meter)?;
        }
    }
    Ok(())
}

fn metadata_and_pages<'a>(
    bytes: &'a [u8],
    meter: &mut Meter<'_>,
) -> Result<(FileMetaData, &'a [u8])> {
    let inner = bytes
        .strip_prefix(b"PAR1")
        .and_then(|v| v.strip_suffix(b"PAR1"))
        .ok_or(Error::Invalid("Parquet magic"))?;
    let (len, data) = inner
        .last_chunk::<4>()
        .map(|b| (u32::from_le_bytes(*b) as usize, &inner[..inner.len() - 4]))
        .ok_or(Error::Invalid("missing footer length"))?;
    let split = data
        .len()
        .checked_sub(len)
        .ok_or(Error::Invalid("footer length"))?;
    let (pages, mut input) = data.split_at(split);
    if len > meter.left[Quantity::Scratch] {
        return Err(Error::Limit(Quantity::Scratch));
    }
    let mut protocol = TCompactInputProtocol::new(&mut input, meter.left[Quantity::Scratch] / 128);
    let meta = FileMetaData::read_from_in_protocol(&mut protocol)?;
    ensure(
        input.is_empty() && matches!(meta.version, 1 | 2),
        "Parquet footer",
    )?;
    if meta.encryption_algorithm.is_some() || meta.footer_signing_key_metadata.is_some() {
        return Err(Error::Unsupported("encrypted or signed footer"));
    }
    meter.charge(Quantity::Scratch, len)?;
    Ok((meta, pages))
}

fn footer<'a>(
    bytes: &'a [u8],
    columns: Columns<'_>,
    meter: &mut Meter<'_>,
) -> Result<(FileMetaData, &'a [u8])> {
    let (meta, pages) = metadata_and_pages(bytes, meter)?;
    metadata(
        meta.key_value_metadata.as_deref().unwrap_or_default(),
        columns,
        meter,
    )?;
    let expected = schema(columns)?;
    ensure(expected.len() == meta.schema.len(), "Parquet schema arity")?;
    let mut owners = columns.iter().enumerate().flat_map(|(index, col)| {
        std::iter::repeat_n(index, if matches!(col.kind, Kind::List) { 3 } else { 1 })
    });
    for (i, (actual, mut target)) in meta.schema.iter().zip(expected).enumerate() {
        target.field_id = actual.field_id;
        if i == 0 {
            target.name.clone_from(&actual.name);
            if actual.repetition_type.is_none() {
                target.repetition_type = None;
            } else {
                ensure(
                    actual.repetition_type == Some(FieldRepetitionType::REQUIRED),
                    "root repetition",
                )?;
            }
        } else {
            meter.at.field = owners.next();
        }
        if actual.converted_type.is_none() {
            target.converted_type = None;
        }
        ensure(*actual == target, "Parquet schema or annotation mismatch")?;
    }
    meter.at.field = None;
    Ok((meta, pages))
}

fn text(bytes: &mut &[u8], meter: &mut Meter<'_>) -> Result<String> {
    let n = number(bytes)?;
    meter.text(take(bytes, n)?)
}

fn scalar(bytes: &mut &[u8], kind: &Kind, meter: &mut Meter<'_>) -> Result<Cell> {
    Ok(match kind {
        Kind::Text | Kind::Enum(_) => Cell::Text(text(bytes, meter)?),
        Kind::Scaled { .. } => Cell::Scaled(i32::from_le_bytes(word(bytes)?)),
        Kind::Utc => Cell::Utc(i64::from_le_bytes(word(bytes)?)),
        Kind::List => return Err(Error::Invalid("list in scalar position")),
    })
}

struct Sink<'a> {
    col: &'a Column<'a>,
    rows: &'a mut [Row],
    next: usize,
    base: usize,
}

impl Sink<'_> {
    fn append(
        &mut self,
        repeat: u8,
        level: u8,
        body: &mut &[u8],
        meter: &mut Meter<'_>,
    ) -> Result<()> {
        meter.stop.check()?;
        meter.at.row = self
            .next
            .checked_sub(usize::from(repeat))
            .map(|n| self.base + n);
        let max = maximum(self.col);
        if repeat == 0 {
            let row = self
                .rows
                .get_mut(self.next)
                .ok_or(Error::Invalid("excess Parquet rows"))?;
            self.next += 1;
            if level == 0 && self.col.nullable {
                row.push(Cell::Null);
                return Ok(());
            }
            if !matches!(self.col.kind, Kind::List) {
                row.push(scalar(body, self.col.kind, meter)?);
                return Ok(());
            }
            row.push(Cell::List(Vec::new()));
            if level == max - 2 {
                return Ok(());
            }
        }
        let Some(Cell::List(items)) = self
            .next
            .checked_sub(1)
            .and_then(|i| self.rows[i].last_mut())
        else {
            return Err(Error::Invalid("orphan repeated element"));
        };
        ensure(
            level >= max - 1 && (repeat == 0 || !items.is_empty()),
            "invalid list continuation",
        )?;
        meter.cells(1)?;
        items.push((level == max).then(|| text(body, meter)).transpose()?);
        Ok(())
    }

    fn page(&mut self, bytes: &mut &[u8], meter: &mut Meter<'_>) -> Result<usize> {
        meter.charge(Quantity::Work, 1)?;
        let header = PageHeader::read_from_in_protocol(&mut TCompactInputProtocol::new(
            &mut *bytes,
            meter.left[Quantity::Scratch] / 128,
        ))?;
        if header.crc.is_some()
            || header.index_page_header.is_some()
            || header.dictionary_page_header.is_some()
        {
            return Err(Error::Unsupported(
                "expected a data page without a checksum",
            ));
        }
        ensure(
            header.compressed_page_size == header.uncompressed_page_size,
            "uncompressed page size",
        )?;
        let mut body = take(bytes, size(header.compressed_page_size)?)?;
        let v2 = header.data_page_header_v2.as_ref();
        let (n, encoding) = match (header.type_, header.data_page_header, v2) {
            (PageType::DATA_PAGE, Some(data), None) => {
                if data.definition_level_encoding != Encoding::RLE
                    || data.repetition_level_encoding != Encoding::RLE
                {
                    return Err(Error::Unsupported("Parquet level encoding"));
                }
                (size(data.num_values)?, data.encoding)
            }
            (PageType::DATA_PAGE_V2, None, Some(data)) => (size(data.num_values)?, data.encoding),
            _ => return Err(Error::Invalid("inconsistent data page header")),
        };
        if encoding != Encoding::PLAIN {
            return Err(Error::Unsupported("Parquet value encoding"));
        }
        if n > meter.left[Quantity::Cells].saturating_add(self.rows.len() - self.next) {
            return Err(Error::Limit(Quantity::Cells));
        }
        let levels_size = n.saturating_mul(2);
        meter.charge(Quantity::Scratch, levels_size)?;
        let list = u8::from(matches!(self.col.kind, Kind::List));
        let repetition = levels::read(
            &mut body,
            list,
            n,
            v2.map(|h| size(h.repetition_levels_byte_length))
                .transpose()?,
            meter,
        )?;
        let max = maximum(self.col);
        let definitions = levels::read(
            &mut body,
            max,
            n,
            v2.map(|h| size(h.definition_levels_byte_length))
                .transpose()?,
            meter,
        )?;
        if v2.is_some() {
            ensure(
                repetition.first().is_none_or(|&r| r == 0),
                "V2 page splits a row",
            )?;
        }
        let start = self.next;
        let mut nulls = 0;
        for (repeat, level) in repetition.into_iter().zip(definitions) {
            self.append(repeat, level, &mut body, meter)?;
            nulls += usize::from(level < max);
        }
        if let Some(data) = v2 {
            ensure(self.next - start == size(data.num_rows)?, "V2 row count")?;
            ensure(nulls == size(data.num_nulls)?, "V2 null count")?;
        }
        meter.left[Quantity::Scratch] += levels_size;
        ensure(body.is_empty(), "trailing Parquet page bytes")?;
        Ok(n)
    }

    fn chunk(
        mut self,
        chunk: &ColumnChunk,
        offset: usize,
        input: &mut &[u8],
        meter: &mut Meter<'_>,
    ) -> Result<()> {
        if chunk.file_path.is_some()
            || chunk.crypto_metadata.is_some()
            || chunk.encrypted_column_metadata.is_some()
            || chunk.offset_index_offset.is_some()
            || chunk.offset_index_length.is_some()
            || chunk.column_index_offset.is_some()
            || chunk.column_index_length.is_some()
        {
            return Err(Error::Unsupported("external, encrypted or indexed chunk"));
        }
        let meta = chunk
            .meta_data
            .as_ref()
            .ok_or(Error::Invalid("missing chunk metadata"))?;
        if meta.codec != CompressionCodec::UNCOMPRESSED
            || meta.index_page_offset.is_some()
            || meta.bloom_filter_offset.is_some()
            || meta.dictionary_page_offset.is_some()
            || meta
                .encodings
                .iter()
                .any(|e| !matches!(*e, Encoding::PLAIN | Encoding::RLE))
        {
            return Err(Error::Unsupported("Parquet chunk encoding or index"));
        }
        if meta
            .key_value_metadata
            .as_ref()
            .is_some_and(|v| !v.is_empty())
        {
            return Err(Error::Unsupported("column-specific metadata"));
        }
        ensure(
            meta.type_ == leaf(self.col.kind) && meta.path_in_schema == path(self.col),
            "chunk schema path",
        )?;
        ensure(
            meta.total_compressed_size == meta.total_uncompressed_size,
            "chunk size mismatch",
        )?;
        let n = size(meta.total_compressed_size)?;
        ensure(
            size(meta.data_page_offset)? == offset || (n == 0 && meta.data_page_offset == 0),
            "chunk offset",
        )?;
        if n != 0 {
            ensure(
                meta.encodings.contains(&Encoding::PLAIN)
                    && (maximum(self.col) == 0 || meta.encodings.contains(&Encoding::RLE)),
                "missing column encoding",
            )?;
        }
        let mut page_count = 0_usize;
        let mut pages = take(input, n)?;
        let mut values = size(meta.num_values)?;
        while !pages.is_empty() {
            page_count += 1;
            let used = self.page(&mut pages, meter)?;
            values = values
                .checked_sub(used)
                .ok_or(Error::Invalid("excess values"))?;
        }
        if let Some(stats) = &meta.encoding_stats {
            let mut left = page_count;
            for stat in stats {
                ensure(
                    stat.page_type == PageType::DATA_PAGE && stat.encoding == Encoding::PLAIN,
                    "contradictory page encoding",
                )?;
                left = left
                    .checked_sub(size(stat.count)?)
                    .ok_or(Error::Invalid("page count"))?;
            }
            ensure(left == 0, "missing page statistics")?;
        }
        ensure(
            values == 0 && self.next == self.rows.len(),
            "truncated column",
        )
    }
}

pub(crate) fn read(bytes: &[u8], fields: &[Field], meter: &mut Meter<'_>) -> Result<Table> {
    meter.columns(fields.len())?;
    let columns = Columns::Profile(fields);
    let (meta, mut input) = footer(bytes, columns, meter)?;
    let page_bytes = input.len();
    let mut table = Vec::new();
    for group in meta.row_groups {
        meter.charge(Quantity::Work, 1)?;
        let count = size(group.num_rows)?;
        meter.rows(count, fields.len())?;
        ensure(
            group.columns.len() == fields.len(),
            "row group column count",
        )?;
        let first = table.len();
        table.extend((0..count).map(|_| Vec::with_capacity(fields.len())));
        let start = input.len();
        for (i, (col, chunk)) in columns.iter().zip(group.columns).enumerate() {
            meter.at.field = Some(i);
            let offset = 4 + page_bytes - input.len();
            Sink {
                col: &col,
                rows: &mut table[first..],
                next: 0,
                base: first,
            }
            .chunk(&chunk, offset, &mut input, meter)?;
            meter.at.field = None;
            meter.at.row = None;
        }
        ensure(
            size(group.total_byte_size)? == start - input.len()
                && group
                    .total_compressed_size
                    .is_none_or(|n| n == group.total_byte_size),
            "row group size",
        )?;
    }
    ensure(
        input.is_empty() && table.len() == size(meta.num_rows)?,
        "file row count or trailing pages",
    )?;
    Ok(table)
}

pub(crate) fn infer(bytes: &[u8], meter: &mut Meter<'_>) -> Result<Vec<Field>> {
    use super::{Logical, Repetition};
    let (meta, _) = metadata_and_pages(bytes, meter)?;
    let (root, mut remaining) = meta
        .schema
        .split_first()
        .ok_or(Error::Invalid("missing root"))?;
    let width = size(
        root.num_children
            .ok_or(Error::Invalid("missing children"))?,
    )?;
    ensure(
        width > 0 && width <= remaining.len(),
        "invalid Parquet width",
    )?;
    let mut fields = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    while let Some((element, rest)) = remaining.split_first() {
        meter.stop.check()?;
        ensure(
            !element.name.is_empty() && names.insert(&element.name),
            "invalid field name",
        )?;
        remaining = rest;
        let kind = match &element.logical_type {
            Some(Logical::STRING(_)) => Kind::Text,
            Some(Logical::DECIMAL(decimal)) if (0..=8).contains(&decimal.scale) => Kind::Scaled {
                scale: u8::try_from(decimal.scale).map_err(|_overflow| Error::Invalid("scale"))?,
                low: -99_999_999,
                high: 99_999_999,
            },
            Some(Logical::TIMESTAMP(_)) => Kind::Utc,
            Some(Logical::LIST(_)) => {
                remaining = rest
                    .get(2..)
                    .ok_or(Error::Invalid("incomplete list schema"))?;
                Kind::List
            }
            _ => return Err(Error::Unsupported("Parquet field type")),
        };
        fields.push(Field {
            name: element.name.clone(),
            predicate: format!("urn:isotrip:field:{}", fields.len()),
            distinction: "Datatype".into(),
            nullable: element.repetition_type == Some(Repetition::OPTIONAL),
            kind,
        });
    }
    ensure(fields.len() == width, "Parquet width mismatch")?;
    Ok(fields)
}
