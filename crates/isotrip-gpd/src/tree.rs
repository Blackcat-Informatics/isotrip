// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The one text of a type expression and of a value that another declaration embeds.

use super::{Domain, Engine, Error, NESTING, Result, Value, quote, value::Form};
use std::fmt::{self, Write};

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
        let mut out = String::with_capacity(self.width());
        // Neither a string nor a count refuses a write.
        let _ = self.spell(&mut out);
        out
    }

    /// The octets of [`Self::expression`], without building it.
    #[must_use]
    pub fn width(&self) -> usize {
        let mut width = Width(0);
        let _ = self.spell(&mut width);
        width.0
    }

    fn spell(&self, out: &mut impl Write) -> fmt::Result {
        let tag = match self {
            Self::Boolean => "boolean",
            Self::Integer => "integer",
            Self::Range(..) => "range",
            Self::Scaled(..) => "scaled",
            Self::Rational => "rational",
            Self::Text => "text",
            Self::Enum(_) => "enum",
            Self::Octets => "octets",
            Self::Utc => "utc",
            Self::Instant => "instant",
            Self::Sequence(_) => "sequence",
            Self::Record(_) => "record",
            Self::Choice(_) => "choice",
            Self::Nullable(_) => "nullable",
        };
        out.write_char('[')?;
        quote(out, tag)?;
        match self {
            Self::Range(low, high) => {
                write!(out, ",\"{low}\",\"{high}\"")?;
            }
            Self::Scaled(scale, low, high) => {
                write!(out, ",\"{scale}\",\"{low}\",\"{high}\"")?;
            }
            Self::Enum(labels) => {
                for label in labels {
                    out.write_char(',')?;
                    quote(out, label)?;
                }
            }
            Self::Sequence(item) | Self::Nullable(item) => {
                out.write_char(',')?;
                item.spell(out)?;
            }
            Self::Record(fields) => {
                for field in fields {
                    out.write_str(",[")?;
                    quote(out, &field.name)?;
                    out.write_str(if field.required { ",\"!\"," } else { ",\"?\"," })?;
                    field.domain.spell(out)?;
                    out.write_char(']')?;
                }
            }
            Self::Choice(cases) => {
                for (label, case) in cases {
                    out.write_str(",[")?;
                    quote(out, label)?;
                    out.write_char(',')?;
                    case.spell(out)?;
                    out.write_char(']')?;
                }
            }
            _ => (),
        }
        out.write_char(']')
    }
}

/// Counts the octets of a text that is not stored.
struct Width(usize);

impl Write for Width {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0 = self.0.saturating_add(text.len());
        Ok(())
    }
}

impl Engine<'_, '_> {
    /// Read the text that [`Self::write_text`] gives a value, and no other text.
    ///
    /// # Errors
    /// Rejects any other text, exhausted limits and cancellation.
    pub fn read_text(&mut self, domain: &Domain, text: &str) -> Result<Value> {
        let value = if domain.composite() {
            // The parser admits the depth of every type, so a deeper tree has no type.
            let tree = self
                .parse(text.as_bytes(), Some(Error::Type("invalid tree")))
                .map_err(|refusal| match refusal {
                    Error::Limit(NESTING) => Error::Type("tree deeper than any type"),
                    other => other,
                })?;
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
        if domain.composite() || matches!(domain, Domain::Boolean) {
            let rendered = self.render(domain, value, tree)?;
            return self.write(&rendered);
        }
        self.visit()?;
        self.atom_text(domain, value, tree)
    }
}
