// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Decode column chunks in file order. A page never owns a new row group.

use super::format::{
    ColumnChunk, CompressionCodec, DataPageHeaderV2, Encoding, FileMetaData, KeyValue, LogicalType,
    Noted, PageHeader, PageType, Repetition, SchemaElement, Standalone, Union,
};
use super::{Annotation, leaf, levels, maximum, path, schema};
use crate::{
    Cell, Column, Columns, Error, Field, Kind, Meter, Quantity, Result, Table, ensure, ipc, number,
    size, take, word,
};

/// The share of the remaining scratch that a footer may reserve for its
/// lists, and the most that a length or count in it may declare: one 8th.
/// `adapters/columnar.md` states the footers that it holds.
pub(crate) const FOOTER_SHARE: usize = 8;

/// The share of the remaining scratch that bounds a length or count in a
/// page header, which reserves nothing: one 128th.
const PAGE_SHARE: usize = 128;

/// Fields of a footer that a profile file never carries.
const REFUSED_FOOTER: [Noted; 2] = [
    Noted::ENCRYPTION_ALGORITHM,
    Noted::FOOTER_SIGNING_KEY_METADATA,
];

/// Fields of a column chunk that point outside the file or into an index or
/// an encrypted part.
const REFUSED_CHUNK: [Noted; 6] = [
    Noted::OFFSET_INDEX_OFFSET,
    Noted::OFFSET_INDEX_LENGTH,
    Noted::COLUMN_INDEX_OFFSET,
    Noted::COLUMN_INDEX_LENGTH,
    Noted::CRYPTO_METADATA,
    Noted::ENCRYPTED_COLUMN_METADATA,
];

/// Fields of the column metadata that name an index page, a dictionary page
/// or a Bloom filter.
const REFUSED_METADATA: [Noted; 3] = [
    Noted::INDEX_PAGE_OFFSET,
    Noted::DICTIONARY_PAGE_OFFSET,
    Noted::BLOOM_FILTER_OFFSET,
];

/// Fields of a page header that a plain data page never carries.
const REFUSED_PAGE: [Noted; 3] = [
    Noted::CHECKSUM,
    Noted::INDEX_PAGE_HEADER,
    Noted::DICTIONARY_PAGE_HEADER,
];

fn metadata(values: &[KeyValue<'_>], columns: Columns<'_>, meter: &mut Meter<'_>) -> Result<()> {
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
) -> Result<(FileMetaData<'a>, &'a [u8])> {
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
    let (pages, input) = data.split_at(split);
    if len > meter.left[Quantity::Scratch] {
        return Err(Error::Limit(Quantity::Scratch));
    }
    let (meta, used) = FileMetaData::read(input, meter.left[Quantity::Scratch] / FOOTER_SHARE)?;
    ensure(
        used == input.len() && matches!(meta.version, 1 | 2),
        "Parquet footer",
    )?;
    if meta.noted.any(&REFUSED_FOOTER) {
        return Err(Error::Unsupported("encrypted or signed footer"));
    }
    meter.charge(Quantity::Scratch, len)?;
    Ok((meta, pages))
}

/// Refuse the first annotation of the schema that the reader does not know,
/// before anything compares the schema. The location names the column where
/// it is one of the `declared` fields of a profile.
fn known(schema: &[SchemaElement<'_>], declared: usize, meter: &mut Meter<'_>) -> Result<()> {
    for (at, element) in schema.iter().enumerate() {
        if let Some(LogicalType::Unknown(union, field)) = element.logical_type {
            let column = column(schema, at);
            meter.at.field = column.map(|(i, _)| i).filter(|&i| i < declared);
            return Err(unknown(union, field, column.map(|(_, name)| name)));
        }
    }
    Ok(())
}

#[cold]
fn unknown(union: Union, field: i16, column: Option<&str>) -> Error {
    Error::Annotation(Box::new(Annotation {
        union,
        field,
        column: column.map(str::to_owned),
    }))
}

/// The position and name of the top-level column that holds the element at
/// `at` of the flattened schema; the root belongs to none.
#[cold]
fn column<'s>(schema: &'s [SchemaElement<'_>], at: usize) -> Option<(usize, &'s str)> {
    let mut next = 1;
    let mut index = 0;
    loop {
        let head = schema.get(next)?;
        let mut open = 1_usize;
        while open > 0 {
            let element = schema.get(next)?;
            if next == at {
                return Some((index, &head.name));
            }
            let children = element.num_children.and_then(|n| usize::try_from(n).ok());
            open = (open - 1).saturating_add(children.unwrap_or(0));
            next += 1;
        }
        index += 1;
    }
}

fn footer<'a>(
    bytes: &'a [u8],
    columns: Columns<'_>,
    meter: &mut Meter<'_>,
) -> Result<(FileMetaData<'a>, &'a [u8])> {
    let (meta, pages) = metadata_and_pages(bytes, meter)?;
    known(&meta.schema, columns.len(), meter)?;
    metadata(&meta.key_value_metadata, columns, meter)?;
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
                    actual.repetition_type == Some(Repetition::REQUIRED),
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

#[inline]
fn scalar(bytes: &mut &[u8], kind: &Kind, meter: &mut Meter<'_>) -> Result<Cell> {
    Ok(match kind {
        Kind::Text | Kind::Enum(_) => Cell::Text(text(bytes, meter)?),
        Kind::Scaled { .. } => Cell::Scaled(i32::from_le_bytes(word(bytes)?)),
        Kind::Utc => Cell::Utc(i64::from_le_bytes(word(bytes)?)),
        Kind::List => return Err(Error::Invalid("list in scalar position")),
    })
}

/// One column of one row group, filling the rows of the table. The first
/// column adds the rows. After reading its levels, a page makes rows ahead:
/// at most one for each value that it declares, no more than its values
/// below the largest definition level and the octets left in its body
/// together, and none beyond the rows that the group declares. For a
/// repeated column these can include rows that a later page begins. A
/// value that begins a row not yet made adds that row. The other columns
/// fill the rows that the first column added.
struct Sink<'a> {
    col: &'a Column<'a>,
    table: &'a mut Table,
    /// The index in the table of the first row of the group.
    base: usize,
    /// The rows that the group declares.
    count: usize,
    /// The cells of a row.
    width: usize,
    /// The rows of the group that the column has begun.
    next: usize,
}

impl Sink<'_> {
    /// Make up to `rows` rows that the column has not begun, within the rows
    /// that the group declares. The caller bounds `rows` by the values of
    /// the page that take no octet and the octets left in its body.
    fn ahead(&mut self, rows: usize) {
        let end = self.base + self.next + rows.min(self.count - self.next);
        if let Some(more) = end.checked_sub(self.table.len()) {
            let width = self.width;
            self.table
                .extend((0..more).map(|_| Vec::with_capacity(width)));
        }
    }

    /// Add a row that the page did not make ahead, within the rows that the
    /// group declares.
    #[cold]
    fn add(&mut self) -> Result<()> {
        ensure(self.next < self.count, "excess Parquet rows")?;
        self.table.push(Vec::with_capacity(self.width));
        Ok(())
    }

    /// The repetition and definition levels of the `n` values of a page. A
    /// column whose largest level of a kind is 0 stores none of that kind.
    fn levels(
        &self,
        body: &mut &[u8],
        n: usize,
        v2: Option<DataPageHeaderV2>,
        meter: &mut Meter<'_>,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let list = u8::from(matches!(self.col.kind, Kind::List));
        let repetition = levels::read(
            body,
            list,
            n,
            v2.map(|h| size(h.repetition_levels_byte_length))
                .transpose()?,
            meter,
        )?;
        let definitions = levels::read(
            body,
            maximum(self.col),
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
        Ok((repetition, definitions))
    }

    /// Append the values of a page by their repetition and definition
    /// levels.
    fn values(
        &mut self,
        levels: impl Iterator<Item = (u8, u8)>,
        body: &mut &[u8],
        meter: &mut Meter<'_>,
    ) -> Result<()> {
        for (repeat, level) in levels {
            self.append(repeat, level, body, meter)?;
        }
        Ok(())
    }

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
            let at = self.base + self.next;
            if at == self.table.len() {
                self.add()?;
            }
            let row = self
                .table
                .get_mut(at)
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
            .and_then(|i| self.table.get_mut(self.base + i))
            .and_then(|row| row.last_mut())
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
        let (header, used) = PageHeader::read(bytes, meter.left[Quantity::Scratch] / PAGE_SHARE)?;
        take(bytes, used)?;
        if header.noted.any(&REFUSED_PAGE) {
            return Err(Error::Unsupported(
                "expected a data page without a checksum",
            ));
        }
        ensure(
            header.compressed_page_size == header.uncompressed_page_size,
            "uncompressed page size",
        )?;
        let mut body = take(bytes, size(header.compressed_page_size)?)?;
        let v2 = header.data_page_header_v2;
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
        if n > meter.left[Quantity::Cells].saturating_add(self.count - self.next) {
            return Err(Error::Limit(Quantity::Cells));
        }
        // A column that is not repeated holds one value for each row, so its
        // level vectors never outgrow the rows that the group was charged.
        ensure(
            matches!(self.col.kind, Kind::List) || n <= self.count - self.next,
            "excess Parquet rows",
        )?;
        let levels_size = n.saturating_mul(2);
        meter.charge(Quantity::Scratch, levels_size)?;
        let (repetition, definitions) = self.levels(&mut body, n, v2, meter)?;
        // A value below the largest definition level takes no octet of the
        // body; every other value takes at least one.
        let max = maximum(self.col);
        let nulls = definitions.iter().filter(|&&level| level < max).count();
        self.ahead(n.min(nulls.saturating_add(body.len())));
        let start = self.next;
        // A column that is neither repeated nor nullable stores no levels.
        if definitions.is_empty() {
            self.values(std::iter::repeat_n((0, 0), n), &mut body, meter)?;
        } else if repetition.is_empty() {
            self.values(std::iter::repeat(0).zip(definitions), &mut body, meter)?;
        } else {
            self.values(repetition.into_iter().zip(definitions), &mut body, meter)?;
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
        chunk: &ColumnChunk<'_>,
        offset: usize,
        input: &mut &[u8],
        meter: &mut Meter<'_>,
    ) -> Result<()> {
        if chunk.file_path.is_some() || chunk.noted.any(&REFUSED_CHUNK) {
            return Err(Error::Unsupported("external, encrypted or indexed chunk"));
        }
        let meta = chunk
            .meta_data
            .as_ref()
            .ok_or(Error::Invalid("missing chunk metadata"))?;
        if meta.codec != CompressionCodec::UNCOMPRESSED
            || meta.noted.any(&REFUSED_METADATA)
            || meta
                .encodings
                .iter()
                .any(|e| !matches!(*e, Encoding::PLAIN | Encoding::RLE))
        {
            return Err(Error::Unsupported("Parquet chunk encoding or index"));
        }
        if meta.noted.any(&[Noted::KEY_VALUE_METADATA]) {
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
        ensure(values == 0 && self.next == self.count, "truncated column")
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
        // The first column adds the rows; ahead of it, the table reserves no
        // more rows than the pages that remain hold octets, and grows by
        // amortized steps across the row groups.
        table.reserve(count.min(input.len()));
        let start = input.len();
        for (i, (col, chunk)) in columns.iter().zip(group.columns).enumerate() {
            meter.at.field = Some(i);
            let offset = 4 + page_bytes - input.len();
            Sink {
                col: &col,
                table: &mut table,
                base: first,
                count,
                width: fields.len(),
                next: 0,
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
    let (meta, _) = metadata_and_pages(bytes, meter)?;
    known(&meta.schema, 0, meter)?;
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
        let kind = match element.logical_type {
            Some(LogicalType::String) => Kind::Text,
            Some(LogicalType::Decimal { scale, .. }) if (0..=8).contains(&scale) => Kind::Scaled {
                scale: u8::try_from(scale).map_err(|_overflow| Error::Invalid("scale"))?,
                low: -99_999_999,
                high: 99_999_999,
            },
            Some(LogicalType::Timestamp { .. }) => Kind::Utc,
            Some(LogicalType::List) => {
                remaining = rest
                    .get(2..)
                    .ok_or(Error::Invalid("incomplete list schema"))?;
                Kind::List
            }
            _ => return Err(Error::Unsupported("Parquet field type")),
        };
        fields.push(Field {
            name: element.name.to_string(),
            predicate: format!("urn:isotrip:field:{}", fields.len()),
            distinction: "Datatype".into(),
            nullable: element.repetition_type == Some(Repetition::OPTIONAL),
            kind,
        });
    }
    ensure(fields.len() == width, "Parquet width mismatch")?;
    Ok(fields)
}
