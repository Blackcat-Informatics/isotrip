// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The structures of the Apache Parquet metadata that the physical profile
//! uses, read and written through the compact protocol of [`super::thrift`].
//!
//! The module is built from the Apache Parquet format release 2.10.0: the
//! Thrift definition `src/main/thrift/parquet.thrift` for every structure,
//! field identifier and enumeration value, the `README.md` for the file
//! layout and the footer, `Encodings.md` for the value encodings and
//! `LogicalTypes.md` for the logical types and the three-level list. It
//! knows Parquet and nothing of the crate that holds it. It reports what a
//! file says and decides no refusal of any profile.
//!
//! Each structure holds the fields that the profile reads or writes.
//! Strings borrow the input. Every other field, and every field that a
//! later release of the format adds, is skipped by its wire type. A field
//! that a profile refuses and that holds nothing else of interest is noted
//! by presence in [`Noted`]; the writer never writes it. An enumeration is
//! its integer, so a value that a later release adds reads as it stands.
//!
//! A field that the definition marks `required` is required here. A field
//! that the module decodes or notes occurs at most once in a struct. A
//! union holds exactly one field. A member of `LogicalType`, or a time
//! unit, that the definition does not name is such a field, and the union
//! reads as that member.

use super::thrift::{Charge, Field, Kind, Reader, Refusal, Wire, Writer, measure};
use std::borrow::Cow;

type Result<T> = std::result::Result<T, Refusal>;

/// Give an element type of a list its [`Charge`] in octets, and assert at
/// compile time that the charge is at least the size of the type on the
/// target that is built.
macro_rules! charge {
    ($type:ty, $octets:literal) => {
        impl Charge for $type {
            const OCTETS: usize = $octets;
        }
        const _: () = assert!(size_of::<$type>() <= $octets);
    };
}

/// A structure that a file holds on its own: the footer and a page header.
pub(crate) trait Standalone<'a>: Sized {
    /// Decode the fields of one value up to its stop.
    ///
    /// # Errors
    /// Refuses a truncated or malformed value, a missing required field and
    /// sizes beyond the allowance of the reader.
    fn decode(r: &mut Reader<'a>) -> Result<Self>;

    /// Decode one value from the start of `bytes` and return it with the
    /// number of bytes that it occupies. Its lists take at most `allowance`
    /// octets of storage together, by the [`Charge`] of their elements, and
    /// no length or count that it declares exceeds `allowance`; a larger
    /// value is refused before the storage of the list that exceeds it is
    /// reserved. Skipped containers use the same allowance for deep nesting.
    ///
    /// # Errors
    /// Refuses what [`Self::decode`] refuses. The offset lies in `bytes`.
    fn bounded(bytes: &'a [u8], allowance: usize, depth: usize) -> Result<(Self, usize)> {
        let mut r = Reader::bounded(bytes, allowance, depth);
        let value = Self::decode(&mut r)?;
        Ok((value, r.position()))
    }

    #[cfg(test)]
    fn read(bytes: &'a [u8], allowance: usize) -> Result<(Self, usize)> {
        Self::bounded(bytes, allowance, 64)
    }
}

/// The physical type of a column, `Type` in the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Type(pub(crate) i32);

impl Type {
    /// `INT32`.
    pub(crate) const INT32: Self = Self(1);
    /// `INT64`.
    pub(crate) const INT64: Self = Self(2);
    /// `FLOAT`.
    pub(crate) const FLOAT: Self = Self(4);
    /// `DOUBLE`.
    pub(crate) const DOUBLE: Self = Self(5);
    /// `BYTE_ARRAY`.
    pub(crate) const BYTE_ARRAY: Self = Self(6);
    /// `FIXED_LEN_BYTE_ARRAY`.
    pub(crate) const FIXED_LEN_BYTE_ARRAY: Self = Self(7);
}

/// The repetition of a schema element, `FieldRepetitionType` in the
/// definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Repetition(pub(crate) i32);

impl Repetition {
    /// `REQUIRED`.
    pub(crate) const REQUIRED: Self = Self(0);
    /// `OPTIONAL`.
    pub(crate) const OPTIONAL: Self = Self(1);
    /// `REPEATED`.
    pub(crate) const REPEATED: Self = Self(2);
}

/// The legacy annotation of a schema element, `ConvertedType` in the
/// definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ConvertedType(pub(crate) i32);

impl ConvertedType {
    /// `UTF8`.
    pub(crate) const UTF8: Self = Self(0);
    /// `MAP`.
    pub(crate) const MAP: Self = Self(1);
    /// `LIST`.
    pub(crate) const LIST: Self = Self(3);
    /// `DECIMAL`.
    pub(crate) const DECIMAL: Self = Self(5);
    /// `TIMESTAMP_MILLIS`.
    pub(crate) const TIMESTAMP_MILLIS: Self = Self(9);
    /// `TIMESTAMP_MICROS`.
    pub(crate) const TIMESTAMP_MICROS: Self = Self(10);
}

/// A value or level encoding, `Encoding` in the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Encoding(pub(crate) i32);

impl Encoding {
    /// `PLAIN`.
    pub(crate) const PLAIN: Self = Self(0);
    /// `RLE`, the hybrid of run-length and bit-packed runs.
    pub(crate) const RLE: Self = Self(3);
    /// The earlier packed level encoding.
    pub(crate) const BIT_PACKED: Self = Self(4);

    /// The two level encodings of a version 1 page, even for an unused level.
    pub(crate) fn level(self) -> bool {
        matches!(self, Self::RLE | Self::BIT_PACKED)
    }

    /// Check known value encodings against the primitive types of this traversal.
    /// The packed and hybrid level tags in a chunk can describe its levels.
    pub(crate) fn value(self, leaf: Type) -> bool {
        match self.0 {
            3 | 4 => false,
            5 => matches!(leaf, Type::INT32 | Type::INT64),
            6 | 7 => leaf == Type::BYTE_ARRAY,
            9 => matches!(
                leaf,
                Type::FLOAT | Type::DOUBLE | Type::INT32 | Type::INT64 | Type::FIXED_LEN_BYTE_ARRAY
            ),
            _ => true,
        }
    }
}

charge!(Encoding, 4);

/// A page compression, `CompressionCodec` in the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompressionCodec(pub(crate) i32);

impl CompressionCodec {
    /// `UNCOMPRESSED`.
    pub(crate) const UNCOMPRESSED: Self = Self(0);
}

/// The kind of a page, `PageType` in the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageType(pub(crate) i32);

impl PageType {
    /// `DATA_PAGE`.
    pub(crate) const DATA_PAGE: Self = Self(0);
    /// `INDEX_PAGE`.
    pub(crate) const INDEX_PAGE: Self = Self(1);
    /// `DICTIONARY_PAGE`.
    pub(crate) const DICTIONARY_PAGE: Self = Self(2);
    /// `DATA_PAGE_V2`.
    pub(crate) const DATA_PAGE_V2: Self = Self(3);
}

/// Optional fields that the reader notes by presence and does not decode.
/// A profile that refuses such a field tests for it here. The writer never
/// writes a noted field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Noted(u16);

impl Noted {
    /// `ColumnChunk.offset_index_offset`.
    pub(crate) const OFFSET_INDEX_OFFSET: Self = Self(1 << 0);
    /// `ColumnChunk.offset_index_length`.
    pub(crate) const OFFSET_INDEX_LENGTH: Self = Self(1 << 1);
    /// `ColumnChunk.column_index_offset`.
    pub(crate) const COLUMN_INDEX_OFFSET: Self = Self(1 << 2);
    /// `ColumnChunk.column_index_length`.
    pub(crate) const COLUMN_INDEX_LENGTH: Self = Self(1 << 3);
    /// `ColumnChunk.crypto_metadata`.
    pub(crate) const CRYPTO_METADATA: Self = Self(1 << 4);
    /// `ColumnChunk.encrypted_column_metadata`.
    pub(crate) const ENCRYPTED_COLUMN_METADATA: Self = Self(1 << 5);
    /// `ColumnMetaData.key_value_metadata`, present and not empty.
    pub(crate) const KEY_VALUE_METADATA: Self = Self(1 << 6);
    /// `ColumnMetaData.index_page_offset`.
    pub(crate) const INDEX_PAGE_OFFSET: Self = Self(1 << 7);
    /// `ColumnMetaData.dictionary_page_offset`.
    pub(crate) const DICTIONARY_PAGE_OFFSET: Self = Self(1 << 8);
    /// `ColumnMetaData.bloom_filter_offset`.
    pub(crate) const BLOOM_FILTER_OFFSET: Self = Self(1 << 9);
    /// `PageHeader.crc`.
    pub(crate) const CHECKSUM: Self = Self(1 << 10);
    /// `PageHeader.index_page_header`.
    pub(crate) const INDEX_PAGE_HEADER: Self = Self(1 << 11);
    /// `PageHeader.dictionary_page_header`.
    pub(crate) const DICTIONARY_PAGE_HEADER: Self = Self(1 << 12);
    /// `FileMetaData.encryption_algorithm`.
    pub(crate) const ENCRYPTION_ALGORITHM: Self = Self(1 << 13);
    /// `FileMetaData.footer_signing_key_metadata`.
    pub(crate) const FOOTER_SIGNING_KEY_METADATA: Self = Self(1 << 14);

    /// Whether any of `fields` is noted.
    pub(crate) fn any(self, fields: &[Self]) -> bool {
        fields.iter().any(|field| self.0 & field.0 != 0)
    }

    fn note(&mut self, flag: Self, field: Field) -> Result<()> {
        if self.0 & flag.0 != 0 {
            return Err(field.refuse(Kind::Duplicate(field.id)));
        }
        self.0 |= flag.0;
        Ok(())
    }
}

/// Store a field that occurs once.
fn once<T>(slot: &mut Option<T>, field: Field, value: T) -> Result<()> {
    if slot.replace(value).is_some() {
        return Err(field.refuse(Kind::Duplicate(field.id)));
    }
    Ok(())
}

/// A field that the definition marks `required`.
fn required<T>(slot: Option<T>, id: i16, r: &Reader<'_>) -> Result<T> {
    slot.ok_or_else(|| r.refuse(Kind::Missing(id)))
}

/// Skip a field and note that it is present.
fn note(
    r: &mut Reader<'_>,
    noted: &mut Noted,
    flag: Noted,
    field: Field,
    wire: Wire,
) -> Result<()> {
    field.expect(wire)?;
    r.skip(field)?;
    noted.note(flag, field)
}

/// A union of the Parquet metadata that says what a column's values mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Union {
    /// `LogicalType`, the logical annotation of a schema element.
    LogicalType,
    /// `TimeUnit`, the unit of a `TIME` or a `TIMESTAMP`.
    TimeUnit,
}

/// The time unit of a time or a timestamp, `TimeUnit` in the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimeUnit {
    /// `MILLIS`.
    Millis,
    /// `MICROS`.
    Micros,
    /// `NANOS`.
    Other,
    /// A field that the definition does not name, by its identifier.
    Unknown(i16),
}

impl TimeUnit {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mut last = 0;
        let mut unit = None;
        while let Some(f) = r.field(&mut last)? {
            let value = match f.id {
                1 => {
                    f.expect(Wire::Struct)?;
                    Self::Millis
                }
                2 => {
                    f.expect(Wire::Struct)?;
                    Self::Micros
                }
                3 => {
                    f.expect(Wire::Struct)?;
                    Self::Other
                }
                id => Self::Unknown(id),
            };
            r.skip(f)?;
            if unit.replace(value).is_some() {
                return Err(f.refuse(Kind::Union));
            }
        }
        unit.ok_or_else(|| r.refuse(Kind::Union))
    }

    fn write(self, w: &mut Writer<'_>, id: i16) -> Result<()> {
        let tag = match self {
            Self::Millis => 1,
            Self::Micros => 2,
            Self::Other | Self::Unknown(_) => return Err(w.unwritable()),
        };
        w.struct_field(id);
        let outer = w.begin();
        w.empty_struct(tag);
        w.end(outer);
        Ok(())
    }
}

/// The logical annotation of a schema element, `LogicalType` in the
/// definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LogicalType {
    /// `STRING`.
    String,
    /// A group annotated as a map.
    Map,
    /// `LIST`.
    List,
    /// `DECIMAL` with its scale and precision.
    Decimal {
        /// Digits right of the decimal point.
        scale: i32,
        /// Digits of the unscaled value.
        precision: i32,
    },
    /// `TIMESTAMP`.
    Timestamp {
        /// Whether the value is normalized to UTC.
        adjusted_to_utc: bool,
        /// The unit of the value.
        unit: TimeUnit,
    },
    /// Every other annotation that the definition names. The writer
    /// refuses it.
    Other,
    /// A member of this union, or of the time unit that it holds, that the
    /// definition does not name, by its field identifier. The writer
    /// refuses it.
    Unknown(Union, i16),
}

impl LogicalType {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mut last = 0;
        let mut chosen = None;
        while let Some(f) = r.field(&mut last)? {
            let variant = match f.id {
                1 | 3 => {
                    f.expect(Wire::Struct)?;
                    r.skip(f)?;
                    if f.id == 1 { Self::String } else { Self::List }
                }
                5 => {
                    f.expect(Wire::Struct)?;
                    Self::decode_decimal(r)?
                }
                7 => {
                    f.expect(Wire::Struct)?;
                    match Self::decode_time(r)? {
                        (_, TimeUnit::Unknown(id)) => Self::Unknown(Union::TimeUnit, id),
                        _ => Self::Other,
                    }
                }
                8 => {
                    f.expect(Wire::Struct)?;
                    let (adjusted_to_utc, unit) = Self::decode_time(r)?;
                    Self::Timestamp {
                        adjusted_to_utc,
                        unit,
                    }
                }
                2 | 4 | 6 | 10..=15 => {
                    f.expect(Wire::Struct)?;
                    r.skip(f)?;
                    if f.id == 2 { Self::Map } else { Self::Other }
                }
                id => {
                    r.skip(f)?;
                    Self::Unknown(Union::LogicalType, id)
                }
            };
            if chosen.replace(variant).is_some() {
                return Err(f.refuse(Kind::Union));
            }
        }
        chosen.ok_or_else(|| r.refuse(Kind::Union))
    }

    fn decode_decimal(r: &mut Reader<'_>) -> Result<Self> {
        let mut last = 0;
        let (mut scale, mut precision) = (None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut scale, f, r.i32(f)?)?,
                2 => once(&mut precision, f, r.i32(f)?)?,
                _ => r.skip(f)?,
            }
        }
        Ok(Self::Decimal {
            scale: required(scale, 1, r)?,
            precision: required(precision, 2, r)?,
        })
    }

    /// `isAdjustedToUTC` and `unit`, the fields of `TimeType` and of
    /// `TimestampType`.
    fn decode_time(r: &mut Reader<'_>) -> Result<(bool, TimeUnit)> {
        let mut last = 0;
        let (mut adjusted_to_utc, mut unit) = (None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut adjusted_to_utc, f, f.bool()?)?,
                2 => {
                    f.expect(Wire::Struct)?;
                    once(&mut unit, f, TimeUnit::decode(r)?)?;
                }
                _ => r.skip(f)?,
            }
        }
        Ok((required(adjusted_to_utc, 1, r)?, required(unit, 2, r)?))
    }

    fn write(self, w: &mut Writer<'_>, id: i16) -> Result<()> {
        w.struct_field(id);
        let outer = w.begin();
        match self {
            Self::String => w.empty_struct(1),
            Self::List => w.empty_struct(3),
            Self::Decimal { scale, precision } => {
                w.struct_field(5);
                let inner = w.begin();
                w.i32(1, scale);
                w.i32(2, precision);
                w.end(inner);
            }
            Self::Timestamp {
                adjusted_to_utc,
                unit,
            } => {
                w.struct_field(8);
                let inner = w.begin();
                w.bool(1, adjusted_to_utc);
                unit.write(w, 2)?;
                w.end(inner);
            }
            Self::Map | Self::Other | Self::Unknown(..) => return Err(w.unwritable()),
        }
        w.end(outer);
        Ok(())
    }
}

charge!(SchemaElement<'_>, 104);

/// An element of the flattened schema tree, `SchemaElement` in the
/// definition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SchemaElement<'a> {
    /// The physical type; absent on a group.
    pub(crate) type_: Option<Type>,
    /// Byte length of a fixed byte array or optional maximum bit length of another leaf.
    pub(crate) type_length: Option<i32>,
    /// The repetition; absent on the root.
    pub(crate) repetition_type: Option<Repetition>,
    /// The name.
    pub(crate) name: Cow<'a, str>,
    /// The number of children of a group.
    pub(crate) num_children: Option<i32>,
    /// The legacy annotation.
    pub(crate) converted_type: Option<ConvertedType>,
    /// The scale of a legacy decimal.
    pub(crate) scale: Option<i32>,
    /// The precision of a legacy decimal.
    pub(crate) precision: Option<i32>,
    /// The identifier that the producing model gave the field.
    pub(crate) field_id: Option<i32>,
    /// The logical annotation.
    pub(crate) logical_type: Option<LogicalType>,
}

impl<'a> SchemaElement<'a> {
    fn decode(r: &mut Reader<'a>) -> Result<Self> {
        let mut last = 0;
        let mut element = Self::default();
        let mut name = None;
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut element.type_, f, Type(r.i32(f)?))?,
                2 => once(&mut element.type_length, f, r.i32(f)?)?,
                3 => once(&mut element.repetition_type, f, Repetition(r.i32(f)?))?,
                4 => once(&mut name, f, r.string(f)?)?,
                5 => once(&mut element.num_children, f, r.i32(f)?)?,
                6 => once(&mut element.converted_type, f, ConvertedType(r.i32(f)?))?,
                7 => once(&mut element.scale, f, r.i32(f)?)?,
                8 => once(&mut element.precision, f, r.i32(f)?)?,
                9 => once(&mut element.field_id, f, r.i32(f)?)?,
                10 => {
                    f.expect(Wire::Struct)?;
                    once(&mut element.logical_type, f, LogicalType::decode(r)?)?;
                }
                _ => r.skip(f)?,
            }
        }
        element.name = Cow::Borrowed(required(name, 4, r)?);
        Ok(element)
    }

    fn write(&self, w: &mut Writer<'_>) -> Result<()> {
        let outer = w.begin();
        if let Some(value) = self.type_ {
            w.i32(1, value.0);
        }
        if let Some(value) = self.type_length {
            w.i32(2, value);
        }
        if let Some(value) = self.repetition_type {
            w.i32(3, value.0);
        }
        w.string(4, &self.name)?;
        for (id, value) in [
            (5, self.num_children),
            (6, self.converted_type.map(|c| c.0)),
        ] {
            if let Some(value) = value {
                w.i32(id, value);
            }
        }
        for (id, value) in [(7, self.scale), (8, self.precision), (9, self.field_id)] {
            if let Some(value) = value {
                w.i32(id, value);
            }
        }
        if let Some(logical) = self.logical_type {
            logical.write(w, 10)?;
        }
        w.end(outer);
        Ok(())
    }
}

charge!(KeyValue<'_>, 32);

/// A key and an optional value, `KeyValue` in the definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeyValue<'a> {
    /// The key.
    pub(crate) key: &'a str,
    /// The value.
    pub(crate) value: Option<&'a str>,
}

impl<'a> KeyValue<'a> {
    fn decode(r: &mut Reader<'a>) -> Result<Self> {
        let mut last = 0;
        let (mut key, mut value) = (None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut key, f, r.string(f)?)?,
                2 => once(&mut value, f, r.string(f)?)?,
                _ => r.skip(f)?,
            }
        }
        Ok(Self {
            key: required(key, 1, r)?,
            value,
        })
    }
}

charge!(PageEncodingStats, 12);

/// The count of pages of one type and encoding, `PageEncodingStats` in the
/// definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageEncodingStats {
    /// The kind of page.
    pub(crate) page_type: PageType,
    /// The encoding of its values.
    pub(crate) encoding: Encoding,
    /// The number of such pages.
    pub(crate) count: i32,
}

impl PageEncodingStats {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mut last = 0;
        let (mut page_type, mut encoding, mut count) = (None, None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut page_type, f, PageType(r.i32(f)?))?,
                2 => once(&mut encoding, f, Encoding(r.i32(f)?))?,
                3 => once(&mut count, f, r.i32(f)?)?,
                _ => r.skip(f)?,
            }
        }
        Ok(Self {
            page_type: required(page_type, 1, r)?,
            encoding: required(encoding, 2, r)?,
            count: required(count, 3, r)?,
        })
    }
}

charge!(Cow<'_, str>, 24);

/// The metadata of one column chunk, `ColumnMetaData` in the definition.
/// The reader decodes `encoding_stats`; the writer does not write it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ColumnMetaData<'a> {
    /// The physical type.
    pub(crate) type_: Type,
    /// The encodings that the chunk uses.
    pub(crate) encodings: Vec<Encoding>,
    /// The path of the column in the schema.
    pub(crate) path_in_schema: Vec<Cow<'a, str>>,
    /// The compression of the pages.
    pub(crate) codec: CompressionCodec,
    /// The number of values, nulls included.
    pub(crate) num_values: i64,
    /// The byte size of the pages before compression.
    pub(crate) total_uncompressed_size: i64,
    /// The byte size of the pages as stored.
    pub(crate) total_compressed_size: i64,
    /// The offset of the first data page.
    pub(crate) data_page_offset: i64,
    /// The count of pages by type and encoding.
    pub(crate) encoding_stats: Option<Vec<PageEncodingStats>>,
    /// The fields of the chunk metadata that are noted by presence.
    pub(crate) noted: Noted,
}

impl<'a> ColumnMetaData<'a> {
    fn decode(r: &mut Reader<'a>) -> Result<Self> {
        let mut last = 0;
        let mut noted = Noted::default();
        let (mut type_, mut encodings, mut path_in_schema, mut codec) = (None, None, None, None);
        let (mut num_values, mut uncompressed, mut compressed) = (None, None, None);
        let (mut data_page_offset, mut encoding_stats) = (None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut type_, f, Type(r.i32(f)?))?,
                2 => {
                    let items = r.elements(f, Wire::I32, |r| r.element_i32().map(Encoding))?;
                    once(&mut encodings, f, items)?;
                }
                3 => {
                    let path =
                        r.elements(f, Wire::Binary, |r| r.element_str().map(Cow::Borrowed))?;
                    once(&mut path_in_schema, f, path)?;
                }
                4 => once(&mut codec, f, CompressionCodec(r.i32(f)?))?,
                5 => once(&mut num_values, f, r.i64(f)?)?,
                6 => once(&mut uncompressed, f, r.i64(f)?)?,
                7 => once(&mut compressed, f, r.i64(f)?)?,
                8 => {
                    if r.skip_list(f, Wire::Struct)? != 0 {
                        noted.note(Noted::KEY_VALUE_METADATA, f)?;
                    }
                }
                9 => once(&mut data_page_offset, f, r.i64(f)?)?,
                10 => note(r, &mut noted, Noted::INDEX_PAGE_OFFSET, f, Wire::I64)?,
                11 => note(r, &mut noted, Noted::DICTIONARY_PAGE_OFFSET, f, Wire::I64)?,
                13 => {
                    let stats = r.elements(f, Wire::Struct, PageEncodingStats::decode)?;
                    once(&mut encoding_stats, f, stats)?;
                }
                14 => note(r, &mut noted, Noted::BLOOM_FILTER_OFFSET, f, Wire::I64)?,
                _ => r.skip(f)?,
            }
        }
        Ok(Self {
            type_: required(type_, 1, r)?,
            encodings: required(encodings, 2, r)?,
            path_in_schema: required(path_in_schema, 3, r)?,
            codec: required(codec, 4, r)?,
            num_values: required(num_values, 5, r)?,
            total_uncompressed_size: required(uncompressed, 6, r)?,
            total_compressed_size: required(compressed, 7, r)?,
            data_page_offset: required(data_page_offset, 9, r)?,
            encoding_stats,
            noted,
        })
    }

    fn write(&self, w: &mut Writer<'_>) -> Result<()> {
        let outer = w.begin();
        w.i32(1, self.type_.0);
        w.list(2, Wire::I32, self.encodings.len())?;
        for encoding in &self.encodings {
            w.element_i32(encoding.0);
        }
        w.list(3, Wire::Binary, self.path_in_schema.len())?;
        for name in &self.path_in_schema {
            w.element_string(name)?;
        }
        w.i32(4, self.codec.0);
        w.i64(5, self.num_values);
        w.i64(6, self.total_uncompressed_size);
        w.i64(7, self.total_compressed_size);
        w.i64(9, self.data_page_offset);
        w.end(outer);
        Ok(())
    }
}

charge!(ColumnChunk<'_>, 152);

/// A column chunk, `ColumnChunk` in the definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ColumnChunk<'a> {
    /// The file that holds the chunk, when it is not this one.
    pub(crate) file_path: Option<&'a str>,
    /// The offset of the chunk metadata in that file; the writer writes `0`.
    pub(crate) file_offset: i64,
    /// The metadata of the chunk.
    pub(crate) meta_data: Option<ColumnMetaData<'a>>,
    /// The fields of the chunk that are noted by presence.
    pub(crate) noted: Noted,
}

impl<'a> ColumnChunk<'a> {
    fn decode(r: &mut Reader<'a>) -> Result<Self> {
        let mut last = 0;
        let mut noted = Noted::default();
        let (mut file_path, mut file_offset, mut meta_data) = (None, None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut file_path, f, r.string(f)?)?,
                2 => once(&mut file_offset, f, r.i64(f)?)?,
                3 => {
                    f.expect(Wire::Struct)?;
                    once(&mut meta_data, f, ColumnMetaData::decode(r)?)?;
                }
                4 => note(r, &mut noted, Noted::OFFSET_INDEX_OFFSET, f, Wire::I64)?,
                5 => note(r, &mut noted, Noted::OFFSET_INDEX_LENGTH, f, Wire::I32)?,
                6 => note(r, &mut noted, Noted::COLUMN_INDEX_OFFSET, f, Wire::I64)?,
                7 => note(r, &mut noted, Noted::COLUMN_INDEX_LENGTH, f, Wire::I32)?,
                8 => note(r, &mut noted, Noted::CRYPTO_METADATA, f, Wire::Struct)?,
                9 => note(
                    r,
                    &mut noted,
                    Noted::ENCRYPTED_COLUMN_METADATA,
                    f,
                    Wire::Binary,
                )?,
                _ => r.skip(f)?,
            }
        }
        Ok(Self {
            file_path,
            file_offset: required(file_offset, 2, r)?,
            meta_data,
            noted,
        })
    }

    fn write(&self, w: &mut Writer<'_>) -> Result<()> {
        let outer = w.begin();
        if let Some(path) = self.file_path {
            w.string(1, path)?;
        }
        w.i64(2, self.file_offset);
        if let Some(meta) = &self.meta_data {
            w.struct_field(3);
            meta.write(w)?;
        }
        w.end(outer);
        Ok(())
    }
}

charge!(RowGroup<'_>, 72);

/// A row group, `RowGroup` in the definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RowGroup<'a> {
    /// One chunk for each column, in schema order.
    pub(crate) columns: Vec<ColumnChunk<'a>>,
    /// The byte size of the column data before compression.
    pub(crate) total_byte_size: i64,
    /// The number of rows.
    pub(crate) num_rows: i64,
    /// The offset of the first page.
    pub(crate) file_offset: Option<i64>,
    /// The byte size of the column data as stored.
    pub(crate) total_compressed_size: Option<i64>,
}

impl<'a> RowGroup<'a> {
    fn decode(r: &mut Reader<'a>) -> Result<Self> {
        let mut last = 0;
        let (mut columns, mut total_byte_size, mut num_rows) = (None, None, None);
        let (mut file_offset, mut total_compressed_size) = (None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => {
                    let items = r.elements(f, Wire::Struct, ColumnChunk::decode)?;
                    once(&mut columns, f, items)?;
                }
                2 => once(&mut total_byte_size, f, r.i64(f)?)?,
                3 => once(&mut num_rows, f, r.i64(f)?)?,
                5 => once(&mut file_offset, f, r.i64(f)?)?,
                6 => once(&mut total_compressed_size, f, r.i64(f)?)?,
                _ => r.skip(f)?,
            }
        }
        Ok(Self {
            columns: required(columns, 1, r)?,
            total_byte_size: required(total_byte_size, 2, r)?,
            num_rows: required(num_rows, 3, r)?,
            file_offset,
            total_compressed_size,
        })
    }

    fn write(&self, w: &mut Writer<'_>) -> Result<()> {
        let outer = w.begin();
        w.list(1, Wire::Struct, self.columns.len())?;
        for column in &self.columns {
            column.write(w)?;
        }
        w.i64(2, self.total_byte_size);
        w.i64(3, self.num_rows);
        if let Some(offset) = self.file_offset {
            w.i64(5, offset);
        }
        if let Some(size) = self.total_compressed_size {
            w.i64(6, size);
        }
        w.end(outer);
        Ok(())
    }
}

/// The footer of a file, `FileMetaData` in the definition. The reader
/// decodes `key_value_metadata`; the writer does not write it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileMetaData<'a> {
    /// The version of the file: 1 or 2.
    pub(crate) version: i32,
    /// The flattened schema tree, root first.
    pub(crate) schema: Vec<SchemaElement<'a>>,
    /// The number of rows in the file.
    pub(crate) num_rows: i64,
    /// The row groups in file order.
    pub(crate) row_groups: Vec<RowGroup<'a>>,
    /// The key-value metadata; empty when the field is absent.
    pub(crate) key_value_metadata: Vec<KeyValue<'a>>,
    /// The fields of the footer that are noted by presence.
    pub(crate) noted: Noted,
}

impl<'a> Standalone<'a> for FileMetaData<'a> {
    fn decode(r: &mut Reader<'a>) -> Result<Self> {
        let mut last = 0;
        let mut noted = Noted::default();
        let (mut version, mut schema, mut num_rows) = (None, None, None);
        let (mut row_groups, mut key_value_metadata) = (None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut version, f, r.i32(f)?)?,
                2 => {
                    let items = r.elements(f, Wire::Struct, SchemaElement::decode)?;
                    once(&mut schema, f, items)?;
                }
                3 => once(&mut num_rows, f, r.i64(f)?)?,
                4 => {
                    let items = r.elements(f, Wire::Struct, RowGroup::decode)?;
                    once(&mut row_groups, f, items)?;
                }
                5 => {
                    let items = r.elements(f, Wire::Struct, KeyValue::decode)?;
                    once(&mut key_value_metadata, f, items)?;
                }
                8 => note(r, &mut noted, Noted::ENCRYPTION_ALGORITHM, f, Wire::Struct)?,
                9 => note(
                    r,
                    &mut noted,
                    Noted::FOOTER_SIGNING_KEY_METADATA,
                    f,
                    Wire::Binary,
                )?,
                _ => r.skip(f)?,
            }
        }
        Ok(Self {
            version: required(version, 1, r)?,
            schema: required(schema, 2, r)?,
            num_rows: required(num_rows, 3, r)?,
            row_groups: required(row_groups, 4, r)?,
            key_value_metadata: key_value_metadata.unwrap_or_default(),
            noted,
        })
    }
}

impl FileMetaData<'_> {
    /// The number of bytes that [`Self::write`] appends, found without
    /// storing them.
    ///
    /// # Errors
    /// Refuses what [`Self::write`] refuses.
    pub(crate) fn encoded_len(&self) -> Result<usize> {
        measure(|w| self.encode(w))
    }

    /// Append the footer to `out`.
    ///
    /// # Errors
    /// Refuses a list or a string that is longer than an `i32` can count and
    /// a logical annotation that has no encoding.
    pub(crate) fn write(&self, out: &mut Vec<u8>) -> Result<()> {
        self.encode(&mut Writer::new(out))
    }

    fn encode(&self, w: &mut Writer<'_>) -> Result<()> {
        let outer = w.begin();
        w.i32(1, self.version);
        w.list(2, Wire::Struct, self.schema.len())?;
        for element in &self.schema {
            element.write(w)?;
        }
        w.i64(3, self.num_rows);
        w.list(4, Wire::Struct, self.row_groups.len())?;
        for group in &self.row_groups {
            group.write(w)?;
        }
        w.end(outer);
        Ok(())
    }
}

/// The header of a data page version 1, `DataPageHeader` in the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DataPageHeader {
    /// The number of values, nulls included.
    pub(crate) num_values: i32,
    /// The encoding of the values.
    pub(crate) encoding: Encoding,
    /// The encoding of the definition levels.
    pub(crate) definition_level_encoding: Encoding,
    /// The encoding of the repetition levels.
    pub(crate) repetition_level_encoding: Encoding,
}

impl DataPageHeader {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mut last = 0;
        let (mut num_values, mut encoding) = (None, None);
        let (mut definition, mut repetition) = (None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut num_values, f, r.i32(f)?)?,
                2 => once(&mut encoding, f, Encoding(r.i32(f)?))?,
                3 => once(&mut definition, f, Encoding(r.i32(f)?))?,
                4 => once(&mut repetition, f, Encoding(r.i32(f)?))?,
                _ => r.skip(f)?,
            }
        }
        Ok(Self {
            num_values: required(num_values, 1, r)?,
            encoding: required(encoding, 2, r)?,
            definition_level_encoding: required(definition, 3, r)?,
            repetition_level_encoding: required(repetition, 4, r)?,
        })
    }

    fn write(self, w: &mut Writer<'_>) {
        let outer = w.begin();
        w.i32(1, self.num_values);
        w.i32(2, self.encoding.0);
        w.i32(3, self.definition_level_encoding.0);
        w.i32(4, self.repetition_level_encoding.0);
        w.end(outer);
    }
}

/// The header of a data page version 2, `DataPageHeaderV2` in the
/// definition. The reader decodes it; the writer does not write it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DataPageHeaderV2 {
    /// The number of values, nulls included.
    pub(crate) num_values: i32,
    /// The number of nulls.
    pub(crate) num_nulls: i32,
    /// The number of rows.
    pub(crate) num_rows: i32,
    /// The encoding of the values.
    pub(crate) encoding: Encoding,
    /// The byte length of the definition levels.
    pub(crate) definition_levels_byte_length: i32,
    /// The byte length of the repetition levels.
    pub(crate) repetition_levels_byte_length: i32,
}

impl DataPageHeaderV2 {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mut last = 0;
        let (mut num_values, mut num_nulls, mut num_rows) = (None, None, None);
        let (mut encoding, mut definitions, mut repetitions) = (None, None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut num_values, f, r.i32(f)?)?,
                2 => once(&mut num_nulls, f, r.i32(f)?)?,
                3 => once(&mut num_rows, f, r.i32(f)?)?,
                4 => once(&mut encoding, f, Encoding(r.i32(f)?))?,
                5 => once(&mut definitions, f, r.i32(f)?)?,
                6 => once(&mut repetitions, f, r.i32(f)?)?,
                _ => r.skip(f)?,
            }
        }
        Ok(Self {
            num_values: required(num_values, 1, r)?,
            num_nulls: required(num_nulls, 2, r)?,
            num_rows: required(num_rows, 3, r)?,
            encoding: required(encoding, 4, r)?,
            definition_levels_byte_length: required(definitions, 5, r)?,
            repetition_levels_byte_length: required(repetitions, 6, r)?,
        })
    }
}

/// The header that precedes a page, `PageHeader` in the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageHeader {
    /// The kind of page.
    pub(crate) type_: PageType,
    /// The byte size of the page body before compression.
    pub(crate) uncompressed_page_size: i32,
    /// The byte size of the page body as stored.
    pub(crate) compressed_page_size: i32,
    /// The header of a version 1 data page.
    #[expect(
        clippy::struct_field_names,
        reason = "the definition names the field `data_page_header`"
    )]
    pub(crate) data_page_header: Option<DataPageHeader>,
    /// The header of a version 2 data page.
    pub(crate) data_page_header_v2: Option<DataPageHeaderV2>,
    /// The fields of the header that are noted by presence.
    pub(crate) noted: Noted,
}

impl Standalone<'_> for PageHeader {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mut last = 0;
        let mut noted = Noted::default();
        let (mut type_, mut uncompressed, mut compressed) = (None, None, None);
        let (mut data, mut data_v2) = (None, None);
        while let Some(f) = r.field(&mut last)? {
            match f.id {
                1 => once(&mut type_, f, PageType(r.i32(f)?))?,
                2 => once(&mut uncompressed, f, r.i32(f)?)?,
                3 => once(&mut compressed, f, r.i32(f)?)?,
                4 => note(r, &mut noted, Noted::CHECKSUM, f, Wire::I32)?,
                5 => {
                    f.expect(Wire::Struct)?;
                    once(&mut data, f, DataPageHeader::decode(r)?)?;
                }
                6 => note(r, &mut noted, Noted::INDEX_PAGE_HEADER, f, Wire::Struct)?,
                7 => note(
                    r,
                    &mut noted,
                    Noted::DICTIONARY_PAGE_HEADER,
                    f,
                    Wire::Struct,
                )?,
                8 => {
                    f.expect(Wire::Struct)?;
                    once(&mut data_v2, f, DataPageHeaderV2::decode(r)?)?;
                }
                _ => r.skip(f)?,
            }
        }
        Ok(Self {
            type_: required(type_, 1, r)?,
            uncompressed_page_size: required(uncompressed, 2, r)?,
            compressed_page_size: required(compressed, 3, r)?,
            data_page_header: data,
            data_page_header_v2: data_v2,
            noted,
        })
    }
}

impl PageHeader {
    /// Append the header to `out`. The writer writes a version 1 data page
    /// header and no other page header.
    ///
    /// # Errors
    /// Refuses a header that holds a version 2 data page header.
    pub(crate) fn write(&self, out: &mut Vec<u8>) -> Result<()> {
        let mut w = Writer::new(out);
        if self.data_page_header_v2.is_some() {
            return Err(w.unwritable());
        }
        let outer = w.begin();
        w.i32(1, self.type_.0);
        w.i32(2, self.uncompressed_page_size);
        w.i32(3, self.compressed_page_size);
        if let Some(data) = self.data_page_header {
            w.struct_field(5);
            data.write(&mut w);
        }
        w.end(outer);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::thrift::written;
    use super::*;

    const PYARROW: &[u8] = include_bytes!("../../../../isotrip/tests/list-v2.parquet");

    fn leaf(name: &str, type_: Type, logical: LogicalType) -> SchemaElement<'_> {
        SchemaElement {
            type_: Some(type_),
            repetition_type: Some(Repetition::OPTIONAL),
            name: Cow::Borrowed(name),
            logical_type: Some(logical),
            ..SchemaElement::default()
        }
    }

    fn chunk<'a>(path: &[&'a str], type_: Type, offset: i64) -> ColumnChunk<'a> {
        ColumnChunk {
            file_path: None,
            file_offset: 0,
            meta_data: Some(ColumnMetaData {
                type_,
                encodings: vec![Encoding::PLAIN, Encoding::RLE],
                path_in_schema: path.iter().map(|name| Cow::Borrowed(*name)).collect(),
                codec: CompressionCodec::UNCOMPRESSED,
                num_values: 3,
                total_uncompressed_size: 40,
                total_compressed_size: 40,
                data_page_offset: offset,
                encoding_stats: None,
                noted: Noted::default(),
            }),
            noted: Noted::default(),
        }
    }

    /// A footer of the shape that the profile writer produces.
    fn footer<'a>() -> FileMetaData<'a> {
        let root = SchemaElement {
            name: Cow::Borrowed("schema"),
            num_children: Some(3),
            ..SchemaElement::default()
        };
        let mut value = leaf(
            "value",
            Type::INT32,
            LogicalType::Decimal {
                scale: 2,
                precision: 8,
            },
        );
        value.converted_type = Some(ConvertedType::DECIMAL);
        value.scale = Some(2);
        value.precision = Some(8);
        let when = leaf(
            "when",
            Type::INT64,
            LogicalType::Timestamp {
                adjusted_to_utc: true,
                unit: TimeUnit::Millis,
            },
        );
        let names = SchemaElement {
            repetition_type: Some(Repetition::OPTIONAL),
            name: Cow::Borrowed("names"),
            num_children: Some(1),
            converted_type: Some(ConvertedType::LIST),
            logical_type: Some(LogicalType::List),
            ..SchemaElement::default()
        };
        FileMetaData {
            version: 2,
            schema: vec![root, value, when, names],
            num_rows: 3,
            row_groups: vec![RowGroup {
                columns: vec![
                    chunk(&["value"], Type::INT32, 4),
                    chunk(&["names", "list", "element"], Type::BYTE_ARRAY, 44),
                ],
                total_byte_size: 80,
                num_rows: 3,
                file_offset: Some(4),
                total_compressed_size: Some(80),
            }],
            key_value_metadata: Vec::new(),
            noted: Noted::default(),
        }
    }

    /// A footer and a page header that the writer produces read back equal
    /// and occupy exactly the bytes that were written, which is the length
    /// that the footer reports before it is written.
    #[test]
    fn written_footers_and_page_headers_read_back_equal() {
        let mut bytes = Vec::new();
        footer().write(&mut bytes).expect("footer");
        assert_eq!(footer().encoded_len(), Ok(bytes.len()));
        let (read, used) = FileMetaData::read(&bytes, 1 << 16).expect("footer");
        assert_eq!((read, used), (footer(), bytes.len()));

        let header = PageHeader {
            type_: PageType::DATA_PAGE,
            uncompressed_page_size: 12,
            compressed_page_size: 12,
            data_page_header: Some(DataPageHeader {
                num_values: 3,
                encoding: Encoding::PLAIN,
                definition_level_encoding: Encoding::RLE,
                repetition_level_encoding: Encoding::RLE,
            }),
            data_page_header_v2: None,
            noted: Noted::default(),
        };
        let mut bytes = Vec::new();
        header.write(&mut bytes).expect("header");
        assert_eq!(
            bytes,
            [
                0x15, 0x00, 0x15, 0x18, 0x15, 0x18, 0x2c, 0x15, 0x06, 0x15, 0x00, 0x15, 0x06, 0x15,
                0x06, 0x00, 0x00
            ]
        );
        assert_eq!(PageHeader::read(&bytes, 1 << 12), Ok((header, bytes.len())));
    }

    /// The footer and the first page of a file from another writer read:
    /// the fields that the profile does not use are skipped, and the
    /// structure ends where the footer ends.
    #[test]
    fn the_footer_of_a_pyarrow_file_reads_with_its_later_fields_skipped() {
        let end = PYARROW.len() - 8;
        let length = u32::from_le_bytes(PYARROW[end..end + 4].try_into().expect("length"));
        let start = end - usize::try_from(length).expect("small");
        let (meta, used) = FileMetaData::read(&PYARROW[start..end], 1 << 16).expect("footer");
        assert_eq!(used, end - start);
        assert_eq!((meta.version, meta.num_rows), (2, 3));
        assert_eq!(meta.noted, Noted::default());
        let names: Vec<_> = meta.schema.iter().map(|e| &*e.name).collect();
        assert_eq!(names, ["schema", "region", "comment", "list", "element"]);
        assert_eq!(meta.schema[1].logical_type, Some(LogicalType::String));
        assert_eq!(meta.schema[2].logical_type, Some(LogicalType::List));
        assert_eq!(meta.schema[2].converted_type, Some(ConvertedType::LIST));
        assert_eq!(meta.schema[3].repetition_type, Some(Repetition::REPEATED));
        let [group] = &meta.row_groups[..] else {
            panic!("one row group");
        };
        assert_eq!(
            (group.total_byte_size, group.total_compressed_size),
            (80, Some(80))
        );
        let paths: Vec<_> = group
            .columns
            .iter()
            .map(|c| c.meta_data.as_ref().expect("metadata").path_in_schema.len())
            .collect();
        assert_eq!(paths, [1, 3]);
        let first = group.columns[0].meta_data.as_ref().expect("metadata");
        assert_eq!(first.type_, Type::BYTE_ARRAY);
        assert_eq!(first.encodings, [Encoding(3), Encoding::PLAIN]);
        assert_eq!(
            first.encoding_stats,
            Some(vec![PageEncodingStats {
                page_type: PageType::DATA_PAGE,
                encoding: Encoding::PLAIN,
                count: 1
            }])
        );
        let (page, used) = PageHeader::read(&PYARROW[4..], 1 << 12).expect("page header");
        assert_eq!((page.type_, used), (PageType::DATA_PAGE_V2, 24));
        let v2 = page.data_page_header_v2.expect("version 2 header");
        assert_eq!(
            (
                v2.num_values,
                v2.num_nulls,
                v2.num_rows,
                v2.definition_levels_byte_length
            ),
            (3, 1, 3, 2)
        );
    }

    fn minimal(extra: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
        written(|w| {
            let outer = w.begin();
            w.i32(1, 2);
            w.list(2, Wire::Struct, 1).expect("list");
            let element = w.begin();
            w.string(4, "schema").expect("name");
            w.end(element);
            w.i64(3, 0);
            w.list(4, Wire::Struct, 0).expect("list");
            extra(w);
            w.end(outer);
        })
    }

    /// A field of a later release, in any wire type and at any identifier,
    /// is skipped and changes nothing that the profile reads.
    #[test]
    fn fields_of_later_releases_are_skipped_by_their_wire_type() {
        let plain = minimal(|_| ());
        let (expected, _) = FileMetaData::read(&plain, 1 << 12).expect("plain");
        let extended = minimal(|w| {
            w.string(6, "writer").expect("string");
            w.list(7, Wire::Struct, 2).expect("list");
            for _ in 0..2 {
                let o = w.begin();
                w.empty_struct(1);
                w.end(o);
            }
            w.struct_field(40);
            let o = w.begin();
            w.bool(1, true);
            w.list(2, Wire::I32, 1).expect("list");
            w.element_i32(-1);
            w.end(o);
            w.i64(10_000, 1);
        });
        let (read, used) = FileMetaData::read(&extended, 1 << 12).expect("extended");
        assert_eq!((read, used), (expected, extended.len()));
    }

    /// A required field that is absent, a field that repeats and a field
    /// of the wrong wire type are refused; the neighbouring valid footer
    /// reads.
    #[test]
    fn required_fields_repeats_and_wire_types_are_checked() {
        let valid = minimal(|_| ());
        assert!(FileMetaData::read(&valid, 1 << 12).is_ok());
        let no_rows = written(|w| {
            let outer = w.begin();
            w.i32(1, 2);
            w.list(2, Wire::Struct, 0).expect("list");
            w.list(4, Wire::Struct, 0).expect("list");
            w.end(outer);
        });
        assert_eq!(
            FileMetaData::read(&no_rows, 1 << 12),
            Err(Refusal {
                kind: Kind::Missing(3),
                offset: no_rows.len()
            })
        );
        let repeat = written(|w| {
            let outer = w.begin();
            w.i32(1, 2);
            w.i32(1, 2);
            w.end(outer);
        });
        assert_eq!(
            FileMetaData::read(&repeat, 1 << 12),
            Err(Refusal {
                kind: Kind::Duplicate(1),
                offset: 2
            })
        );
        let wrong = written(|w| {
            let outer = w.begin();
            w.i64(1, 2);
            w.end(outer);
        });
        assert_eq!(
            FileMetaData::read(&wrong, 1 << 12),
            Err(Refusal {
                kind: Kind::FieldType(1),
                offset: 0
            })
        );
    }

    fn logical(variants: &[i16]) -> Vec<u8> {
        written(|w| {
            let outer = w.begin();
            for &id in variants {
                w.empty_struct(id);
            }
            w.end(outer);
        })
    }

    /// A union holds exactly one field: one reads, none and two are refused.
    /// A variant that the module does not model reads as `Other`, and a
    /// field that the definition does not name reads as `Unknown` with its
    /// identifier. Such a field counts as any other, beside a named variant
    /// and beside another.
    #[test]
    fn unions_hold_exactly_one_field() {
        let read = |bytes: &[u8]| LogicalType::decode(&mut Reader::new(bytes, 0));
        assert_eq!(read(&logical(&[1])), Ok(LogicalType::String));
        assert_eq!(read(&logical(&[12])), Ok(LogicalType::Other));
        assert_eq!(read(&logical(&[3])), Ok(LogicalType::List));
        for id in [9, 16, 2555] {
            assert_eq!(
                read(&logical(&[id])),
                Ok(LogicalType::Unknown(Union::LogicalType, id))
            );
        }
        assert_eq!(
            read(&logical(&[])),
            Err(Refusal {
                kind: Kind::Union,
                offset: 1
            })
        );
        for two in [[1, 3], [3, 9], [16, 17]] {
            assert_eq!(
                read(&logical(&two)).map_err(|r| r.kind),
                Err(Kind::Union),
                "{two:?}"
            );
        }
    }

    /// The time unit of a timestamp reads as milliseconds or as one of the
    /// two other units that the definition names, which the profile can
    /// refuse as unsupported. A unit that the definition does not name reads
    /// with its identifier, and the union holds exactly one field.
    #[test]
    fn timestamp_units_other_than_milliseconds_read_as_other() {
        let read =
            |ids: &[i16]| TimeUnit::decode(&mut Reader::new(&logical(ids), 0)).map_err(|r| r.kind);
        for (id, unit) in [
            (1, TimeUnit::Millis),
            (2, TimeUnit::Micros),
            (3, TimeUnit::Other),
            (4, TimeUnit::Unknown(4)),
        ] {
            assert_eq!(read(&[id]), Ok(unit));
        }
        assert_eq!(read(&[]), Err(Kind::Union));
        assert_eq!(read(&[1, 4]), Err(Kind::Union));
    }

    /// A refused field is noted by presence and is not written; a repeat of
    /// it is refused.
    #[test]
    fn refused_fields_are_noted_by_presence() {
        fn read(bytes: &[u8]) -> Result<ColumnChunk<'_>> {
            ColumnChunk::decode(&mut Reader::new(bytes, 1 << 12))
        }
        let with = |ids: &[i16]| {
            written(|w| {
                let outer = w.begin();
                w.i64(2, 0);
                for &id in ids {
                    match id {
                        4 | 6 => w.i64(id, 0),
                        5 | 7 => w.i32(id, 0),
                        8 => w.empty_struct(id),
                        _ => w.string(id, "x").expect("string"),
                    }
                }
                w.end(outer);
            })
        };
        assert_eq!(read(&with(&[])).map(|c| c.noted), Ok(Noted::default()));
        let all = read(&with(&[4, 5, 6, 7, 8, 9])).expect("chunk").noted;
        assert!(all.any(&[Noted::OFFSET_INDEX_OFFSET]));
        assert!(all.any(&[Noted::OFFSET_INDEX_LENGTH]));
        assert!(all.any(&[Noted::COLUMN_INDEX_OFFSET]));
        assert!(all.any(&[Noted::COLUMN_INDEX_LENGTH]));
        assert!(all.any(&[Noted::CRYPTO_METADATA]));
        assert!(all.any(&[Noted::ENCRYPTED_COLUMN_METADATA]));
        assert!(!all.any(&[Noted::BLOOM_FILTER_OFFSET]));
        assert_eq!(
            read(&with(&[4, 4])).map(|c| c.noted),
            Err(Refusal {
                kind: Kind::Duplicate(4),
                offset: 4
            })
        );
    }

    /// The writer refuses a value that the module cannot encode instead of
    /// writing a different one.
    #[test]
    fn values_without_an_encoding_are_refused_by_the_writer() {
        let mut out = Vec::new();
        let mut w = Writer::new(&mut out);
        assert_eq!(
            LogicalType::Other.write(&mut w, 10).map_err(|r| r.kind),
            Err(Kind::Unwritable)
        );
        assert_eq!(
            TimeUnit::Other.write(&mut w, 2).map_err(|r| r.kind),
            Err(Kind::Unwritable)
        );
        let mut out = Vec::new();
        let header = PageHeader {
            type_: PageType::DATA_PAGE_V2,
            uncompressed_page_size: 0,
            compressed_page_size: 0,
            data_page_header: None,
            data_page_header_v2: Some(DataPageHeaderV2 {
                num_values: 0,
                num_nulls: 0,
                num_rows: 0,
                encoding: Encoding::PLAIN,
                definition_levels_byte_length: 0,
                repetition_levels_byte_length: 0,
            }),
            noted: Noted::default(),
        };
        assert_eq!(
            header.write(&mut out).map_err(|r| r.kind),
            Err(Kind::Unwritable)
        );
    }

    /// A footer whose lists are charged more octets than the allowance is
    /// refused; one whose charges fit exactly reads.
    #[test]
    fn the_allowance_bounds_what_a_footer_reserves() {
        let mut bytes = Vec::new();
        footer().write(&mut bytes).expect("footer");
        // The schema, the row groups, the chunks, two encodings to a chunk
        // and the paths of one and three names.
        let needed = 4 * SchemaElement::OCTETS
            + RowGroup::OCTETS
            + 2 * ColumnChunk::OCTETS
            + 2 * 2 * Encoding::OCTETS
            + (1 + 3) * Cow::<str>::OCTETS;
        assert_eq!(needed, 904);
        assert!(FileMetaData::read(&bytes, needed).is_ok());
        let refusal = FileMetaData::read(&bytes, needed - 1).expect_err("one octet short");
        assert_eq!(refusal.kind, Kind::Allowance);
    }
}
