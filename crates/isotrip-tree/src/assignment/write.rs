// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::borrow::Cow;

use super::{Account, Accounted, Bounds, Float, Integers, Scalar, cost, temporal};
use isotrip_value::{
    Compound, Event, ExternalEnumWriter, ModelError, ModelPath, Representation,
    Scalar as EventScalar, Sink, ValueWriter,
};

use super::emit::{self, Body, Node};

/// A fresh TOML model writer. The destination is written on completion.
///
/// Enums use the external representation of [`ExternalEnumWriter`]: a unit
/// variant is its name as a string, and any other variant is a table with one
/// key, the variant name, whose value is the payload. The alias reaches the
/// operations of that adapter: [`ExternalEnumWriter::get_ref`] lends the inner
/// tree writer, whose type cannot be named outside this crate, and
/// [`ExternalEnumWriter::new`] needs such an inner writer, which only the
/// TOML codec builds.
pub type Writer<'out, S> = ExternalEnumWriter<Accounted<Tree<'out, S>>>;

/// A writer of `integers` into `sink` whose document and storage `bounds` limit.
pub(super) fn writer<S: Sink + ?Sized>(
    sink: &mut S,
    bounds: Bounds,
    integers: Integers,
) -> Writer<'_, S> {
    ExternalEnumWriter::new(Accounted {
        account: Account::new(bounds.max_model_bytes),
        state: Tree::new(sink, bounds, integers),
    })
}

/// The table tree of one TOML document, built before it is written.
#[derive(Debug)]
pub struct Tree<'out, S: Sink + ?Sized> {
    sink: &'out mut S,
    bounds: Bounds,
    integers: Integers,
    nodes: Vec<Node>,
    frames: Vec<Frame>,
    root: Option<usize>,
    depth: u64,
    /// Bytes the parser charges to read this model back, so a completed
    /// document is never one the same `Bounds` refuse to admit.
    reader_bytes: u64,
    complete: bool,
}

#[derive(Debug)]
enum Frame {
    Table {
        node: usize,
        map: bool,
        key: Option<Cow<'static, str>>,
        members: Option<usize>,
        seen: usize,
    },
    Array {
        node: usize,
        members: Option<usize>,
    },
    Wrapped {
        present: bool,
        has_child: bool,
    },
}

impl<'out, S: Sink + ?Sized> Tree<'out, S> {
    fn new(sink: &'out mut S, bounds: Bounds, integers: Integers) -> Self {
        Self {
            sink,
            bounds,
            integers,
            nodes: Vec::new(),
            frames: Vec::new(),
            root: None,
            depth: 0,
            reader_bytes: 0,
            complete: false,
        }
    }
}

impl<S: Sink + ?Sized> Accounted<Tree<'_, S>> {
    fn text(&mut self, path: &ModelPath<'_>, text: &str) -> Result<String, ModelError> {
        self.account.admit(path, |memory| memory.string(text))
    }

    fn slot(
        &mut self,
        path: &ModelPath<'_>,
    ) -> Result<(Option<usize>, Option<Cow<'static, str>>), ModelError> {
        for frame in self.state.frames.iter_mut().rev() {
            match frame {
                Frame::Wrapped { has_child, .. } => {
                    if *has_child {
                        return Err(ModelError::mismatch(path, "one wrapped table value"));
                    }
                    *has_child = true;
                }
                Frame::Table { node, key, .. } => {
                    let key = key
                        .take()
                        .ok_or_else(|| ModelError::mismatch(path, "named table member"))?;
                    return Ok((Some(*node), Some(key)));
                }
                Frame::Array { node, .. } => return Ok((Some(*node), None)),
            }
        }
        if self.state.root.is_some() {
            return Err(ModelError::mismatch(path, "one root table"));
        }
        Ok((None, None))
    }

    fn add(&mut self, path: &ModelPath<'_>, body: Body) -> Result<usize, ModelError> {
        if self.state.depth > u64::from(self.state.bounds.max_depth) {
            return Err(super::limit(
                path,
                "table nesting",
                u64::from(self.state.bounds.max_depth),
            ));
        }
        if self.state.nodes.len() as u64 >= u64::from(self.state.bounds.max_nodes) {
            return Err(super::limit(
                path,
                "model nodes",
                u64::from(self.state.bounds.max_nodes),
            ));
        }
        let (parent, key) = self.slot(path)?;
        if parent.is_none() && !matches!(body, Body::Table) {
            return Err(
                ModelError::mismatch(path, "root table").unsupported(Representation::NonTableRoot)
            );
        }
        let index = self.state.nodes.len();
        let path_len = parent.map_or(0, |parent| {
            cost::path_len(
                self.state.nodes[parent].path_len,
                key.as_deref(),
                self.state.nodes[parent].children.len(),
            )
        });
        let scalar_bytes = match &body {
            Body::Atom(Scalar::String(text)) | Body::Time(text) => text.len(),
            _ => 0,
        };
        self.state.reader_bytes = self.state.reader_bytes.saturating_add(cost::node(
            path_len,
            scalar_bytes,
            key.as_deref().map(str::len),
        ));
        if self.state.reader_bytes > self.state.bounds.max_model_bytes {
            return Err(reader_limit(path, self.state.bounds));
        }
        self.account.admit(path, |memory| {
            memory.push(
                &mut self.state.nodes,
                Node {
                    parent,
                    key,
                    body,
                    children: Vec::new(),
                    path_len,
                },
            )?;
            if let Some(parent) = parent {
                memory.push(&mut self.state.nodes[parent].children, index)?;
            }
            Ok(())
        })?;
        if parent.is_none() {
            self.state.root = Some(index);
        }
        Ok(index)
    }

    fn begin(
        &mut self,
        path: &ModelPath<'_>,
        kind: &Compound<'_>,
        members: Option<usize>,
    ) -> Result<(), ModelError> {
        let frame = match kind {
            Compound::Record | Compound::Map => Frame::Table {
                node: self.add(path, Body::Table)?,
                map: *kind == Compound::Map,
                key: None,
                members,
                seen: 0,
            },
            Compound::Sequence | Compound::Tuple => Frame::Array {
                node: self.add(path, Body::Array)?,
                members,
            },
            Compound::Some | Compound::Newtype if matches!(members, None | Some(1)) => {
                Frame::Wrapped {
                    has_child: false,
                    present: *kind == Compound::Some,
                }
            }
            Compound::Some | Compound::Newtype => {
                return Err(ModelError::mismatch(
                    path,
                    "one declared wrapped table value",
                ));
            }
            _ => {
                return Err(
                    ModelError::mismatch(path, "compound representable in table")
                        .unsupported(Representation::OtherTag),
                );
            }
        };
        let container = !matches!(frame, Frame::Wrapped { .. });
        self.account
            .admit(path, |memory| memory.push(&mut self.state.frames, frame))?;
        self.state.depth += u64::from(container);
        Ok(())
    }

    fn key(&mut self, path: &ModelPath<'_>, name: &str, map_key: bool) -> Result<(), ModelError> {
        // A map key may sit inside newtype wrappers that `awaiting_map_key`
        // already filled; a field name must be the innermost frame.
        let frame = if map_key {
            self.state
                .frames
                .iter_mut()
                .rev()
                .find(|frame| !matches!(frame, Frame::Wrapped { .. }))
        } else {
            self.state.frames.last_mut()
        };
        let Some(Frame::Table {
            key,
            map,
            members,
            seen,
            ..
        }) = frame
        else {
            return Err(ModelError::mismatch(path, "table field"));
        };
        if key.is_some() || *map != map_key {
            return Err(ModelError::mismatch(path, "next table key"));
        }
        if *members == Some(*seen) {
            return Err(ModelError::mismatch(path, "declared table member count"));
        }
        let next = seen
            .checked_add(1)
            .ok_or_else(|| ModelError::mismatch(path, "representable table member count"))?;
        *key = Some(
            self.account
                .admit(path, |memory| path.retain_name(name, memory))?,
        );
        *seen = next;
        Ok(())
    }

    /// Whether the next scalar is a map key: the innermost frame that is not a
    /// fresh newtype wrapper is a map table with no pending key. Consuming the
    /// key marks every wrapper in between as filled.
    fn awaiting_map_key(&mut self) -> bool {
        let depth = self
            .state
            .frames
            .iter()
            .rev()
            .take_while(|frame| {
                matches!(
                    frame,
                    Frame::Wrapped {
                        has_child: false,
                        ..
                    }
                )
            })
            .count();
        let Some(index) = self.state.frames.len().checked_sub(depth + 1) else {
            return false;
        };
        if !matches!(
            self.state.frames[index],
            Frame::Table {
                map: true,
                key: None,
                ..
            }
        ) {
            return false;
        }
        for frame in &mut self.state.frames[index + 1..] {
            if let Frame::Wrapped { has_child, .. } = frame {
                *has_child = true;
            }
        }
        true
    }

    fn absent(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        let Some(Frame::Table {
            map: false, key, ..
        }) = self.state.frames.last_mut()
        else {
            return Err(
                ModelError::mismatch(path, "table value (null has no table spelling)")
                    .unsupported(Representation::NullValue),
            );
        };
        let key = key
            .take()
            .ok_or_else(|| ModelError::mismatch(path, "named field for an absent table value"))?;
        if let Cow::Owned(key) = key {
            self.account
                .admit(path, |memory| memory.release_string(key))?;
        }
        Ok(())
    }

    fn in_present_option(&self) -> bool {
        self.state
            .frames
            .iter()
            .rev()
            .take_while(|frame| matches!(frame, Frame::Wrapped { .. }))
            .any(|frame| matches!(frame, Frame::Wrapped { present: true, .. }))
    }

    fn scalar(&mut self, path: &ModelPath<'_>, scalar: EventScalar<'_>) -> Result<(), ModelError> {
        if self.awaiting_map_key() {
            return match scalar {
                EventScalar::Text(text) => self.key(path, &text, true),
                EventScalar::Char(ch) => self.key(path, ch.encode_utf8(&mut [0; 4]), true),
                _ => Err(
                    ModelError::mismatch(path, crate::operation::assignment::KEY_DOMAIN)
                        .unsupported(Representation::NonTextKey),
                ),
            };
        }
        if matches!(scalar, EventScalar::None | EventScalar::Unit) && self.in_present_option() {
            return Err(
                ModelError::mismatch(path, "present table value other than null")
                    .unsupported(Representation::PresentNull),
            );
        }
        if matches!(scalar, EventScalar::None) {
            return self.absent(path);
        }
        let integers = self.state.integers;
        // A definition can admit the unsigned range. No definition admits an
        // integer beyond it, so that refusal names no representation.
        let integer_range = || {
            let error = ModelError::mismatch(path, integers.expected());
            match integers {
                Integers::Signed => error.unsupported(Representation::WideInteger),
                Integers::Unsigned => error,
            }
        };
        let atom = |scalar| Body::Atom(scalar);
        let body = match scalar {
            EventScalar::Bool(value) => atom(Scalar::Boolean(value)),
            EventScalar::Signed(value) => atom(integers.admit(value).ok_or_else(integer_range)?),
            EventScalar::Unsigned(value) => atom(integers.admit(value).ok_or_else(integer_range)?),
            EventScalar::Float32(value) if value.is_nan() => atom(Scalar::Float(Float::Nan {
                negative: value.is_sign_negative(),
            })),
            EventScalar::Float32(value) => atom(Scalar::Float(float(f64::from(value)))),
            EventScalar::Float64(value) => atom(Scalar::Float(float(value))),
            EventScalar::Text(text) => atom(Scalar::String(self.text(path, &text)?)),
            EventScalar::Char(ch) => atom(Scalar::String(
                self.text(path, ch.encode_utf8(&mut [0; 4]))?,
            )),
            EventScalar::Temporal { kind, text } => {
                if text.len() as u64 > self.state.bounds.max_source_bytes {
                    return Err(super::limit(
                        path,
                        "output bytes",
                        self.state.bounds.max_source_bytes,
                    ));
                }
                let normalized = self
                    .account
                    .admit(path, |memory| temporal::normalize(&text, kind, memory))?
                    .ok_or_else(|| {
                        ModelError::mismatch(
                            path,
                            "valid table temporal value of the supplied kind",
                        )
                    })?;
                Body::Time(normalized)
            }
            EventScalar::Unit | EventScalar::None => {
                return Err(
                    ModelError::mismatch(path, "table value (null has no table spelling)")
                        .unsupported(Representation::NullValue),
                );
            }
            EventScalar::Bytes(_) => {
                return Err(ModelError::mismatch(path, "scalar with a native spelling")
                    .unsupported(Representation::Bytes));
            }
            _ => return Err(ModelError::mismatch(path, "supported scalar")),
        };
        self.add(path, body).map(|_| ())
    }

    fn sort_keys(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        for index in 0..self.state.nodes.len() {
            if !matches!(self.state.nodes[index].body, Body::Table) {
                continue;
            }
            let mut children = std::mem::take(&mut self.state.nodes[index].children);
            children
                .sort_unstable_by(|&a, &b| self.state.nodes[a].key.cmp(&self.state.nodes[b].key));
            let duplicate = children
                .windows(2)
                .find(|pair| self.state.nodes[pair[0]].key == self.state.nodes[pair[1]].key)
                .and_then(|pair| self.state.nodes[pair[0]].key.as_deref());
            if let Some(key) = duplicate {
                return Err(ModelError::mismatch(&path.key(key), "unique table key"));
            }
            self.state.nodes[index].children = children;
        }
        Ok(())
    }

    fn end(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        let container = match self.state.frames.last() {
            Some(Frame::Table {
                key: None,
                members,
                seen,
                ..
            }) if members.is_none_or(|count| count == *seen) => true,
            Some(Frame::Array { node, members })
                if members.is_none_or(|count| count == self.state.nodes[*node].children.len()) =>
            {
                true
            }
            Some(Frame::Wrapped {
                has_child: true, ..
            }) => false,
            _ => {
                return Err(ModelError::mismatch(
                    path,
                    "complete table compound with its declared members",
                ));
            }
        };
        self.state.frames.pop();
        self.state.depth -= u64::from(container);
        Ok(())
    }
}

impl<S: Sink + ?Sized> ValueWriter for Accounted<Tree<'_, S>> {
    fn write(&mut self, path: &ModelPath<'_>, event: Event<'_>) -> Result<(), ModelError> {
        if self.state.complete {
            return Err(ModelError::mismatch(path, "one table document"));
        }
        match event {
            Event::Field(name) => self.key(path, &name, false),
            Event::Begin { kind, members } => self.begin(path, &kind, members),
            Event::Scalar(scalar) => self.scalar(path, scalar),
            Event::End => self.end(path),
            _ => Err(ModelError::mismatch(path, "supported document event")),
        }
    }

    fn finish(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        let root = self.state.root.ok_or_else(|| {
            ModelError::mismatch(path, "root table").unsupported(Representation::NonTableRoot)
        })?;
        if self.state.complete || !self.state.frames.is_empty() {
            return Err(ModelError::mismatch(path, "one complete root table"));
        }
        self.state.complete = true;
        self.sort_keys(path)?;
        // Measure first, into nowhere, so a document the output limit or the
        // reader's retained-model limit would refuse writes no byte. The
        // measuring pass takes the same storage budget as the writing pass.
        let mut measuring = self.account.fork();
        emit::document(
            |_| Ok(()),
            &self.state.nodes,
            root,
            &mut measuring,
            self.state.bounds,
            self.state.reader_bytes,
        )
        .map_err(|fault| refusal(path, fault))?;
        emit::document(
            |bytes| self.state.sink.write_all_bytes(bytes),
            &self.state.nodes,
            root,
            &mut self.account,
            self.state.bounds,
            self.state.reader_bytes,
        )
        .map_err(|fault| refusal(path, fault))
    }
}

fn refusal(path: &ModelPath<'_>, failure: emit::Error) -> ModelError {
    match failure {
        emit::Error::Storage(cause) => ModelError::storage(path, cause),
        emit::Error::Sink(cause) => ModelError::sink(path, cause),
        emit::Error::Limit(resource, maximum) => super::limit(path, resource, maximum),
        emit::Error::Invalid(expected) => ModelError::mismatch(path, expected),
    }
}

/// The refusal for a document whose retained model the reader would not admit.
pub(super) fn reader_limit(path: &ModelPath<'_>, bounds: Bounds) -> ModelError {
    super::limit(
        path,
        "model bytes a reader must admit",
        bounds.max_model_bytes,
    )
}

fn float(value: f64) -> Float {
    if value.is_nan() {
        Float::Nan {
            negative: value.is_sign_negative(),
        }
    } else if value.is_infinite() {
        Float::Infinity {
            negative: value.is_sign_negative(),
        }
    } else {
        Float::Finite(value)
    }
}
