// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Registered losses for semantic exports of a logical unit.

/// Source covers and membership loss.
pub const ASSET: (&str, &str) = (
    "source-cover-omitted",
    "Source bytes and asset membership are absent from the projection.",
);
/// Term kind loss.
pub const TERM: (&str, &str) = (
    "rdf-term-spelling",
    "Readable cells cannot distinguish all RDF term kinds.",
);
/// Datatype loss.
pub const DATATYPE: (&str, &str) = ("rdf-datatype-omitted", "A literal loses its datatype.");
/// Language loss.
pub const LANGUAGE: (&str, &str) = ("rdf-language-omitted", "A literal loses its language tag.");
/// Direction loss.
pub const DIRECTION: (&str, &str) = (
    "rdf-direction-omitted",
    "A literal loses its base direction.",
);
/// Empty named graph loss.
pub const EMPTY: (&str, &str) = (
    "rdf-empty-graph-omitted",
    "No assertion represents this named graph.",
);
/// Triple term loss.
pub const TRIPLE: (&str, &str) = ("rdf-triple-display", "A triple term becomes display text.");
/// Unmatched assertion loss.
pub const UNMAPPED: (&str, &str) = (
    "unmapped-assertion",
    "No selected field carries this assertion.",
);
/// Record identity loss.
pub const IDENTITY: (&str, &str) = (
    "record-identity-omitted",
    "The record omits its subject and graph identity.",
);
/// Missing value loss.
pub const MISSING: (&str, &str) = (
    "missing-field-empty",
    "An absent value becomes an empty string.",
);
/// Record schema loss.
pub const SCHEMA: (&str, &str) = (
    "record-schema-omitted",
    "Field types and nullability are absent from the record projection.",
);

/// Null cell loss.
pub const NULL: (&str, &str) = ("null-cell-empty", "A null cell becomes an empty string.");
/// List boundaries and item nullability loss.
pub const LIST: (&str, &str) = (
    "list-cell-joined",
    "A list becomes comma-separated display text.",
);

/// The registered loss of an export that `code` names.
#[must_use]
pub fn registered(code: &str) -> Option<(&'static str, &'static str)> {
    EXPORT.iter().copied().find(|(name, _)| *name == code)
}

pub(super) const EXPORT: &[(&str, &str)] = &[
    ASSET, TERM, DATATYPE, LANGUAGE, DIRECTION, EMPTY, TRIPLE, UNMAPPED, IDENTITY, MISSING, SCHEMA,
    NULL, LIST,
];
