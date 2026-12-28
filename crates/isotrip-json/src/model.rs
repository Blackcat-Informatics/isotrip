// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::ops::Range;

use purrdf_core::ContentDigest;

/// A caller-named UTF-8 JSON source. Its IRI is validated by [`crate::analyze`].
#[derive(Clone, Copy, Debug)]
pub struct SourceDocument<'a> {
    /// Absolute source IRI, independent of the derived document identity.
    pub id: &'a str,
    /// Original bytes, including leading and trailing whitespace.
    pub bytes: &'a [u8],
}

pub use isotrip_tree::{Kind, Value};

/// A validated, immutable model borrowing its source. Construction is only through
/// [`crate::analyze`], so projection cannot accept fabricated offsets or paths.
#[derive(Clone, Debug)]
pub struct Document<'a> {
    pub(crate) source: SourceDocument<'a>,
    pub(crate) tree: isotrip_tree::Tree<'a>,
    pub(crate) digest: ContentDigest,
    pub(crate) id: String,
    pub(crate) profile_id: ContentDigest,
}

impl<'a> Document<'a> {
    /// Content-addressed RDF document IRI.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
    /// The caller's original source descriptor.
    #[must_use]
    pub const fn source(&self) -> SourceDocument<'a> {
        self.source
    }
    /// Original JSON, without normalization or a second owned copy.
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.tree.text()
    }
    /// Every value occurrence, in document preorder.
    #[must_use]
    pub fn values(&self) -> &[Value] {
        self.tree.values()
    }
    /// Maximal byte runs outside scalar lexical spans, in ascending order.
    #[must_use]
    pub fn structure(&self) -> &[Range<usize>] {
        self.tree.structure()
    }
    /// SHA-256 digest of the original bytes.
    #[must_use]
    pub const fn digest(&self) -> ContentDigest {
        self.digest
    }
}
