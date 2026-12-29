// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::borrow::Cow;

use super::{Account, Accounted, Float, Kind, Node, Scalar};
use isotrip_value::{
    Compound, Event, ExternalEnumReader, ModelError, ModelPath, ReadHint, Scalar as EventScalar,
    Shape, TemporalKind, ValueReader,
};

/// A model event reader backed by the validated TOML arena.
///
/// Enums use the external representation of [`ExternalEnumReader`]. The
/// alias reaches the operations of that adapter: [`ExternalEnumReader::get_ref`]
/// and [`ExternalEnumReader::get_mut`] lend the inner arena reader, whose type
/// cannot be named outside this crate and which reads events without the
/// enum representation. [`ExternalEnumReader::new`] needs such an inner
/// reader, which only the TOML codec builds.
pub type Reader = ExternalEnumReader<Accounted<Arena>>;

/// A reader of validated nodes whose storage `max_model_bytes` bounds.
pub(crate) fn reader(nodes: Vec<Node>, max_model_bytes: u64) -> Reader {
    ExternalEnumReader::new(Accounted {
        account: Account::new(max_model_bytes),
        state: Arena {
            nodes,
            stack: Vec::new(),
            started: false,
        },
    })
}

/// The validated nodes of one TOML document and the reader's place in them.
#[derive(Debug)]
pub struct Arena {
    nodes: Vec<Node>,
    stack: Vec<Frame>,
    started: bool,
}

#[derive(Clone, Copy, Debug)]
enum Mode {
    Record,
    Map,
    Sequence,
    Wrapped,
    /// A newtype around the key of the node, which reads as its text.
    KeyWrapped,
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    node: usize,
    next: usize,
    mode: Mode,
    has_key: bool,
}

impl Accounted<Arena> {
    fn begin<'de>(
        &mut self,
        path: &ModelPath<'_>,
        node: usize,
        mode: Mode,
        kind: Compound<'de>,
        members: usize,
    ) -> Result<Event<'de>, ModelError> {
        // The parser already checked physical nesting. Model wrappers add
        // traversal state, not TOML nesting, and share this stack's byte ceiling.
        self.account.admit(path, |memory| {
            memory.push(
                &mut self.state.stack,
                Frame {
                    node,
                    mode,
                    next: 0,
                    has_key: false,
                },
            )
        })?;
        Ok(Event::Begin {
            kind,
            members: Some(members),
        })
    }

    fn value<'de>(
        &mut self,
        path: &ModelPath<'_>,
        node: usize,
        hint: ReadHint,
    ) -> Result<Event<'de>, ModelError> {
        let shape = match hint {
            ReadHint::Value(shape) => Some(shape),
            // A validated TOML value has a reading of any shape.
            ReadHint::Any | ReadHint::PassOver => None,
            _ => return Err(ModelError::mismatch(path, "table value")),
        };
        if let Some(shape) = shape {
            let wrapper = match shape {
                Shape::Option(_) => Some(Compound::Some),
                Shape::Newtype(_) | Shape::MappedNewtype(_) => Some(Compound::Newtype),
                _ => None,
            };
            if let Some(wrapper) = wrapper {
                return self.begin(path, node, Mode::Wrapped, wrapper, 1);
            }
        }
        let item = &mut self.state.nodes[node];
        let members = item.children.len();
        match &mut item.kind {
            Kind::Scalar(scalar) => read_scalar(scalar, shape, path).map(Event::Scalar),
            Kind::Table(_) if matches!(shape, Some(Shape::Map { .. })) => {
                self.begin(path, node, Mode::Map, Compound::Map, members)
            }
            Kind::Table(_) => self.begin(path, node, Mode::Record, Compound::Record, members),
            Kind::Array | Kind::ArrayOfTables => {
                let kind = if matches!(shape, Some(Shape::Tuple(_) | Shape::MappedTuple(_))) {
                    Compound::Tuple
                } else {
                    Compound::Sequence
                };
                self.begin(path, node, Mode::Sequence, kind, members)
            }
        }
    }

    /// The key of a map member: its text, or a newtype around it.
    fn key<'de>(
        &mut self,
        path: &ModelPath<'_>,
        node: usize,
        hint: ReadHint,
    ) -> Result<Event<'de>, ModelError> {
        if matches!(
            hint,
            ReadHint::Value(Shape::Newtype(_) | Shape::MappedNewtype(_))
        ) {
            return self.begin(path, node, Mode::KeyWrapped, Compound::Newtype, 1);
        }
        let key = self.state.nodes[node]
            .key
            .as_mut()
            .ok_or_else(|| ModelError::mismatch(path, "named table member"))?;
        let key = std::mem::take(&mut key.decoded);
        read_text(key, hint, path).map(Event::Scalar)
    }
}

impl<'de> ValueReader<'de> for Accounted<Arena> {
    fn read(
        &mut self,
        path: &ModelPath<'_>,
        hint: ReadHint,
    ) -> Result<Option<Event<'de>>, ModelError> {
        let Some(frame) = self.state.stack.last_mut() else {
            if self.state.started {
                return Ok(None);
            }
            self.state.started = true;
            return self.value(path, 0, hint).map(Some);
        };
        if matches!(frame.mode, Mode::Wrapped) && frame.next == 0 {
            frame.next = 1;
            let node = frame.node;
            return self.value(path, node, hint).map(Some);
        }
        if matches!(frame.mode, Mode::KeyWrapped) {
            if frame.next == 0 {
                frame.next = 1;
                let node = frame.node;
                return self.key(path, node, hint).map(Some);
            }
            self.state.stack.pop();
            return Ok(Some(Event::End));
        }
        let Some(&child) = self.state.nodes[frame.node]
            .children
            .get(frame.next)
            .filter(|_| !matches!(frame.mode, Mode::Wrapped))
        else {
            self.state.stack.pop();
            return Ok(Some(Event::End));
        };
        if !frame.has_key && matches!(frame.mode, Mode::Record | Mode::Map) {
            frame.has_key = true;
            if matches!(frame.mode, Mode::Map) {
                return self.key(path, child, hint).map(Some);
            }
            let key = self.state.nodes[child]
                .key
                .as_mut()
                .ok_or_else(|| ModelError::mismatch(path, "named table member"))?;
            let key = std::mem::take(&mut key.decoded);
            return Ok(Some(Event::Field(Cow::Owned(key))));
        }
        frame.has_key = false;
        frame.next += 1;
        self.value(path, child, hint).map(Some)
    }
}

fn read_text<'de>(
    text: String,
    hint: ReadHint,
    path: &ModelPath<'_>,
) -> Result<EventScalar<'de>, ModelError> {
    if matches!(hint, ReadHint::Value(Shape::Char)) {
        let mut chars = text.chars();
        return match (chars.next(), chars.next()) {
            (Some(value), None) => Ok(EventScalar::Char(value)),
            _ => Err(ModelError::mismatch(path, "one Unicode scalar")),
        };
    }
    Ok(EventScalar::Text(Cow::Owned(text)))
}

fn read_scalar<'de>(
    scalar: &mut Scalar,
    shape: Option<Shape>,
    path: &ModelPath<'_>,
) -> Result<EventScalar<'de>, ModelError> {
    Ok(match scalar {
        Scalar::String(value) => {
            return read_text(
                std::mem::take(value),
                shape.map_or(ReadHint::Any, ReadHint::Value),
                path,
            );
        }
        Scalar::Boolean(value) => EventScalar::Bool(*value),
        Scalar::Integer(value) if matches!(shape, Some(Shape::Unsigned(_))) => {
            EventScalar::Unsigned(
                u128::try_from(*value)
                    .map_err(|_invalid| ModelError::mismatch(path, "nonnegative table integer"))?,
            )
        }
        Scalar::Integer(value) => EventScalar::Signed(i128::from(*value)),
        Scalar::Unsigned(value) => EventScalar::Unsigned(u128::from(*value)),
        Scalar::Float(value) => read_float(*value, shape, path)?,
        Scalar::OffsetDateTime(text) => read_time(TemporalKind::OffsetDateTime, text),
        Scalar::LocalDateTime(text) => read_time(TemporalKind::LocalDateTime, text),
        Scalar::LocalDate(text) => read_time(TemporalKind::LocalDate, text),
        Scalar::LocalTime(text) => read_time(TemporalKind::LocalTime, text),
    })
}

fn read_time<'de>(kind: TemporalKind, text: &mut String) -> EventScalar<'de> {
    EventScalar::Temporal {
        kind,
        text: Cow::Owned(std::mem::take(text)),
    }
}

fn read_float<'de>(
    value: Float,
    shape: Option<Shape>,
    path: &ModelPath<'_>,
) -> Result<EventScalar<'de>, ModelError> {
    let value = match value {
        Float::Finite(value) => value,
        Float::Infinity { negative: false } => f64::INFINITY,
        Float::Infinity { negative: true } => f64::NEG_INFINITY,
        Float::Nan { negative: false } => f64::NAN,
        Float::Nan { negative: true } => -f64::NAN,
    };
    if matches!(shape, Some(Shape::Float32)) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The requested scalar is single precision and overflow is checked below."
        )]
        let narrow = value as f32;
        if value.is_finite() && !narrow.is_finite() {
            return Err(ModelError::mismatch(path, "single-precision table float"));
        }
        let narrow = if value.is_nan() {
            f32::NAN.copysign(if value.is_sign_negative() { -1.0 } else { 1.0 })
        } else {
            narrow
        };
        Ok(EventScalar::Float32(narrow))
    } else {
        Ok(EventScalar::Float64(value))
    }
}
