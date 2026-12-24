// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The JSON command boundary: bounded reading and closed decoding.
//!
//! [`read`] admits a number when a `binary64` reader without round-trip
//! parsing holds it: an integer stays as written when it fits `u64`, or
//! `i64` when negative, and every other number takes the shortest spelling
//! of the `binary64` that reader computes. A magnitude that overflows that
//! computation is refused. [`variant`] accepts a unit variant as its name or
//! as a one-member object whose value is `null`. [`Fields`] takes the members
//! of an object by name and refuses whatever is left.

use super::Progress;
use isotrip_core::Cancellation;
use purrdf_lex::json::{self, Number, Object, Value, record};

/// Why a document was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A depth, value-count, string-length or storage bound.
    Limit,
    /// Cancellation was requested before the document was complete.
    Cancelled,
    /// The text is not one JSON document, or a number is out of range.
    Invalid,
}

fn refusal(error: &json::Error) -> Refusal {
    match error.kind() {
        json::ErrorKind::Interrupted => Refusal::Cancelled,
        json::ErrorKind::Depth { .. }
        | json::ErrorKind::Values { .. }
        | json::ErrorKind::StringBytes { .. }
        | json::ErrorKind::Storage(_) => Refusal::Limit,
        _ => Refusal::Invalid,
    }
}

/// Read one complete document under `limits` and admit its numbers.
///
/// # Errors
///
/// Returns [`Refusal::Limit`] at a bound of `limits`, [`Refusal::Cancelled`]
/// when `stop` is requested during or at the end of the read, and
/// [`Refusal::Invalid`] for a grammar error or an out-of-range number.
pub fn read(text: &str, limits: json::Limits, stop: &Cancellation) -> Result<Value, Refusal> {
    let mut progress = Progress(stop);
    let mut reader = json::Reader::new_observed(text, limits, &mut progress);
    let mut value = reader
        .read_value()
        .and_then(|value| reader.finish().map(|()| value))
        .map_err(|error| refusal(&error))?;
    if stop.requested() {
        return Err(Refusal::Cancelled);
    }
    if admit(&mut value) {
        Ok(value)
    } else {
        Err(Refusal::Invalid)
    }
}

/// Check one complete document under `limits` without building it.
/// The verdict on grammar and bounds is that of [`read`]; numbers are not
/// admitted.
///
/// # Errors
///
/// Returns the refusals of [`read`], except an out-of-range number.
pub fn check(text: &str, limits: json::Limits, stop: &Cancellation) -> Result<(), Refusal> {
    let mut progress = Progress(stop);
    let mut reader = json::Reader::new_observed(text, limits, &mut progress);
    reader
        .check_value()
        .and_then(|_span| reader.finish())
        .map_err(|error| refusal(&error))?;
    if stop.requested() {
        Err(Refusal::Cancelled)
    } else {
        Ok(())
    }
}

/// Give every number in `value` its admitted spelling. Returns `false`,
/// leaving the tree partly rewritten, when a number is out of range.
pub fn admit(value: &mut Value) -> bool {
    match value {
        Value::Number(number) => match reading(number.lexeme()) {
            Reading::Kept => true,
            Reading::Float(float) => match Number::from_f64(float) {
                Some(spelled) => {
                    *number = spelled;
                    true
                }
                None => false,
            },
            Reading::Overflow => false,
        },
        Value::Array(items) => items.iter_mut().all(admit),
        Value::Object(object) => object.values_mut().all(admit),
        _ => true,
    }
}

/// The next decimal place of `significand`, or `None` past `u64`.
fn place(significand: u64, digit: u8) -> Option<u64> {
    significand
        .checked_mul(10)?
        .checked_add(u64::from(digit - b'0'))
}

/// What a number lexeme reads as.
enum Reading {
    /// An integer kept as written.
    Kept,
    /// Any other number, as a finite `binary64`.
    Float(f64),
    /// A magnitude past the `binary64` range.
    Overflow,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "The admitted value rounds the truncated significand to binary64."
)]
fn reading(lexeme: &str) -> Reading {
    let (positive, unsigned) = lexeme
        .strip_prefix('-')
        .map_or((true, lexeme), |rest| (false, rest));
    let mut bytes = unsigned.bytes().peekable();
    let (mut significand, mut exponent, mut integer) = (0_u64, 0_i32, true);
    while let Some(digit) = bytes.next_if(u8::is_ascii_digit) {
        if let Some(next) = place(significand, digit).filter(|_| integer) {
            significand = next;
        } else {
            integer = false;
            exponent = exponent.saturating_add(1);
        }
    }
    if bytes.next_if_eq(&b'.').is_some() {
        integer = false;
        let mut kept = true;
        while let Some(digit) = bytes.next_if(u8::is_ascii_digit) {
            if let Some(next) = place(significand, digit).filter(|_| kept) {
                significand = next;
                exponent = exponent.saturating_sub(1);
            } else {
                kept = false;
            }
        }
    }
    let sign = |magnitude: f64| if positive { magnitude } else { -magnitude };
    if bytes.next_if(|b| matches!(b, b'e' | b'E')).is_some() {
        let ascending = bytes.next_if(|b| matches!(b, b'+' | b'-')) != Some(b'-');
        let mut power = 0_i32;
        for digit in bytes {
            let Some(next) = power
                .checked_mul(10)
                .and_then(|p| p.checked_add(i32::from(digit - b'0')))
            else {
                return if significand == 0 || !ascending {
                    Reading::Float(sign(0.0))
                } else {
                    Reading::Overflow
                };
            };
            power = next;
        }
        exponent = if ascending {
            exponent.saturating_add(power)
        } else {
            exponent.saturating_sub(power)
        };
    } else if integer {
        return if positive || (1..=i64::MIN.unsigned_abs()).contains(&significand) {
            Reading::Kept
        } else {
            Reading::Float(sign(significand as f64))
        };
    }
    scaled(significand as f64, exponent).map_or(Reading::Overflow, |m| Reading::Float(sign(m)))
}

/// `10^power` correctly rounded, for `power` up to `f64::MAX_10_EXP`.
fn ten(power: u32) -> Option<f64> {
    let mut text = *b"1e000";
    for (slot, unit) in text[2..].iter_mut().zip([100, 10, 1]) {
        *slot = b'0' + u8::try_from(power / unit % 10).ok()?;
    }
    str::from_utf8(&text).ok()?.parse().ok()
}

/// Scale by `10^exponent` in table steps, refusing overflow to infinity.
fn scaled(mut float: f64, mut exponent: i32) -> Option<f64> {
    let table = f64::MAX_10_EXP.unsigned_abs();
    loop {
        let magnitude = exponent.unsigned_abs();
        if magnitude <= table {
            let power = ten(magnitude)?;
            if exponent < 0 {
                return Some(float / power);
            }
            float *= power;
            return float.is_finite().then_some(float);
        }
        if float == 0.0 {
            return Some(float);
        }
        if exponent >= 0 {
            return None;
        }
        float /= ten(table)?;
        exponent = exponent.saturating_add(f64::MAX_10_EXP);
    }
}

/// The value of the unit variant `value` names in `table`: its name as a
/// string, or a one-member object holding `null` under its name.
#[must_use]
pub fn variant<T: Copy>(value: &Value, table: &[(&str, T)]) -> Option<T> {
    let name = match value {
        Value::String(name) => name,
        Value::Object(object) => match object.members() {
            [(name, Value::Null)] => name,
            _ => return None,
        },
        _ => return None,
    };
    table
        .iter()
        .find(|(known, _)| known == name)
        .map(|&(_, variant)| variant)
}

/// The string `value` holds.
#[must_use]
pub fn string(value: Value) -> Option<String> {
    match record::into_owned(value) {
        record::Owned::String(text) => Some(text),
        _ => None,
    }
}

/// Each string of the array `value`.
#[must_use]
pub fn strings(value: Value) -> Option<Vec<String>> {
    items(value, string)
}

/// Each item of the array `value`, read by `read`.
#[must_use]
pub fn items<T>(value: Value, read: impl FnMut(Value) -> Option<T>) -> Option<Vec<T>> {
    match record::into_owned(value) {
        record::Owned::Array(items) => items.into_iter().map(read).collect(),
        _ => None,
    }
}

/// The items of an array of exactly `N` values.
#[must_use]
pub fn tuple<const N: usize>(value: Value) -> Option<[Value; N]> {
    match record::into_owned(value) {
        record::Owned::Array(items) => items.try_into().ok(),
        _ => None,
    }
}

/// Each member of the object `value` in document order, its value read by
/// `read`.
#[must_use]
pub fn members<T>(
    value: Value,
    mut read: impl FnMut(Value) -> Option<T>,
) -> Option<Vec<(String, T)>> {
    let Fields(object) = Fields::of(value)?;
    object
        .into_members()
        .into_iter()
        .map(|(name, member)| Some((name, read(member)?)))
        .collect()
}

/// The members of one object, each taken once by name.
#[derive(Debug)]
pub struct Fields(Object);

impl Fields {
    /// The members of the object `value`.
    #[must_use]
    pub fn of(value: Value) -> Option<Self> {
        match record::into_owned(value) {
            record::Owned::Object(object) => Some(Self(object)),
            _ => None,
        }
    }

    /// Take the member `name`, which must be present, and read it.
    pub fn required<T>(&mut self, name: &str, read: impl FnOnce(Value) -> Option<T>) -> Option<T> {
        self.0.remove(name).and_then(read)
    }

    /// Take the member `name`. An absent member or `null` is `Some(None)`.
    pub fn optional<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(Value) -> Option<T>,
    ) -> Option<Option<T>> {
        match self.0.remove(name) {
            Some(value) if !value.is_null() => read(value).map(Some),
            _ => Some(None),
        }
    }

    /// Take the member `name`. An absent member is the default; a present
    /// one, `null` included, is read.
    pub fn defaulted<T: Default>(
        &mut self,
        name: &str,
        read: impl FnOnce(Value) -> Option<T>,
    ) -> Option<T> {
        self.0.remove(name).map_or_else(|| Some(T::default()), read)
    }

    /// `Some` when every member was taken.
    #[must_use]
    pub fn close(self) -> Option<()> {
        self.0.is_empty().then_some(())
    }
}
