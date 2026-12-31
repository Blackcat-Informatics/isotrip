// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The one text of a type expression and of a value that another declaration embeds.

use super::{Domain, Engine, Error, Integer, Json, Result, Value, json, value::Form};

impl Domain {
    /// Whether a value of this domain holds values of others.
    #[must_use]
    pub const fn composite(&self) -> bool {
        matches!(
            self,
            Self::Sequence(_) | Self::Record(_) | Self::Choice(_) | Self::Nullable(_)
        )
    }

    /// The type expression in its one spelling without optional whitespace.
    /// Members and labels keep their order.
    #[must_use]
    pub fn expression(&self) -> String {
        json::write_compact(&self.to_json())
    }

    fn to_json(&self) -> Json {
        let tagged = |tag: &str, rest: Vec<Json>| {
            Json::Array(std::iter::once(Json::from(tag)).chain(rest).collect())
        };
        let bounds = |lo: &Integer, hi: &Integer| [lo, hi].map(|n| Json::String(n.to_string()));
        match self {
            Self::Boolean => tagged("boolean", vec![]),
            Self::Integer => tagged("integer", vec![]),
            Self::Range(lo, hi) => tagged("range", bounds(lo, hi).into()),
            Self::Scaled(scale, lo, hi) => {
                let mut rest = vec![Json::String(scale.to_string())];
                rest.extend(bounds(lo, hi));
                tagged("scaled", rest)
            }
            Self::Rational => tagged("rational", vec![]),
            Self::Text => tagged("text", vec![]),
            Self::Enum(labels) => {
                tagged("enum", labels.iter().cloned().map(Json::String).collect())
            }
            Self::Octets => tagged("octets", vec![]),
            Self::Utc => tagged("utc", vec![]),
            Self::Instant => tagged("instant", vec![]),
            Self::Sequence(item) => tagged("sequence", vec![item.to_json()]),
            Self::Nullable(item) => tagged("nullable", vec![item.to_json()]),
            Self::Record(fields) => tagged(
                "record",
                fields
                    .iter()
                    .map(|field| {
                        let mode = if field.required { "!" } else { "?" };
                        tagged(&field.name, vec![Json::from(mode), field.domain.to_json()])
                    })
                    .collect(),
            ),
            Self::Choice(cases) => tagged(
                "choice",
                cases
                    .iter()
                    .map(|(label, domain)| tagged(label, vec![domain.to_json()]))
                    .collect(),
            ),
        }
    }
}

impl Engine<'_, '_> {
    /// Read the text of a type expression that another declaration embeds.
    /// Unlike [`Self::declare`] this admits [`Domain::Instant`].
    ///
    /// # Errors
    /// Refuses malformed text and every expression that [`Self::domain_from_json`] refuses.
    pub fn embedded(&mut self, text: &str) -> Result<Domain> {
        let raw = self.parse(text.as_bytes(), Some(Error::Schema("invalid schema JSON")))?;
        self.domain_from_json(&raw)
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

    /// Read the text that [`Self::write_text`] gives a value, and no other text.
    ///
    /// # Errors
    /// Rejects any other text, exhausted limits and cancellation.
    pub fn read_text(&mut self, domain: &Domain, text: &str) -> Result<Value> {
        let value = if domain.composite() {
            let tree = self.parse(text.as_bytes(), Some(Error::Type("invalid tree")))?;
            self.interpret(domain, &tree, Form::Tree)?
        } else {
            self.budget.charge(1, text.len())?;
            self.text_atom(domain, text, Form::Tree)?
        };
        if self.write_text(domain, &value)? != text {
            return Err(Error::Type("noncanonical tree"));
        }
        Ok(value)
    }

    /// The canonical tree of one value as text. A composite value is JSON
    /// without optional whitespace, and an atom has no quotation marks.
    /// Under one domain, equal text is equal value.
    ///
    /// # Errors
    /// Rejects a value outside the domain, exhausted limits and cancellation.
    pub fn write_text(&mut self, domain: &Domain, value: &Value) -> Result<String> {
        self.write_form(domain, value, true)
    }

    /// Read an atom from its native spelling, such as `1.20` for a scaled
    /// value, and a composite value from its canonical text.
    ///
    /// # Errors
    /// Rejects a spelling outside the domain, exhausted limits and cancellation.
    pub fn read_spelling(&mut self, domain: &Domain, text: &str) -> Result<Value> {
        if domain.composite() {
            return self.read_text(domain, text);
        }
        self.budget.charge(1, text.len())?;
        self.text_atom(domain, text, Form::Native)
    }

    /// The spelling that [`Self::read_spelling`] reads. A scaled value has
    /// exactly the declared number of fractional digits.
    ///
    /// # Errors
    /// Rejects a value outside the domain, exhausted limits and cancellation.
    pub fn write_spelling(&mut self, domain: &Domain, value: &Value) -> Result<String> {
        self.write_form(domain, value, domain.composite())
    }

    fn write_form(&mut self, domain: &Domain, value: &Value, tree: bool) -> Result<String> {
        match &mut self.render(domain, value, tree)? {
            Json::String(text) if !domain.composite() => Ok(std::mem::take(text)),
            Json::Number(number) => Ok(number.lexeme().to_owned()),
            tree => self.write(tree),
        }
    }
}
