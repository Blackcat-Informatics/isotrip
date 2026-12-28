// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::MimeError;
pub use isotrip_format::PartExtent as Limits;
use purrdf_core::{BaseIri, ContentDigest};

/// An offered standard namespace, used only through explicit selection.
pub const STANDARD_NAMESPACE: &str = "https://w3id.org/purrdf/mime#";

pub(crate) const TERMS: [&str; 36] = [
    "Span",
    "Segment",
    "Parameter",
    "Document",
    "Part",
    "Header",
    "Structure",
    "Problem",
    "source",
    "sourceDigest",
    "byteLength",
    "profile",
    "document",
    "byteStart",
    "byteEnd",
    "verbatim",
    "part",
    "parent",
    "ordinal",
    "occurrence",
    "name",
    "value",
    "segment",
    "bodyStart",
    "bodyEnd",
    "mediaType",
    "parameter",
    "parameterName",
    "parameterValue",
    "transferEncoding",
    "kind",
    "related",
    "child",
    "digest",
    "decodedDigest",
    "depth",
];

/// Explicit MIME vocabulary. No codec entry point supplies a fallback namespace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vocabulary {
    base: String,
    terms: [String; TERMS.len()],
}

impl Vocabulary {
    /// Derive this codec's declared local names under a caller-owned namespace.
    ///
    /// # Errors
    /// Refuses an invalid absolute IRI or a namespace not ending in slash/hash.
    pub fn under(base: impl Into<String>) -> Result<Self, MimeError> {
        let base = base.into();
        BaseIri::parse(&base)?;
        if !base.ends_with(['#', '/']) {
            return Err(MimeError::Namespace(base));
        }
        let terms = TERMS.map(|local| format!("{base}{local}"));
        Ok(Self { base, terms })
    }

    /// Explicitly select the standard vocabulary shipped with this codec.
    ///
    /// # Errors
    /// Returns namespace validation failures, with no implicit replacement.
    pub fn standard() -> Result<Self, MimeError> {
        Self::under(STANDARD_NAMESPACE)
    }

    /// The exact caller-selected namespace.
    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }

    /// Resolve a documented codec term without inventing unknown terms.
    ///
    /// # Errors
    /// Refuses a local name absent from the shipped vocabulary.
    pub fn term(&self, local: &str) -> Result<&str, MimeError> {
        let Some(index) = TERMS.iter().position(|name| *name == local) else {
            return Err(MimeError::UnknownTerm(
                purrdf_lex::allocation::Memory::new(&mut purrdf_lex::allocation::Resident)
                    .string(local)?,
            ));
        };
        Ok(&self.terms[index])
    }

    #[expect(
        clippy::expect_used,
        reason = "Invariant: shipped MIME term is declared."
    )]
    pub(crate) fn iri(&self, local: &str) -> &str {
        self.term(local).expect("shipped MIME term is declared")
    }
}

/// Immutable explicit profile whose identity includes every caller-selected knob.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    name: String,
    vocabulary: Vocabulary,
    limits: Limits,
    identity: ContentDigest,
}

impl Profile {
    /// Select a vocabulary and all resource policy; no defaults are inserted.
    ///
    /// # Errors
    /// Refuses an empty caller profile name.
    pub fn new(
        name: impl Into<String>,
        vocabulary: Vocabulary,
        limits: Limits,
    ) -> Result<Self, MimeError> {
        let name = name.into();
        if name.is_empty() {
            return Err(MimeError::EmptyProfile);
        }
        let preimage = crate::identity::profile(
            &name,
            vocabulary.base(),
            [
                limits.source_bytes,
                limits.headers,
                limits.parts,
                limits.depth,
                limits.line_bytes,
            ],
        );
        let identity = ContentDigest::of(&preimage);
        Ok(Self {
            name,
            vocabulary,
            limits,
            identity,
        })
    }

    /// Original caller profile label.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Original caller vocabulary.
    #[must_use]
    pub const fn vocabulary(&self) -> &Vocabulary {
        &self.vocabulary
    }
    /// Explicit caller limits, unchanged.
    #[must_use]
    pub const fn limits(&self) -> Limits {
        self.limits
    }
    /// Deterministic semantic profile identity.
    #[must_use]
    pub const fn identity(&self) -> ContentDigest {
        self.identity
    }

    pub(crate) fn document_id(&self, source: &str, digest: ContentDigest) -> String {
        let preimage = crate::identity::document(source, &self.identity.to_hex(), &digest.to_hex());
        format!("urn:purrdf:mime:{}", ContentDigest::of(&preimage).to_hex())
    }
}
