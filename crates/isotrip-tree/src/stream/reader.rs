// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::borrow::Cow;

use crate::operation::flow::lex;
use purrdf_lex::allocation::{Ceiling, Memory};

use isotrip_value::{
    Compound, DocumentStorage, Event, ModelError, ModelPath, ReadHint, Representation, Scalar,
    Shape, ValueReader,
};

use super::key::{Keys, Refusal};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Value,
    MapKey,
    Field,
}

#[derive(Clone, Copy)]
struct Item {
    id: lex::NodeId,
    role: Role,
    alias_at: Option<usize>,
}

#[derive(Clone, Copy)]
struct Location {
    end: usize,
    alias_at: Option<usize>,
}

enum Frame<'arena> {
    Sequence {
        items: &'arena [lex::NodeId],
        next: usize,
        location: Location,
    },
    Map {
        entries: &'arena [lex::SyntaxEntry],
        next: usize,
        value_next: bool,
        key_role: Role,
        keys: Keys,
        location: Location,
    },
    Wrapper(usize),
}

enum Step {
    Node(Item),
    End(usize),
    Finished,
}

pub(crate) struct Reader<'arena, 'input, 'values> {
    syntax: &'arena lex::SyntaxStream<'input>,
    core: &'values mut lex::CoreScalars<'arena, 'input>,
    pending: Option<Item>,
    frames: Vec<Frame<'arena>>,
    pub(crate) at: usize,
}

impl DocumentStorage for Reader<'_, '_, '_> {
    type Admission = Ceiling;

    fn document_memory<T, E>(
        &mut self,
        body: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<T, E>,
    ) -> Result<T, E> {
        self.core.with_memory(body)
    }
}

impl<'arena, 'input, 'values> Reader<'arena, 'input, 'values> {
    pub(crate) fn new(
        syntax: &'arena lex::SyntaxStream<'input>,
        core: &'values mut lex::CoreScalars<'arena, 'input>,
        root: lex::NodeId,
    ) -> Self {
        Self {
            syntax,
            core,
            pending: Some(Item {
                id: root,
                role: Role::Value,
                alias_at: None,
            }),
            frames: Vec::new(),
            at: syntax.node(root).map_or(0, |node| node.span.start),
        }
    }

    fn next(&mut self, path: &ModelPath<'_>) -> Result<Step, ModelError> {
        if let Some(item) = self.pending.take() {
            return Ok(Step::Node(item));
        }
        let end = match self.frames.last_mut() {
            Some(Frame::Sequence {
                items,
                next,
                location,
            }) => {
                if let Some(&id) = items.get(*next) {
                    *next += 1;
                    return Ok(Step::Node(Item {
                        id,
                        role: Role::Value,
                        alias_at: location.alias_at,
                    }));
                }
                location.end
            }
            Some(Frame::Map {
                entries,
                next,
                value_next,
                key_role,
                location,
                ..
            }) => {
                if let Some(entry) = entries.get(*next) {
                    let (id, role) = if *value_next {
                        *next += 1;
                        (entry.value, Role::Value)
                    } else {
                        (entry.key, *key_role)
                    };
                    *value_next = !*value_next;
                    return Ok(Step::Node(Item {
                        id,
                        role,
                        alias_at: location.alias_at,
                    }));
                }
                location.end
            }
            Some(Frame::Wrapper(at)) => *at,
            None => return Ok(Step::Finished),
        };
        if let Some(Frame::Map { keys, .. }) = self.frames.pop() {
            self.core
                .with_memory(|memory| keys.release(memory))
                .map_err(|cause| ModelError::storage(path, cause))?;
        }
        Ok(Step::End(end))
    }

    /// Remember the key of a passed-over mapping that is a number no model
    /// type represents, and report it without a model reading.
    fn unread_key(
        &mut self,
        path: &ModelPath<'_>,
        spelling: &str,
    ) -> Result<Event<'input>, ModelError> {
        let Some(Frame::Map { keys, .. }) = self.frames.last_mut() else {
            return Err(ModelError::mismatch(path, "stream map key position"));
        };
        let at = self.at;
        self.core
            .with_memory(|memory| keys.unread_number(path, spelling, at, memory))?;
        Ok(Event::Scalar(Scalar::Unit))
    }

    /// Report a passed-over node that the Core schema does not resolve: a
    /// collection opens as it does without its tag, and a scalar arrives
    /// without a model reading. A key that is a number that is not finite
    /// (`spelled`) is compared by its spelling; a key with a tag outside the
    /// schema is not compared, as two tags on one text are two keys.
    fn unresolved(
        &mut self,
        path: &ModelPath<'_>,
        item: Item,
        resolved: &'arena lex::SyntaxNode,
        spelled: bool,
    ) -> Result<Event<'input>, ModelError> {
        let lex::NodeKind::Scalar(scalar) = &resolved.kind else {
            return self.open(path, item, resolved, None);
        };
        if item.role == Role::MapKey && spelled {
            return self.unread_key(path, &scalar.text);
        }
        Ok(Event::Scalar(Scalar::Unit))
    }

    /// Preserve scalar map keys when no application shape selects record fields.
    fn open(
        &mut self,
        path: &ModelPath<'_>,
        item: Item,
        resolved: &'arena lex::SyntaxNode,
        shape: Option<Shape>,
    ) -> Result<Event<'input>, ModelError> {
        let location = Location {
            end: item.alias_at.unwrap_or(resolved.span.end),
            alias_at: item.alias_at,
        };
        let (frame, kind, count) = match &resolved.kind {
            lex::NodeKind::Sequence { items, .. } => (
                Frame::Sequence {
                    items,
                    next: 0,
                    location,
                },
                if matches!(shape, Some(Shape::Tuple(_) | Shape::MappedTuple(_))) {
                    Compound::Tuple
                } else {
                    Compound::Sequence
                },
                items.len(),
            ),
            lex::NodeKind::Mapping { entries, .. } => {
                let typed = matches!(shape, None | Some(Shape::Map { .. }));
                (
                    Frame::Map {
                        entries,
                        next: 0,
                        value_next: false,
                        location,
                        key_role: if typed { Role::MapKey } else { Role::Field },
                        keys: Keys::default(),
                    },
                    if typed {
                        Compound::Map
                    } else {
                        Compound::Record
                    },
                    entries.len(),
                )
            }
            _ => return Err(ModelError::mismatch(path, "stream collection")),
        };
        self.push(path, frame)?;
        Ok(Event::Begin {
            kind,
            members: Some(count),
        })
    }

    fn push(&mut self, path: &ModelPath<'_>, frame: Frame<'arena>) -> Result<(), ModelError> {
        self.core
            .with_memory(|memory| memory.push(&mut self.frames, frame))
            .map_err(|cause| ModelError::storage(path, cause))
    }

    pub(crate) fn release(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        let frames = std::mem::take(&mut self.frames);
        self.core
            .with_memory(|memory| memory.release_vec(frames))
            .map_err(|cause| ModelError::storage(path, cause))
    }

    fn text(
        &mut self,
        path: &ModelPath<'_>,
        scalar: &lex::SyntaxScalar,
    ) -> Result<Cow<'input, str>, ModelError> {
        if let Some(payload) = crate::operation::flow::payload(self.syntax, scalar) {
            return Ok(Cow::Borrowed(payload));
        }
        self.core
            .copy_text(&scalar.text, self.at)
            .map(Cow::Owned)
            .map_err(|error| ModelError::malformed(path, "stream text", error))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Keep the ordered validation steps together with their shared cursor and error positions."
    )]
    fn node(
        &mut self,
        path: &ModelPath<'_>,
        mut item: Item,
        hint: ReadHint,
    ) -> Result<Event<'input>, ModelError> {
        let syntax = self.syntax;
        let occurrence = syntax
            .node(item.id)
            .ok_or_else(|| ModelError::mismatch(path, "admitted stream occurrence"))?;
        let resolved = if matches!(occurrence.kind, lex::NodeKind::Alias { .. }) {
            item.alias_at = item.alias_at.or(Some(occurrence.span.start));
            syntax
                .resolve_alias(item.id)
                .and_then(|id| syntax.node(id))
                .ok_or_else(|| ModelError::mismatch(path, "admitted stream alias target"))?
        } else {
            occurrence
        };
        self.at = item.alias_at.unwrap_or(occurrence.span.start);
        let shape = match hint {
            ReadHint::Value(shape) => Some(shape),
            _ => None,
        };
        // A passed-over value has no model reading: any mapping is a map,
        // whatever its keys, and a number has any range.
        let pass_over = matches!(hint, ReadHint::PassOver);
        let native = match self.core.resolve(item.id) {
            Ok(native) => native,
            // A passed-over node that the Core schema does not resolve, by a
            // tag outside it or a number that is not finite, is well-formed
            // YAML without a model reading.
            Err(error)
                if pass_over
                    && matches!(
                        error.kind(),
                        lex::ErrorKind::Tag | lex::ErrorKind::NonFinite
                    ) =>
            {
                let spelled = matches!(error.kind(), lex::ErrorKind::NonFinite);
                return self.unresolved(path, item, resolved, spelled);
            }
            Err(error) => {
                let feature = match error.kind() {
                    lex::ErrorKind::NonFinite => Some(Representation::NonFinite),
                    lex::ErrorKind::Tag => Some(Representation::OtherTag),
                    _ => None,
                };
                let cause = ModelError::malformed(path, "Core node", error);
                return Err(if let Some(kind) = feature {
                    cause.unsupported(kind)
                } else {
                    cause
                });
            }
        };
        if matches!(shape, Some(Shape::Temporal(_))) {
            return Err(
                ModelError::mismatch(path, crate::operation::flow::SCALAR_DOMAIN)
                    .unsupported(Representation::Temporal),
            );
        }
        if item.role != Role::Field {
            // A newtype key wraps its scalar, as a newtype value does.
            let wrapper = match shape {
                Some(Shape::Option(_))
                    if item.role == Role::Value
                        && !matches!(native, Some(lex::CoreScalar::Null)) =>
                {
                    Some(Compound::Some)
                }
                Some(Shape::Newtype(_) | Shape::MappedNewtype(_)) => Some(Compound::Newtype),
                _ => None,
            };
            if let Some(kind) = wrapper {
                self.push(path, Frame::Wrapper(self.at))?;
                self.pending = Some(item);
                return Ok(Event::Begin {
                    kind,
                    members: Some(1),
                });
            }
        }
        let Some(native) = native else {
            // A passed-over mapping may have a collection key; it is read
            // as a value and not compared with the other keys.
            if item.role != Role::Value && !pass_over {
                return Err(ModelError::malformed(
                    path,
                    "scalar stream key",
                    Refusal::CollectionKey,
                )
                .unsupported(Representation::CollectionKey));
            }
            return self.open(path, item, resolved, shape);
        };
        let scalar = match native {
            lex::CoreScalar::Null => {
                if matches!(shape, Some(Shape::Option(_))) {
                    Scalar::None
                } else {
                    Scalar::Unit
                }
            }
            lex::CoreScalar::Bool(value) => Scalar::Bool(value),
            lex::CoreScalar::Number(_) if pass_over && item.role == Role::Value => Scalar::Unit,
            lex::CoreScalar::Number(value) => match isotrip_value::ObjectMapping::number(
                path,
                shape,
                value.as_number_ref(),
                "representable stream number",
            ) {
                Ok(scalar) => scalar,
                Err(_unread) if pass_over => {
                    let lex::NodeKind::Scalar(scalar) = &resolved.kind else {
                        return Err(ModelError::mismatch(path, "stream number scalar"));
                    };
                    return self.unread_key(path, &scalar.text);
                }
                Err(error) => return Err(error),
            },
            lex::CoreScalar::Text(_) => {
                let lex::NodeKind::Scalar(scalar) = &resolved.kind else {
                    return Err(ModelError::mismatch(path, "stream text scalar"));
                };
                if item.role != Role::Field && matches!(shape, Some(Shape::Char)) {
                    let mut chars = scalar.text.chars();
                    match (chars.next(), chars.next()) {
                        (Some(ch), None) => Scalar::Char(ch),
                        _ => return Err(ModelError::mismatch(path, "one stream Unicode scalar")),
                    }
                } else {
                    Scalar::Text(self.text(path, scalar)?)
                }
            }
        };
        match item.role {
            Role::Value => Ok(Event::Scalar(scalar)),
            Role::MapKey => {
                // The wrappers of a newtype key stand above its mapping.
                let Some(Frame::Map { keys, .. }) = self
                    .frames
                    .iter_mut()
                    .rev()
                    .find(|frame| !matches!(frame, Frame::Wrapper(_)))
                else {
                    return Err(ModelError::mismatch(path, "stream map key position"));
                };
                self.core
                    .with_memory(|memory| keys.remember(path, &scalar, self.at, memory))?;
                Ok(Event::Scalar(scalar))
            }
            Role::Field => {
                let Scalar::Text(text) = scalar else {
                    return Err(ModelError::mismatch(path, "stream text field name"));
                };
                let field_path = path.key(&text);
                let Some(Frame::Map { keys, .. }) = self.frames.last_mut() else {
                    return Err(ModelError::mismatch(path, "stream record field position"));
                };
                self.core
                    .with_memory(|memory| keys.field(&field_path, &text, self.at, memory))?;
                Ok(Event::Field(text))
            }
        }
    }
}

impl<'input> ValueReader<'input> for Reader<'_, 'input, '_> {
    fn read(
        &mut self,
        path: &ModelPath<'_>,
        hint: ReadHint,
    ) -> Result<Option<Event<'input>>, ModelError> {
        match self.next(path)? {
            Step::Node(item) => self.node(path, item, hint).map(Some),
            Step::End(at) => {
                self.at = at;
                Ok(Some(Event::End))
            }
            Step::Finished => Ok(None),
        }
    }
}
