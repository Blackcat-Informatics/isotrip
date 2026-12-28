// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use isotrip_tree::assignment::{Key, Kind, Node, Statement};
use purrdf_core::ContentDigest;
use std::ops::Range;

/// Explicitly named original UTF-8 source.
#[derive(Clone, Copy, Debug)]
pub struct SourceDocument<'a> {
    /// Absolute source IRI.
    pub id: &'a str,
    /// Original bytes, including comments and line endings.
    pub bytes: &'a [u8],
}

/// Validated model; constructors are private so projection cannot trust forged
/// source ranges. Source text is borrowed and never rewritten.
#[derive(Clone, Debug)]
pub struct Document<'a> {
    pub(crate) source: SourceDocument<'a>,
    pub(crate) text: &'a str,
    pub(crate) nodes: Vec<Node>,
    pub(crate) statements: Vec<Statement>,
    pub(crate) keys: Vec<Key>,
    pub(crate) digest: ContentDigest,
    pub(crate) id: String,
    pub(crate) profile: ContentDigest,
    pub(crate) binding: isotrip_tree::documents::Binding,
}

impl<'a> Document<'a> {
    /// Content-addressed document IRI.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
    /// Original source descriptor.
    #[must_use]
    pub const fn source(&self) -> SourceDocument<'a> {
        self.source
    }
    /// Original bytes interpreted as UTF-8.
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.text
    }
    /// Semantic arena, rooted at index zero.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
    /// Authored statements in exact source order.
    #[must_use]
    pub fn statements(&self) -> &[Statement] {
        &self.statements
    }
    /// Every authored key token in source order, including inline dotted keys.
    #[must_use]
    pub fn keys(&self) -> &[Key] {
        &self.keys
    }
    /// Maximal source runs between scalar verbatim spans, in byte order. Together
    /// with the scalar spans these form the complete, nonoverlapping byte cover.
    pub fn structure(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        let mut end = 0;
        self.nodes
            .iter()
            .filter_map(|node| matches!(node.kind, Kind::Scalar(_)).then_some(node.span.clone()))
            .chain(std::iter::once(self.text.len()..self.text.len()))
            .filter_map(move |span| {
                let gap = end..span.start;
                end = span.end;
                (!gap.is_empty()).then_some(gap)
            })
    }
    /// Shared native digest of the original bytes.
    #[must_use]
    pub const fn digest(&self) -> ContentDigest {
        self.digest
    }
}
