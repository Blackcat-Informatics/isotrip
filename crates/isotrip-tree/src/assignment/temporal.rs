// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::borrow::Cow;
use std::str::FromStr;

use purrdf_lex::allocation::{Admission, Memory, Resident, StorageError};

use super::{Error, Location, Scalar, parse};
use isotrip_value::{
    Decode, Describe, Description, Encode, Event, ModelError, ModelPath, ReadHint,
    Scalar as EventScalar, Shape, TemporalKind, ValueReader, ValueWriter,
};

pub(super) fn normalize(
    raw: &str,
    kind: TemporalKind,
    memory: &mut Memory<'_, impl Admission>,
) -> Result<Option<String>, StorageError> {
    let (parsed, text) = match parse::temporal(raw, memory)? {
        Some(Scalar::OffsetDateTime(text)) => (TemporalKind::OffsetDateTime, text),
        Some(Scalar::LocalDateTime(text)) => (TemporalKind::LocalDateTime, text),
        Some(Scalar::LocalDate(text)) => (TemporalKind::LocalDate, text),
        Some(Scalar::LocalTime(text)) => (TemporalKind::LocalTime, text),
        _ => return Ok(None),
    };
    if parsed == kind {
        Ok(Some(text))
    } else {
        memory.release_string(text)?;
        Ok(None)
    }
}

const fn expected(kind: TemporalKind) -> &'static str {
    match kind {
        TemporalKind::OffsetDateTime => "table offset date-time",
        TemporalKind::LocalDateTime => "table local date-time",
        TemporalKind::LocalDate => "table local date",
        TemporalKind::LocalTime => "table local time",
        _ => "supported temporal value",
    }
}

macro_rules! temporal {
    ($name:ident, $description:literal) => {
        #[doc = $description]
        #[derive(Clone, Debug, Eq, PartialEq)]
        pub struct $name(String);

        impl $name {
            /// Validated spelling, including all fractional digits and any
            /// offset. Omitted seconds are normalized to zero.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl FromStr for $name {
            type Err = Error;

            fn from_str(text: &str) -> Result<Self, Error> {
                normalize(text, TemporalKind::$name, &mut Memory::new(&mut Resident))?
                    .map(Self)
                    .ok_or(Error::Syntax {
                        location: Location {
                            byte: 0,
                            line: 1,
                            column: 1,
                        },
                        expected: expected(TemporalKind::$name),
                    })
            }
        }

        impl Describe for $name {
            fn describe() -> Description {
                Description {
                    name: None,
                    shape: Shape::Temporal(TemporalKind::$name),
                }
            }
        }

        impl Encode for $name {
            fn encode(
                &self,
                path: &ModelPath<'_>,
                writer: &mut dyn ValueWriter,
            ) -> Result<(), ModelError> {
                writer.write(
                    path,
                    Event::Scalar(EventScalar::Temporal {
                        kind: TemporalKind::$name,
                        text: Cow::Borrowed(&self.0),
                    }),
                )
            }
        }

        impl<'de> Decode<'de> for $name {
            fn decode(
                path: &ModelPath<'_>,
                reader: &mut dyn ValueReader<'de>,
            ) -> Result<Self, ModelError> {
                let Some(Event::Scalar(EventScalar::Temporal {
                    kind: TemporalKind::$name,
                    text,
                })) = reader.read(path, ReadHint::Value(Self::describe().shape))?
                else {
                    return Err(ModelError::mismatch(path, expected(TemporalKind::$name)));
                };
                text.parse().map_err(|cause| {
                    ModelError::malformed(path, expected(TemporalKind::$name), cause)
                })
            }
        }
    };
}

temporal!(
    OffsetDateTime,
    "A table date and time with an explicit UTC offset."
);
temporal!(LocalDateTime, "A table date and time without an offset.");
temporal!(LocalDate, "A table calendar date without a time or offset.");
temporal!(LocalTime, "A table clock time without a date or offset.");
