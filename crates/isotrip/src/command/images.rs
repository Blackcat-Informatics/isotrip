// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read, change and move the fields of an image through its RDF terms.
use super::{Code, Context, Failure, Field, Object, Result, Value, decode, record};
use isotrip_exchange::document::{Fields, string};
use isotrip_format::{Direction, Quantity};
use isotrip_rdf::resource::{LayoutBinding, LayoutTermError};
use isotrip_tree::image::Binding;
use isotrip_value::layout::{AccessError, Epoch, InstanceId, RelayoutReport, StateImage};
use purrdf_core::TermValue;

impl From<LayoutTermError> for Failure {
    fn from(error: LayoutTermError) -> Self {
        match error {
            LayoutTermError::Binding { .. } => isotrip_format::Code::Schema.into(),
            LayoutTermError::Storage(_)
            | LayoutTermError::Access(AccessError::Storage(_) | AccessError::Shared(_)) => {
                Code::Limit.into()
            }
            _ => isotrip_format::Code::Type.into(),
        }
    }
}

/// The closed record of one term: a literal with its datatype, or a reference.
fn term(value: Value) -> Result<Option<TermValue>> {
    if value == Value::Null {
        return Ok(None);
    }
    let mut fields = Fields::of(value).ok_or(Code::Route)?;
    let term = if let Some(iri) = fields.optional("reference", string).ok_or(Code::Route)? {
        TermValue::Iri(iri)
    } else {
        TermValue::Literal {
            lexical_form: fields.required("literal", string).ok_or(Code::Route)?,
            datatype: fields.required("datatype", string).ok_or(Code::Route)?,
            language: None,
            direction: None,
        }
    };
    fields.close().ok_or(Code::Route)?;
    Ok(Some(term))
}

fn rendered(term: Option<TermValue>) -> Result<Value> {
    Ok(match term {
        None => Value::Null,
        Some(TermValue::Iri(iri)) => Object::new().with("reference", iri).into(),
        Some(TermValue::Literal {
            lexical_form,
            datatype,
            ..
        }) => Object::new()
            .with("datatype", datatype)
            .with("literal", lexical_form)
            .into(),
        Some(_) => return Err(isotrip_format::Code::Type.into()),
    })
}

fn moved(report: &RelayoutReport) -> Value {
    let ids = |ids: &[u32]| Value::array(ids.iter().map(u32::to_string).collect::<Vec<_>>());
    let truncated = report
        .truncated
        .iter()
        .map(|(field, elements)| {
            Value::from(
                Object::new()
                    .with("elements", elements.to_string())
                    .with("field", field.to_string()),
            )
        })
        .collect::<Vec<_>>();
    Object::new()
        .with("carried", ids(&report.carried))
        .with("dropped", ids(&report.dropped))
        .with("initialized", ids(&report.initialized))
        .with("truncated", Value::array(truncated))
        .into()
}

impl Context<'_> {
    pub(super) fn image(&self, doc: Value, local: &crate::host::Local) -> Result<Vec<u8>> {
        let mut fields = Fields::of(doc).ok_or(Code::Route)?;
        fields.required("op", string).ok_or(Code::Route)?;
        let carrier = fields.required("carrier", string).ok_or(Code::Bind)?;
        let source = fields.required("source", string).ok_or(Code::Evidence)?;
        let target = fields.optional("to", string).ok_or(Code::Route)?;
        let changes = fields
            .defaulted("set", |v| {
                if let record::Owned::Array(changes) = record::into_owned(v) {
                    Some(changes)
                } else {
                    None
                }
            })
            .ok_or(Code::Route)?;
        fields.close().ok_or(Code::Route)?;

        let mut binding = local.image(&carrier)?;
        if source.len() / 2 > binding.limits()[Quantity::Input] {
            return Err(Code::Limit.into());
        }
        // A command holds one image, so it names no instance or sequence.
        let epoch = Epoch {
            instance: InstanceId([0; 16]),
            sequence: 0,
        };
        let mut image = binding
            .draft(decode(&source)?, epoch, self.stop)
            .map_err(|e| Failure::from(&e))?;
        let declaration = binding.declaration()?;
        let layout = image.layout().try_clone().map_err(|_count| Code::Limit)?;
        let terms = LayoutBinding::new(&declaration.terms, declaration.spelling, &layout)?;
        self.set(&binding, &mut image, &terms, changes)?;
        let mut report = None;
        let values = if let Some(target) = target {
            let next = local.image(&target)?;
            let (moved_image, lost) = binding
                .relayout(&image, &next, self.stop)
                .map_err(|e| Failure::from(&e))?;
            (binding, image, report) = (next, moved_image, Some(lost));
            let declaration = binding.declaration()?;
            let target_terms =
                LayoutBinding::new(&declaration.terms, declaration.spelling, image.layout())?;
            self.values(&binding, &image, &target_terms)?
        } else {
            binding
                .present(&image, self.stop)
                .map_err(|e| Failure::from(&e))?;
            self.values(&binding, &image, &terms)?
        };
        let mut members = vec![
            ("fields", Field::Value(&values)),
            ("primary", Field::Hex(image.as_bytes())),
        ];
        let report = report.as_ref().map(moved);
        if let Some(report) = &report {
            members.push(("relayout", Field::Value(report)));
        }
        members.push(("status", Field::Text("image")));
        self.reply(&members)
    }

    fn set(
        &self,
        binding: &Binding,
        image: &mut StateImage,
        terms: &LayoutBinding<'_>,
        changes: Vec<Value>,
    ) -> Result<()> {
        if changes.is_empty() {
            return Ok(());
        }
        binding.plan(Direction::Write)?;
        let declaration = binding.declaration()?;
        for change in changes {
            self.check()?;
            let mut fields = Fields::of(change).ok_or(Code::Route)?;
            let name = fields.required("field", string).ok_or(Code::Route)?;
            let index = fields
                .required("index", string)
                .and_then(|text| text.parse::<u64>().ok().filter(|n| n.to_string() == text))
                .ok_or(Code::Route)?;
            let value = term(fields.required("term", Some).ok_or(Code::Route)?)?;
            fields.close().ok_or(Code::Route)?;
            let field = declaration
                .layout
                .schema
                .fields
                .iter()
                .find(|field| field.name == name)
                .ok_or(Code::Selection)?;
            binding
                .optional(value.is_some())
                .map_err(|e| Failure::from(&e))?;
            terms.write(image, field.id, index, value.as_ref())?;
        }
        Ok(())
    }

    /// Every element of the fields that have a term, in the declared order.
    /// Each term is charged as it is built: its text to `Text`, and the text of
    /// its record to the bytes that the reply may hold.
    fn values(
        &self,
        binding: &Binding,
        image: &StateImage,
        terms: &LayoutBinding<'_>,
    ) -> Result<Value> {
        let declaration = binding.declaration()?;
        let layout = image.layout();
        let limits = binding.limits();
        let mut left = limits[Quantity::Values];
        let mut text = limits[Quantity::Text];
        let mut reply = self.command_bytes;
        let mut values = Vec::new();
        for declared in &declaration.terms {
            let field = layout
                .field(declared.field)
                .map_err(|_unknown| Code::Selection)?;
            let info = layout.describe(field).map_err(|_unknown| Code::Selection)?;
            for index in 0..info.count {
                self.check()?;
                left = left.checked_sub(1).ok_or(Code::Limit)?;
                let term = terms.read(image, declared.field, index)?;
                binding
                    .optional(term.is_some())
                    .map_err(|e| Failure::from(&e))?;
                let index = index.to_string();
                let spelled = match &term {
                    None => 0,
                    Some(TermValue::Literal {
                        lexical_form,
                        datatype,
                        ..
                    }) => lexical_form.len() + datatype.len(),
                    Some(TermValue::Iri(iri)) => iri.len(),
                    Some(_) => return Err(isotrip_format::Code::Type.into()),
                };
                text = text.checked_sub(spelled).ok_or(Code::Limit)?;
                reply = reply
                    .checked_sub(spelled + info.name.len() + index.len())
                    .ok_or(Code::Limit)?;
                values.push(Value::from(
                    Object::new()
                        .with("field", info.name)
                        .with("index", index)
                        .with("term", rendered(term)?),
                ));
            }
        }
        Ok(Value::array(values))
    }
}
