// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Self-contained Parquet with uncompressed PLAIN data pages, RLE levels
//! and one primitive leaf per declared field.

mod levels;
mod reader;
mod writer;

pub(super) use reader::{infer, read};
pub(super) use writer::write;

use crate::{Column, Columns, Kind, Result, short};
use parquet_format_safe::{
    ConvertedType as Legacy, DecimalType, FieldRepetitionType as Repetition, ListType,
    LogicalType as Logical, MilliSeconds, SchemaElement, StringType, TimeUnit, TimestampType, Type,
};

fn leaf(kind: &Kind) -> Type {
    match kind {
        Kind::Text | Kind::Enum(_) | Kind::List => Type::BYTE_ARRAY,
        Kind::Utc => Type::INT64,
        Kind::Scaled { .. } => Type::INT32,
    }
}

fn path(column: &Column<'_>) -> Vec<String> {
    let mut names = vec![column.name.to_string()];
    if matches!(column.kind, Kind::List) {
        names.extend(["list".to_owned(), "element".to_owned()]);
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

fn element(name: String, repetition: Repetition) -> SchemaElement {
    SchemaElement::new(
        None, None, repetition, name, None, None, None, None, None, None,
    )
}

fn schema(columns: Columns<'_>) -> Result<Vec<SchemaElement>> {
    let mut root = element("schema".to_owned(), Repetition::REQUIRED);
    root.num_children = Some(short(columns.len())?);
    let mut schema = vec![root];
    for column in columns.iter() {
        let repetition = if column.nullable {
            Repetition::OPTIONAL
        } else {
            Repetition::REQUIRED
        };
        let mut entry = element(column.name.into_owned(), repetition);
        if matches!(column.kind, Kind::List) {
            entry.num_children = Some(1);
            entry.converted_type = Some(Legacy::LIST);
            entry.logical_type = Some(Logical::LIST(ListType::new()));
            schema.push(entry);
            let mut items = element("list".to_owned(), Repetition::REPEATED);
            items.num_children = Some(1);
            schema.push(items);
            entry = element("element".to_owned(), Repetition::OPTIONAL);
        }
        entry.type_ = Some(leaf(column.kind));
        let (legacy, logical) = match *column.kind {
            Kind::Text | Kind::Enum(_) | Kind::List => {
                (Legacy::UTF8, Logical::STRING(StringType::new()))
            }
            Kind::Scaled { scale, .. } => {
                entry.scale = Some(i32::from(scale));
                entry.precision = Some(8);
                (
                    Legacy::DECIMAL,
                    Logical::DECIMAL(DecimalType::new(i32::from(scale), 8)),
                )
            }
            Kind::Utc => (
                Legacy::TIMESTAMP_MILLIS,
                Logical::TIMESTAMP(TimestampType::new(
                    true,
                    TimeUnit::MILLIS(MilliSeconds::new()),
                )),
            ),
        };
        entry.converted_type = Some(legacy);
        entry.logical_type = Some(logical);
        schema.push(entry);
    }
    Ok(schema)
}
