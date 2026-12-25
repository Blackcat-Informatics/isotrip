// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::borrow::Cow;

use purrdf_lex::{
    allocation::{Ceiling, Memory},
    yaml as lex,
};

use crate::{
    Compound, DocumentStorage, Event, ModelError, ModelPath, ReadHint, Scalar, Shape, ValueReader,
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

pub(super) struct Reader<'arena, 'input, 'values> {
    syntax: &'arena lex::SyntaxStream<'input>,
    core: &'values mut lex::CoreScalars<'arena, 'input>,
    pending: Option<Item>,
    frames: Vec<Frame<'arena>>,
    pub(super) at: usize,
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
    pub(super) fn new(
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
            return Err(ModelError::mismatch(path, "YAML map key position"));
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
            return self.open(path, item, resolved, None, true);
        };
        if item.role == Role::MapKey && spelled {
            return self.unread_key(path, &scalar.text);
        }
        Ok(Event::Scalar(Scalar::Unit))
    }

    /// Open the collection at `resolved`. A mapping is a map where the model
    /// reads a map or the value is passed over, and a record otherwise.
    fn open(
        &mut self,
        path: &ModelPath<'_>,
        item: Item,
        resolved: &'arena lex::SyntaxNode,
        shape: Option<Shape>,
        pass_over: bool,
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
                let typed = pass_over || matches!(shape, Some(Shape::Map { .. }));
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
            _ => return Err(ModelError::mismatch(path, "YAML collection")),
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

    pub(super) fn release(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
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
        if let Some(raw) = self.syntax.raw(scalar.raw) {
            if raw == scalar.text {
                return Ok(Cow::Borrowed(raw));
            }
            // Borrow an unescaped quoted payload only when it equals the
            // parser's normalized scalar byte for byte.
            if let [quote @ (b'"' | b'\''), .., end] = raw.as_bytes()
                && quote == end
                && let Some(payload) = raw.get(1..raw.len() - 1)
                && payload == scalar.text
            {
                return Ok(Cow::Borrowed(payload));
            }
        }
        self.core
            .copy_text(&scalar.text, self.at)
            .map(Cow::Owned)
            .map_err(|error| ModelError::malformed(path, "YAML text", error))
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
            .ok_or_else(|| ModelError::mismatch(path, "admitted YAML occurrence"))?;
        let resolved = if matches!(occurrence.kind, lex::NodeKind::Alias { .. }) {
            item.alias_at = item.alias_at.or(Some(occurrence.span.start));
            syntax
                .resolve_alias(item.id)
                .and_then(|id| syntax.node(id))
                .ok_or_else(|| ModelError::mismatch(path, "admitted YAML alias target"))?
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
            Err(error) => return Err(ModelError::malformed(path, "YAML Core node", error)),
        };
        if matches!(shape, Some(Shape::Temporal(_))) {
            return Err(ModelError::mismatch(path, "non-temporal YAML Core scalar"));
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
                    "scalar YAML key",
                    Refusal::CollectionKey,
                ));
            }
            return self.open(path, item, resolved, shape, pass_over);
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
            lex::CoreScalar::Number(value) => match crate::json::project_number(
                path,
                shape,
                value.as_number_ref(),
                "representable YAML number",
                || None,
            ) {
                Ok(scalar) => scalar,
                Err(_unread) if pass_over => {
                    let lex::NodeKind::Scalar(scalar) = &resolved.kind else {
                        return Err(ModelError::mismatch(path, "YAML number scalar"));
                    };
                    return self.unread_key(path, &scalar.text);
                }
                Err(error) => return Err(error),
            },
            lex::CoreScalar::Text(_) => {
                let lex::NodeKind::Scalar(scalar) = &resolved.kind else {
                    return Err(ModelError::mismatch(path, "YAML text scalar"));
                };
                if item.role != Role::Field && matches!(shape, Some(Shape::Char)) {
                    let mut chars = scalar.text.chars();
                    match (chars.next(), chars.next()) {
                        (Some(ch), None) => Scalar::Char(ch),
                        _ => return Err(ModelError::mismatch(path, "one YAML Unicode scalar")),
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
                    return Err(ModelError::mismatch(path, "YAML map key position"));
                };
                self.core
                    .with_memory(|memory| keys.remember(path, &scalar, self.at, memory))?;
                Ok(Event::Scalar(scalar))
            }
            Role::Field => {
                let Scalar::Text(text) = scalar else {
                    return Err(ModelError::mismatch(path, "YAML text field name"));
                };
                let field_path = path.key(&text);
                let Some(Frame::Map { keys, .. }) = self.frames.last_mut() else {
                    return Err(ModelError::mismatch(path, "YAML record field position"));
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
