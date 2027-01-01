// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Structural domains separate optional membership, null and alternative identity.

use super::{Declaration, Domain, Engine, Error, Field, Json, Rational, Result, TOKEN, digest};
use purrdf_lex::json::Object;
use std::{collections::BTreeMap, iter::Peekable};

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
    /// Valid UTC millisecond in canonical notation.
    Instant(String),
    /// Ordered elements.
    Sequence(Vec<Self>),
    /// One slot per declaration. None means absent.
    Record(Vec<Option<Self>>),
    /// Selected alternative and payload.
    Choice(String, Box<Self>),
    /// Present null.
    Null,
}

impl Value {
    /// The number of values inside this one, at every depth.
    #[must_use]
    pub fn inside(&self) -> usize {
        let each = |child: &Self| 1 + child.inside();
        match self {
            Self::Sequence(items) => items.iter().map(each).sum(),
            Self::Record(slots) => slots.iter().flatten().map(each).sum(),
            Self::Choice(_, payload) => each(payload),
            _ => 0,
        }
    }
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
    Tree,
}

fn array(input: &Json) -> Result<&[Json]> {
    input
        .as_array()
        .map(Vec::as_slice)
        .ok_or(Error::Type("array required"))
}

// Object members in source order. Members that follow the declaration are
// matched in place; the first out-of-order field indexes the remainder.
struct Members<'v, I: Iterator<Item = (&'v String, &'v Json)>> {
    ordered: Peekable<I>,
    keyed: Option<BTreeMap<&'v str, &'v Json>>,
}

impl<'v, I: Iterator<Item = (&'v String, &'v Json)>> Members<'v, I> {
    fn take(&mut self, name: &str) -> Option<&'v Json> {
        if self.keyed.is_none() {
            if let Some((_, value)) = self.ordered.next_if(|(key, _)| *key == name) {
                return Some(value);
            }
            let rest = self
                .ordered
                .by_ref()
                .map(|(key, value)| (key.as_str(), value));
            self.keyed = Some(rest.collect());
        }
        self.keyed.as_mut()?.remove(name)
    }

    // Whether any member is left unmatched by a declared field.
    fn remain(&mut self) -> bool {
        match &self.keyed {
            Some(keyed) => !keyed.is_empty(),
            None => self.ordered.peek().is_some(),
        }
    }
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
        self.from_records(text, rows)
    }

    /// Interpret decoded profile 02 records without copying their cells.
    /// Each row yields its cells in column order. Admission, charges and
    /// refusals are those of [`Self::from_cells`] over the same cells.
    ///
    /// # Errors
    /// Rejects a non-tabular declaration, wrong widths, invalid members,
    /// exhausted limits and cancellation.
    pub fn from_records<R>(&mut self, text: &str, rows: R) -> Result<Typed>
    where
        R: IntoIterator,
        R::Item: IntoIterator,
        <R::Item as IntoIterator>::IntoIter: ExactSizeIterator,
        <R::Item as IntoIterator>::Item: AsRef<str>,
    {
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
        let rows = rows.into_iter();
        // Each row costs an item, so the remaining budget bounds the rows kept.
        let mut values = Vec::with_capacity(rows.size_hint().0.min(self.budget.remaining().items));
        for row in rows {
            self.visit()?;
            let cells = row.into_iter();
            if cells.len() != fields.len() {
                return Err(Error::Type("CSV width"));
            }
            let mut slots = Vec::with_capacity(fields.len());
            for (field, cell) in fields.iter().zip(cells) {
                let cell = cell.as_ref();
                self.budget.charge(1, cell.len())?;
                slots.push(Some(self.text_atom(&field.domain, cell, Form::Native)?));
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
        let value = self.read_tree(&schema.root, tree)?;
        Ok(Typed { schema, value })
    }

    /// Read the canonical tree of one value of an embedded type.
    ///
    /// # Errors
    /// Rejects a noncanonical tree, a value outside the domain, exhausted
    /// limits and cancellation.
    pub fn read_tree(&mut self, domain: &Domain, tree: &Json) -> Result<Value> {
        let value = self.interpret(domain, tree, Form::Tree)?;
        if !self.render(domain, &value, true)?.same_text(tree) {
            return Err(Error::Type("noncanonical tree"));
        }
        Ok(value)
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

    pub(super) fn interpret(&mut self, t: &Domain, v: &Json, form: Form) -> Result<Value> {
        self.visit()?;
        match t {
            Domain::Nullable(child) => {
                if v.is_null() {
                    Ok(Value::Null)
                } else {
                    self.interpret(child, v, form)
                }
            }
            Domain::Sequence(child) => {
                let items = array(v)?;
                self.hold::<Value>(items.len())?;
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.interpret(child, item, form)?);
                }
                Ok(Value::Sequence(values))
            }
            Domain::Choice(cases) => {
                let [Json::String(label), payload] = array(v)? else {
                    return Err(Error::Type("choice pair required"));
                };
                self.search(cases.len())?;
                self.hold::<Value>(1)?;
                self.hold::<u8>(label.len())?;
                let value = self.interpret(alternative(cases, label)?, payload, form)?;
                Ok(Value::Choice(label.clone(), Box::new(value)))
            }
            Domain::Record(fields) => self.record(fields, v, form),
            _ => self.atom(t, v, form),
        }
    }

    fn record(&mut self, fields: &[Field], v: &Json, form: Form) -> Result<Value> {
        self.hold::<Option<Value>>(fields.len())?;
        let mut slots = Vec::with_capacity(fields.len());
        let mut members = if form == Form::Tree {
            None
        } else {
            let object = v.as_object().ok_or(Error::Type("object required"))?;
            Some(Members {
                ordered: object.iter().peekable(),
                keyed: None,
            })
        };
        for (i, field) in fields.iter().enumerate() {
            self.visit()?;
            let item = if let Some(members) = &mut members {
                members.take(&field.name)
            } else {
                let items = array(v)?;
                if items.len() != fields.len() {
                    return Err(Error::Type("wrong slot count"));
                }
                match array(&items[i])? {
                    [] => None,
                    [item] => Some(item),
                    _ => return Err(Error::Type("invalid record slot")),
                }
            };
            if item.is_none() && field.required {
                return Err(Error::Type("absent required component"));
            }
            slots.push(
                item.map(|x| self.interpret(&field.domain, x, form))
                    .transpose()?,
            );
        }
        if members.as_mut().is_some_and(Members::remain) {
            return Err(Error::Type("undeclared member"));
        }
        Ok(Value::Record(slots))
    }

    pub(super) fn render(&mut self, t: &Domain, value: &Value, tree: bool) -> Result<Json> {
        self.visit()?;
        match (t, value) {
            (Domain::Nullable(_), Value::Null) => Ok(Json::Null),
            (Domain::Nullable(child), _) => self.render(child, value, tree),
            (Domain::Sequence(child), Value::Sequence(items)) => {
                self.hold_tree(items.len())?;
                let mut rendered = Vec::with_capacity(items.len());
                for item in items {
                    rendered.push(self.render(child, item, tree)?);
                }
                Ok(Json::Array(rendered))
            }
            (Domain::Choice(cases), Value::Choice(label, v)) => {
                self.budget.charge(0, label.len())?;
                self.search(cases.len())?;
                self.hold_tree(2)?;
                let child = alternative(cases, label)?;
                Ok(Json::Array(vec![
                    Json::String(label.clone()),
                    self.render(child, v, tree)?,
                ]))
            }
            (Domain::Record(fields), Value::Record(values)) if fields.len() == values.len() => {
                // One array for each member, and the value in each present one.
                self.hold_tree(fields.len() + values.iter().flatten().count())?;
                let (mut object, mut slots) = if tree {
                    (Object::new(), Vec::with_capacity(fields.len()))
                } else {
                    (Object::with_capacity(fields.len()), Vec::new())
                };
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
