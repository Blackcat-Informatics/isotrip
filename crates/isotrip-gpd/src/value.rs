// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Structural domains separate optional membership, null and alternative identity.

use super::{Declaration, Domain, Engine, Error, Json, Rational, Result, TOKEN, digest};
use purrdf_lex::json::Object;
use std::collections::BTreeMap;

/// Mathematical value for an outward map or a candidate for an inward map.
/// Record slots use declaration order and preserve absent fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Boolean truth.
    Boolean(bool),
    /// Exact integer, scaled decimal or rational in reduced form.
    Number(Rational),
    /// Scalar sequence.
    Text(String),
    /// Unordered label.
    State(String),
    /// Decoded bytes.
    Octets(Vec<u8>),
    /// Valid UTC second in canonical notation.
    Utc(String),
    /// Ordered elements.
    Sequence(Vec<Self>),
    /// One slot per declaration. None means absent.
    Record(Vec<Option<Self>>),
    /// Selected alternative and payload.
    Choice(String, Box<Self>),
    /// Present null.
    Null,
}

/// A complete typed result. Equality requires the exact schema text and
/// the same mathematical value, including all constructor discriminants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    schema: Declaration,
    value: Value,
}

impl Typed {
    /// Return the checked declaration with its structural paths.
    #[must_use]
    pub const fn declaration(&self) -> &Declaration {
        &self.schema
    }

    /// Apply the outward mapping. Keep the declaration to recover type identity.
    #[must_use]
    pub const fn outward(&self) -> &Value {
        &self.value
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    Native,
    Csv,
    Tree,
}

fn array(input: &Json) -> Result<&[Json]> {
    input
        .as_array()
        .map(Vec::as_slice)
        .ok_or(Error::Type("array required"))
}

fn alternative<'a>(cases: &'a [(String, Domain)], key: &str) -> Result<&'a Domain> {
    cases
        .iter()
        .find(|(name, _)| name == key)
        .map(|pair| &pair.1)
        .ok_or(Error::Type("unknown alternative"))
}

impl Engine<'_, '_> {
    /// Interpret one profile 01 source using exact numeric tokens and the supplied S.
    ///
    /// # Errors
    /// Rejects schema, JSON, type, resource and cancellation failures.
    pub fn from_json(&mut self, text: &str, source: &[u8]) -> Result<Typed> {
        let schema = self.declare(text)?;
        let native = self.parse(source, None)?;
        let value = self.interpret(&schema.root, &native, Form::Native)?;
        Ok(Typed { schema, value })
    }

    /// Interpret decoded profile 02 cells. Supply every row in order,
    /// after validating the CSV grammar. An empty matrix still needs a
    /// sequence of records with required atomic columns.
    ///
    /// # Errors
    /// Rejects a non-tabular declaration, wrong widths, invalid members,
    /// exhausted limits and cancellation.
    pub fn from_cells(&mut self, text: &str, rows: &[Vec<String>]) -> Result<Typed> {
        let schema = self.declare(text)?;
        let Domain::Sequence(record) = &schema.root else {
            return Err(Error::Schema("CSV sequence required"));
        };
        let Domain::Record(fields) = record.as_ref() else {
            return Err(Error::Schema("CSV record required"));
        };
        if fields.iter().any(|f| {
            !f.required
                || matches!(
                    f.domain,
                    Domain::Record(_)
                        | Domain::Choice(_)
                        | Domain::Nullable(_)
                        | Domain::Sequence(_)
                )
        }) {
            return Err(Error::Schema("required atomic CSV fields only"));
        }
        let mut values = Vec::new();
        for row in rows {
            self.visit()?;
            if row.len() != fields.len() {
                return Err(Error::Type("CSV width"));
            }
            let mut slots = Vec::new();
            for (field, cell) in fields.iter().zip(row) {
                self.budget.charge(1, cell.len())?;
                slots.push(Some(self.atom(
                    &field.domain,
                    &Json::String(cell.clone()),
                    Form::Csv,
                )?));
            }
            values.push(Value::Record(slots));
        }
        Ok(Typed {
            schema,
            value: Value::Sequence(values),
        })
    }

    /// Apply the inward map under S. Require an exact round trip through the tree.
    ///
    /// # Errors
    /// Rejects invalid declarations, inexact rescaling, invalid components,
    /// exhausted limits and cancellation.
    pub fn inward(&mut self, text: &str, value: &Value) -> Result<Typed> {
        let schema = self.declare(text)?;
        let tree = self.render(&schema.root, value, true)?;
        let actual = self.interpret(&schema.root, &tree, Form::Tree)?;
        if &actual != value {
            return Err(Error::Type("inexact inward map"));
        }
        Ok(Typed {
            schema,
            value: actual,
        })
    }

    /// Read one gpd-values document under an optional independent schema pin.
    ///
    /// # Errors
    /// Rejects an invalid wrapper, pin mismatch, noncanonical tree, domain
    /// violation, exceeded limit or cancellation.
    pub fn read_view(&mut self, source: &[u8], expected: Option<&str>) -> Result<Typed> {
        let wrapper = self.parse(source, Some(Error::Schema("invalid typed JSON")))?;
        let [
            Json::String(token),
            Json::String(pin),
            Json::String(text),
            tree,
        ] = wrapper.as_array().map_or_default(Vec::as_slice)
        else {
            return Err(Error::Schema("typed wrapper"));
        };
        if token != TOKEN {
            return Err(Error::Schema("unsupported mapping"));
        }
        if digest(text.as_bytes()) != *pin || expected.is_some_and(|p| p != pin) {
            return Err(Error::Bind("schema pin mismatch"));
        }
        let schema = self.declare(text)?;
        let value = self.interpret(&schema.root, tree, Form::Tree)?;
        if !self.render(&schema.root, &value, true)?.same_text(tree) {
            return Err(Error::Type("noncanonical tree"));
        }
        Ok(Typed { schema, value })
    }

    /// Emit a complete gpd-values document with exact S and its pin.
    ///
    /// # Errors
    /// Returns resource, domain or cancellation errors under the active limits.
    pub fn write_view(&mut self, typed: &Typed) -> Result<String> {
        let schema = self.declare(typed.schema.text())?;
        let tree = self.render(&schema.root, &typed.value, true)?;
        self.write(&Json::Array(vec![
            Json::from(TOKEN),
            Json::String(schema.pin()),
            Json::String(schema.text),
            tree,
        ]))
    }

    /// Produce a JSON representative in declaration order and reapply the
    /// mapping before returning it. Original syntax requires a separate witness.
    ///
    /// # Errors
    /// Rejects an inexact inverse, a representative exceeding the digit
    /// ceiling, other exhausted limits and cancellation.
    pub fn representative(&mut self, typed: &Typed) -> Result<String> {
        let schema = self.declare(typed.schema.text())?;
        let native = self.render(&schema.root, &typed.value, false)?;
        let json = self.write(&native)?;
        let reopened = self.from_json(typed.schema.text(), json.as_bytes())?;
        if &reopened != typed {
            return Err(Error::Type("inverse changed typed value"));
        }
        Ok(json)
    }

    fn interpret(&mut self, t: &Domain, v: &Json, form: Form) -> Result<Value> {
        self.visit()?;
        match t {
            Domain::Nullable(child) => {
                if matches!(v, Json::Null) {
                    Ok(Value::Null)
                } else {
                    self.interpret(child, v, form)
                }
            }
            Domain::Sequence(child) => Ok(Value::Sequence(
                array(v)?
                    .iter()
                    .map(|item| self.interpret(child, item, form))
                    .collect::<Result<_>>()?,
            )),
            Domain::Choice(cases) => {
                let [Json::String(label), payload] = array(v)? else {
                    return Err(Error::Type("choice pair required"));
                };
                let value = self.interpret(alternative(cases, label)?, payload, form)?;
                Ok(Value::Choice(label.clone(), Box::new(value)))
            }
            Domain::Record(fields) => {
                let mut slots = Vec::new();
                let mut members = if form == Form::Tree {
                    BTreeMap::new()
                } else {
                    v.as_object()
                        .ok_or(Error::Type("object required"))?
                        .iter()
                        .collect()
                };
                for (i, field) in fields.iter().enumerate() {
                    self.visit()?;
                    let item = if form == Form::Tree {
                        let items = array(v)?;
                        if items.len() != fields.len() {
                            return Err(Error::Type("wrong slot count"));
                        }
                        match array(&items[i])? {
                            [] => None,
                            [item] => Some(item),
                            _ => return Err(Error::Type("invalid record slot")),
                        }
                    } else {
                        members.remove(&field.name)
                    };
                    if item.is_none() && field.required {
                        return Err(Error::Type("absent required component"));
                    }
                    slots.push(
                        item.map(|x| self.interpret(&field.domain, x, form))
                            .transpose()?,
                    );
                }
                if !members.is_empty() {
                    return Err(Error::Type("undeclared member"));
                }
                Ok(Value::Record(slots))
            }
            _ => self.atom(t, v, form),
        }
    }

    fn render(&mut self, t: &Domain, value: &Value, tree: bool) -> Result<Json> {
        self.visit()?;
        match (t, value) {
            (Domain::Nullable(_), Value::Null) => Ok(Json::Null),
            (Domain::Nullable(child), _) => self.render(child, value, tree),
            (Domain::Sequence(child), Value::Sequence(items)) => Ok(Json::Array(
                items
                    .iter()
                    .map(|item| self.render(child, item, tree))
                    .collect::<Result<_>>()?,
            )),
            (Domain::Choice(cases), Value::Choice(label, v)) => {
                self.budget.charge(0, label.len())?;
                let child = alternative(cases, label)?;
                Ok(Json::Array(vec![
                    Json::String(label.clone()),
                    self.render(child, v, tree)?,
                ]))
            }
            (Domain::Record(fields), Value::Record(values)) if fields.len() == values.len() => {
                let mut object = Object::new();
                let mut slots = Vec::new();
                for (field, v) in fields.iter().zip(values) {
                    self.visit()?;
                    if v.is_none() && field.required {
                        return Err(Error::Type("absent required component"));
                    }
                    let payload = v
                        .as_ref()
                        .map(|x| self.render(&field.domain, x, tree))
                        .transpose()?;
                    if tree {
                        slots.push(Json::Array(payload.into_iter().collect()));
                    } else if let Some(item) = payload {
                        self.budget.charge(0, field.name.len())?;
                        object.push(field.name.clone(), item);
                    }
                }
                Ok(if tree {
                    Json::Array(slots)
                } else {
                    Json::Object(object)
                })
            }
            _ => self.render_atom(t, value, tree),
        }
    }
}
