// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The tables of an Arrow IPC schema message and record batch message, from
//! `format/Message.fbs` and `format/Schema.fbs` of `apache/arrow` at
//! `apache-arrow-20.0.0` (Arrow Columnar Format 1.5).
//!
//! A reader refuses what it cannot decode, which includes an unknown union
//! tag and an unknown metadata version, byte order or time unit. It reports
//! everything else that a message says, including the presence of a field that
//! this module does not read further, and decides no question of the profile.
//! A field that holds its default may be absent or stored. A writer omits each
//! default.

// Each accessor that is forced inline is read once for each table that has it,
// and passing its result out of a call costs more than the body does.
#![expect(
    clippy::inline_always,
    reason = "measured in retired instructions for each record batch"
)]

use super::flatbuffers::{At, Builder, Elements, ROOT, Refusal, Table, Value};

type Result<T> = std::result::Result<T, Refusal>;

/// `MetadataVersion.V5`, the last of the five versions.
pub(super) const V5: i16 = 4;
/// `Endianness.Little`.
pub(super) const LITTLE: i16 = 0;
/// `TimeUnit.MILLISECOND`.
pub(super) const MILLISECOND: i16 = 1;
/// `TimeUnit.MICROSECOND`.
pub(super) const MICROSECOND: i16 = 2;

/// The last valid discriminant of each schema union in release 20.0.0.
/// These bounds belong to the versioned table layout. A storage declaration
/// can restrict a valid member but cannot assign another union tag.
#[repr(u8)]
enum UnionBound {
    MessageHeader = 5,
    FieldType = 26,
}
const SCHEMA: u8 = 1;
const RECORD_BATCH: u8 = 3;
/// The members of `Endianness` and of `TimeUnit`.
const ENDIANNESS: i16 = 2;
const TIME_UNITS: i16 = 4;
const UTF8: u8 = 5;
const DECIMAL: u8 = 7;
const TIMESTAMP: u8 = 10;
const LIST: u8 = 12;
/// The default of `Decimal.bitWidth`.
const BIT_WIDTH: i32 = 128;

/// The `Type` of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Type<'a> {
    Utf8,
    Decimal {
        precision: i32,
        scale: i32,
        bit_width: i32,
    },
    Timestamp {
        unit: i16,
        timezone: Option<&'a str>,
    },
    List,
    /// Any other member of the union, by its tag.
    Other(u8),
}

/// The structure `FieldNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FieldNode {
    pub(super) length: i64,
    pub(super) null_count: i64,
}

/// The structure `Buffer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Buffer {
    pub(super) offset: i64,
    pub(super) length: i64,
}

fn pair(octets: [u8; 16]) -> (i64, i64) {
    let [mut first, mut second] = [[0; 8]; 2];
    let (head, tail) = octets.split_at(8);
    first.copy_from_slice(head);
    second.copy_from_slice(tail);
    (i64::from_le_bytes(first), i64::from_le_bytes(second))
}

fn octets(first: i64, second: i64) -> [u8; 16] {
    (u128::from(first.cast_unsigned()) | u128::from(second.cast_unsigned()) << 64).to_le_bytes()
}

impl From<[u8; 16]> for FieldNode {
    fn from(value: [u8; 16]) -> Self {
        let (length, null_count) = pair(value);
        Self { length, null_count }
    }
}

impl From<[u8; 16]> for Buffer {
    fn from(value: [u8; 16]) -> Self {
        let (offset, length) = pair(value);
        Self { offset, length }
    }
}

fn int(table: &Table<'_>, slot: usize, default: i32) -> Result<i32> {
    Ok(table.scalar(slot)?.map_or(default, i32::from_le_bytes))
}

#[inline(always)]
fn long(table: &Table<'_>, slot: usize) -> Result<i64> {
    Ok(table.scalar(slot)?.map_or(0, i64::from_le_bytes))
}

/// The `custom_metadata` of a message, schema or field.
#[inline(always)]
fn pairs<'a>(
    table: &Table<'a>,
    slot: usize,
) -> Result<Option<impl ExactSizeIterator<Item = Result<KeyValue<'a>>> + use<'a>>> {
    Ok(table
        .tables(slot)?
        .map(|items| items.iter().map(|item| item.map(KeyValue))))
}

fn fields<'a>(
    table: &Table<'a>,
    slot: usize,
) -> Result<Option<impl ExactSizeIterator<Item = Result<Field<'a>>> + use<'a>>> {
    Ok(table
        .tables(slot)?
        .map(|items| items.iter().map(|item| item.map(Field))))
}

/// The table `KeyValue`.
#[derive(Clone, Copy, Debug)]
pub(super) struct KeyValue<'a>(Table<'a>);

impl<'a> KeyValue<'a> {
    /// The `key` and the `value`.
    pub(super) fn pair(&self) -> Result<(Option<&'a str>, Option<&'a str>)> {
        Ok((self.0.string(0)?, self.0.string(1)?))
    }
}

/// The table `Message`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Message<'a>(Table<'a>);

/// The `header` of a message.
#[derive(Clone, Copy, Debug)]
pub(super) enum Header<'a> {
    Schema(Schema<'a>),
    RecordBatch(RecordBatch<'a>),
    /// A dictionary batch, tensor or sparse tensor.
    Other,
}

impl<'a> Message<'a> {
    #[inline(always)]
    pub(super) fn bounded(metadata: &'a [u8], depth: usize) -> Result<Self> {
        Table::bounded(metadata, depth).map(Self)
    }

    #[cfg(test)]
    pub(super) fn read(metadata: &'a [u8]) -> Result<Self> {
        Table::root(metadata).map(Self)
    }

    #[inline(always)]
    pub(super) fn version(&self) -> Result<i16> {
        self.0.member(0, V5 + 1)
    }

    #[inline(always)]
    pub(super) fn header(&self) -> Result<Option<Header<'a>>> {
        Ok(self
            .0
            .union(1, UnionBound::MessageHeader as u8)?
            .map(|(tag, table)| match tag {
                SCHEMA => Header::Schema(Schema(table)),
                RECORD_BATCH => Header::RecordBatch(RecordBatch(table)),
                _ => Header::Other,
            }))
    }

    #[inline(always)]
    pub(super) fn body_length(&self) -> Result<i64> {
        long(&self.0, 3)
    }

    #[inline(always)]
    pub(super) fn custom_metadata(
        &self,
    ) -> Result<Option<impl ExactSizeIterator<Item = Result<KeyValue<'a>>> + use<'a>>> {
        pairs(&self.0, 4)
    }
}

/// The table `Schema`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Schema<'a>(Table<'a>);

impl<'a> Schema<'a> {
    pub(super) fn endianness(&self) -> Result<i16> {
        self.0.member(0, ENDIANNESS)
    }

    pub(super) fn fields(
        &self,
    ) -> Result<Option<impl ExactSizeIterator<Item = Result<Field<'a>>> + use<'a>>> {
        fields(&self.0, 1)
    }

    #[inline(always)]
    pub(super) fn custom_metadata(
        &self,
    ) -> Result<Option<impl ExactSizeIterator<Item = Result<KeyValue<'a>>> + use<'a>>> {
        pairs(&self.0, 2)
    }

    /// The `features` vector of `long` enumeration values.
    pub(super) fn features(&self) -> Result<Option<&'a [[u8; 8]]>> {
        self.0.structs(3, 8)
    }
}

/// The table `Field`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Field<'a>(Table<'a>);

impl<'a> Field<'a> {
    pub(super) fn name(&self) -> Result<Option<&'a str>> {
        self.0.string(0)
    }

    pub(super) fn nullable(&self) -> Result<bool> {
        Ok(self.0.scalar(1)?.is_some_and(|[value]: [u8; 1]| value != 0))
    }

    pub(super) fn physical(&self) -> Result<Option<Type<'a>>> {
        let Some((tag, table)) = self.0.union(2, UnionBound::FieldType as u8)? else {
            return Ok(None);
        };
        Ok(Some(match tag {
            UTF8 => Type::Utf8,
            DECIMAL => Type::Decimal {
                precision: int(&table, 0, 0)?,
                scale: int(&table, 1, 0)?,
                bit_width: int(&table, 2, BIT_WIDTH)?,
            },
            TIMESTAMP => Type::Timestamp {
                unit: table.member(0, TIME_UNITS)?,
                timezone: table.string(1)?,
            },
            LIST => Type::List,
            other => Type::Other(other),
        }))
    }

    pub(super) fn has_dictionary(&self) -> Result<bool> {
        Ok(self.0.table(4)?.is_some())
    }

    pub(super) fn children(
        &self,
    ) -> Result<Option<impl ExactSizeIterator<Item = Result<Field<'a>>> + use<'a>>> {
        fields(&self.0, 5)
    }

    #[inline(always)]
    pub(super) fn custom_metadata(
        &self,
    ) -> Result<Option<impl ExactSizeIterator<Item = Result<KeyValue<'a>>> + use<'a>>> {
        pairs(&self.0, 6)
    }
}

/// The table `RecordBatch`.
#[derive(Clone, Copy, Debug)]
pub(super) struct RecordBatch<'a>(Table<'a>);

impl<'a> RecordBatch<'a> {
    #[inline(always)]
    pub(super) fn length(&self) -> Result<i64> {
        long(&self.0, 0)
    }

    #[inline(always)]
    pub(super) fn nodes(&self) -> Result<Option<&'a [[u8; 16]]>> {
        self.0.structs(1, 8)
    }

    #[inline(always)]
    pub(super) fn buffers(&self) -> Result<Option<&'a [[u8; 16]]>> {
        self.0.structs(2, 8)
    }

    #[inline(always)]
    pub(super) fn has_compression(&self) -> Result<bool> {
        let Some(compression) = self.0.table(3)? else {
            return Ok(false);
        };
        compression.byte_member(0, 2)?;
        compression.byte_member(1, 1)?;
        Ok(true)
    }

    /// The `variadicBufferCounts` vector of `long` values.
    #[inline(always)]
    pub(super) fn variadic_buffer_counts(&self) -> Result<Option<&'a [[u8; 8]]>> {
        self.0.structs(4, 8)
    }
}

/// Start a message of version V5 and return where its header table goes.
fn message(builder: &mut Builder, header: u8, body_length: i64) -> At {
    let body = if body_length == 0 {
        Value::Absent
    } else {
        Value::I64(body_length)
    };
    let [_, _, header, _] = builder.table(
        ROOT,
        [Value::I16(V5), Value::U8(header), Value::Offset, body],
    );
    header
}

/// One field to write, with at most one child.
#[derive(Clone, Copy, Debug)]
pub(super) struct FieldSpec<'a> {
    pub(super) name: &'a str,
    pub(super) nullable: bool,
    pub(super) physical: Type<'a>,
    pub(super) child: Option<&'a FieldSpec<'a>>,
}

/// A little-endian schema message under construction.
#[derive(Debug)]
pub(super) struct SchemaWriter {
    builder: Builder,
    fields: Elements,
}

impl SchemaWriter {
    /// A message whose schema holds `count` fields, each of which the caller
    /// adds in order with [`Self::field`].
    pub(super) fn new(count: usize) -> Self {
        let mut builder = Builder::new(96 + count.saturating_mul(128));
        let header = message(&mut builder, SCHEMA, 0);
        let [_, fields] = builder.table(header, [Value::Absent, Value::Offset]);
        let fields = builder.tables(fields, count);
        Self { builder, fields }
    }

    pub(super) fn field(&mut self, field: &FieldSpec<'_>) {
        if let Some(at) = self.fields.next() {
            write_field(&mut self.builder, at, field);
        }
    }

    pub(super) fn finish(self) -> Vec<u8> {
        self.builder.finish()
    }
}

fn write_field(builder: &mut Builder, from: At, field: &FieldSpec<'_>) {
    let tag = match field.physical {
        Type::Utf8 => UTF8,
        Type::Decimal { .. } => DECIMAL,
        Type::Timestamp { .. } => TIMESTAMP,
        Type::List => LIST,
        Type::Other(tag) => tag,
    };
    let nullable = if field.nullable {
        Value::U8(1)
    } else {
        Value::Absent
    };
    // Some readers require the `children` vector of every field.
    let [name, _, _, physical, _, children] = builder.table(
        from,
        [
            Value::Offset,
            nullable,
            Value::U8(tag),
            Value::Offset,
            Value::Absent,
            Value::Offset,
        ],
    );
    builder.string(name, field.name);
    write_type(builder, physical, field.physical);
    let Some(child) = field.child else {
        builder.empty_vector(children);
        return;
    };
    if let Some(at) = builder.tables(children, 1).next() {
        write_field(builder, at, child);
    }
}

fn int_value(value: i32, default: i32) -> Value {
    if value == default {
        Value::Absent
    } else {
        Value::I32(value)
    }
}

fn write_type(builder: &mut Builder, from: At, physical: Type<'_>) {
    match physical {
        Type::Utf8 | Type::List | Type::Other(_) => builder.empty_table(from),
        Type::Decimal {
            precision,
            scale,
            bit_width,
        } => {
            builder.table(
                from,
                [
                    int_value(precision, 0),
                    int_value(scale, 0),
                    int_value(bit_width, BIT_WIDTH),
                ],
            );
        }
        Type::Timestamp { unit, timezone } => {
            let unit = if unit == 0 {
                Value::Absent
            } else {
                Value::I16(unit)
            };
            let zone = timezone.map_or(Value::Absent, |_| Value::Offset);
            let [_, at] = builder.table(from, [unit, zone]);
            if let Some(timezone) = timezone {
                builder.string(at, timezone);
            }
        }
    }
}

/// A record batch message without compression or variadic buffers.
pub(super) fn record_batch(
    length: i64,
    nodes: &[FieldNode],
    buffers: &[Buffer],
    body_length: i64,
) -> Vec<u8> {
    let mut builder = Builder::new(128 + 16 * (nodes.len() + buffers.len()));
    let header = message(&mut builder, RECORD_BATCH, body_length);
    let [_, node_slot, buffer_slot] =
        builder.table(header, [Value::I64(length), Value::Offset, Value::Offset]);
    builder.structs(
        node_slot,
        8,
        nodes.iter().map(|n| octets(n.length, n.null_count)),
    );
    builder.structs(
        buffer_slot,
        8,
        buffers.iter().map(|b| octets(b.offset, b.length)),
    );
    builder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_field(field: Field<'_>) -> (Option<&str>, bool, Option<Type<'_>>, usize) {
        (
            field.name().expect("name"),
            field.nullable().expect("nullable"),
            field.physical().expect("type"),
            field.children().expect("children").map_or(0, |c| c.len()),
        )
    }

    #[test]
    fn a_written_schema_message_reads_back() {
        let element = FieldSpec {
            name: "element",
            nullable: true,
            physical: Type::Utf8,
            child: None,
        };
        let types = [
            Type::Utf8,
            Type::Decimal {
                precision: 8,
                scale: 0,
                bit_width: 128,
            },
            Type::Timestamp {
                unit: MILLISECOND,
                timezone: Some("UTC"),
            },
            Type::List,
        ];
        let mut writer = SchemaWriter::new(types.len());
        for physical in types {
            writer.field(&FieldSpec {
                name: "f",
                nullable: false,
                physical,
                child: (physical == Type::List).then_some(&element),
            });
        }
        let bytes = writer.finish();
        let message = Message::read(&bytes).expect("message");
        assert_eq!(message.version(), Ok(V5));
        assert_eq!(message.body_length(), Ok(0));
        assert!(message.custom_metadata().expect("metadata").is_none());
        let Ok(Some(Header::Schema(schema))) = message.header() else {
            panic!("schema header");
        };
        assert_eq!(schema.endianness(), Ok(LITTLE));
        assert_eq!(schema.features(), Ok(None));
        let fields: Vec<_> = schema
            .fields()
            .expect("fields")
            .expect("present")
            .map(|f| f.expect("field"))
            .collect();
        for (field, physical) in fields.iter().zip(types) {
            assert_eq!(field.has_dictionary(), Ok(false));
            assert_eq!(
                read_field(*field),
                (
                    Some("f"),
                    false,
                    Some(physical),
                    usize::from(physical == Type::List)
                )
            );
        }
        let child = fields[3]
            .children()
            .expect("children")
            .and_then(|mut c| c.next())
            .expect("child")
            .expect("field");
        assert_eq!(
            read_field(child),
            (Some("element"), true, Some(Type::Utf8), 0)
        );
    }

    #[test]
    fn a_written_batch_message_reads_back() {
        let nodes = [FieldNode {
            length: 3,
            null_count: 1,
        }];
        let buffers = [
            Buffer {
                offset: 0,
                length: 1,
            },
            Buffer {
                offset: 8,
                length: i64::MAX,
            },
        ];
        let bytes = record_batch(3, &nodes, &buffers, 16);
        let message = Message::read(&bytes).expect("message");
        assert_eq!(message.body_length(), Ok(16));
        let Ok(Some(Header::RecordBatch(batch))) = message.header() else {
            panic!("batch header");
        };
        assert_eq!(batch.length(), Ok(3));
        let read: Vec<_> = batch
            .nodes()
            .expect("nodes")
            .expect("present")
            .iter()
            .map(|n| FieldNode::from(*n))
            .collect();
        assert_eq!(read, nodes);
        let read: Vec<_> = batch
            .buffers()
            .expect("buffers")
            .expect("present")
            .iter()
            .map(|b| Buffer::from(*b))
            .collect();
        assert_eq!(read, buffers);
        assert_eq!(batch.has_compression(), Ok(false));
        assert_eq!(batch.variadic_buffer_counts(), Ok(None));
    }

    #[test]
    fn what_the_profile_refuses_is_reported() {
        // Dictionary batch, tensor and sparse tensor headers.
        for tag in [2, 4, 5] {
            let mut builder = Builder::new(0);
            let header = message(&mut builder, tag, 0);
            builder.table(header, []);
            let bytes = builder.finish();
            let header = Message::read(&bytes).expect("message").header();
            assert!(matches!(header, Ok(Some(Header::Other))), "{tag}");
        }
        // A dictionary and a type outside the four.
        let mut builder = Builder::new(0);
        let [_, _, _, physical, dictionary] = builder.table(
            ROOT,
            [
                Value::Absent,
                Value::Absent,
                Value::U8(2),
                Value::Offset,
                Value::Offset,
            ],
        );
        builder.table(physical, []);
        builder.table(dictionary, []);
        let bytes = builder.finish();
        let field = Field(Table::root(&bytes).expect("table"));
        assert_eq!(field.has_dictionary(), Ok(true));
        assert_eq!(field.physical(), Ok(Some(Type::Other(2))));
        // Schema features.
        let mut builder = Builder::new(0);
        let [_, _, _, features] = builder.table(
            ROOT,
            [Value::Absent, Value::Absent, Value::Absent, Value::Offset],
        );
        builder.structs(features, 8, [2_i64.to_le_bytes()].into_iter());
        let bytes = builder.finish();
        let schema = Schema(Table::root(&bytes).expect("table"));
        assert_eq!(schema.features().map(|f| f.map(<[_]>::len)), Ok(Some(1)));
        // Body compression and variadic buffer counts.
        let mut builder = Builder::new(0);
        let [_, _, _, compression, counts] = builder.table(
            ROOT,
            [
                Value::Absent,
                Value::Absent,
                Value::Absent,
                Value::Offset,
                Value::Offset,
            ],
        );
        builder.table(compression, []);
        builder.structs(counts, 8, [1_i64.to_le_bytes()].into_iter());
        let bytes = builder.finish();
        let batch = RecordBatch(Table::root(&bytes).expect("table"));
        assert_eq!(batch.has_compression(), Ok(true));
        assert_eq!(
            batch.variadic_buffer_counts().map(|v| v.map(<[_]>::len)),
            Ok(Some(1))
        );
    }

    #[test]
    fn stored_defaults_and_later_fields_read_as_absent_ones_do() {
        // `Field` with a stored `nullable` default and a slot of a later release.
        let mut builder = Builder::new(0);
        let [_, _, _, physical, _, _, _, _] = builder.table(
            ROOT,
            [
                Value::Absent,
                Value::U8(0),
                Value::U8(DECIMAL),
                Value::Offset,
                Value::Absent,
                Value::Absent,
                Value::Absent,
                Value::I64(1),
            ],
        );
        builder.table(
            physical,
            [Value::I32(8), Value::I32(0), Value::I32(128), Value::I32(1)],
        );
        let bytes = builder.finish();
        let field = Field(Table::root(&bytes).expect("table"));
        assert_eq!(
            read_field(field),
            (
                None,
                false,
                Some(Type::Decimal {
                    precision: 8,
                    scale: 0,
                    bit_width: 128
                }),
                0
            )
        );
    }
}
