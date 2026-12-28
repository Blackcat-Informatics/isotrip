// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Structural event mappings for typed items and expanded element names.
pub mod elements;
pub mod items;
mod operation;

/// A physical representation that the selected mapping cannot admit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Physical depth exceeded.
    Depth,
    /// Layout comparisons exhausted the work allowance.
    Work,
    /// Text among ordered children.
    Run,
    /// A document type declaration.
    DocumentType,
    /// A simple value outside the typed vocabulary.
    Simple,
    /// An unrecognized tag.
    Tag,
    /// An optional projection onto a concrete item.
    Optional,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "unsupported representation {self:?}")
    }
}
impl std::error::Error for Refusal {}
impl purrdf_hash::error::StructuredError for Refusal {
    purrdf_hash::error_visit! {
        Depth => "event-depth" {},
        Work => "event-work" {},
        Run => "event-character-run" {},
        DocumentType => "event-document-type" {},
        Simple => "event-simple" {},
        Tag => "event-tag" {},
        Optional => "event-optional" {},
    }
}

/// Classify a native mapping refusal without interpreting diagnostic text.
#[must_use]
pub fn refusal(error: &isotrip_value::ModelError) -> Option<Refusal> {
    use operation::elements::{SyntaxError, SyntaxFault};
    use std::error::Error as _;
    let cause = error.source()?;
    if let Some(native) = cause.downcast_ref::<SyntaxError>() {
        return match native.kind() {
            SyntaxFault::DepthLimit { .. } => Some(Refusal::Depth),
            SyntaxFault::Doctype => Some(Refusal::DocumentType),
            _ => None,
        };
    }
    cause
        .downcast_ref::<Refusal>()
        .copied()
        .or_else(|| items::refusal(cause))
}
