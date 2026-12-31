// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Preserve the logical evidence for either profile carrier.

use super::contract::Mapping;
use super::{Cancellation, Error, Projection, Result};
use isotrip_profile::{Cell, Field};
use isotrip_value::{
    Compound, Decode, Describe, Description, Encode, Event, ModelError, ModelPath, ReadHint,
    Scalar, Shape, ValueReader, ValueWriter, read_position,
};
use std::borrow::Cow;

/// The logical value of one cell. A coefficient and an instant are text.
pub(super) enum Written<'a> {
    Null,
    Text(Cow<'a, str>),
    List(Vec<Option<Cow<'a, str>>>),
}

/// The logical rows of a projection.
pub(super) type Rows<'a> = Vec<Vec<Written<'a>>>;

impl<'a> Written<'a> {
    /// The logical value of `cell`, with an instant as `field` spells it.
    pub(super) fn of(field: &Field, cell: &'a Cell) -> Result<Self> {
        Ok(match cell {
            Cell::Null => Self::Null,
            Cell::Text(text) => Self::Text(text.into()),
            Cell::Scaled(coefficient) => Self::Text(coefficient.to_string().into()),
            Cell::Utc(_) => {
                let text = field.display_cell(cell);
                Self::Text(text.map_err(|_bad| Error::Evidence)?.into())
            }
            Cell::List(items) => Self::List(
                items
                    .iter()
                    .map(|item| item.as_deref().map(Cow::Borrowed))
                    .collect(),
            ),
        })
    }
}

impl Describe for Written<'_> {
    fn describe() -> Description {
        Description {
            name: None,
            shape: Shape::Sequence(Option::<String>::describe),
        }
    }
}

impl Encode for Written<'_> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        match self {
            Self::Null => writer.write(path, Event::Scalar(Scalar::None)),
            Self::Text(text) => text.encode(path, writer),
            Self::List(items) => items.encode(path, writer),
        }
    }
}

impl<'de: 'a, 'a> Decode<'de> for Written<'a> {
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        match reader.read(path, ReadHint::Any)? {
            Some(Event::Scalar(Scalar::None | Scalar::Unit)) => Ok(Self::Null),
            Some(Event::Scalar(Scalar::Text(text))) => Ok(Self::Text(text)),
            Some(Event::Begin {
                kind: Compound::Sequence,
                ..
            }) => {
                let shape = Option::<Cow<'a, str>>::describe().shape;
                let (mut items, mut ended) = (Vec::new(), false);
                while let Some(item) = read_position(
                    &mut ended,
                    &path.index(items.len()),
                    reader,
                    shape,
                    Option::decode,
                )? {
                    items.push(item);
                }
                Ok(Self::List(items))
            }
            _ => Err(ModelError::mismatch(path, "text, a list or null")),
        }
    }
}

/// The logical rows of `view` through the definition that `map` holds.
pub(super) fn rows(map: &Mapping<'_>, view: &Projection, stop: &Cancellation) -> Result<Vec<u8>> {
    let rows = view.rows().iter().map(|row| {
        stop.check()?;
        view.fields()
            .iter()
            .zip(row)
            .map(|(field, cell)| Written::of(field, cell))
            .collect()
    });
    let rows: Rows<'_> = rows.collect::<Result<_>>()?;
    Ok(map.records.rows.encode(&rows, stop)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use isotrip_profile::Kind;

    /// The evidence of a row never drops the milliseconds of an instant.
    #[test]
    fn a_logical_instant_keeps_its_milliseconds_or_is_refused() {
        let field = |kind| Field {
            name: "at".into(),
            predicate: "urn:test:at".into(),
            distinction: "Contextual".into(),
            nullable: false,
            kind,
        };
        let cell = Cell::Utc(-1);
        assert!(matches!(
            Written::of(&field(Kind::Instant), &cell),
            Ok(Written::Text(text)) if text == "1969-12-31T23:59:59.999Z"
        ));
        assert!(matches!(
            Written::of(&field(Kind::Utc), &cell),
            Err(Error::Evidence)
        ));
    }
}
