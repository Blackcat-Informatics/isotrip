// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Decode column chunks in file order. A page never owns a new row group.

use super::super::{
    Column, Columns, Cost, Epoch, Error, Feature, Kind, Page, Physical, Quantity, Result, Sink,
    Value, Visitor, Zone, ensure, number, size, take, word,
};
use super::format::{
    ColumnChunk, CompressionCodec, ConvertedType, DataPageHeaderV2, Encoding, FileMetaData,
    KeyValue, LogicalType, Noted, PageEncodingStats, PageHeader, PageType, Repetition,
    SchemaElement, Standalone, TimeUnit, Type, Union,
};
use super::{Annotation, Coefficient, Layout, leaf, levels, maximum, path, schema};

/// The share of the remaining scratch that a footer may reserve for its
/// lists, and the most that a length or count in it may declare: one 8th.
/// `adapters/columnar.md` states the footers that it holds.
pub(crate) const FOOTER_SHARE: usize = 8;

/// The share of the remaining scratch that bounds a length or count in a
/// page header, including the stack of skipped containers: one 128th.
const PAGE_SHARE: usize = 128;

/// Translate the wire presence flags into the features of the traversal.
/// A sender cannot enable an operation by deleting a refusal.
fn features(noted: Noted) -> Result<()> {
    use Feature::{Checksum, ColumnMetadata, Dictionary, Index, Protected};
    for (flag, feature) in [
        (Noted::ENCRYPTION_ALGORITHM, Protected),
        (Noted::FOOTER_SIGNING_KEY_METADATA, Protected),
        (Noted::OFFSET_INDEX_OFFSET, Index),
        (Noted::OFFSET_INDEX_LENGTH, Index),
        (Noted::COLUMN_INDEX_OFFSET, Index),
        (Noted::COLUMN_INDEX_LENGTH, Index),
        (Noted::CRYPTO_METADATA, Protected),
        (Noted::ENCRYPTED_COLUMN_METADATA, Protected),
        (Noted::INDEX_PAGE_OFFSET, Index),
        (Noted::DICTIONARY_PAGE_OFFSET, Dictionary),
        (Noted::BLOOM_FILTER_OFFSET, Index),
        (Noted::CHECKSUM, Checksum),
        (Noted::INDEX_PAGE_HEADER, Index),
        (Noted::DICTIONARY_PAGE_HEADER, Dictionary),
        (Noted::KEY_VALUE_METADATA, ColumnMetadata),
    ] {
        if noted.any(&[flag]) {
            return Err(Error::Unsupported(feature, "unsupported optional member"));
        }
    }
    Ok(())
}

fn metadata<V: Visitor>(
    values: &[KeyValue<'_>],
    meter: &mut V,
    mut embedded: impl FnMut(&mut V, &[u8]) -> Result<()>,
) -> Result<()> {
    let mut seen = false;
    for entry in values {
        if entry.key.starts_with("ARROW:extension:") {
            return Err(Error::Unsupported(
                Feature::Extension,
                "Parquet extension metadata",
            ));
        }
        if entry.key == "ARROW:schema" {
            meter.embedded()?;
            ensure(!seen, "duplicate embedded Arrow schema")?;
            seen = true;
            let encoded = entry
                .value
                .ok_or(Error::Invalid("missing embedded schema"))?;
            meter.spend(Quantity::Scratch, encoded.len())?;
            let bytes = purrdf_xsd::parse_base64(encoded)
                .map_err(|_lexical| Error::Invalid("invalid schema Base64"))?;
            embedded(meter, &bytes)?;
        } else {
            meter.metadata()?;
        }
    }
    Ok(())
}

fn metadata_and_pages<'a>(
    bytes: &'a [u8],
    meter: &mut impl Visitor,
) -> Result<(FileMetaData<'a>, &'a [u8])> {
    let inner = bytes;
    let (len, data) = inner
        .last_chunk::<4>()
        .map(|b| (u32::from_le_bytes(*b) as usize, &inner[..inner.len() - 4]))
        .ok_or(Error::Invalid("missing footer length"))?;
    let split = data
        .len()
        .checked_sub(len)
        .ok_or(Error::Invalid("footer length"))?;
    let (pages, input) = data.split_at(split);
    if len > meter.left(Quantity::Scratch) {
        return Err(Error::Cost(Cost::Limit(Quantity::Scratch)));
    }
    let (meta, used) = FileMetaData::bounded(
        input,
        meter.left(Quantity::Scratch) / FOOTER_SHARE,
        meter.left(Quantity::Depth),
    )?;
    let surplus = input.len() - used;
    ensure(
        surplus == 0 || (surplus == 28 && meta.noted.any(&[Noted::ENCRYPTION_ALGORITHM])),
        "surplus footer data",
    )?;
    size(meta.num_rows)?;
    let version = u8::try_from(meta.version).map_err(|_range| Error::Invalid("invalid version"))?;
    ensure(version != 0, "invalid metadata version")?;
    meter.version(version)?;
    features(meta.noted)?;
    meter.spend(Quantity::Scratch, len)?;
    Ok((meta, pages))
}

/// Refuse the first annotation of the schema that the reader does not know,
/// before anything compares the schema. The location names the column where
/// it is one of the `declared` fields of a profile.
fn known(schema: &[SchemaElement<'_>], declared: usize, meter: &mut impl Visitor) -> Result<()> {
    let mut open = 1_usize;
    let mut owner = None;
    let mut top = 0;
    let mut remaining = 0;
    for (at, element) in schema.iter().enumerate() {
        meter.check()?;
        ensure(open > 0, "surplus schema element")?;
        // The next top-level element starts when only its siblings remain
        // open. Descendants keep their parent's location, even on malformed input.
        if at > 0 && open == remaining {
            owner = Some(element.name.as_ref());
            meter.field((top < declared).then_some(top));
            top += 1;
            remaining -= 1;
        }
        if at == 0 {
            // A root has no parent. Its repetition never sets a level.
            ensure(
                element.type_.is_none()
                    && matches!(
                        element.repetition_type,
                        None | Some(
                            Repetition::REQUIRED | Repetition::OPTIONAL | Repetition::REPEATED
                        )
                    ),
                "invalid root",
            )?;
        } else {
            ensure(
                matches!(
                    element.repetition_type,
                    Some(Repetition::REQUIRED | Repetition::OPTIONAL | Repetition::REPEATED)
                ),
                "missing or invalid field repetition",
            )?;
        }
        let children = match (element.type_, element.num_children) {
            (Some(Type::FIXED_LEN_BYTE_ARRAY), None | Some(0)) => {
                ensure(
                    element.type_length.is_some_and(|length| length > 0),
                    "fixed byte width",
                )?;
                0
            }
            (Some(_), None | Some(0)) => 0,
            (None, Some(count)) => size(count)?,
            _ => return Err(Error::Invalid("invalid schema element shape")),
        };
        open = (open - 1).saturating_add(children);
        if at == 0 {
            remaining = children;
        }
        ensure(open < schema.len() - at, "incomplete schema")?;
        // The only child of a LIST immediately follows its parent in the
        // flattened schema. A two-level list can itself be that child.
        let nested_list = at > 0
            && is_list(&schema[at - 1])
            && schema
                .get(at + 1)
                .is_some_and(|child| child.repetition_type == Some(Repetition::REPEATED));
        check_leaf(element, nested_list)?;
        let unknown_member = match element.logical_type {
            Some(LogicalType::Timestamp {
                unit: TimeUnit::Unknown(id),
                ..
            }) => Some((Union::TimeUnit, id)),
            Some(LogicalType::Unknown(union, field)) => Some((union, field)),
            _ => None,
        };
        if let Some((union, field)) = unknown_member {
            return Err(unknown(union, field, owner));
        }
    }
    meter.field(None);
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

fn footer(
    meta: &FileMetaData<'_>,
    columns: &impl Columns,
    layout: Layout<'_>,
    meter: &mut impl Visitor,
) -> Result<()> {
    let expected = schema(columns, layout)?;
    ensure(expected.len() == meta.schema.len(), "Parquet schema arity")?;
    let mut owners = columns.iter().enumerate().flat_map(|(index, col)| {
        std::iter::repeat_n(index, if matches!(col.kind, Kind::List) { 3 } else { 1 })
    });
    for (i, (actual, mut target)) in meta.schema.iter().zip(expected).enumerate() {
        target.field_id = actual.field_id;
        if i == 0 {
            target.name.clone_from(&actual.name);
            target.repetition_type = actual.repetition_type;
        } else {
            meter.field(owners.next());
        }
        if actual.type_.is_some() {
            target.num_children = actual.num_children;
            if actual.type_ != Some(Type::FIXED_LEN_BYTE_ARRAY) {
                target.type_length = actual.type_length;
            }
        }
        // Each deprecated member is optional. Compare the ones present
        // before applying the reader's policy on their presence.
        let missing = (target.converted_type.is_some() && actual.converted_type.is_none())
            || (target.scale.is_some() && actual.scale.is_none())
            || (target.precision.is_some() && actual.precision.is_none());
        target.converted_type = actual.converted_type.and(target.converted_type);
        target.scale = actual.scale.and(target.scale);
        target.precision = actual.precision.and(target.precision);
        ensure(*actual == target, "Parquet schema or annotation mismatch")?;
        let legacy =
            actual.converted_type.is_some() || actual.scale.is_some() || actual.precision.is_some();
        meter.legacy(legacy, missing)?;
    }
    meter.field(None);
    Ok(())
}

fn text<'a>(bytes: &mut &'a [u8], meter: &mut impl Visitor) -> Result<&'a str> {
    let n = number(bytes)?;
    meter.text(take(bytes, n)?)
}

#[inline]
fn scalar<'a>(
    bytes: &mut &'a [u8],
    kind: Kind,
    layout: Layout<'_>,
    meter: &mut impl Visitor,
) -> Result<Value<'a, usize>> {
    Ok(match kind {
        Kind::Text => Value::Text(text(bytes, meter)?),
        Kind::Scaled { .. } if layout.decimal == Coefficient::I64 => Value::Scaled(
            i32::try_from(i64::from_le_bytes(word(bytes)?))
                .map_err(|_range| Error::Invalid("coefficient overflow"))?,
        ),
        Kind::Scaled { .. } => Value::Scaled(i32::from_le_bytes(word(bytes)?)),
        Kind::Utc => Value::Instant(i64::from_le_bytes(word(bytes)?)),
        Kind::List => return Err(Error::Invalid("list in scalar position")),
    })
}

/// Check the decoded header and its extents before selecting page operations.
fn page_layout(header: &PageHeader, length: usize, physical: Type) -> Result<usize> {
    let v1 = header.data_page_header;
    let v2 = header.data_page_header_v2;
    ensure(
        header.noted.any(&[Noted::INDEX_PAGE_HEADER]) == (header.type_ == PageType::INDEX_PAGE)
            && header.noted.any(&[Noted::DICTIONARY_PAGE_HEADER])
                == (header.type_ == PageType::DICTIONARY_PAGE)
            && v1.is_some() == (header.type_ == PageType::DATA_PAGE)
            && v2.is_some() == (header.type_ == PageType::DATA_PAGE_V2),
        "inconsistent page header",
    )?;
    let (n, encoding) = if let Some(data) = v1 {
        let n = size(data.num_values)?;
        let levels = [
            data.definition_level_encoding,
            data.repetition_level_encoding,
        ];
        ensure(levels.iter().all(|e| e.level()), "invalid level encoding")?;
        ensure(data.encoding.value(physical), "invalid value encoding")?;
        if levels != [Encoding::RLE; 2] {
            return Err(Error::Unsupported(
                Feature::LevelEncoding,
                "Parquet level encoding",
            ));
        }
        (n, data.encoding)
    } else if let Some(data) = v2 {
        let n = size(data.num_values)?;
        ensure(
            size(data.num_rows)? <= n && size(data.num_nulls)? <= n,
            "invalid page counts",
        )?;
        let definitions = size(data.definition_levels_byte_length)?;
        let repetitions = size(data.repetition_levels_byte_length)?;
        ensure(
            definitions.saturating_add(repetitions) <= length,
            "levels outside page",
        )?;
        ensure(data.encoding.value(physical), "invalid value encoding")?;
        (n, data.encoding)
    } else {
        features(header.noted)?;
        return Err(Error::Unsupported(Feature::PageKind, "page kind"));
    };
    features(header.noted)?;
    if encoding != Encoding::PLAIN {
        return Err(Error::Unsupported(
            Feature::ValueEncoding,
            "Parquet value encoding",
        ));
    }
    Ok(n)
}

/// A V1 page may continue the last list of the preceding page. A missing
/// or null parent and an empty list give different continuation errors.
enum ListState {
    Absent,
    Empty,
    Open,
}

/// One column of one row group, filling the rows of the table. The first
/// column adds the rows. After reading its levels, a page makes rows ahead:
/// at most one for each value that it declares, no more than its values
/// below the largest definition level and the octets left in its body
/// together, and none beyond the rows that the group declares. For a
/// repeated column these can include rows that a later page begins. A
/// value that begins a row not yet made adds that row. The other columns
/// fill the rows that the first column added.
struct Chunk<'a, S> {
    col: &'a Column<'a>,
    table: &'a mut S,
    layout: Layout<'a>,
    index: usize,
    list: ListState,
    /// The index in the table of the first row of the group.
    base: usize,
    /// The rows that the group declares.
    count: usize,
    /// The cells of a row.
    width: usize,
    /// The rows of the group that the column has begun.
    next: usize,
}

impl<S: Sink> Chunk<'_, S> {
    /// Make up to `rows` rows that the column has not begun, within the rows
    /// that the group declares. The caller bounds `rows` by the values of
    /// the page that take no octet and the octets left in its body.
    fn ahead(&mut self, rows: usize) {
        let end = self.base + self.next + rows.min(self.count - self.next);
        self.table.grow(end, self.width);
    }

    /// The repetition and definition levels of the `n` values of a page. A
    /// column whose largest level of a kind is 0 stores none of that kind.
    fn levels(
        &self,
        body: &mut &[u8],
        n: usize,
        v2: Option<DataPageHeaderV2>,
        meter: &mut impl Visitor,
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
        meter: &mut impl Visitor,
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
        meter: &mut impl Visitor,
    ) -> Result<()> {
        meter.check()?;
        meter.row(
            self.next
                .checked_sub(usize::from(repeat))
                .map(|n| self.base + n),
        );
        let max = maximum(self.col);
        let field = self.index;
        if repeat == 0 {
            ensure(self.next < self.count, "excess Parquet rows")?;
            let row = self.base + self.next;
            self.table.grow(row + 1, self.width);
            self.next += 1;
            self.list = ListState::Absent;
            if level == 0 && self.col.nullable {
                return self.table.push(row, field, Value::Null);
            }
            if !matches!(self.col.kind, Kind::List) {
                let value = scalar(body, self.col.kind, self.layout, meter)?;
                return self.table.push(row, field, value);
            }
            self.table.push(row, field, Value::List(0))?;
            if level == max - 2 {
                self.list = ListState::Empty;
                return Ok(());
            }
        } else {
            match self.list {
                ListState::Absent => return Err(Error::Invalid("orphan repeated element")),
                ListState::Empty => return Err(Error::Invalid("invalid list continuation")),
                ListState::Open => {}
            }
        }
        ensure(level >= max - 1, "invalid list continuation")?;
        self.list = ListState::Open;
        meter.cells(1)?;
        let value = (level == max).then(|| text(body, meter)).transpose()?;
        self.table.element(self.base + self.next - 1, field, value)
    }

    fn page(&mut self, bytes: &mut &[u8], meter: &mut impl Visitor) -> Result<(usize, bool)> {
        meter.spend(Quantity::Work, 1)?;
        let (header, used) = PageHeader::bounded(
            bytes,
            meter.left(Quantity::Scratch) / PAGE_SHARE,
            meter.left(Quantity::Depth),
        )?;
        take(bytes, used)?;
        ensure(
            header.compressed_page_size == header.uncompressed_page_size,
            "uncompressed page size",
        )?;
        let mut body = take(bytes, size(header.compressed_page_size)?)?;
        let v2 = header.data_page_header_v2;
        let n = page_layout(&header, body.len(), leaf(self.col.kind, self.layout))?;
        meter.page(if v2.is_some() { Page::V2 } else { Page::V1 })?;
        if n > meter
            .left(Quantity::Cells)
            .saturating_add(self.count - self.next)
        {
            return Err(Error::Cost(Cost::Limit(Quantity::Cells)));
        }
        // A column that is not repeated holds one value for each row, so its
        // level vectors never outgrow the rows that the group was charged.
        ensure(
            matches!(self.col.kind, Kind::List) || n <= self.count - self.next,
            "excess Parquet rows",
        )?;
        let levels_size = n.saturating_mul(2);
        meter.spend(Quantity::Scratch, levels_size)?;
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
        meter.release(levels_size);
        ensure(body.is_empty(), "trailing Parquet page bytes")?;
        Ok((n, v2.is_some()))
    }

    fn chunk(
        mut self,
        chunk: &ColumnChunk<'_>,
        offset: usize,
        input: &mut &[u8],
        meter: &mut impl Visitor,
    ) -> Result<()> {
        let meta = chunk
            .meta_data
            .as_ref()
            .ok_or(Error::Invalid("missing chunk metadata"))?;
        features(chunk.noted)?;
        features(meta.noted)?;
        if meta.codec != CompressionCodec::UNCOMPRESSED {
            return Err(Error::Unsupported(Feature::Compression, "compressed chunk"));
        }
        if meta
            .encodings
            .iter()
            .any(|e| !matches!(*e, Encoding::PLAIN | Encoding::RLE))
        {
            return Err(Error::Unsupported(Feature::ValueEncoding, "chunk encoding"));
        }
        let n = size(meta.total_compressed_size)?;
        let start = size(meta.data_page_offset)?;
        if start != offset && (n != 0 || start != 0) {
            // check_chunks has already bounded the stored range in the file.
            ensure(start > offset, "overlapping chunks")?;
            return Err(Error::Unsupported(
                Feature::ChunkGap,
                "unreferenced bytes before a chunk",
            ));
        }
        if n != 0 {
            // Some writers list only the value encoding here. V1 pages
            // declare their level encodings and V2 fixes the hybrid codec.
            ensure(
                meta.encodings.contains(&Encoding::PLAIN),
                "missing column encoding",
            )?;
        }
        let mut page_count = 0_usize;
        let mut v2_count = 0_usize;
        let mut pages = take(input, n)?;
        let mut values = size(meta.num_values)?;
        while !pages.is_empty() {
            page_count += 1;
            let (used, v2) = self.page(&mut pages, meter)?;
            v2_count += usize::from(v2);
            values = values
                .checked_sub(used)
                .ok_or(Error::Invalid("excess values"))?;
        }
        if let Some(stats) = &meta.encoding_stats {
            page_statistics(stats, page_count, v2_count, meter)?;
        }
        ensure(values == 0 && self.next == self.count, "truncated column")
    }
}

fn page_statistics(
    stats: &[PageEncodingStats],
    mut left: usize,
    mut v2_count: usize,
    meter: &mut impl Visitor,
) -> Result<()> {
    for stat in stats {
        meter.spend(Quantity::Work, 1)?;
        let count = size(stat.count)?;
        // This operation has already observed every page as plain data.
        if count == 0 {
            continue;
        }
        ensure(
            stat.encoding == Encoding::PLAIN,
            "contradictory page statistics encoding",
        )?;
        // A generic tag covers both layouts. A specific claim needs as many V2 headers.
        match stat.page_type {
            PageType::DATA_PAGE => (),
            PageType::DATA_PAGE_V2 => {
                v2_count = v2_count
                    .checked_sub(count)
                    .ok_or(Error::Invalid("version 2 page count"))?;
            }
            _ => return Err(Error::Invalid("contradictory page statistics kind")),
        }
        left = left
            .checked_sub(count)
            .ok_or(Error::Invalid("page count"))?;
    }
    ensure(left == 0, "missing page statistics")
}

/// Charge each group once and compare its row count with the file total
/// before a feature of any individual chunk can interrupt the traversal.
fn check_groups(file: &FileMetaData<'_>, width: usize, meter: &mut impl Visitor) -> Result<()> {
    let mut remaining = size(file.num_rows)?;
    for group in &file.row_groups {
        meter.spend(Quantity::Work, 1)?;
        ensure(group.columns.len() == width, "row group column count")?;
        let rows = size(group.num_rows)?;
        meter.rows(rows, width)?;
        remaining = remaining
            .checked_sub(rows)
            .ok_or(Error::Invalid("excess group rows"))?;
    }
    ensure(remaining == 0, "missing group rows")
}

/// Validate the metadata shared by stored, compressed and external chunks.
/// The group size counts uncompressed bytes and cannot bound a stored range.
fn check_chunks(
    file: &FileMetaData<'_>,
    columns: &impl Columns,
    layout: Layout<'_>,
    bytes: usize,
    meter: &mut impl Visitor,
) -> Result<()> {
    for group in &file.row_groups {
        let rows = size(group.num_rows)?;
        size(group.total_byte_size)?;
        group.total_compressed_size.map(size).transpose()?;
        for (i, (col, chunk)) in columns.iter().zip(&group.columns).enumerate() {
            meter.check()?;
            meter.field(Some(i));
            if let Some(meta) = &chunk.meta_data {
                ensure(
                    meta.type_ == leaf(col.kind, layout)
                        && meta.path_in_schema == path(&col, layout),
                    "chunk schema path",
                )?;
                let values = size(meta.num_values)?;
                ensure(
                    values == rows || (matches!(col.kind, Kind::List) && rows > 0 && values > rows),
                    "column value count",
                )?;
                let stored = size(meta.total_compressed_size)?;
                let plain = size(meta.total_uncompressed_size)?;
                let offset = size(meta.data_page_offset)?;
                ensure(
                    meta.codec != CompressionCodec::UNCOMPRESSED || stored == plain,
                    "chunk size mismatch",
                )?;
                ensure(
                    meta.encodings.iter().all(|e| {
                        matches!(*e, Encoding::RLE | Encoding::BIT_PACKED) || e.value(meta.type_)
                    }),
                    "invalid column encoding",
                )?;
                if chunk.file_path.is_none() && (offset != 0 || stored != 0) {
                    ensure(stored <= bytes, "chunk outside pages")?;
                    // An index or dictionary precedes the data offset. If
                    // there are no values, that offset can be unused and zero.
                    if meta
                        .noted
                        .any(&[Noted::DICTIONARY_PAGE_OFFSET, Noted::INDEX_PAGE_OFFSET])
                    {
                        ensure(
                            (values == 0 && offset == 0)
                                || offset
                                    .checked_sub(layout.origin)
                                    .is_some_and(|n| n <= bytes),
                            "data offset outside pages",
                        )?;
                        features(meta.noted)?;
                    }
                    let start = offset
                        .checked_sub(layout.origin)
                        .ok_or(Error::Invalid("chunk before pages"))?;
                    ensure(start <= bytes - stored, "chunk outside pages")?;
                }
            } else {
                features(chunk.noted)?;
                ensure(chunk.file_path.is_some(), "missing chunk metadata")?;
            }
            if chunk.file_path.is_some() {
                return Err(Error::Unsupported(Feature::External, "external chunk"));
            }
        }
    }
    meter.field(None);
    Ok(())
}

/// A backward offset can indicate either an alternative physical order or
/// overlapping extents. Only the former is a feature. The ordinary ordered
/// traversal needs no temporary index.
fn check_order(meta: &FileMetaData<'_>, meter: &mut impl Visitor) -> Result<()> {
    let chunks = meta
        .row_groups
        .iter()
        .flat_map(|g| &g.columns)
        .filter(|c| c.file_path.is_none())
        .filter_map(|c| c.meta_data.as_ref())
        .filter(|c| c.total_compressed_size != 0);
    let mut end = 0;
    let mut ordered = true;
    for col in chunks.clone() {
        let start = size(col.data_page_offset)?;
        if start < end {
            ordered = false;
            break;
        }
        end = start
            .checked_add(size(col.total_compressed_size)?)
            .ok_or(Error::Invalid("chunk end"))?;
    }
    if ordered {
        return Ok(());
    }
    let count = chunks.clone().count();
    meter.reserve(count, size_of::<(usize, usize)>())?;
    let steps = count.checked_ilog2().unwrap_or(0) as usize + 1;
    meter.spend(Quantity::Work, count.saturating_mul(steps))?;
    let mut ranges = Vec::with_capacity(count);
    for col in chunks {
        meter.check()?;
        let start = size(col.data_page_offset)?;
        let end = start
            .checked_add(size(col.total_compressed_size)?)
            .ok_or(Error::Invalid("chunk end"))?;
        ranges.push((start, end));
    }
    ranges.sort_unstable();
    ensure(
        ranges.windows(2).all(|pair| pair[0].1 <= pair[1].0),
        "overlapping chunks",
    )?;
    Err(Error::Unsupported(
        Feature::ChunkOrder,
        "physical column order",
    ))
}

/// The schema and remaining page bytes stay borrowed until the caller
/// accepts the fields. Reading can then resume without reparsing the footer.
pub(crate) struct File<'a> {
    meta: FileMetaData<'a>,
    input: &'a [u8],
}

pub(crate) fn read<'a, V: Visitor>(
    bytes: &'a [u8],
    declared: Option<usize>,
    meter: &mut V,
    accept: impl FnMut(&str, bool, V::Type),
) -> Result<File<'a>> {
    let (meta, input) = metadata_and_pages(bytes, meter)?;
    infer(&meta, declared, meter, accept)?;
    Ok(File { meta, input })
}

pub(crate) fn rows<V: Visitor>(
    file: File<'_>,
    columns: &impl Columns,
    layout: Layout<'_>,
    meter: &mut V,
    table: &mut impl Sink,
    embedded: impl FnMut(&mut V, &[u8]) -> Result<()>,
) -> Result<()> {
    let File { meta, mut input } = file;
    metadata(&meta.key_value_metadata, meter, embedded)?;
    footer(&meta, columns, layout, meter)?;
    let page_bytes = input.len();
    check_groups(&meta, columns.len(), meter)?;
    check_chunks(&meta, columns, layout, page_bytes, meter)?;
    check_order(&meta, meter)?;
    let mut first = 0;
    for group in meta.row_groups {
        let count = size(group.num_rows)?;
        meter.check()?;
        // The first column adds the rows; ahead of it, the table reserves no
        // more rows than the pages that remain hold octets, and grows by
        // amortized steps across the row groups.
        table.reserve_rows(count.min(input.len()));
        let start = input.len();
        let declared_size = size(group.total_byte_size)?;
        for (i, (col, chunk)) in columns.iter().zip(group.columns).enumerate() {
            meter.field(Some(i));
            let offset = layout.origin + page_bytes - input.len();
            Chunk {
                col: &col,
                table: &mut *table,
                layout,
                index: i,
                list: ListState::Absent,
                base: first,
                count,
                width: columns.len(),
                next: 0,
            }
            .chunk(&chunk, offset, &mut input, meter)?;
            meter.field(None);
            meter.row(None);
        }
        ensure(
            declared_size == start - input.len()
                && group
                    .total_compressed_size
                    .is_none_or(|n| n == group.total_byte_size),
            "row group size",
        )?;
        first += count;
    }
    ensure(first == size(meta.num_rows)?, "file row count")?;
    if !input.is_empty() {
        return Err(Error::Unsupported(
            Feature::PagePadding,
            "unreferenced bytes after chunks",
        ));
    }
    Ok(())
}

fn infer<V: Visitor>(
    meta: &FileMetaData<'_>,
    declared: Option<usize>,
    meter: &mut V,
    mut accept: impl FnMut(&str, bool, V::Type),
) -> Result<()> {
    known(&meta.schema, declared.unwrap_or(0), meter)?;
    let (root, mut remaining) = meta
        .schema
        .split_first()
        .ok_or(Error::Invalid("missing root"))?;
    let width = size(
        root.num_children
            .ok_or(Error::Invalid("missing children"))?,
    )?;
    ensure(width <= remaining.len(), "invalid Parquet width")?;
    if width == 0 {
        ensure(
            remaining.is_empty() && meta.row_groups.iter().all(|g| g.columns.is_empty()),
            "unexpected columns",
        )?;
        return Err(Error::Unsupported(
            Feature::EmptyPageSchema,
            "empty page schema",
        ));
    }
    if width > meter.left(Quantity::Fields) {
        return Err(Error::Cost(Cost::Limit(Quantity::Fields)));
    }

    let mut index = 0;
    let mut names = std::collections::BTreeSet::new();
    while let Some((element, rest)) = remaining.split_first() {
        meter.check()?;
        ensure(index < width, "Parquet width mismatch")?;
        meter.field(declared.filter(|&count| index < count).map(|_| index));
        if declared.is_none() {
            meter.string(element.name.len())?;
            if element.name.is_empty() || !names.insert(&element.name) {
                return Err(Error::Unsupported(
                    Feature::FieldIdentity,
                    "missing or ambiguous column name",
                ));
            }
        }
        let (kind, consumed) = physical_kind(element, rest, meter)?;
        remaining = &rest[consumed..];
        if declared.is_none() {
            accept(
                &element.name,
                element.repetition_type == Some(Repetition::OPTIONAL),
                kind,
            );
        }
        index += 1;
    }
    meter.field(None);
    ensure(index == width, "Parquet width mismatch")?;
    Ok(())
}

fn is_list(element: &SchemaElement<'_>) -> bool {
    element.logical_type == Some(LogicalType::List)
        || element.converted_type == Some(ConvertedType::LIST)
}

/// Check physical constraints before reporting an unsupported layout.
fn check_leaf(element: &SchemaElement<'_>, in_list: bool) -> Result<()> {
    ensure(
        element.type_length.is_none_or(|length| length >= 0),
        "negative type length",
    )?;
    if is_list(element)
        || element.logical_type == Some(LogicalType::Map)
        || element.converted_type == Some(ConvertedType::MAP)
    {
        ensure(
            element.type_.is_none()
                && element.num_children == Some(1)
                && (in_list
                    || matches!(
                        element.repetition_type,
                        Some(Repetition::REQUIRED | Repetition::OPTIONAL)
                    )),
            "invalid list or map group",
        )?;
    }
    if let Some(legacy) = element.converted_type {
        let agrees = match element.logical_type {
            Some(LogicalType::String) => legacy == ConvertedType::UTF8,
            Some(LogicalType::List) => legacy == ConvertedType::LIST,
            Some(LogicalType::Map) => legacy == ConvertedType::MAP,
            Some(LogicalType::Decimal { .. }) => legacy == ConvertedType::DECIMAL,
            Some(LogicalType::Timestamp { unit, .. }) => matches!(
                (unit, legacy),
                (TimeUnit::Millis, ConvertedType::TIMESTAMP_MILLIS)
                    | (TimeUnit::Micros, ConvertedType::TIMESTAMP_MICROS)
                    | (
                        TimeUnit::Unknown(_),
                        ConvertedType::TIMESTAMP_MILLIS | ConvertedType::TIMESTAMP_MICROS
                    )
            ),
            _ => true,
        };
        ensure(agrees, "contradictory legacy annotation")?;
    }
    if element.logical_type == Some(LogicalType::String)
        || element.converted_type == Some(ConvertedType::UTF8)
    {
        ensure(
            element.type_ == Some(Type::BYTE_ARRAY),
            "string physical type",
        )?;
    }
    if matches!(element.logical_type, Some(LogicalType::Timestamp { .. }))
        || matches!(
            element.converted_type,
            Some(ConvertedType::TIMESTAMP_MILLIS | ConvertedType::TIMESTAMP_MICROS)
        )
    {
        ensure(
            element.type_ == Some(Type::INT64),
            "timestamp physical type",
        )?;
    }
    check_decimal(element)
}

/// Validate the declared scale and precision against the coefficient width.
fn check_decimal(element: &SchemaElement<'_>) -> Result<()> {
    let (precision, scale) = match element.logical_type {
        Some(LogicalType::Decimal { precision, scale }) => {
            ensure(
                element.precision.is_none_or(|p| p == precision)
                    && element.scale.is_none_or(|s| s == scale),
                "contradictory decimal annotation",
            )?;
            (precision, scale)
        }
        _ if element.converted_type == Some(ConvertedType::DECIMAL) => (
            element
                .precision
                .ok_or(Error::Invalid("missing decimal precision"))?,
            element.scale.unwrap_or(0),
        ),
        _ => return Ok(()),
    };
    ensure(
        precision > 0 && (0..=precision).contains(&scale),
        "invalid page decimal precision or scale",
    )?;
    let bytes = match element.type_ {
        Some(Type::BYTE_ARRAY) => return Ok(()),
        Some(Type::INT32) => 4,
        Some(Type::INT64) => 8,
        Some(Type::FIXED_LEN_BYTE_ARRAY) => element
            .type_length
            .filter(|n| *n > 0)
            .ok_or(Error::Invalid("missing or invalid decimal width"))?,
        _ => return Err(Error::Invalid("decimal physical type")),
    };
    // The precision divided by the number of magnitude bits must be less
    // than the base ten logarithm of two. The fraction below and
    // 579001193 / 1923400330 bracket that logarithm.
    // Their cross products differ by one, so any fraction strictly between
    // them has denominator at least their denominator sum, above 8 * i32::MAX.
    let bits = i128::from(bytes) * 8 - 1;
    ensure(
        i128::from(precision) * 82_361_153_417 <= bits * 24_793_177_656,
        "decimal precision exceeds its width",
    )
}

fn physical_kind<V: Visitor>(
    element: &SchemaElement<'_>,
    rest: &[SchemaElement<'_>],
    meter: &V,
) -> Result<(V::Type, usize)> {
    if element.repetition_type == Some(Repetition::REPEATED) {
        if element.type_.is_none() {
            return Err(Error::Unsupported(Feature::FieldType, "repeated group"));
        }
        return Err(Error::Unsupported(
            Feature::Repeated,
            "unannotated repeated column",
        ));
    }
    let kind = match element.logical_type {
        Some(LogicalType::String) => meter.interpret(Physical::Text)?,
        Some(LogicalType::Decimal { precision, scale }) => {
            let bits = match element.type_ {
                Some(Type::INT32) => 32,
                Some(Type::INT64) => 64,
                _ => {
                    return Err(Error::Unsupported(
                        Feature::DecimalStorage,
                        "decimal coefficient representation",
                    ));
                }
            };
            meter.interpret(Physical::Decimal {
                precision,
                scale,
                bits,
                array: false,
            })?
        }
        Some(LogicalType::Timestamp {
            adjusted_to_utc,
            unit,
        }) => meter.interpret(Physical::Timestamp {
            epoch: match unit {
                TimeUnit::Millis => Some(Epoch::Milliseconds),
                TimeUnit::Micros => Some(Epoch::Microseconds),
                _ => None,
            },
            zone: Zone::Adjusted(adjusted_to_utc),
        })?,
        Some(LogicalType::List) => return list_kind(element, rest, meter),
        _ => return Err(Error::Unsupported(Feature::FieldType, "Parquet field type")),
    };
    Ok((kind, 0))
}

fn list_kind<V: Visitor>(
    element: &SchemaElement<'_>,
    rest: &[SchemaElement<'_>],
    meter: &V,
) -> Result<(V::Type, usize)> {
    let Some((repeated, inner)) = rest.split_first() else {
        return Err(Error::Invalid("incomplete list schema"));
    };
    ensure(
        repeated.repetition_type == Some(Repetition::REPEATED),
        "list repetition",
    )?;
    // A repeated primitive is the element itself. A following
    // schema entry would belong to a different column.
    if repeated.type_.is_some() {
        return Err(Error::Unsupported(
            Feature::ListChild,
            "required list element",
        ));
    }
    let count = size(
        repeated
            .num_children
            .ok_or(Error::Invalid("missing list arity"))?,
    )?;
    ensure(count > 0 && count <= inner.len(), "invalid list arity")?;
    if count != 1 || super::tuple_group(&element.name, &repeated.name) {
        return Err(Error::Unsupported(Feature::ListChild, "group list element"));
    }
    let (child, tail) = inner
        .split_first()
        .ok_or(Error::Invalid("missing list element"))?;
    // A repeated child identifies a two-level list whose required
    // element is the group itself. It needs a nested element operation.
    if child.logical_type != Some(LogicalType::String)
        || child.repetition_type != Some(Repetition::OPTIONAL)
    {
        return Err(Error::Unsupported(Feature::ListChild, "list element type"));
    }
    meter.list_names(Some(&repeated.name), Some(&child.name))?;
    let kind = meter.interpret(Physical::List)?;
    Ok((kind, rest.len() - tail.len()))
}
