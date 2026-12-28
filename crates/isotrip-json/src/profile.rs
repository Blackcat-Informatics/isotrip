// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use purrdf_core::{BaseIri, ContentDigest};
use thin_rust_frame::{Domain, frame_le};

use crate::JsonError;

/// The explicitly offered standard vocabulary. [`Vocabulary::standard`] is an
/// opt-in constructor; no API silently supplies a namespace.
pub const STANDARD_NAMESPACE: &str = "https://w3id.org/purrdf/json#";

pub(crate) use purrdf_core::datatype::{XSD_INTEGER, XSD_STRING};
pub(crate) use purrdf_core::vocab::rdf::TYPE as RDF_TYPE;
pub(crate) const TERMS: [&str; 20] = [
    "Document",
    "Value",
    "Structure",
    "source",
    "sourceDigest",
    "byteLength",
    "profile",
    "document",
    "byteStart",
    "byteEnd",
    "text",
    "path",
    "kind",
    "occurrence",
    "parent",
    "ordinal",
    "digest",
    "verbatimText",
    "verbatim",
    "size",
];

/// Immutable vocabulary derived under a caller-supplied absolute namespace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vocabulary {
    base: String,
    terms: [String; TERMS.len()],
}

impl Vocabulary {
    /// Derive terms by appending the documented local names to `base`. A slash or
    /// hash terminator is required so terms and node identities remain distinct.
    /// # Errors
    /// Reject an invalid namespace or a term outside the IRI limits.
    pub fn under(base: impl Into<String>) -> Result<Self, JsonError> {
        let base = base.into();
        BaseIri::parse(&base).map_err(JsonError::Iri)?;
        if !base.ends_with(['#', '/']) {
            return Err(JsonError::Profile("namespace must end in # or /"));
        }
        let terms = TERMS.map(|term| format!("{base}{term}"));
        for term in &terms {
            BaseIri::parse(term).map_err(JsonError::Iri)?;
        }
        Ok(Self { base, terms })
    }

    /// Explicitly select the vocabulary offered with this codec.
    /// # Errors
    /// Propagate vocabulary and profile validation failures.
    pub fn standard() -> Result<Self, JsonError> {
        Self::under(STANDARD_NAMESPACE)
    }

    /// Namespace from which this vocabulary derives every term.
    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }

    /// Resolve one of this codec's documented local names. Unknown terms refuse.
    /// # Errors
    /// Reject a local name outside this vocabulary.
    pub fn term(&self, local: &str) -> Result<&str, JsonError> {
        let index = TERMS
            .iter()
            .position(|term| *term == local)
            .ok_or(JsonError::Profile("unknown vocabulary local name"))?;
        Ok(&self.terms[index])
    }

    #[expect(
        clippy::expect_used,
        reason = "Invariant: codec term belongs to the vocabulary."
    )]
    pub(crate) fn iri(&self, local: &str) -> &str {
        self.term(local)
            .expect("codec term belongs to the vocabulary")
    }
}

pub use isotrip_tree::Bounds;

/// An immutable, validated language and emission contract. This version accepts
/// RFC 8259 JSON encoded in UTF-8 without BOM, with paired surrogate escapes in
/// member names; scalar values retain all escape spellings, including unpaired
/// surrogate escapes. Duplicate object keys remain distinct occurrences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    name: String,
    version: u32,
    vocabulary: Vocabulary,
    bounds: Bounds,
    identity: ContentDigest,
}

impl Profile {
    /// Bind a caller's nonempty profile name and nonzero version to this codec's
    /// language, vocabulary and resource limits.
    /// # Errors
    /// Reject invalid identity, vocabulary or resource bounds.
    pub fn new(
        name: impl Into<String>,
        version: u32,
        vocabulary: Vocabulary,
        bounds: Bounds,
    ) -> Result<Self, JsonError> {
        let declared = isotrip_format::tree_definition().1;
        if bounds.max_source_bytes == 0
            || bounds.max_source_bytes > u64::from(u32::MAX)
            || bounds.max_values == 0
            || bounds.max_values > declared.extent.max_values
            || bounds.max_depth == 0
            || bounds.max_depth > declared.extent.max_depth
            || bounds.max_pointer_bytes == 0
            || bounds.max_pointer_bytes > u64::from(u32::MAX)
        {
            return Err(JsonError::Profile(
                "bounds exceed the portable codec limits",
            ));
        }
        Self::build(
            name.into(),
            version,
            vocabulary,
            bounds,
            declared.profile_name_bytes,
        )
    }

    fn build(
        name: String,
        version: u32,
        vocabulary: Vocabulary,
        bounds: Bounds,
        name_bytes: u32,
    ) -> Result<Self, JsonError> {
        if name.is_empty() || name.len() > name_bytes as usize || version == 0 {
            return Err(JsonError::Profile(
                "profile name outside its extent or zero version",
            ));
        }
        let mut profile = Self {
            name,
            version,
            vocabulary,
            bounds,
            identity: ContentDigest::of(&[]),
        };
        profile.identity = ContentDigest::of(&profile.canonical_bytes());
        Ok(profile)
    }

    /// Explicitly choose the shipped language, vocabulary and bounds.
    /// # Errors
    /// Propagate vocabulary and profile validation failures.
    pub fn standard() -> Result<Self, JsonError> {
        Self::for_binding(isotrip_tree::installed())
    }

    /// Use the cover extent committed by a selected traversal, independent of local ceilings.
    /// # Errors
    /// Reject an unavailable reader, invalid name or vocabulary.
    pub fn for_binding(binding: &isotrip_tree::Binding) -> Result<Self, JsonError> {
        let plan = binding
            .plan(isotrip_format::Direction::Read)
            .map_err(|code| JsonError::Binding(code.into()))?;
        let isotrip_format::Storage::Tree(spec) = plan.storage() else {
            return Err(JsonError::ProfileMismatch);
        };
        Self::build(
            "purrdf-json-ordered".into(),
            1,
            Vocabulary::standard()?,
            spec.extent,
            spec.profile_name_bytes,
        )
    }

    /// A named cover can declare a larger source or pointer extent than
    /// the installed cover. Bind that extent to its own definition identity.
    pub(crate) fn traversal(
        &self,
    ) -> Result<std::borrow::Cow<'static, isotrip_tree::Binding>, JsonError> {
        let installed = isotrip_tree::installed();
        let extent = Bounds::standard();
        if self.bounds.max_source_bytes <= extent.max_source_bytes
            && self.bounds.max_pointer_bytes <= extent.max_pointer_bytes
        {
            return Ok(std::borrow::Cow::Borrowed(installed));
        }
        let alias = installed.alias();
        let mut spec = isotrip_format::definition(alias).ok_or(JsonError::ProfileMismatch)?;
        let isotrip_format::Storage::Tree(binding) = &mut spec.storage else {
            return Err(JsonError::ProfileMismatch);
        };
        binding.extent = self.bounds;
        spec.id = format!("urn:sha256:{}", self.identity.to_hex());
        let mut limits = isotrip_tree::ceilings();
        limits.set(
            isotrip_format::Quantity::Input,
            usize::try_from(self.bounds.max_source_bytes)
                .map_err(|_size| JsonError::ProfileMismatch)?,
        );
        limits.set(
            isotrip_format::Quantity::Scratch,
            usize::try_from(self.bounds.max_pointer_bytes)
                .map_err(|_size| JsonError::ProfileMismatch)?,
        );
        isotrip_tree::Binding::compile(
            &isotrip_tree::registry(),
            alias.clone(),
            std::sync::Arc::new(spec),
            limits,
        )
        .map(std::borrow::Cow::Owned)
        .map_err(|code| JsonError::Binding(code.into()))
    }

    /// SHA-256 of the complete, framed canonical profile description.
    #[must_use]
    pub const fn identity(&self) -> ContentDigest {
        self.identity
    }
    /// Caller-supplied vocabulary.
    #[must_use]
    pub const fn vocabulary(&self) -> &Vocabulary {
        &self.vocabulary
    }
    /// Validated resource bounds.
    #[must_use]
    pub const fn bounds(&self) -> Bounds {
        self.bounds
    }
    /// Caller-assigned profile name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Caller-assigned profile version.
    #[must_use]
    pub const fn version(&self) -> u32 {
        self.version
    }

    /// The exact portable identity preimage, as specified in `SPEC.md`.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for field in [
            PROFILE_DOMAIN.as_str(),
            "rfc8259-utf8-no-bom-scalar-member-names",
            "preorder-occurrences-rfc6901-duplicates",
            "scalar-lexical-cover-sha256-sized-containers-fragment-v-s",
            &self.name,
            self.vocabulary.base(),
        ] {
            frame_le(&mut bytes, field.as_bytes());
        }
        bytes.extend_from_slice(&self.version.to_le_bytes());
        bytes.extend_from_slice(&self.bounds.max_source_bytes.to_le_bytes());
        bytes.extend_from_slice(&self.bounds.max_values.to_le_bytes());
        bytes.extend_from_slice(&self.bounds.max_depth.to_le_bytes());
        bytes.extend_from_slice(&self.bounds.max_pointer_bytes.to_le_bytes());
        for term in TERMS {
            frame_le(&mut bytes, term.as_bytes());
        }
        bytes
    }

    pub(crate) fn document_id(&self, source: &str, digest: &ContentDigest) -> String {
        let mut bytes = Vec::new();
        frame_le(&mut bytes, DOCUMENT_DOMAIN.as_bytes());
        frame_le(&mut bytes, source.as_bytes());
        bytes.extend_from_slice(self.identity.as_bytes());
        bytes.extend_from_slice(digest.as_bytes());
        let namespace = self.vocabulary.base();
        let root = namespace
            .split_once('#')
            .map_or(namespace, |(prefix, _)| prefix);
        let separator = if root.ends_with('/') { "" } else { "/" };
        format!(
            "{root}{separator}document-{}",
            ContentDigest::of(&bytes).to_hex()
        )
    }
}

/// The hash domain leading [`Profile::canonical_bytes`], the profile
/// identity preimage `SPEC.md` specifies.
const PROFILE_DOMAIN: Domain = Domain::new(b"purrdf-json-profile-v1");

/// The hash domain leading a document identifier's preimage.
const DOCUMENT_DOMAIN: Domain = Domain::new(b"purrdf-json-document-v1");
