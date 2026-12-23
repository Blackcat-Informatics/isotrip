// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage-level cells retain the exact coefficient and signed epoch count.

use super::{Code, Json, Meter, Quantity, Result};
use isotrip_gpd::{Bounds, Domain, Engine, Error as GpdError, Limits};
use purrdf_xsd::rfc3339;

/// Effective registered type. An outer nullable wrapper belongs to the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Unicode scalar sequence.
    Text,
    /// Exact text label from this declaration.
    Enum(Vec<String>),
    /// Inclusive coefficient interval after specialization.
    Scaled {
        /// Number of fractional decimal places.
        scale: u8,
        /// Smallest permitted coefficient.
        low: i32,
        /// Largest permitted coefficient.
        high: i32,
    },
    /// Whole UTC seconds, stored as milliseconds.
    Utc,
    /// Ordered list of nullable text.
    List,
}

/// Checked field binding. The schema order fixes its ordinal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// Exact storage field name.
    pub name: String,
    /// Property IRI of this cell.
    pub predicate: String,
    /// GMEOW distinction suffix for accounting.
    pub distinction: String,
    /// Whether null is admitted.
    pub nullable: bool,
    /// Effective non-null type.
    pub kind: Kind,
}

/// One cell in declaration order. A null and an empty list are distinct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Null cell in a nullable field.
    Null,
    /// Exact text or enum label.
    Text(String),
    /// Signed coefficient at the field's scale.
    Scaled(i32),
    /// Signed Unix milliseconds divisible by one thousand.
    Utc(i64),
    /// Ordered, potentially repeated, nullable values.
    List(Vec<Option<String>>),
}

/// One cell per field without record wrappers.
pub type Row = Vec<Cell>;
/// Rows in physical source order.
pub type Table = Vec<Row>;

fn atom(domain: Domain, meter: &mut Meter<'_>) -> Result<Kind> {
    let fail = || meter.schema("type outside registered subset");
    match domain {
        Domain::Text => Ok(Kind::Text),
        Domain::Enum(labels) => Ok(Kind::Enum(labels)),
        Domain::Scaled(scale, a, b) if scale <= 8 => {
            let low = a.to_string().parse::<i32>().map_err(|e| fail().caused(e))?;
            let high = b.to_string().parse::<i32>().map_err(|e| fail().caused(e))?;
            if low < -99_999_999 || high > 99_999_999 {
                return Err(fail());
            }
            meter.digits(&low.to_string())?;
            meter.digits(&high.to_string())?;
            Ok(Kind::Scaled { scale, low, high })
        }
        Domain::Utc => Ok(Kind::Utc),
        Domain::Sequence(item) if matches!(item.as_ref(), Domain::Nullable(inner) if **inner == Domain::Text) => {
            Ok(Kind::List)
        }
        _ => Err(fail()),
    }
}

pub(super) fn kind(value: &Json, meter: &mut Meter<'_>) -> Result<(Kind, bool)> {
    let mut budget = Limits {
        items: meter.used[Quantity::Values],
        bytes: meter.used[Quantity::Text],
    }
    .start(meter.stop);
    let mut engine = Engine::new(
        &mut budget,
        Bounds {
            digits: meter.limits[Quantity::Digits],
            depth: 64,
        },
    );
    let domain = engine.domain_from_json(value).map_err(|e| {
        let err = match e {
            GpdError::Limit(_) => meter.limit(Quantity::Digits),
            GpdError::Interrupted(isotrip_core::Interrupt::Cancelled) => {
                meter.error(Code::Cancel, "cancelled type")
            }
            _ => meter.schema("invalid type expression"),
        };
        err.caused(e)
    })?;
    if let Domain::Nullable(child) = domain {
        Ok((atom(*child, meter)?, true))
    } else {
        Ok((atom(domain, meter)?, false))
    }
}

pub(super) fn utc(text: &str) -> Option<i64> {
    if !isotrip_gpd::utc(text) {
        return None;
    }
    let (seconds, _) = rfc3339::parse(
        text,
        rfc3339::Separator::Rfc3339Abnf,
        rfc3339::LeapSecond::MonthEnd,
    )
    .ok()?;
    seconds.checked_mul(1000)
}

pub(super) fn timestamp(ms: i64) -> Option<String> {
    if ms % 1000 != 0 {
        return None;
    }
    rfc3339::format(ms / 1000, 0)
        .ok()
        .filter(|s| isotrip_gpd::utc(s))
}

pub(super) fn coefficient(text: &str, meter: &mut Meter<'_>, code: Code) -> Result<i32> {
    meter.digits(text)?;
    text.parse::<i32>()
        .ok()
        .filter(|n| n.to_string() == text)
        .ok_or_else(|| meter.error(code, "expected canonical coefficient"))
}

pub(super) fn decimal(n: i32, scale: u8) -> String {
    if scale == 0 {
        return format!("{n}.0");
    }
    let factor = 10_u32.pow(u32::from(scale));
    let sign = if n < 0 { "-" } else { "" };
    let magnitude = n.unsigned_abs();
    format!(
        "{sign}{}.{:0width$}",
        magnitude / factor,
        magnitude % factor,
        width = usize::from(scale)
    )
}

impl Field {
    pub(super) fn cell(&self, value: &Json, meter: &mut Meter<'_>, code: Code) -> Result<Cell> {
        let invalid = || meter.error(code, "invalid tree cell");
        let cell = match (value, &self.kind) {
            (Json::Null, _) => Cell::Null,
            (Json::String(s), Kind::Text | Kind::Enum(_)) => {
                meter.reserve(1, s.len())?;
                Cell::Text(s.clone())
            }
            (Json::String(s), Kind::Scaled { .. }) => Cell::Scaled(coefficient(s, meter, code)?),
            (Json::String(s), Kind::Utc) => Cell::Utc(utc(s).ok_or_else(invalid)?),
            (Json::Array(values), Kind::List) => {
                meter.reserve(values.len(), size_of::<Option<String>>())?;
                let mut items = Vec::new();
                for v in values {
                    meter.poll()?;
                    items.push(match v {
                        Json::Null => None,
                        Json::String(s) => {
                            meter.reserve(1, s.len())?;
                            Some(s.clone())
                        }
                        _ => return Err(meter.error(code, "expected text list item")),
                    });
                }
                Cell::List(items)
            }
            _ => return Err(invalid()),
        };
        self.check(&cell, meter, code)?;
        Ok(cell)
    }

    pub(super) fn check(&self, cell: &Cell, meter: &mut Meter<'_>, code: Code) -> Result<()> {
        let valid = match (cell, &self.kind) {
            (Cell::Null, _) => self.nullable,
            (Cell::Text(_), Kind::Text) | (Cell::List(_), Kind::List) => true,
            (Cell::Text(label), Kind::Enum(labels)) => {
                meter.add(Quantity::Work, labels.len())?;
                labels.contains(label)
            }
            (Cell::Scaled(n), Kind::Scaled { scale, low, high }) => {
                meter.digits(&n.to_string())?;
                meter.digits(&decimal(*n, *scale))?;
                (low..=high).contains(&n)
            }
            (Cell::Utc(ms), Kind::Utc) => {
                meter.digits(&ms.to_string())?;
                timestamp(*ms).is_some()
            }
            _ => false,
        };
        if valid {
            Ok(())
        } else {
            Err(meter.error(code, "cell outside declared domain"))
        }
    }
}

impl Field {
    /// Spell a cell for human-readable records. Nulls become empty strings.
    /// # Errors
    /// Reject incompatible physical types, precision over eight digits or invalid timestamps.
    pub fn display_cell(&self, cell: &Cell) -> std::result::Result<String, &'static str> {
        match (&self.kind, cell) {
            (_, Cell::Null) if self.nullable => Ok(String::new()),
            (Kind::Text | Kind::Enum(_), Cell::Text(s)) => Ok(s.clone()),
            (Kind::Utc, Cell::Utc(ms)) => timestamp(*ms).ok_or("invalid UTC timestamp"),
            (Kind::Scaled { scale, low, high }, Cell::Scaled(n))
                if *scale <= 8 && (low..=high).contains(&n) =>
            {
                Ok(decimal(*n, *scale))
            }
            (Kind::List, Cell::List(items)) => Ok(items
                .iter()
                .map(|s| s.as_deref().unwrap_or_default())
                .collect::<Vec<_>>()
                .join(", ")),
            _ => Err("incompatible cell"),
        }
    }
}
