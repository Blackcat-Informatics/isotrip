// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Self-contained Parquet with uncompressed PLAIN data pages, RLE levels
//! and one primitive leaf per column.

pub(crate) mod format;
mod levels;
mod reader;
mod thrift;
mod writer;

pub use format::Union;
#[cfg(test)]
pub(crate) use reader::FOOTER_SHARE;
pub(crate) use reader::{read, rows};
pub use thrift::{Kind as RefusalKind, Refusal};
pub(crate) use writer::write;

use super::{Column, Columns, Epoch, Error, Feature, Kind, Result, ensure, short};
use format::{ConvertedType, LogicalType, Repetition, SchemaElement, TimeUnit, Type};

use std::borrow::Cow;

/// An annotation of a column that the reader does not know: a member of a
/// union that release 2.10.0 of the format does not name, as a later release
/// adds. The refusal carries it.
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

/// Admitted physical choices, lent by the caller for one traversal.
#[derive(Clone, Copy)]
pub(crate) struct Layout<'a> {
    pub(crate) root: &'a str,
    pub(crate) repeated: &'a str,
    pub(crate) element: &'a str,
    pub(crate) precision: u8,
    pub(crate) decimal: Coefficient,
    pub(crate) epoch: Epoch,
    pub(crate) adjusted_to_utc: bool,
    pub(crate) annotate: bool,
    pub(crate) version: u8,
    pub(crate) origin: usize,
    pub(crate) chunk_size: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Coefficient {
    I32,
    I64,
}

/// A protected footer must have a possible nonempty extent before its
/// protection can be reported as a feature.
pub(crate) fn protected(inner: &[u8]) -> Result<()> {
    let trailer = inner
        .last_chunk::<4>()
        .ok_or(Error::Invalid("missing footer length"))?;
    let length = u32::from_le_bytes(*trailer) as usize;
    ensure(
        length > 0 && length <= inner.len() - 4,
        "protected footer extent",
    )?;
    Err(Error::Unsupported(Feature::Protected, "protected footer"))
}

fn leaf(kind: Kind, pages: Layout<'_>) -> Type {
    match kind {
        Kind::Text | Kind::List => Type::BYTE_ARRAY,
        Kind::Utc => Type::INT64,
        Kind::Scaled { .. } if pages.decimal == Coefficient::I64 => Type::INT64,
        Kind::Scaled { .. } => Type::INT32,
    }
}

fn path<'a>(column: &Column<'a>, pages: Layout<'a>) -> Vec<Cow<'a, str>> {
    let mut names = vec![column.name.clone()];
    if matches!(column.kind, Kind::List) {
        names.extend([Cow::Borrowed(pages.repeated), Cow::Borrowed(pages.element)]);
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

/// These names identify a required tuple even in a group with one member.
fn tuple_group(parent: &str, repeated: &str) -> bool {
    repeated == "array" || repeated.strip_suffix("_tuple") == Some(parent)
}

fn schema<'a>(columns: &'a impl Columns, pages: Layout<'a>) -> Result<Vec<SchemaElement<'a>>> {
    let precision = pages.precision;
    let mut root = element(Cow::Borrowed(pages.root), Repetition::REQUIRED);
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
            if tuple_group(&entry.name, pages.repeated) {
                return Err(Error::Unsupported(Feature::ListChild, "group list element"));
            }
            entry.num_children = Some(1);
            entry.converted_type = Some(ConvertedType::LIST);
            entry.logical_type = Some(LogicalType::List);
            schema.push(entry);
            let mut items = element(Cow::Borrowed(pages.repeated), Repetition::REPEATED);
            items.num_children = Some(1);
            schema.push(items);
            entry = element(Cow::Borrowed(pages.element), Repetition::OPTIONAL);
        }
        entry.type_ = Some(leaf(column.kind, pages));
        let (legacy, logical) = match column.kind {
            Kind::Text | Kind::List => (ConvertedType::UTF8, LogicalType::String),
            Kind::Scaled { scale, .. } => {
                entry.scale = Some(i32::from(scale));
                entry.precision = Some(i32::from(precision));
                (
                    ConvertedType::DECIMAL,
                    LogicalType::Decimal {
                        scale: i32::from(scale),
                        precision: i32::from(precision),
                    },
                )
            }
            Kind::Utc => {
                let (legacy, unit) = match pages.epoch {
                    Epoch::Milliseconds => (ConvertedType::TIMESTAMP_MILLIS, TimeUnit::Millis),
                    Epoch::Microseconds => (ConvertedType::TIMESTAMP_MICROS, TimeUnit::Micros),
                };
                (
                    legacy,
                    LogicalType::Timestamp {
                        adjusted_to_utc: pages.adjusted_to_utc,
                        unit,
                    },
                )
            }
        };
        entry.converted_type = Some(legacy);
        entry.logical_type = Some(logical);
        schema.push(entry);
    }
    Ok(schema)
}
