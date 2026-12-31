// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The JSON command boundary: bounded reading and closed decoding.
//!
//! [`read`] takes a document through the definition that owns it. [`variant`]
//! accepts a unit variant as its name or
//! as a one-member object whose value is `null`. [`Fields`] takes the members
//! of an object by name and refuses whatever is left.

use super::Progress;
use isotrip_core::Cancellation;
use isotrip_tree::events::Binding;
use isotrip_value::{
    Compound, Decode, Event, ModelError, ModelPath, ReadHint, Scalar, ValueReader,
};
use purrdf_lex::json::{self, Number, Object, Value, record};

/// Why a document was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A depth, value-count, string-length or storage bound.
    Limit,
    /// Cancellation was requested before the document was complete.
    Cancelled,
    /// The text is not one JSON document.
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

/// Read one complete document through the definition that owns it. The value
/// keeps the order of the members.
///
/// # Errors
///
/// Returns the refusals of [`Binding::decode`].
pub fn read(
    binding: &Binding,
    bytes: &[u8],
    stop: &Cancellation,
) -> Result<Value, isotrip_tree::Error> {
    binding.decode::<Open>(bytes, stop).map(|Open(value)| value)
}

/// A document value whose members its definition does not name.
#[derive(Debug)]
pub struct Open(pub Value);

impl<'de> Decode<'de> for Open {
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let event = next(path, reader)?;
        open(event, path, reader).map(Self)
    }
}

fn next<'de>(
    path: &ModelPath<'_>,
    reader: &mut dyn ValueReader<'de>,
) -> Result<Event<'de>, ModelError> {
    reader
        .read(path, ReadHint::Any)?
        .ok_or_else(|| ModelError::mismatch(path, "a complete document value"))
}

/// The value that `event` begins.
fn open<'de>(
    event: Event<'de>,
    path: &ModelPath<'_>,
    reader: &mut dyn ValueReader<'de>,
) -> Result<Value, ModelError> {
    let mismatch = || ModelError::mismatch(path, "a document value");
    match event {
        Event::Scalar(scalar) => Ok(match scalar {
            Scalar::Unit => Value::Null,
            Scalar::Bool(flag) => flag.into(),
            Scalar::Text(text) => Value::String(text.into_owned()),
            Scalar::Signed(number) => Value::Number(number.into()),
            Scalar::Unsigned(number) => Value::Number(number.into()),
            Scalar::Float64(number) => {
                Value::Number(Number::from_f64(number).ok_or_else(mismatch)?)
            }
            _ => return Err(mismatch()),
        }),
        Event::Begin {
            kind: Compound::Record,
            ..
        } => {
            let mut members = Object::new();
            loop {
                match next(path, reader)? {
                    Event::Field(name) => {
                        let path = path.key(&name);
                        let value = next(&path, reader)?;
                        members.push(name.as_ref(), open(value, &path, reader)?);
                    }
                    Event::End => return Ok(members.into()),
                    _ => return Err(mismatch()),
                }
            }
        }
        Event::Begin {
            kind: Compound::Sequence,
            ..
        } => {
            let mut items = Vec::new();
            loop {
                match next(path, reader)? {
                    Event::End => return Ok(Value::Array(items)),
                    event => items.push(open(event, &path.index(items.len()), reader)?),
                }
            }
        }
        _ => Err(mismatch()),
    }
}

/// Check one complete document under `limits` without building it.
/// A number of any magnitude passes.
///
/// # Errors
///
/// Returns [`Refusal::Limit`] at a bound of `limits`, [`Refusal::Cancelled`]
/// when `stop` is requested during or at the end of the check, and
/// [`Refusal::Invalid`] for a grammar error.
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
