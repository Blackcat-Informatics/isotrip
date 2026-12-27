// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage-level cells retain the exact coefficient and signed epoch count.

use super::{Code, Json, Meter, Quantity, Result, limits::digit_count};
use isotrip_gpd::{Bounds, Domain, Engine, Error as GpdError, Limits};
use purrdf_xsd::rfc3339;
use std::{fmt::NumBuffer, ops::RangeInclusive, sync::OnceLock};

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
            meter.number(low.unsigned_abs().into())?;
            meter.number(high.unsigned_abs().into())?;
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

/// The first and last instants [`utc`] reads, in Unix milliseconds: the
/// four-digit years 0001 through 9999.
fn instants() -> Option<RangeInclusive<i64>> {
    static ENDS: OnceLock<Option<(i64, i64)>> = OnceLock::new();
    let ends = ENDS.get_or_init(|| utc("0001-01-01T00:00:00Z").zip(utc("9999-12-31T23:59:59Z")));
    ends.map(|(first, last)| first..=last)
}

/// Whether the count is a whole second that [`utc`] can read back.
fn whole_second(ms: i64) -> bool {
    ms % 1000 == 0 && instants().is_some_and(|range| range.contains(&ms))
}

pub(super) fn timestamp(ms: i64) -> Option<String> {
    if !whole_second(ms) {
        return None;
    }
    rfc3339::format(ms / 1000, 0).ok()
}

/// Whether text that parses as an integer has no plus sign, leading zero or
/// negative zero.
pub(super) fn canonical(text: &str) -> bool {
    matches!(
        text.as_bytes(),
        [b'0'] | [b'1'..=b'9', ..] | [b'-', b'1'..=b'9', ..]
    )
}

pub(super) fn coefficient(text: &str, meter: &mut Meter<'_>, code: Code) -> Result<i32> {
    meter.digits(text)?;
    text.parse::<i32>()
        .ok()
        .filter(|_| canonical(text))
        .ok_or_else(|| meter.error(code, "expected canonical coefficient"))
}

/// Append the canonical decimal, with at least one fractional digit.
pub(super) fn push_decimal(out: &mut String, n: i32, scale: u8) {
    let factor = 10_u32.pow(u32::from(scale));
    let magnitude = n.unsigned_abs();
    let mut buffer = NumBuffer::new();
    if n < 0 {
        out.push('-');
    }
    out.push_str((magnitude / factor).format_into(&mut buffer));
    out.push('.');
    let fraction = (magnitude % factor).format_into(&mut buffer);
    for _ in fraction.len()..usize::from(scale) {
        out.push('0');
    }
    out.push_str(fraction);
}

impl Field {
    /// Check one tree value and move its text into the cell.
    pub(super) fn cell(&self, value: &mut Json, meter: &mut Meter<'_>, code: Code) -> Result<Cell> {
        let invalid = || meter.error(code, "invalid tree cell");
        let cell = match (value, &self.kind) {
            (Json::Null, _) => Cell::Null,
            (Json::String(s), Kind::Text | Kind::Enum(_)) => {
                meter.reserve(1, s.len())?;
                Cell::Text(std::mem::take(s))
            }
            (Json::String(s), Kind::Scaled { .. }) => Cell::Scaled(coefficient(s, meter, code)?),
            (Json::String(s), Kind::Utc) => Cell::Utc(utc(s).ok_or_else(invalid)?),
            (Json::Array(values), Kind::List) => {
                meter.reserve(values.len(), size_of::<Option<String>>())?;
                let mut items = Vec::with_capacity(values.len());
                for v in values {
                    meter.poll()?;
                    items.push(match v {
                        Json::Null => None,
                        Json::String(s) => {
                            meter.reserve(1, s.len())?;
                            Some(std::mem::take(s))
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
                // The decimal spelling never has fewer digits than the coefficient.
                let whole = n.unsigned_abs() / 10_u32.pow(u32::from(*scale));
                meter.peak(
                    Quantity::Digits,
                    digit_count(whole.into()) + usize::from(*scale).max(1),
                )?;
                (low..=high).contains(&n)
            }
            (Cell::Utc(ms), Kind::Utc) => {
                meter.number(ms.unsigned_abs())?;
                whole_second(*ms)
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

/// The coefficient of a decimal spelling at `scale` fractional digits, or
/// `None` when the spelling is not a plain signed decimal, has more
/// fractional digits than the canonical spelling of [`push_decimal`], or
/// exceeds 32 bits. The canonical spelling keeps one fractional digit at
/// scale 0, which is a zero. The digits are read in place, and the
/// spelling is not copied.
fn decimal_coefficient(text: &str, scale: u8) -> Option<i32> {
    let body = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    let dotted = body.len() > whole.len();
    let fraction = if scale == 0 && fraction == "0" {
        ""
    } else if dotted && fraction.is_empty() {
        return None;
    } else {
        fraction
    };
    if whole.is_empty() || !digits(whole) || !digits(fraction) || fraction.len() > scale.into() {
        return None;
    }
    let padding = usize::from(scale) - fraction.len();
    let mut magnitude = 0_i64;
    for digit in whole
        .bytes()
        .chain(fraction.bytes())
        .map(|b| b - b'0')
        .chain(std::iter::repeat_n(0, padding))
    {
        magnitude = magnitude.checked_mul(10)?.checked_add(digit.into())?;
    }
    i32::try_from(if text.starts_with('-') {
        -magnitude
    } else {
        magnitude
    })
    .ok()
}

impl Field {
    /// Read the spelling of one value as a cell of this field. Text and enum
    /// labels are taken exactly, a scaled value is a plain signed decimal with
    /// at most the field's fractional digits, and a UTC value is a whole-second
    /// RFC 3339 instant. A field of scale 0 also takes the one zero digit
    /// that [`Self::display_cell`] writes. A list is not a single spelling. The result lies in
    /// the declared domain. Compare [`Self::display_cell`] with `text` to
    /// find a spelling that the cell does not keep.
    ///
    /// # Errors
    /// Refuses a list field, a spelling outside the field's type and a value
    /// outside its declared interval or labels.
    pub fn parse_cell(&self, text: &str) -> std::result::Result<Cell, &'static str> {
        let cell = match &self.kind {
            Kind::Text => Cell::Text(text.to_owned()),
            Kind::Enum(labels) if labels.iter().any(|label| label == text) => {
                Cell::Text(text.to_owned())
            }
            Kind::Enum(_) => return Err("label outside the enumeration"),
            Kind::Scaled { scale, low, high } => {
                let n = decimal_coefficient(text, *scale).ok_or("inexact or malformed decimal")?;
                if !(low..=high).contains(&&n) {
                    return Err("decimal outside the declared interval");
                }
                Cell::Scaled(n)
            }
            Kind::Utc => Cell::Utc(utc(text).ok_or("expected a whole-second UTC instant")?),
            Kind::List => return Err("a list needs one spelling for each element"),
        };
        Ok(cell)
    }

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
                let mut text = String::new();
                push_decimal(&mut text, *n, *scale);
                Ok(text)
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
