// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The one kind of a type expression, and the types that have no kind of their own.

use super::{Cancellation, Code, Kind};
use isotrip_core::Interrupt;
use isotrip_gpd::{Bounds, Budget, Engine, Limits};
pub use isotrip_gpd::{Domain, Error as Refusal, Integer, Value};
use isotrip_value::{
    Decode, Describe, Description, Encode, ModelError, ModelPath, TextBounds, ValueReader,
    ValueWriter, conversion,
};
use std::sync::Arc;

/// A type expression that has no other kind. [`Kind::of`] is the one way to
/// build it, so a type never has two kinds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expression(Arc<Parts>);

#[derive(Debug, PartialEq, Eq)]
struct Parts {
    text: String,
    domain: Domain,
}

/// One value of a type expression, read from its native spelling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spelled {
    /// The canonical tree, which is the text of the cell.
    pub cell: String,
    /// The value.
    pub value: Value,
    /// Whether the cell spells back to the text that was read.
    pub exact: bool,
}

impl Expression {
    /// The expression in its one spelling, which is its identity.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.0.text
    }

    /// The type that the expression declares.
    #[must_use]
    pub fn domain(&self) -> &Domain {
        &self.0.domain
    }

    /// Read `text` as the cell text of one value of this type. The budget is
    /// charged for each visited value, each label that a search can compare
    /// and the heap that the check holds.
    /// # Errors
    /// Refuse a noncanonical text, a value outside the type, a number of more
    /// than `digits` digits, work beyond `budget` and cancellation.
    pub fn check(
        &self,
        text: &str,
        digits: usize,
        budget: &mut Budget<'_>,
    ) -> Result<Value, Refusal> {
        let bounds = Bounds {
            digits,
            ..Bounds::default()
        };
        Engine::new(budget, bounds)
            .holding()
            .read_text(self.domain(), text)
    }

    /// Read the native spelling of one value of this type. The budget is
    /// charged as [`Self::check`] states.
    /// # Errors
    /// Refuse a spelling outside the type, a number of more than `digits`
    /// digits, work beyond `budget` and cancellation.
    pub fn read_spelling(
        &self,
        text: &str,
        digits: usize,
        budget: &mut Budget<'_>,
    ) -> Result<Spelled, Refusal> {
        let bounds = Bounds {
            digits,
            ..Bounds::default()
        };
        let mut engine = Engine::new(budget, bounds).holding();
        let domain = self.domain();
        let value = engine.read_spelling(domain, text)?;
        Ok(Spelled {
            cell: engine.write_text(domain, &value)?,
            // A composite value has one spelling, which the engine compared.
            exact: domain.composite() || engine.write_spelling(domain, &value)? == text,
            value,
        })
    }

    /// Read a stored expression under the bounds of its reader. Each octet of
    /// the text begins at most one value and names at most one type, which
    /// bounds the work.
    fn read(text: &str, host: TextBounds<'_>) -> Result<Self, Code> {
        let limits = Limits {
            items: text.len().saturating_mul(4),
            bytes: text.len(),
        };
        let unstopped = Cancellation::default();
        let mut budget = limits.start(host.stop.unwrap_or(&unstopped));
        let bounds = Bounds {
            digits: host.digits,
            ..Bounds::default()
        };
        let domain = Engine::new(&mut budget, bounds)
            .embedded(text)
            .map_err(|refusal| match refusal {
                Refusal::Limit("numeric digits") => Code::Limit,
                Refusal::Interrupted(Interrupt::Cancelled) => Code::Cancel,
                _ => Code::Evidence,
            })?;
        match Kind::of(domain) {
            (Kind::Tree(expression), false) if expression.text() == text => Ok(expression),
            _ => Err(Code::Evidence),
        }
    }
}

impl Kind {
    /// The kind of a type, and whether the type admits null. A type has a kind
    /// of its own where a cell holds its values without a tree, and has
    /// [`Self::Tree`] otherwise.
    #[must_use]
    pub fn of(domain: Domain) -> (Self, bool) {
        let kind = match domain {
            Domain::Nullable(inner) => return (Self::of(*inner).0, true),
            Domain::Text => Self::Text,
            Domain::Enum(labels) => Self::Enum(labels),
            Domain::Utc => Self::Utc,
            Domain::Instant => Self::Instant,
            Domain::Sequence(ref item) if matches!(item.as_ref(), Domain::Nullable(inner) if **inner == Domain::Text) => {
                Self::List
            }
            other => Self::scaled(&other).unwrap_or_else(|| {
                Self::Tree(Expression(Arc::new(Parts {
                    text: other.expression(),
                    domain: other,
                })))
            }),
        };
        (kind, false)
    }

    /// The compact kind of a scaled type whose power of ten and bounds fit a
    /// signed 32-bit coefficient.
    fn scaled(domain: &Domain) -> Option<Self> {
        let Domain::Scaled(scale, low, high) = domain else {
            return None;
        };
        10_u32.checked_pow((*scale).into())?;
        let bound = |n: &Integer| i32::try_from(n.as_i128()?).ok();
        Some(Self::Scaled {
            scale: *scale,
            low: bound(low)?,
            high: bound(high)?,
        })
    }
}

impl Describe for Expression {
    fn describe() -> Description {
        String::describe()
    }
}

impl Encode for Expression {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        self.text().encode(path, writer)
    }
}

impl<'de> Decode<'de> for Expression {
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let text = String::decode(path, reader)?;
        Self::read(&text, reader.bounds()).map_err(|code| {
            conversion(
                path,
                "a canonical type expression without a kind of its own",
                code,
            )
        })
    }
}
