// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Source ranges, part ordering and the interpretation of body declarations.
use super::{Algorithm, Code, Feature};
use isotrip_value::Model;
use std::collections::BTreeSet;

/// Identity of ordered part trees with exact source coverage.
pub const PARTS: &str = "https://isotrip.dev/model/ordered-parts/1";

/// The five extents committed by a cover. Local ceilings can be smaller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Model)]
pub struct PartExtent {
    /// Length of the complete source in bytes.
    pub source_bytes: Option<u64>,
    /// Number of header occurrences across the source.
    pub headers: Option<u64>,
    /// Number of parts including the root.
    pub parts: Option<u64>,
    /// Maximum nesting depth, starting at zero.
    pub depth: Option<u64>,
    /// Maximum length of a physical line without the line ending.
    pub line_bytes: Option<u64>,
}

/// A case-insensitive token and the operation that interprets the body.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct TransferRule {
    /// Canonical lower case ASCII token.
    pub name: String,
    /// Decoder used on an occurrence.
    pub operation: Algorithm,
}

/// The physical traversal, declared body variants and cover identity.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct PartBinding {
    /// Source identifier used for a standalone document.
    pub source: String,
    /// Name committed to the identity of a cover.
    pub profile: String,
    /// Vocabulary base of the occurrence mapping.
    pub namespace: String,
    /// Profile bounds, independent of the caller's resource limits.
    pub extent: PartExtent,
    /// Operation when no transfer is declared.
    pub implicit: Algorithm,
    /// Admitted body declarations.
    pub transfers: Vec<TransferRule>,
    /// Ordered operations for scanning parts.
    pub read: Vec<Algorithm>,
    /// Reopen the exact source for a verified export.
    pub write: Vec<Algorithm>,
    /// Prohibited observations, including unknown declarations.
    pub exclusions: BTreeSet<Feature>,
}

impl PartBinding {
    pub(crate) fn check(&self) -> Result<(), Code> {
        let body =
            |op: Algorithm| matches!(op.contract().extension, Some((Algorithm::HeaderParts, _)));
        let mut names = BTreeSet::new();
        if self.profile.is_empty()
            || self.source.is_empty()
            || !self.namespace.ends_with(['#', '/'])
            || !body(self.implicit)
            || self.transfers.iter().any(|rule| {
                !body(rule.operation)
                    || rule.name.is_empty()
                    || !rule.name.bytes().all(|c| {
                        c.is_ascii_lowercase()
                            || c.is_ascii_digit()
                            || matches!(c, b'-' | b'_' | b'.' | b'+')
                    })
                    || !names.insert(&rule.name)
            })
            || self.exclusions.iter().any(|f| {
                !matches!(
                    f,
                    Feature::SevenBit
                        | Feature::EightBit
                        | Feature::BinaryTransfer
                        | Feature::Base64Transfer
                        | Feature::PrintableTransfer
                        | Feature::UnknownTransfer
                        | Feature::NestedParts
                )
            })
        {
            return Err(Code::Schema);
        }
        Ok(())
    }
}
