// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Checks of one native RDF term: the label of a blank node and the identity
//! of a literal. `purrdf-rdf` applies the same two checks and keeps them
//! private to its crate, so this module carries them. Each refusal has the
//! text and the structured record that `purrdf-rdf` gives it.

use std::{error::Error, fmt};

use purrdf_core::{RdfLiteral, RdfTextDirection};
use purrdf_hash::error::{ErrorValue, ErrorVisitor, StructuredError};
use purrdf_iri::langtag;
use purrdf_iri::vocab::rdf::LANG_STRING as RDF_LANG_STRING;
use purrdf_lex::allocation::{Memory, Resident, StorageError};

/// The input that a term check refused, with the original refusal.
#[derive(Debug)]
pub(super) enum InvalidInput {
    Iri {
        field: &'static str,
        value: String,
        cause: purrdf_iri::IriError,
    },
    Language {
        tag: String,
        cause: langtag::LanguageTagError,
    },
}

impl fmt::Display for InvalidInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Iri {
                field,
                value,
                cause,
            } => {
                let code = cause.diagnostic_code();
                write!(f, "{field} must be an absolute IRI: {code}: ")?;
                if matches!(cause, purrdf_iri::IriError::NonAbsoluteBase(_)) {
                    write!(
                        f,
                        "`{value}` is a relative IRI reference. A \
                        projection configuration is not an RDF document and has no base of its own, so \
                        there is nothing to resolve it against: write the value in absolute form, with a \
                        scheme"
                    )
                } else {
                    cause.fmt(f)
                }
            }
            Self::Language { tag, cause } => write!(f, "invalid language tag {tag:?}: {cause}"),
        }
    }
}

impl Error for InvalidInput {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Iri { cause, .. } => Some(cause),
            Self::Language { cause, .. } => Some(cause),
        }
    }
}

impl StructuredError for InvalidInput {
    purrdf_hash::error_visit! {
        Iri { field, value, cause } => "projection-invalid-iri" {
            "field" => Text(field), "value" => Text(value), "cause" => Cause(cause)
        },
        Language { tag, cause } => "projection-invalid-language" {
            "tag" => Text(tag), "cause" => Cause(cause)
        },
    }
}

/// A native RDF term that is malformed or invalid in its position.
#[derive(Debug)]
pub(super) enum TermError {
    /// The term breaks a rule that the message states.
    Rule(String),
    /// A datatype IRI or a language tag is not valid.
    Input(InvalidInput),
    /// Storage for the refused input was itself refused.
    Storage(StorageError),
}

impl TermError {
    fn term(message: impl Into<String>) -> Self {
        Self::Rule(message.into())
    }

    fn invalid_language(tag: &str, cause: langtag::LanguageTagError) -> Self {
        match Memory::new(&mut Resident).string(tag) {
            Ok(tag) => Self::Input(InvalidInput::Language { tag, cause }),
            Err(error) => Self::Storage(error),
        }
    }
}

impl From<StorageError> for TermError {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

impl fmt::Display for TermError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rule(message) => write!(f, "projection term error: {message}"),
            Self::Input(input) => write!(f, "projection term error: {input}"),
            Self::Storage(cause) => write!(f, "projection storage error: {cause}"),
        }
    }
}

impl Error for TermError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Rule(_) => None,
            Self::Input(input) => Some(input),
            Self::Storage(cause) => Some(cause),
        }
    }
}

impl StructuredError for TermError {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        let (kind, message, cause): (_, &str, Option<&dyn StructuredError>) = match self {
            Self::Rule(message) => ("term", message, None),
            Self::Input(input) => {
                let message = match input {
                    InvalidInput::Iri { field, .. } => field,
                    InvalidInput::Language { .. } => "language",
                };
                ("term", message, Some(input))
            }
            Self::Storage(cause) => ("storage", "native projection storage refused", Some(cause)),
        };
        visitor.variant("rdf-projection");
        visitor.value(Some("kind"), ErrorValue::Code(kind));
        visitor.value(Some("message"), ErrorValue::Text(message));
        visitor.value(Some("path"), ErrorValue::Absent);
        visitor.value(
            Some("cause"),
            cause.map_or(ErrorValue::Absent, ErrorValue::Cause),
        );
        visitor.value(Some("source_type"), ErrorValue::Absent);
    }
}

/// Check that `value` is an absolute IRI and name `field` in the refusal.
fn validate_absolute_iri(value: &str, field: &'static str) -> Result<(), TermError> {
    use purrdf_iri::{IriError, IriReadError};
    let mut resident = Resident;
    let mut memory = Memory::new(&mut resident);
    let cause = match purrdf_iri::is_absolute_with_memory(value, &mut memory) {
        Ok(true) => return Ok(()),
        Ok(false) => IriError::NonAbsoluteBase(memory.string(value)?),
        Err(IriReadError::Lexical(cause)) => cause,
        Err(IriReadError::Storage(cause)) => return Err(cause.into()),
    };
    Err(TermError::Input(InvalidInput::Iri {
        field,
        value: memory.string(value)?,
        cause,
    }))
}

pub(super) fn validate_blank_label(label: &str) -> Result<(), TermError> {
    if label.is_empty() || label.chars().any(char::is_control) {
        Err(TermError::term(
            "blank-node label must be non-empty and control-free",
        ))
    } else {
        Ok(())
    }
}

pub(super) fn validate_literal_identity(
    datatype: &str,
    language: Option<&str>,
    direction: Option<RdfTextDirection>,
) -> Result<(), TermError> {
    validate_absolute_iri(datatype, "literal datatype")?;
    if direction.is_some() && language.is_none() {
        return Err(TermError::term(
            "an RDF 1.2 literal direction requires a language tag",
        ));
    }
    if let Some(language) = language {
        validate_language_tag(language)?;
        if !langtag::is_identity_folded(language) {
            return Err(TermError::term(
                "language tag must use lowercase canonical form",
            ));
        }
        let expected = RdfLiteral::language_datatype_iri(direction);
        if datatype != expected {
            return Err(TermError::term(format!(
                "language-tagged literals must use datatype {expected}"
            )));
        }
    } else if datatype == RDF_LANG_STRING
        || datatype == RdfLiteral::language_datatype_iri(Some(RdfTextDirection::Ltr))
    {
        return Err(TermError::term(
            "language string datatypes require a language tag",
        ));
    }
    Ok(())
}

/// The language tag of a literal, read under the bounded concrete-syntax
/// profile of [`purrdf_iri::langtag`]: the tags that every native codec
/// accepts.
fn validate_language_tag(tag: &str) -> Result<(), TermError> {
    langtag::parse_with(tag, langtag::Profile::ConcreteSyntaxLangtagBounded)
        .map(|_| ())
        .map_err(|error| TermError::invalid_language(tag, error))
}
