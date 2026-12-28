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

use super::{
    Progress,
    operation::{Reading, reading},
};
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

/// The value of the unit variant `value` names in `table`: its name as a
/// string, or a one-member object holding `null` under its name.
#[must_use]
pub fn variant<T: Copy>(value: &Value, table: &[(impl AsRef<str>, T)]) -> Option<T> {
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
        .find(|(known, _)| known.as_ref() == name)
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
