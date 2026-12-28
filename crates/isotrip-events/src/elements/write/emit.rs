// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::operation::elements::diagnostic;
use std::fmt;
use std::io;

use crate::operation::elements::{self as syntax, EmitError, Markup};

use super::{Field, Id, Value};
use crate::elements::{Account, Attribute, Child, Content, Element, Elements, Item, Name, Segment};
use isotrip_value::{ModelError, ModelPath, Sink};

enum Task<'values> {
    Open(Id, &'values Element, usize),
    Close(&'values Name),
    Text(&'values str),
    Enter(Segment<'values>),
    Leave,
}

struct Output<'out, S: ?Sized> {
    sink: &'out mut S,
    failure: Option<io::Error>,
}

impl<S: Sink + ?Sized> fmt::Write for Output<'_, S> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.failure.is_some() {
            return Err(fmt::Error);
        }
        self.sink.write_all_bytes(text.as_bytes()).map_err(|error| {
            self.failure = Some(error);
            fmt::Error
        })
    }
}

struct Emitter<'a, 'path, 'out, S: ?Sized> {
    codec: Elements<'a>,
    base: &'a ModelPath<'path>,
    at: Vec<Segment<'a>>,
    values: &'a [Value],
    pending: Vec<Task<'a>>,
    account: &'a mut Account,
    output: Output<'out, S>,
}

pub(super) fn emit<S: Sink + ?Sized>(
    codec: Elements<'_>,
    sink: &mut S,
    values: &[Value],
    account: &mut Account,
    path: &ModelPath<'_>,
    root: Id,
) -> Result<(), ModelError> {
    let mut emitter = Emitter {
        codec,
        base: path,
        at: Vec::new(),
        values,
        pending: Vec::new(),
        account,
        output: Output {
            sink,
            failure: None,
        },
    };
    emitter
        .run(root)
        .map_err(|error| error.extend_path(&emitter.at))
}

impl<'a, S: Sink + ?Sized> Emitter<'a, '_, '_, S> {
    fn mismatch(&self, expected: &'static str) -> ModelError {
        ModelError::mismatch(self.base, expected)
    }

    fn task(&mut self, task: Task<'a>) -> Result<(), ModelError> {
        self.account
            .admit(self.base, |mem| mem.push(&mut self.pending, task))
    }

    fn enter(&mut self, segment: Segment<'a>) -> Result<(), ModelError> {
        self.account
            .admit(self.base, |mem| mem.push(&mut self.at, segment))
    }

    fn run(&mut self, root: Id) -> Result<(), ModelError> {
        self.task(Task::Open(root, &self.codec.layout[0], 1))?;
        while let Some(task) = self.pending.pop() {
            match task {
                Task::Open(value, element, depth) => self.open(value, element, depth)?,
                Task::Close(name) => {
                    self.emit(Markup::Close(name.namespace.as_deref(), &name.local))?;
                }
                Task::Text(text) => self.emit(Markup::Text(text))?,
                Task::Enter(segment) => self.enter(segment)?,
                Task::Leave => {
                    self.at.pop();
                }
            }
        }
        Ok(())
    }

    fn value(&self, mut id: Id) -> &'a Value {
        // A value is inserted after its children, so wrapper ids decrease.
        while let Value::Wrapper(child) = self.values[id] {
            id = child;
        }
        &self.values[id]
    }

    fn lexical(&self, id: Id) -> Result<&'a str, ModelError> {
        let Value::Text(text) = self.value(id) else {
            return Err(self.mismatch(diagnostic::ONE_LEXICAL_SCALAR_FOR_THE_ATTRIBUTE_OR_TEXT));
        };
        Ok(text)
    }

    fn open(&mut self, id: Id, layout: &'a Element, depth: usize) -> Result<(), ModelError> {
        if depth > self.codec.limits.max_depth {
            return Err(ModelError::depth(
                self.base,
                diagnostic::ELEMENT_WITHIN_THE_DEPTH_LIMIT,
                self.codec.limits.max_depth,
                depth as u128,
            ));
        }
        let name = layout.name();
        self.task(Task::Close(name))?;
        let start = self.pending.len();
        match layout {
            Element::Scalar(_) => {
                let text = self.lexical(id)?;
                self.emit(Markup::Start(name.namespace.as_deref(), &name.local))?;
                self.emit(Markup::EndStart)?;
                self.task(Task::Text(text))?;
            }
            Element::Record {
                attributes,
                content,
                ..
            } => {
                let Value::Record(fields) = self.value(id) else {
                    return Err(self.mismatch(diagnostic::RECORD_VALUE));
                };
                // Each field looks up its declaration, then each declaration looks up its value.
                let named = attributes.len().saturating_add(match content {
                    Content::Children(groups) => groups.len(),
                    _ => 1,
                });
                self.account.inspect(
                    self.base,
                    named.saturating_mul(fields.len().saturating_mul(2).saturating_add(1)),
                )?;
                if fields
                    .iter()
                    .any(|field| !mapped(&field.name, attributes, content))
                {
                    return Err(self.mismatch(diagnostic::LAYOUT_ENTRIES_FOR_ALL_MODEL_FIELDS));
                }
                self.schedule(fields, content, depth)?;
                self.record_start(name, attributes, fields)?;
            }
        }
        self.pending[start..].reverse();
        Ok(())
    }

    fn schedule(
        &mut self,
        fields: &'a [Field],
        content: &'a Content,
        depth: usize,
    ) -> Result<(), ModelError> {
        match content {
            Content::Text { field } => {
                self.enter(Segment::Key(field))?;
                let id = record_field(fields, field)
                    .ok_or_else(|| self.mismatch(diagnostic::VALUE_FOR_THE_TEXT_FIELD))?;
                let text = self.lexical(id)?;
                self.at.pop();
                self.task(Task::Enter(Segment::Key(field)))?;
                self.task(Task::Text(text))?;
                self.task(Task::Leave)
            }
            Content::Children(groups) => self.groups(fields, groups, depth),
            Content::Ordered { field, items } => self.ordered_field(fields, field, items, depth),
        }
    }

    fn groups(
        &mut self,
        fields: &'a [Field],
        groups: &'a [Child],
        depth: usize,
    ) -> Result<(), ModelError> {
        for group in groups {
            self.enter(Segment::Key(&group.field))?;
            let value = record_field(fields, &group.field);
            if group.repeated {
                let Some(Value::Sequence(items)) = value.map(|id| self.value(id)) else {
                    return Err(self.mismatch(diagnostic::SEQUENCE_FOR_THE_REPEATED_CHILD_FIELD));
                };
                self.task(Task::Enter(Segment::Key(&group.field)))?;
                for (index, &id) in items.iter().enumerate() {
                    self.task(Task::Enter(Segment::Index(index)))?;
                    self.task(Task::Open(
                        id,
                        &self.codec.layout[group.element as usize],
                        depth + 1,
                    ))?;
                    self.task(Task::Leave)?;
                }
                self.task(Task::Leave)?;
            } else if let Some(id) = value.filter(|id| !matches!(self.values[*id], Value::Absent)) {
                self.task(Task::Enter(Segment::Key(&group.field)))?;
                self.task(Task::Open(
                    id,
                    &self.codec.layout[group.element as usize],
                    depth + 1,
                ))?;
                self.task(Task::Leave)?;
            }
            self.at.pop();
        }
        Ok(())
    }

    fn ordered_field(
        &mut self,
        fields: &'a [Field],
        field: &'a str,
        items: &'a [Item],
        depth: usize,
    ) -> Result<(), ModelError> {
        self.enter(Segment::Key(field))?;
        let Some(Value::Sequence(values)) = record_field(fields, field).map(|id| self.value(id))
        else {
            return Err(self.mismatch(diagnostic::ONE_SEQUENCE_FOR_ORDERED_CONTENT));
        };
        self.task(Task::Enter(Segment::Key(field)))?;
        let mut follows_text = false;
        for (index, &id) in values.iter().enumerate() {
            self.enter(Segment::Index(index))?;
            self.task(Task::Enter(Segment::Index(index)))?;
            follows_text = self.ordered_item(id, items, follows_text, depth)?;
            self.task(Task::Leave)?;
            self.at.pop();
        }
        self.at.pop();
        self.task(Task::Leave)
    }

    fn ordered_item(
        &mut self,
        id: Id,
        items: &'a [Item],
        follows_text: bool,
        depth: usize,
    ) -> Result<bool, ModelError> {
        let Value::Variant { name, value } = self.value(id) else {
            return Err(self.mismatch(diagnostic::NEWTYPE_VARIANT_IN_ORDERED_CONTENT));
        };
        self.account.inspect(self.base, items.len())?;
        let item = items
            .iter()
            .find(|item| item.variant() == name)
            .ok_or_else(|| self.mismatch(diagnostic::ORDERED_CONTENT_VARIANT_IN_THE_LAYOUT))?;
        if let Some(layout) = item.child(self.codec.layout) {
            self.task(Task::Open(*value, layout, depth + 1))?;
            Ok(false)
        } else {
            if !self.codec.runs {
                return Err(ModelError::malformed(
                    self.base,
                    "ordered element content",
                    crate::Refusal::Run,
                ));
            }
            let text = self.lexical(*value)?;
            if follows_text || text.is_empty() {
                return Err(self.mismatch(diagnostic::ONE_NONEMPTY_TEXT_RUN_BETWEEN_ELEMENTS));
            }
            self.task(Task::Text(text))?;
            Ok(true)
        }
    }

    fn emit(&mut self, part: Markup<'_>) -> Result<(), ModelError> {
        let result = syntax::emit(&mut self.output, part);
        if let Some(error) = self.output.failure.take() {
            return Err(ModelError::sink(self.base, error));
        }
        result.map_err(|error| match error {
            EmitError::Character(cause) => {
                ModelError::malformed(self.base, diagnostic::CHARACTER_VALUE, cause)
            }
            EmitError::Sink(cause) => ModelError::sink(
                self.base,
                purrdf_hash::error::io_error(io::ErrorKind::Other, cause),
            ),
        })
    }

    fn record_start(
        &mut self,
        name: &Name,
        attributes: &'a [Attribute],
        fields: &'a [Field],
    ) -> Result<(), ModelError> {
        self.emit(Markup::Start(name.namespace.as_deref(), &name.local))?;
        for (index, attribute) in attributes.iter().enumerate() {
            if let Some(id) = record_field(fields, &attribute.field)
                .filter(|id| !matches!(self.values[*id], Value::Absent))
            {
                self.enter(Segment::Key(&attribute.field))?;
                let value = self.lexical(id)?;
                self.emit(Markup::Attribute(
                    attribute.name.namespace.as_deref(),
                    &attribute.name.local,
                    index,
                    value,
                ))?;
                self.at.pop();
            }
        }
        self.emit(Markup::EndStart)
    }
}

fn record_field(fields: &[Field], name: &str) -> Option<Id> {
    fields
        .iter()
        .find(|field| field.name == name)
        .map(|field| field.value)
}

fn mapped(field: &str, attributes: &[Attribute], content: &Content) -> bool {
    attributes.iter().any(|attribute| attribute.field == field)
        || match content {
            Content::Text { field: name } | Content::Ordered { field: name, .. } => field == name,
            Content::Children(children) => children.iter().any(|child| field == child.field),
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Accepts bytes until it is asked to take the escaped fragment.
    struct FailsOnEscape;

    impl Sink for FailsOnEscape {
        fn write_some(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes == "&amp;".as_bytes() {
                return Err(io::Error::other("closed on the escaped fragment"));
            }
            Ok(bytes.len())
        }
    }

    /// A sink failure raised while escaped text is written is returned by
    /// the emitter, so the failing write is reported at the call that
    /// caused it and not at a later write.
    #[test]
    fn escaped_returns_the_sink_failure_of_its_own_write() {
        let root = [Element::Scalar(Name {
            namespace: None,
            local: "r".into(),
        })];
        let codec = Elements::new(
            &root,
            crate::elements::Limits {
                max_depth: 1,
                max_model_bytes: 1 << 20,
            },
        );
        let path = ModelPath::root();
        let mut account = Account::new(codec);
        let mut sink = FailsOnEscape;
        let mut emitter = Emitter {
            codec,
            base: &path,
            at: Vec::new(),
            values: &[],
            pending: Vec::new(),
            account: &mut account,
            output: Output {
                sink: &mut sink,
                failure: None,
            },
        };
        emitter.emit(Markup::Text("ok")).unwrap();
        let error = emitter.emit(Markup::Text("&")).unwrap_err();
        assert!(
            matches!(
                error.kind(),
                isotrip_value::ModelErrorKind::Sink(cause) if cause.to_string() == "closed on the escaped fragment"
            ),
            "{error:?}"
        );
    }
}
