// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Self-contained Parquet with uncompressed PLAIN data pages, RLE levels
//! and one primitive leaf per declared field. The metadata structures and
//! the compact protocol that carries them are the modules `format` and
//! `thrift`; this module and its children hold the profile rules.

pub(crate) mod format;
mod levels;
mod reader;
mod thrift;
mod writer;

pub use format::Union;
#[cfg(test)]
pub(super) use reader::FOOTER_SHARE;
pub(super) use reader::{infer, read};
pub use thrift::{Kind as RefusalKind, Refusal};
pub(super) use writer::write;

use crate::{Column, Columns, Kind, Result, short};
use format::{ConvertedType, LogicalType, Repetition, SchemaElement, TimeUnit, Type};
use std::borrow::Cow;

/// An annotation of a column that the reader does not know: a member of a
/// union that release 2.10.0 of the format does not name, as a later release
/// adds. [`Error::Annotation`](crate::Error::Annotation) carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotation {
    /// The union that holds the member.
    pub union: Union,
    /// The field identifier of the member in that union.
    pub field: i16,
    /// The name of the top-level column whose schema element, or whose
    /// child element, holds the member. `None` for the root of the schema.
    pub column: Option<String>,
}

impl std::fmt::Display for Annotation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let union = match self.union {
            Union::LogicalType => "LogicalType",
            Union::TimeUnit => "TimeUnit",
        };
        write!(
            f,
            "unknown Parquet annotation: {union} field {}",
            self.field
        )?;
        match &self.column {
            Some(column) => write!(f, " of column {column:?}"),
            None => f.write_str(" of the schema root"),
        }
    }
}

fn leaf(kind: &Kind) -> Type {
    match kind {
        Kind::Text | Kind::Enum(_) | Kind::List => Type::BYTE_ARRAY,
        Kind::Utc => Type::INT64,
        Kind::Scaled { .. } => Type::INT32,
    }
}

fn path<'a>(column: &Column<'a>) -> Vec<Cow<'a, str>> {
    let mut names = vec![column.name.clone()];
    if matches!(column.kind, Kind::List) {
        names.extend([Cow::Borrowed("list"), Cow::Borrowed("element")]);
    }
    names
}

fn maximum(column: &Column<'_>) -> u8 {
    u8::from(column.nullable)
        + if matches!(column.kind, Kind::List) {
            2
        } else {
            0
        }
}

fn element(name: Cow<'_, str>, repetition: Repetition) -> SchemaElement<'_> {
    SchemaElement {
        repetition_type: Some(repetition),
        name,
        ..SchemaElement::default()
    }
}

fn schema(columns: Columns<'_>) -> Result<Vec<SchemaElement<'_>>> {
    let mut root = element(Cow::Borrowed("schema"), Repetition::REQUIRED);
    root.num_children = Some(short(columns.len())?);
    let mut schema = vec![root];
    for column in columns.iter() {
        let repetition = if column.nullable {
            Repetition::OPTIONAL
        } else {
            Repetition::REQUIRED
        };
        let mut entry = element(column.name, repetition);
        if matches!(column.kind, Kind::List) {
            entry.num_children = Some(1);
            entry.converted_type = Some(ConvertedType::LIST);
            entry.logical_type = Some(LogicalType::List);
            schema.push(entry);
            let mut items = element(Cow::Borrowed("list"), Repetition::REPEATED);
            items.num_children = Some(1);
            schema.push(items);
            entry = element(Cow::Borrowed("element"), Repetition::OPTIONAL);
        }
        entry.type_ = Some(leaf(column.kind));
        let (legacy, logical) = match *column.kind {
            Kind::Text | Kind::Enum(_) | Kind::List => (ConvertedType::UTF8, LogicalType::String),
            Kind::Scaled { scale, .. } => {
                entry.scale = Some(i32::from(scale));
                entry.precision = Some(8);
                (
                    ConvertedType::DECIMAL,
                    LogicalType::Decimal {
                        scale: i32::from(scale),
                        precision: 8,
                    },
                )
            }
            Kind::Utc => (
                ConvertedType::TIMESTAMP_MILLIS,
                LogicalType::Timestamp {
                    adjusted_to_utc: true,
                    unit: TimeUnit::Millis,
                },
            ),
        };
        entry.converted_type = Some(legacy);
        entry.logical_type = Some(logical);
        schema.push(entry);
    }
    Ok(schema)
}
