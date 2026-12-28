// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::TomlError;
use crate::identity;
use isotrip_format::{DocumentRules, Quantity};
use isotrip_tree::assignment::Bounds;
use isotrip_tree::documents::{self, Binding};
use purrdf_core::{BaseIri, ContentDigest};

/// The grammar accepted by this profile.
pub const SPECIFICATION_VERSION: &str = "1.1.0";
/// Explicitly offered namespace; never selected by an implicit default.
pub const STANDARD_NAMESPACE: &str = "https://w3id.org/purrdf/toml#";
pub(crate) const TERMS: &[&str] = &[
    "Document",
    "Value",
    "Statement",
    "Key",
    "Structure",
    "source",
    "sourceDigest",
    "byteLength",
    "profile",
    "document",
    "byteStart",
    "byteEnd",
    "verbatim",
    "verbatimText",
    "path",
    "kind",
    "occurrence",
    "parent",
    "ordinal",
    "key",
    "value",
    "node",
    "header",
    "digest",
    "size",
    "OffsetDateTime",
    "LocalDateTime",
    "LocalDate",
    "LocalTime",
];

/// Absolute namespace under which every vocabulary term is derived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vocabulary(String);

impl Vocabulary {
    /// Validate the caller namespace, ending with a slash or hash.
    /// # Errors
    /// Reject an invalid namespace or a term outside the IRI limits.
    pub fn under(base: impl Into<String>) -> Result<Self, TomlError> {
        let base = base.into();
        BaseIri::parse(&base)?;
        if !base.ends_with(['/', '#']) {
            return Err(TomlError::Profile("namespace must end with / or #"));
        }
        for local in TERMS {
            BaseIri::parse(&format!("{base}{local}"))?;
        }
        Ok(Self(base))
    }
    /// Deliberately opt into the shipped vocabulary.
    /// # Errors
    /// Propagate vocabulary and profile validation failures.
    pub fn standard() -> Result<Self, TomlError> {
        Self::under(STANDARD_NAMESPACE)
    }
    /// The exact configured namespace.
    #[must_use]
    pub fn base(&self) -> &str {
        &self.0
    }
    /// Resolve a documented vocabulary local name; unknown names fail.
    /// # Errors
    /// Reject a local name outside this vocabulary.
    pub fn term(&self, local: &str) -> Result<String, TomlError> {
        if !TERMS.contains(&local) {
            return Err(TomlError::Profile("unknown vocabulary term"));
        }
        Ok(format!("{}{local}", self.0))
    }
}

/// Immutable language, vocabulary, version and admission law.
#[derive(Clone, Debug)]
pub struct Profile {
    vocabulary: Vocabulary,
    bounds: Bounds,
    name: String,
    version: u32,
    identity: ContentDigest,
    pub(crate) binding: Binding,
    pub(crate) identifier_bytes: usize,
}

impl Profile {
    /// Bind caller-owned naming and resource policy to the shipped grammar.
    /// # Errors
    /// Reject invalid identity, vocabulary or resource bounds.
    pub fn new(
        name: impl Into<String>,
        version: u32,
        vocabulary: Vocabulary,
        bounds: Bounds,
    ) -> Result<Self, TomlError> {
        let mut d = documents::assignments().clone();
        d.profile = name.into();
        d.version = version;
        d.namespace = vocabulary.0;
        let count = |n| {
            u32::try_from(n)
                .map_err(|_overflow| TomlError::Profile("extent exceeds portable count"))
        };
        d.bytes = count(bounds.max_source_bytes)?;
        d.model_bytes = count(bounds.max_model_bytes)?;
        d.depth = bounds.max_depth;
        d.nodes = bounds.max_nodes;
        let binding = Binding::standalone(d).map_err(isotrip_tree::Error::from)?;
        Self::selected(&binding)
    }
    /// Explicitly select the shipped profile and its bounds.
    /// # Errors
    /// Propagate vocabulary and profile validation failures.
    pub fn standard() -> Result<Self, TomlError> {
        Self::selected(
            &Binding::standalone(documents::assignments().clone())
                .map_err(isotrip_tree::Error::from)?,
        )
    }

    /// Bind the vocabulary and identity of the selected declaration.
    /// # Errors
    /// Reject a missing reader or invalid declaration.
    pub fn selected(binding: &Binding) -> Result<Self, TomlError> {
        let d = binding.controls().map_err(isotrip_tree::Error::from)?;
        if !matches!(d.rules, DocumentRules::Assignments) {
            return Err(TomlError::Profile("expected table assignments"));
        }
        let identifier_bytes = d.identifier_bytes as usize;
        if TERMS
            .iter()
            .any(|term| d.namespace.len().saturating_add(term.len()) > identifier_bytes)
        {
            return Err(TomlError::Binding(isotrip_format::Code::Limit.into()));
        }
        let vocabulary = Vocabulary::under(d.namespace.clone())?;
        let name = d.profile.clone();
        let version = d.version;
        let bounds = Bounds::from(d);
        let bytes = identity::profile(
            &name,
            version,
            vocabulary.base(),
            (
                bounds.max_source_bytes,
                bounds.max_nodes,
                bounds.max_depth,
                bounds.max_model_bytes,
            ),
            TERMS,
        );
        Ok(Self {
            vocabulary,
            bounds,
            name,
            version,
            identity: ContentDigest::of(&bytes),
            binding: binding.clone(),
            identifier_bytes,
        })
    }
    pub(crate) fn admit_identifier(&self, text: &str) -> Result<(), TomlError> {
        if text.len() > self.identifier_bytes {
            return Err(TomlError::Binding(isotrip_format::Code::Limit.into()));
        }
        Ok(())
    }
    pub(crate) fn statements(&self) -> usize {
        self.binding.limits()[Quantity::Quads]
    }

    pub(crate) fn effective(&self) -> Bounds {
        let mut b = self.bounds;
        let limits = self.binding.limits();
        b.max_source_bytes = b.max_source_bytes.min(limits[Quantity::Input] as u64);
        b.max_model_bytes = b.max_model_bytes.min(limits[Quantity::Scratch] as u64);
        b
    }
    /// Content identity of the full profile law.
    #[must_use]
    pub const fn identity(&self) -> ContentDigest {
        self.identity
    }
    /// Configured vocabulary.
    #[must_use]
    pub const fn vocabulary(&self) -> &Vocabulary {
        &self.vocabulary
    }
    /// Declared resource contract.
    #[must_use]
    pub const fn bounds(&self) -> Bounds {
        self.bounds
    }
    /// Caller profile name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Caller profile version.
    #[must_use]
    pub const fn version(&self) -> u32 {
        self.version
    }
    pub(crate) fn document_id(&self, source: &str, digest: ContentDigest) -> String {
        let bytes = identity::document(source, self.identity.as_bytes(), digest.as_bytes());
        let base = self
            .vocabulary
            .base()
            .split_once('#')
            .map_or_else(|| self.vocabulary.base(), |(base, _)| base);
        format!(
            "{}/document-{}",
            base.trim_end_matches('/'),
            ContentDigest::of(&bytes).to_hex()
        )
    }
}
