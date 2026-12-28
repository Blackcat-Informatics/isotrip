// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ordered rectangular text and its spelling witness.
use crate::{Algorithm, Code, Feature};
use isotrip_value::Model;
use std::collections::BTreeSet;

/// Identity of rectangular text. An empty field is present, even when bare.
pub const MATRIX: &str = "https://isotrip.dev/model/text-matrix/1";

/// A candidate for recovering the spelling of an ordered text matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
pub enum Recovery {
    /// The inverse can reproduce every field and separator.
    Intrinsic,
    /// Retain one quoting choice per cell and the ending of each record.
    Residual,
    /// Retain the complete source.
    Archival,
    /// Permit spelling loss only with an explicit waiver.
    Irreversible,
}

/// The vocabulary of a transfer between the three representations of a matrix.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct MatrixMapping {
    /// Delimited source and its archival witness.
    pub text: String,
    /// Nested sequences of text.
    pub sequences: String,
    /// Column batches of text.
    pub batches: String,
    /// Mapping from delimited source to sequences.
    pub forward: String,
    /// Mapping from sequences to canonical delimited text.
    pub reverse: String,
    /// Mapping between sequences and batches in either direction.
    pub columns: String,
    /// Name of the preserved cell values.
    pub cells: String,
    /// Name of the distinction lost when the source spelling changes.
    pub spelling: String,
    /// Residual witness that records quoting and line endings.
    pub witness: String,
    /// Allowed methods, in preference order.
    pub recovery: Vec<Recovery>,
}

/// Controls for a rectangular text source and its record and matrix projections.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct MatrixBinding {
    /// ASCII field separator.
    pub delimiter: u8,
    /// Doubled ASCII quoting character.
    pub quote: u8,
    /// Write CRLF for a complete record, or LF if false.
    pub crlf: bool,
    /// Enclose every field of a matrix in quotes.
    pub quote_all: bool,
    /// Enclose empty cells of a named record in quotes.
    pub quote_empty: bool,
    /// Transfer and recovery contract.
    pub mapping: MatrixMapping,
    /// Operations that admit text.
    pub read: Vec<Algorithm>,
    /// Operations that render text.
    pub write: Vec<Algorithm>,
    /// Features refused under this definition.
    pub exclusions: BTreeSet<Feature>,
}

impl MatrixBinding {
    pub(crate) fn check(&self) -> Result<(), Code> {
        let m = &self.mapping;
        let names = [
            &m.text,
            &m.sequences,
            &m.batches,
            &m.forward,
            &m.reverse,
            &m.columns,
            &m.cells,
            &m.spelling,
            &m.witness,
        ];
        if self.delimiter == self.quote
            || ![self.delimiter, self.quote]
                .iter()
                .all(|c| c.is_ascii_graphic() || matches!(c, b' ' | b'\t'))
            || names.iter().enumerate().any(|(i, n)| {
                n.is_empty()
                    || names[..i].contains(n)
                    || !n
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            })
            || m.recovery.is_empty()
            || m.recovery
                .iter()
                .enumerate()
                .any(|(i, r)| m.recovery[..i].contains(r))
        {
            return Err(Code::Schema);
        }
        Ok(())
    }
}

impl Recovery {
    /// Lowercase name used in controls, reports and discovery.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Intrinsic => "intrinsic",
            Self::Residual => "residual",
            Self::Archival => "archival",
            Self::Irreversible => "irreversible",
        }
    }
}
