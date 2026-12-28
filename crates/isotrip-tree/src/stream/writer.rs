// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::{borrow::Cow, fmt, io};

use crate::operation::flow as syntax;
use purrdf_lex::allocation::{Ceiling, Memory};

use isotrip_value::{
    Compound, DocumentAccount, DocumentStorage, Event, ModelError, ModelPath, Representation,
    Scalar, Sink, ValueWriter,
};

use super::{
    WriteLimits, WriteProgress,
    key::{Keys, Refusal},
};

pub(crate) struct Counted<'a, S: ?Sized> {
    sink: &'a mut S,
    pub(crate) progress: WriteProgress,
}

impl<'a, S: ?Sized> Counted<'a, S> {
    pub(crate) fn new(sink: &'a mut S) -> Self {
        Self {
            sink,
            progress: WriteProgress::default(),
        }
    }
}

impl<S: Sink + ?Sized> Sink for Counted<'_, S> {
    fn write_some(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // Refuse an unaccountable offer before asking the sink to accept it.
        if self.progress.bytes.checked_add(bytes.len()).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "stream output count exceeds addressable bytes",
            ));
        }
        let accepted = self.sink.write_some(bytes)?;
        // The shared Sink driver rejects an impossible count. Do not report
        // those bytes as confirmed while it propagates that failure.
        if accepted <= bytes.len() {
            self.progress.bytes += accepted;
        }
        Ok(accepted)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Array,
    Record,
    Map,
    Some,
    Newtype,
    /// A newtype around a map key, which writes its one scalar as the key.
    KeyNewtype,
}

struct Frame {
    kind: Kind,
    count: usize,
    expected: Option<usize>,
    waiting_for_value: bool,
    keys: Keys,
}

impl Frame {
    fn new(kind: Kind, expected: Option<usize>) -> Self {
        Self {
            kind,
            count: 0,
            expected,
            waiting_for_value: false,
            keys: Keys::default(),
        }
    }
}

pub(crate) struct Writer {
    limits: WriteLimits,
    scratch: DocumentAccount<Ceiling>,
    frames: Vec<Frame>,
    started: bool,
    depth: usize,
    pub(crate) output: String,
}

impl DocumentStorage for Writer {
    type Admission = Ceiling;

    fn document_memory<T, E>(
        &mut self,
        body: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<T, E>,
    ) -> Result<T, E> {
        self.scratch.document_memory(body)
    }
}

impl Writer {
    pub(crate) const fn new(limits: WriteLimits) -> Self {
        Self {
            limits,
            scratch: DocumentAccount::new(Ceiling(limits.max_allocation_bytes)),
            frames: Vec::new(),
            started: false,
            depth: 0,
            output: String::new(),
        }
    }

    fn emit(&mut self, path: &ModelPath<'_>, text: &str) -> Result<(), ModelError> {
        let limit = self.limits.max_document_bytes;
        if text.len() > limit.saturating_sub(self.output.len()) {
            return Err(ModelError::malformed(
                path,
                "bounded stream output",
                Refusal::Output {
                    attempted: self.output.len() as u128 + text.len() as u128,
                    limit,
                },
            ));
        }
        self.scratch
            .document_memory(|memory| memory.push_str(&mut self.output, text))
            .map_err(|cause| ModelError::storage(path, cause))
    }

    fn value(&mut self, path: &ModelPath<'_>, null: bool) -> Result<(), ModelError> {
        let Some(frame) = self.frames.last_mut() else {
            if self.started {
                return Err(ModelError::mismatch(path, "one stream document root"));
            }
            self.started = true;
            return self.emit(path, syntax::START);
        };
        if frame.expected == Some(frame.count) {
            return Err(ModelError::mismatch(path, "end of stream compound"));
        }
        let comma = match frame.kind {
            Kind::Array => frame.count > 0,
            Kind::Record | Kind::Map => {
                if !frame.waiting_for_value {
                    return Err(ModelError::mismatch(
                        path,
                        "stream map key before its value",
                    ));
                }
                frame.waiting_for_value = false;
                false
            }
            Kind::Some | Kind::Newtype => {
                if frame.count > 0 {
                    return Err(ModelError::mismatch(path, "one stream wrapper member"));
                }
                false
            }
            Kind::KeyNewtype => {
                return Err(ModelError::malformed(
                    path,
                    "scalar stream key",
                    Refusal::CollectionKey,
                )
                .unsupported(Representation::CollectionKey));
            }
        };
        frame.count += 1;
        if null
            && self
                .frames
                .iter()
                .rev()
                .take_while(|frame| matches!(frame.kind, Kind::Some | Kind::Newtype))
                .any(|frame| frame.kind == Kind::Some)
        {
            return Err(ModelError::malformed(
                path,
                "non-null present stream option",
                Refusal::NullOption,
            )
            .unsupported(Representation::PresentNull));
        }
        if comma {
            self.emit(path, syntax::COMMA)?;
        }
        Ok(())
    }

    fn key(
        &mut self,
        path: &ModelPath<'_>,
        kind: Kind,
        scalar: &Scalar<'_>,
    ) -> Result<(), ModelError> {
        // Core has one floating key type. Use the same exact widening for
        // its spelling as for duplicate identity, even in heterogeneous maps.
        let widened;
        let scalar = if let Scalar::Float32(value) = scalar {
            widened = Scalar::Float64(f64::from(*value));
            &widened
        } else {
            scalar
        };
        // A key inside newtype wrappers belongs to the mapping below them.
        let frame = self
            .frames
            .iter_mut()
            .rev()
            .find(|frame| frame.kind != Kind::KeyNewtype)
            .ok_or_else(|| ModelError::mismatch(path, "stream mapping frame"))?;
        if frame.kind != kind || frame.waiting_for_value || frame.expected == Some(frame.count) {
            return Err(ModelError::mismatch(path, "stream map key position"));
        }
        self.scratch.document_memory(|memory| {
            frame.keys.remember(path, scalar, self.output.len(), memory)
        })?;
        let comma = frame.count > 0;
        frame.waiting_for_value = true;
        if comma {
            self.emit(path, syntax::COMMA)?;
        }
        // Explicit flow keys avoid a simple key's length and line restrictions.
        self.emit(path, syntax::KEY)?;
        self.scalar_body(path, scalar)?;
        self.emit(path, syntax::SEPARATOR)
    }

    fn text(&mut self, path: &ModelPath<'_>, value: &str) -> Result<(), ModelError> {
        let remaining = self
            .limits
            .max_allocation_bytes
            .saturating_sub(self.scratch.live());
        self.scratch
            .document_memory(|memory| {
                syntax::quoted(
                    &mut self.output,
                    value,
                    self.limits.max_document_bytes,
                    remaining,
                    memory,
                )
            })
            .map_err(|e| match e {
                syntax::lex::EmitError::Storage(cause) => ModelError::storage(path, cause),
                error => ModelError::malformed(path, "stream text spelling", error),
            })
    }

    fn display(
        &mut self,
        path: &ModelPath<'_>,
        value: &impl fmt::Display,
    ) -> Result<(), ModelError> {
        let mut digits = [0; 40];
        let bytes = isotrip_value::number_bytes(path, &mut digits, value)?;
        let text = std::str::from_utf8(bytes)
            .map_err(|cause| ModelError::malformed(path, "numeric text", cause))?;
        self.emit(path, text)
    }

    fn scalar_body(&mut self, path: &ModelPath<'_>, scalar: &Scalar<'_>) -> Result<(), ModelError> {
        match scalar {
            Scalar::Bool(true) => self.emit(path, syntax::TRUE),
            Scalar::Bool(false) => self.emit(path, syntax::FALSE),
            Scalar::Unit | Scalar::None => self.emit(path, syntax::NULL),
            Scalar::Text(value) => self.text(path, value),
            Scalar::Char(value) => self.text(path, value.encode_utf8(&mut [0; 4])),
            Scalar::Signed(value) => self.display(path, value),
            Scalar::Unsigned(value) => self.display(path, value),
            Scalar::Float32(value) if value.is_finite() => {
                self.display(path, &format_args!("{value:e}"))
            }
            Scalar::Float64(value) if value.is_finite() => {
                self.display(path, &format_args!("{value:e}"))
            }
            Scalar::Float32(value) => {
                Err(
                    isotrip_value::ObjectMapping::invalid_f32(path, "finite stream float", *value)
                        .unsupported(Representation::NonFinite),
                )
            }
            Scalar::Float64(value) => {
                Err(
                    isotrip_value::ObjectMapping::invalid_f64(path, "finite stream float", *value)
                        .unsupported(Representation::NonFinite),
                )
            }
            Scalar::Bytes(_) => Err(ModelError::mismatch(path, "stream value other than bytes")
                .unsupported(Representation::Bytes)),
            Scalar::Temporal { .. } => Err(ModelError::mismatch(
                path,
                crate::operation::flow::SCALAR_DOMAIN,
            )
            .unsupported(Representation::Temporal)),
            _ => Err(ModelError::mismatch(path, "supported scalar")),
        }
    }

    /// Close the innermost compound.
    fn end(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        let frame = self
            .frames
            .pop()
            .ok_or_else(|| ModelError::mismatch(path, "open stream compound"))?;
        self.scratch
            .document_memory(|memory| frame.keys.release(memory))
            .map_err(|cause| ModelError::storage(path, cause))?;
        let expect = if matches!(frame.kind, Kind::Some | Kind::Newtype | Kind::KeyNewtype) {
            Some(1)
        } else {
            frame.expected
        };
        if frame.waiting_for_value || expect.is_some_and(|count| count != frame.count) {
            return Err(ModelError::mismatch(path, "complete stream compound"));
        }
        let closing = match frame.kind {
            Kind::Array => syntax::ARRAY_CLOSE,
            Kind::Map | Kind::Record => syntax::MAP_CLOSE,
            Kind::Some | Kind::Newtype => "",
            Kind::KeyNewtype => {
                // The key fills every newtype around it.
                if let Some(outer) = self.frames.last_mut()
                    && outer.kind == Kind::KeyNewtype
                {
                    outer.count = 1;
                }
                ""
            }
        };
        if !closing.is_empty() {
            self.depth -= 1;
        }
        self.emit(path, closing)
    }

    /// Whether the next value is a map key: the innermost frame is a map that
    /// waits for a key, or an empty newtype around such a key.
    fn awaiting_key(&self) -> bool {
        self.frames.last().is_some_and(|frame| match frame.kind {
            Kind::Map => !frame.waiting_for_value,
            Kind::KeyNewtype => frame.count == 0,
            _ => false,
        })
    }

    fn scalar(&mut self, path: &ModelPath<'_>, scalar: &Scalar<'_>) -> Result<(), ModelError> {
        if self.awaiting_key() {
            if let Some(frame) = self.frames.last_mut()
                && frame.kind == Kind::KeyNewtype
            {
                frame.count = 1;
            }
            return self.key(path, Kind::Map, scalar);
        }
        self.value(path, matches!(scalar, Scalar::Unit | Scalar::None))?;
        self.scalar_body(path, scalar)
    }
}

impl ValueWriter for Writer {
    fn write(&mut self, path: &ModelPath<'_>, event: Event<'_>) -> Result<(), ModelError> {
        match event {
            Event::Scalar(value) => self.scalar(path, &value),
            Event::Field(name) => self.key(path, Kind::Record, &Scalar::Text(Cow::Borrowed(&name))),
            Event::Begin { kind, members } => {
                if self.awaiting_key() {
                    if matches!(kind, Compound::Newtype) {
                        return self
                            .scratch
                            .document_memory(|memory| {
                                memory.push(&mut self.frames, Frame::new(Kind::KeyNewtype, members))
                            })
                            .map_err(|cause| ModelError::storage(path, cause));
                    }
                    return Err(ModelError::malformed(
                        path,
                        "scalar stream key",
                        Refusal::CollectionKey,
                    )
                    .unsupported(Representation::CollectionKey));
                }
                let (kind, opening) = match kind {
                    Compound::Sequence | Compound::Tuple => (Kind::Array, syntax::ARRAY_OPEN),
                    Compound::Map => (Kind::Map, syntax::MAP_OPEN),
                    Compound::Record => (Kind::Record, syntax::MAP_OPEN),
                    Compound::Some => (Kind::Some, ""),
                    Compound::Newtype => (Kind::Newtype, ""),
                    _ => {
                        return Err(ModelError::mismatch(path, "external enum representation")
                            .unsupported(Representation::OtherTag));
                    }
                };
                if !opening.is_empty() {
                    let limit = self.limits.max_depth;
                    if self.depth == limit {
                        return Err(ModelError::malformed(
                            path,
                            "bounded stream depth",
                            Refusal::Depth { limit },
                        ));
                    }
                    self.depth += 1;
                }
                self.value(path, false)?;
                self.scratch
                    .document_memory(|memory| {
                        memory.push(&mut self.frames, Frame::new(kind, members))
                    })
                    .map_err(|cause| ModelError::storage(path, cause))?;
                self.emit(path, opening)
            }
            Event::End => self.end(path),
            _ => Err(ModelError::mismatch(path, "supported document event")),
        }
    }

    fn finish(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        if !self.started || !self.frames.is_empty() {
            return Err(ModelError::mismatch(path, "complete stream document"));
        }
        let frames = std::mem::take(&mut self.frames);
        self.scratch
            .document_memory(|memory| memory.release_vec(frames))
            .map_err(|cause| ModelError::storage(path, cause))?;
        self.emit(path, syntax::END)
    }
}
