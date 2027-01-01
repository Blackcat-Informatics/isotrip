// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage-level cells retain the exact coefficient and signed epoch count.

use super::{Cancellation, Code, Json, Meter, Quantity, Result, limits::digit_count};
use isotrip_core::Interrupt;
use isotrip_format::{Integer, Value};
use isotrip_gpd::{Bounds, Domain, Engine, Error as Refusal, Limits, instant, utc};
use purrdf_xsd::rfc3339;
use std::{
    fmt::{NumBuffer, Write as _},
    ops::RangeInclusive,
    str::FromStr,
    sync::OnceLock,
    time::Duration,
};

use super::{Cell, Kind};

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

/// Run the value engine on what is left of the `Work`, `Scratch` and `Digits`
/// ceilings while `live` scratch bytes stay in use. Charge its work, and return
/// the scratch bytes that it held beside its result. A refused value has `code`.
pub(super) fn run_beside<T>(
    meter: &mut Meter<'_>,
    live: usize,
    code: Code,
    work: impl FnOnce(&mut Engine<'_, '_>) -> std::result::Result<T, Refusal>,
) -> Result<(T, usize)> {
    let limits = Limits {
        items: meter.limits[Quantity::Work] - meter.used[Quantity::Work],
        bytes: meter.limits[Quantity::Scratch].saturating_sub(live),
    };
    let mut budget = limits.start(meter.stop);
    let bounds = Bounds {
        digits: meter.limits[Quantity::Digits],
        ..Bounds::default()
    };
    let result = work(&mut Engine::new(&mut budget, bounds).holding());
    let left = budget.remaining();
    let held = limits.bytes - left.bytes;
    meter.add(Quantity::Work, limits.items - left.items)?;
    meter.touch(live + held)?;
    let value = result.map_err(|e| {
        let error = match e {
            Refusal::Limit("numeric digits") => meter.limit(Quantity::Digits),
            Refusal::Interrupted(Interrupt::Items) => meter.limit(Quantity::Work),
            Refusal::Limit(_) | Refusal::Interrupted(Interrupt::Bytes) => {
                meter.limit(Quantity::Scratch)
            }
            Refusal::Interrupted(Interrupt::Cancelled) => {
                meter.error(Code::Cancel, "cancelled value")
            }
            _ => meter.error(code, "invalid value tree"),
        };
        error.caused(e)
    })?;
    Ok((value, held))
}

/// Run the value engine beside the scratch bytes that the meter keeps. The
/// caller reserves what it keeps of the result.
pub(super) fn run<T>(
    meter: &mut Meter<'_>,
    code: Code,
    work: impl FnOnce(&mut Engine<'_, '_>) -> std::result::Result<T, Refusal>,
) -> Result<T> {
    let live = meter.used[Quantity::Scratch];
    run_beside(meter, live, code, work).map(|(value, _)| value)
}

/// Convert between the two texts of a value that is already in memory. Its
/// length bounds the visits, and `digits` bounds the cost of each number.
fn respell(
    digits: usize,
    stop: &Cancellation,
    run: impl FnOnce(&mut Engine<'_, '_>) -> std::result::Result<String, Refusal>,
) -> std::result::Result<String, &'static str> {
    let mut budget = Limits {
        items: usize::MAX,
        bytes: usize::MAX,
    }
    .start(stop);
    let bounds = Bounds {
        digits,
        ..Bounds::default()
    };
    run(&mut Engine::new(&mut budget, bounds)).map_err(|refusal| match refusal {
        Refusal::Limit("numeric digits") => "a number of more digits than the ceiling",
        Refusal::Interrupted(Interrupt::Cancelled) => "cancelled",
        _ => "a value outside the declared type",
    })
}

/// Record the digits of each number, and count the values inside `value`.
fn inside(value: &Value, meter: &mut Meter<'_>) -> Result<usize> {
    let mut count = 0_usize;
    let mut enter = |child: &Value| -> Result<()> {
        meter.poll()?;
        count = count
            .saturating_add(1)
            .saturating_add(inside(child, meter)?);
        Ok(())
    };
    match value {
        Value::Sequence(items) => items.iter().try_for_each(enter)?,
        Value::Record(slots) => slots.iter().flatten().try_for_each(enter)?,
        Value::Choice(_, payload) => enter(payload)?,
        Value::Number(number) => {
            for part in [number.numerator(), number.denominator()] {
                let digits = usize::try_from(part.decimal_digits()).unwrap_or(usize::MAX);
                meter.peak(Quantity::Digits, digits)?;
            }
        }
        _ => (),
    }
    Ok(count)
}

/// The scale of a scaled type of any width.
pub(super) fn scale(kind: &Kind) -> Option<u8> {
    match kind {
        Kind::Scaled { scale, .. } => Some(*scale),
        Kind::Tree(expression) => match expression.domain() {
            Domain::Scaled(scale, ..) => Some(*scale),
            _ => None,
        },
        _ => None,
    }
}

/// The coefficient in a checked cell of a scaled type, or `None` for null.
pub(super) fn exact(cell: &Cell) -> Option<Integer> {
    match cell {
        Cell::Scaled(n) => Some(Integer::from_i128((*n).into())),
        Cell::Text(text) => text.parse().ok(),
        _ => None,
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
            depth: meter.limits[Quantity::Depth],
        },
    );
    let domain = engine.domain_from_json(value).map_err(|e| {
        let err = match e {
            Refusal::Limit(what) => meter.limit(if what == "declaration depth" {
                Quantity::Depth
            } else {
                Quantity::Digits
            }),
            Refusal::Interrupted(Interrupt::Cancelled) => {
                meter.error(Code::Cancel, "cancelled type")
            }
            _ => meter.schema("invalid type expression"),
        };
        err.caused(e)
    })?;
    let (kind, nullable) = Kind::of(domain);
    match &kind {
        Kind::Scaled { low, high, .. } => {
            meter.number(low.unsigned_abs().into())?;
            meter.number(high.unsigned_abs().into())?;
        }
        Kind::Tree(expression) => meter.reserve(1, expression.text().len())?,
        _ => (),
    }
    Ok((kind, nullable))
}

/// Read the one spelling that `kind` gives an instant, in Unix milliseconds.
pub(super) fn unix_millis(kind: &Kind, text: &str) -> Option<i64> {
    let spelled = match kind {
        Kind::Utc => utc(text),
        Kind::Instant => instant(text),
        _ => false,
    };
    if !spelled {
        return None;
    }
    let (seconds, nanos) = rfc3339::parse(
        text,
        rfc3339::Separator::Rfc3339Abnf,
        rfc3339::LeapSecond::MonthEnd,
    )
    .ok()?;
    seconds
        .checked_mul(1000)?
        .checked_add(Duration::from_nanos(nanos.into()).subsec_millis().into())
}

/// The first and last instants that [`unix_millis`] reads, in Unix milliseconds: the
/// four-digit years 0001 through 9999.
fn instants() -> Option<RangeInclusive<i64>> {
    static ENDS: OnceLock<Option<(i64, i64)>> = OnceLock::new();
    let ends = ENDS.get_or_init(|| {
        let end = |text| unix_millis(&Kind::Instant, text);
        end("0001-01-01T00:00:00.000Z").zip(end("9999-12-31T23:59:59.999Z"))
    });
    ends.map(|(first, last)| first..=last)
}

/// Whether `kind` has a spelling of the count that [`unix_millis`] reads back.
fn admits(kind: &Kind, ms: i64) -> bool {
    let resolved = match kind {
        Kind::Utc => ms % 1000 == 0,
        Kind::Instant => true,
        _ => false,
    };
    resolved && instants().is_some_and(|years| years.contains(&ms))
}

/// Spell the count as `kind` declares, or `None` where `kind` does not admit it.
pub(super) fn timestamp(kind: &Kind, ms: i64) -> Option<String> {
    if !admits(kind, ms) {
        return None;
    }
    let mut text = rfc3339::format(ms.div_euclid(1000), 0).ok()?;
    if *kind == Kind::Instant {
        text.pop();
        write!(text, ".{:03}Z", ms.rem_euclid(1000)).ok()?;
    }
    Some(text)
}

/// Whether text that parses as an integer has no plus sign, leading zero or
/// negative zero.
pub(super) fn canonical(text: &str) -> bool {
    matches!(
        text.as_bytes(),
        [b'0'] | [b'1'..=b'9', ..] | [b'-', b'1'..=b'9', ..]
    )
}

/// A canonical integer that `T` holds.
pub(super) fn coefficient<T: FromStr>(text: &str, meter: &mut Meter<'_>, code: Code) -> Result<T> {
    meter.digits(text)?;
    text.parse()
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
            (tree, Kind::Tree(expression)) => {
                let domain = expression.domain();
                let text = run(meter, code, |engine| {
                    let value = engine.read_tree(domain, tree)?;
                    engine.write_text(domain, &value)
                })?;
                meter.reserve(1, text.len())?;
                Cell::Text(text)
            }
            (Json::String(s), Kind::Text | Kind::Enum(_)) => {
                meter.reserve(1, s.len())?;
                Cell::Text(std::mem::take(s))
            }
            (Json::String(s), Kind::Scaled { .. }) => Cell::Scaled(coefficient(s, meter, code)?),
            (Json::String(s), Kind::Utc | Kind::Instant) => {
                Cell::Utc(unix_millis(&self.kind, s).ok_or_else(invalid)?)
            }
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

    /// Require a cell of the declared type, and count the values inside its tree.
    pub(super) fn check(&self, cell: &Cell, meter: &mut Meter<'_>, code: Code) -> Result<usize> {
        let valid = match (cell, &self.kind) {
            (Cell::Text(text), Kind::Tree(expression)) => {
                let value = run(meter, code, |engine| {
                    engine.read_text(expression.domain(), text)
                })?;
                return inside(&value, meter);
            }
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
            (Cell::Utc(ms), Kind::Utc | Kind::Instant) => {
                meter.number(ms.unsigned_abs())?;
                admits(&self.kind, *ms)
            }
            _ => false,
        };
        if valid {
            Ok(0)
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
    /// RFC 3339 instant. An instant has exactly three fractional digits. A
    /// field of scale 0 also takes the one zero digit that [`Self::display_cell`] writes. A list is not a single spelling. The result lies in
    /// the declared domain. Compare [`Self::display_cell`] with `text` to
    /// find a spelling that the cell does not keep.
    /// A type of [`Kind::Tree`] takes the native spelling of an atom, such as
    /// `true` or `1/3`, and the canonical tree of any other value.
    ///
    /// # Errors
    /// Refuses a list field, a spelling outside the field's type and a value
    /// outside its declared interval or labels. In a type of [`Kind::Tree`] it
    /// refuses a number of more than `digits` digits, and it stops on request.
    pub fn parse_cell(
        &self,
        text: &str,
        digits: usize,
        stop: &Cancellation,
    ) -> std::result::Result<Cell, &'static str> {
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
            Kind::Utc => Cell::Utc(
                unix_millis(&self.kind, text).ok_or("expected a whole-second UTC instant")?,
            ),
            Kind::Instant => Cell::Utc(
                unix_millis(&self.kind, text)
                    .ok_or("expected a UTC instant with three fractional digits")?,
            ),
            Kind::List => return Err("a list needs one spelling for each element"),
            Kind::Tree(expression) => {
                let domain = expression.domain();
                let tree = respell(digits, stop, |engine| {
                    let value = engine.read_spelling(domain, text)?;
                    engine.write_text(domain, &value)
                });
                Cell::Text(tree?)
            }
        };
        Ok(cell)
    }

    /// Spell a cell for human-readable records. Nulls become empty strings.
    /// # Errors
    /// Reject incompatible physical types, coefficients outside the field's interval or
    /// invalid timestamps. In a type of [`Kind::Tree`] reject a number of more
    /// than `digits` digits, and stop on request.
    pub fn display_cell(
        &self,
        cell: &Cell,
        digits: usize,
        stop: &Cancellation,
    ) -> std::result::Result<String, &'static str> {
        display(&self.kind, self.nullable, cell, digits, stop)
    }
}

/// Render a structural cell for the readable record projection.
/// # Errors
/// Refuse mismatched types and values outside the supported range. In a type of
/// [`Kind::Tree`] refuse a number of more than `digits` digits, and stop on request.
pub fn display_column(
    column: &isotrip_format::Column,
    cell: &Cell,
    time: isotrip_format::TimeDisplay,
    digits: usize,
    stop: &Cancellation,
) -> std::result::Result<String, &'static str> {
    if let (Kind::Utc | Kind::Instant, Cell::Utc(ms)) = (&column.kind, cell)
        && time == isotrip_format::TimeDisplay::Milliseconds
    {
        return Ok(ms.to_string());
    }
    if let (Kind::Utc, Cell::Utc(ms)) = (&column.kind, cell) {
        let fraction = Duration::from_millis(ms.rem_euclid(1000).cast_unsigned());
        return rfc3339::format(ms.div_euclid(1000), fraction.subsec_nanos())
            .map_err(|_error| "invalid UTC timestamp");
    }
    display(&column.kind, column.nullable, cell, digits, stop)
}

fn display(
    kind: &Kind,
    nullable: bool,
    cell: &Cell,
    digits: usize,
    stop: &Cancellation,
) -> std::result::Result<String, &'static str> {
    match (kind, cell) {
        (_, Cell::Null) if nullable => Ok(String::new()),
        (Kind::Text | Kind::Enum(_), Cell::Text(s)) => Ok(s.clone()),
        (Kind::Tree(expression), Cell::Text(text)) => {
            let domain = expression.domain();
            respell(digits, stop, |engine| {
                let value = engine.read_text(domain, text)?;
                engine.write_spelling(domain, &value)
            })
        }
        (Kind::Utc | Kind::Instant, Cell::Utc(ms)) => {
            timestamp(kind, *ms).ok_or("invalid UTC timestamp")
        }
        (Kind::Scaled { scale, low, high }, Cell::Scaled(n))
            if 10_u32.checked_pow(u32::from(*scale)).is_some() && (low..=high).contains(&n) =>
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
