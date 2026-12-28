// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{Header, MimeError, Part, Problem, Structure};
use purrdf_core::{ContentDigest, content_store::ContentHasher, cover::ByteCover};
/// Caller-owned original message bytes and absolute source identifier.
#[derive(Clone, Copy, Debug)]
pub struct SourceDocument<'a> {
    /// Absolute caller source identity.
    pub id: &'a str,
    /// Exact original bytes, irrespective of encoding or conformance.
    pub bytes: &'a [u8],
}

/// Exact deterministic decoded attachment bytes and their replicable identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedAttachment {
    /// Decoded octets, with no newline or charset conversion.
    pub bytes: Vec<u8>,
    /// The shared content digest of those decoded octets.
    pub digest: ContentDigest,
}

/// Lossless flat MIME model borrowing original source, with one verified cover.
#[derive(Debug)]
pub struct Document<'a> {
    /// Exact caller source descriptor.
    pub(crate) source: SourceDocument<'a>,
    /// Complete byte partition emitted under the shared cover law.
    pub(crate) cover: ByteCover<'a>,
    pub(crate) tree: isotrip_parts::Document<'a>,
    pub(crate) id: String,
    pub(crate) profile_id: ContentDigest,
    pub(crate) quad_limit: usize,
}

impl<'a> Document<'a> {
    /// Exact original source bound to this analyzed document.
    #[must_use]
    pub const fn source(&self) -> SourceDocument<'a> {
        self.source
    }

    /// Verified original-byte partition established during analysis.
    #[must_use]
    pub const fn cover(&self) -> &ByteCover<'a> {
        &self.cover
    }

    /// Part occurrences in canonical source traversal order.
    #[must_use]
    pub fn parts(&self) -> &[Part] {
        self.tree.parts()
    }

    /// Ordered original header occurrences, including repeats and defects.
    #[must_use]
    pub fn headers(&self) -> &[Header] {
        self.tree.headers()
    }

    /// Original preamble, delimiter and epilogue occurrences.
    #[must_use]
    pub fn structures(&self) -> &[Structure] {
        self.tree.framing()
    }

    /// Typed observations of defects in the unchanged source.
    #[must_use]
    pub fn problems(&self) -> &[Problem] {
        self.tree.problems()
    }

    /// Deterministic document identity bound to source/profile/content.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Reproduce a part's decoded attachment directly from covered bytes,
    /// including an attached message whose internal structure has children.
    /// Filename and containing-message identity do not enter its content digest.
    ///
    /// # Errors
    /// Refuses unknown parts, unknown/conflicting encodings or broken
    /// transfer syntax. No partial decoded payload is returned.
    pub fn decoded_attachment(&self, part: usize) -> Result<DecodedAttachment, MimeError> {
        self.parts().get(part).ok_or(MimeError::UnknownPart(part))?;
        let bytes = self
            .tree
            .decode(part)
            .map_err(|(at, cause)| MimeError::Transfer { part, at, cause })?;
        let digest = ContentDigest::of(&bytes);
        Ok(DecodedAttachment { bytes, digest })
    }

    /// Compute the attachment identity without retaining its decoded payload.
    pub(crate) fn decoded_digest(
        &self,
        index: usize,
    ) -> Result<ContentDigest, isotrip_parts::DecodeError<'_>> {
        let mut hasher = ContentHasher::default();
        self.tree.visit(index, |bytes| hasher.update(bytes))?;
        Ok(hasher.finish())
    }

    /// Cover a nested part's exact original octets under the shared identity
    /// emitter. Its model coordinates remain absolute in the containing source;
    /// this independent cover uses coordinates relative to the nested bytes.
    ///
    /// # Errors
    /// Refuses an unknown part.
    pub fn part_cover(&self, part: usize) -> Result<ByteCover<'_>, MimeError> {
        let entry = self.parts().get(part).ok_or(MimeError::UnknownPart(part))?;
        Ok(ByteCover::identity(&self.source.bytes[entry.span.clone()]))
    }
}
