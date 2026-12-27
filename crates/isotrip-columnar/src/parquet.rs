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
pub(super) use reader::read;
pub use thrift::{Kind as RefusalKind, Refusal};
pub(super) use writer::write;

use crate::{Column, Columns, Kind, Result, short};
use format::{ConvertedType, LogicalType, Repetition, SchemaElement, TimeUnit, Type};
use isotrip_format::{Epoch, Leaf, Width};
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

fn leaf(kind: &Kind, pages: &isotrip_format::PageLayout) -> Type {
    let tag = match kind {
        Kind::Text | Kind::Enum(_) | Kind::List => pages.text,
        Kind::Utc => pages.instant,
        Kind::Scaled { .. } => pages.decimal,
    };
    match tag {
        Leaf::ByteArray => Type::BYTE_ARRAY,
        Leaf::I32 => Type::INT32,
        Leaf::I64 => Type::INT64,
    }
}

fn coefficient_width(pages: &isotrip_format::PageLayout) -> Result<Width> {
    match pages.decimal {
        Leaf::I32 => Ok(Width::I32),
        Leaf::I64 => Ok(Width::I64),
        Leaf::ByteArray => Err(crate::Error::Contract(isotrip_format::Code::Schema)),
    }
}

fn path<'a>(column: &Column<'a>, meter: &crate::Meter<'a>) -> Result<Vec<Cow<'a, str>>> {
    let mut names = vec![column.name.clone()];
    if matches!(column.kind, Kind::List) {
        names.extend([
            Cow::Borrowed(meter.pages()?.repeated.as_str()),
            Cow::Borrowed(meter.plan.binding().element.as_str()),
        ]);
    }
    Ok(names)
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

fn schema<'a>(columns: Columns<'a>, meter: &crate::Meter<'a>) -> Result<Vec<SchemaElement<'a>>> {
    let pages = meter.pages()?;
    let precision = meter.plan.binding().precision;
    let mut root = element(Cow::Borrowed(&pages.root), Repetition::REQUIRED);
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
            if tuple_group(&entry.name, &pages.repeated) {
                return Err(
                    meter.unavailable(isotrip_format::Feature::ListChild, "group list element")
                );
            }
            entry.num_children = Some(1);
            entry.converted_type = Some(ConvertedType::LIST);
            entry.logical_type = Some(LogicalType::List);
            schema.push(entry);
            let mut items = element(Cow::Borrowed(&pages.repeated), Repetition::REPEATED);
            items.num_children = Some(1);
            schema.push(items);
            entry = element(
                Cow::Borrowed(&meter.plan.binding().element),
                Repetition::OPTIONAL,
            );
        }
        entry.type_ = Some(leaf(column.kind, pages));
        let (legacy, logical) = match *column.kind {
            Kind::Text | Kind::Enum(_) | Kind::List => (ConvertedType::UTF8, LogicalType::String),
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
                let (legacy, unit) = match meter.plan.binding().epoch {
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
