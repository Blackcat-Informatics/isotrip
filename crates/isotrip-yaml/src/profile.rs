// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::YamlError;
use crate::identity;
use isotrip_format::{DocumentRules, Quantity};
use isotrip_tree::documents::{self, Binding};
use purrdf_core::{BaseIri, ContentDigest};
use purrdf_lex::{
    allocation::{Admission, Memory, Resident},
    yaml::SyntaxStreamLimits,
};

/// Explicitly offered vocabulary; never supplied implicitly by analysis.
pub const STANDARD_NAMESPACE: &str = "https://w3id.org/purrdf/yaml#";
pub(crate) const SPECIFICATION: &str = "yaml-1.2.2-acyclic-lexical-stream-cover-v1";
pub(crate) const TERMS: &[&str] = &[
    "Stream",
    "Document",
    "Node",
    "Item",
    "Entry",
    "Trivia",
    "Directive",
    "Escape",
    "CoverSpan",
    "source",
    "sourceDigest",
    "lexBlake3",
    "byteLength",
    "profile",
    "profileName",
    "profileVersion",
    "vocabulary",
    "specification",
    "stream",
    "document",
    "ordinal",
    "byteStart",
    "byteEnd",
    "prologueStart",
    "prologueEnd",
    "startMarkerStart",
    "startMarkerEnd",
    "endMarkerStart",
    "endMarkerEnd",
    "root",
    "node",
    "item",
    "entry",
    "key",
    "value",
    "parent",
    "kind",
    "style",
    "text",
    "rawStart",
    "rawEnd",
    "rawText",
    "anchorStart",
    "anchorEnd",
    "anchorText",
    "tagStart",
    "tagEnd",
    "tagText",
    "tagKind",
    "tagName",
    "explicitKeyStart",
    "explicitKeyEnd",
    "blockStart",
    "blockEnd",
    "chomping",
    "indentIndicator",
    "contentIndent",
    "target",
    "attachment",
    "attachmentNode",
    "decoded",
    "escapeKind",
    "verbatim",
    "verbatimText",
    "sha256Digest",
    "blake3Digest",
];

/// Cached terms derived under an explicit caller namespace.
#[derive(Debug)]
pub struct Vocabulary {
    base: String,
    terms: Vec<String>,
    pub(crate) identifier_bytes: usize,
}
impl Vocabulary {
    /// Validate and cache a namespace ending in slash or hash within the installed bounds.
    /// # Errors
    /// Reject an invalid namespace or a term outside the IRI limits.
    pub fn under(base: &str) -> Result<Self, YamlError> {
        Self::bounded(base, documents::streams().0)
    }
    fn bounded(base: &str, d: &isotrip_format::DocumentBinding) -> Result<Self, YamlError> {
        let identifier_bytes = d.identifier_bytes as usize;
        if base.len() > d.namespace_bytes as usize || !base.ends_with(['/', '#']) {
            return Err(YamlError::Profile(
                "namespace must end in / or # and fit the declared size",
            ));
        }
        validate_iri(base, identifier_bytes)?;
        let mut resident = Resident;
        let mut memory = Memory::new(&mut resident);
        let mut terms = Vec::new();
        for local in TERMS {
            let text = memory.format(&format_args!("{base}{local}"))?;
            validate_iri(&text, identifier_bytes)?;
            memory.push(&mut terms, text)?;
        }
        Ok(Self {
            base: memory.string(base)?,
            terms,
            identifier_bytes,
        })
    }
    /// Explicitly opt into the shipped vocabulary.
    /// # Errors
    /// Propagate vocabulary and profile validation failures.
    pub fn standard() -> Result<Self, YamlError> {
        Self::under(STANDARD_NAMESPACE)
    }
    /// The exact namespace.
    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }
    /// A known vocabulary term; unknown locals are configuration failures.
    /// # Errors
    /// Reject a local name outside this vocabulary.
    pub fn term(&self, local: &str) -> Result<&str, YamlError> {
        TERMS
            .iter()
            .position(|&term| term == local)
            .map(|index| self.terms[index].as_str())
            .ok_or(YamlError::Profile("unknown vocabulary local name"))
    }
}

/// Separate explicit phase ceilings, all included in profile identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// Complete source/occurrence/parser admission through Lex.
    pub syntax: SyntaxStreamLimits,
    /// Maximum distinct partition spans.
    pub max_cover_spans: usize,
    /// Partition, identity and coverage verification scratch, additional to Lex.
    pub max_partition_bytes: usize,
    /// Maximum projected or selected metadata statements.
    pub max_statements: usize,
    /// Sum of lexical/IRI component bytes over metadata statements, before deduplication.
    pub max_payload_bytes: usize,
    /// Additional RDF builder, index, temporary text and freeze storage.
    pub max_projection_bytes: usize,
    /// Selected metadata collection and shared cover reconstruction storage.
    pub max_decode_bytes: usize,
}
impl Bounds {
    /// Installed extent of the lexical stream and its projection.
    #[must_use]
    pub fn standard() -> Self {
        let (d, s) = documents::streams();
        Self::declared(d, s)
    }
    fn declared(d: &isotrip_format::DocumentBinding, s: &isotrip_format::StreamExtent) -> Self {
        Self {
            syntax: documents::syntax(d, s),
            max_cover_spans: s.spans as usize,
            max_partition_bytes: s.partition_bytes as usize,
            max_statements: s.statements as usize,
            max_payload_bytes: s.payload_bytes as usize,
            max_projection_bytes: s.projection_bytes as usize,
            max_decode_bytes: s.decode_bytes as usize,
        }
    }
}

/// Versioned, immutable source grammar, vocabulary and phase-admission law.
#[derive(Debug)]
pub struct Profile {
    name: String,
    version: u32,
    vocabulary: Vocabulary,
    bounds: Bounds,
    identity: ContentDigest,
    pub(crate) binding: Binding,
}
impl Profile {
    /// Bind a nonempty caller name/version, vocabulary and portable phase bounds.
    /// Zero resource ceilings are legitimate refusal policies.
    /// # Errors
    /// Reject invalid identity, vocabulary or resource bounds.
    pub fn new(
        name: &str,
        version: u32,
        vocabulary: Vocabulary,
        bounds: Bounds,
    ) -> Result<Self, YamlError> {
        let (base, extent) = documents::streams();
        let mut d = base.clone();
        let mut s = extent.clone();
        name.clone_into(&mut d.profile);
        d.namespace = vocabulary.base;
        d.version = version;
        let count = |n| {
            u32::try_from(n)
                .map_err(|_overflow| YamlError::Profile("extent exceeds portable count"))
        };
        let syntax = bounds.syntax.syntax;
        d.bytes = count(syntax.max_input_bytes as u64)?;
        d.model_bytes = count(syntax.max_allocation_bytes as u64)?;
        d.depth = count(syntax.max_depth as u64)?;
        d.nodes = count(syntax.max_occurrences)?;
        s.aliases = syntax.aliases;
        s.documents = count(bounds.syntax.max_documents as u64)?;
        s.spans = count(bounds.max_cover_spans as u64)?;
        s.partition_bytes = count(bounds.max_partition_bytes as u64)?;
        s.statements = count(bounds.max_statements as u64)?;
        s.payload_bytes = count(bounds.max_payload_bytes as u64)?;
        s.projection_bytes = count(bounds.max_projection_bytes as u64)?;
        s.decode_bytes = count(bounds.max_decode_bytes as u64)?;
        d.rules = DocumentRules::Stream(s);
        let binding = Binding::standalone(d).map_err(isotrip_tree::Error::from)?;
        Self::selected(&binding)
    }
    /// Explicitly select the shipped schema, vocabulary and standard bounds.
    /// # Errors
    /// Propagate vocabulary and profile validation failures.
    pub fn standard() -> Result<Self, YamlError> {
        Self::selected(
            &Binding::standalone(documents::streams().0.clone())
                .map_err(isotrip_tree::Error::from)?,
        )
    }

    /// Apply receiver ceilings separately from the declared identity.
    /// # Errors
    /// Reject an unavailable reader or an invalid stream profile.
    pub fn selected(binding: &Binding) -> Result<Self, YamlError> {
        let d = binding.controls().map_err(isotrip_tree::Error::from)?;
        let DocumentRules::Stream(s) = &d.rules else {
            return Err(YamlError::Profile("expected a lexical stream"));
        };
        let version = d.version;
        let name = &d.profile;
        let vocabulary = Vocabulary::bounded(&d.namespace, d)?;
        let bounds = Bounds::declared(d, s);
        let numbers = bounds.numbers();
        let mut resident = Resident;
        let mut memory = Memory::new(&mut resident);
        let bytes = identity::profile(
            name,
            version,
            vocabulary.base(),
            SPECIFICATION,
            TERMS,
            numbers,
            bounds.syntax.syntax.aliases,
        )?;
        let identity = ContentDigest::of(&bytes);
        Ok(Self {
            name: memory.string(name)?,
            version,
            vocabulary,
            bounds,
            identity,
            binding: binding.clone(),
        })
    }
    pub(crate) fn effective(&self) -> Bounds {
        let mut b = self.bounds;
        let limits = self.binding.limits();
        let scratch = limits[Quantity::Scratch];
        b.syntax.syntax.max_input_bytes =
            b.syntax.syntax.max_input_bytes.min(limits[Quantity::Input]);
        b.max_partition_bytes = b.max_partition_bytes.min(scratch);
        b.max_statements = b.max_statements.min(limits[Quantity::Quads]);
        b.max_projection_bytes = b.max_projection_bytes.min(scratch);
        b.max_decode_bytes = b.max_decode_bytes.min(scratch);
        b
    }
    /// SHA-256 of the complete versioned profile law.
    #[must_use]
    pub const fn identity(&self) -> ContentDigest {
        self.identity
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
    /// Cached caller vocabulary.
    #[must_use]
    pub const fn vocabulary(&self) -> &Vocabulary {
        &self.vocabulary
    }
    /// Exact phase bounds.
    #[must_use]
    pub const fn bounds(&self) -> Bounds {
        self.bounds
    }
    pub(crate) fn stream_id<S: Admission + ?Sized>(
        &self,
        source: &str,
        digest: ContentDigest,
        memory: &mut Memory<'_, S>,
    ) -> Result<String, YamlError> {
        let bytes = identity::stream(source, self.identity.as_bytes(), digest.as_bytes(), memory)?;
        let identity = ContentDigest::of(&bytes);
        memory.release_vec(bytes)?;
        let id = memory.format(&format_args!("urn:purrdf:yaml:{identity}"))?;
        crate::admit_count(
            id.len(),
            self.vocabulary.identifier_bytes,
            "identifier bytes",
        )?;
        Ok(id)
    }
}

impl Bounds {
    fn numbers(self) -> [u64; 11] {
        [
            self.syntax.syntax.max_input_bytes as u64,
            self.syntax.syntax.max_allocation_bytes as u64,
            self.syntax.syntax.max_occurrences,
            self.syntax.syntax.max_depth as u64,
            self.syntax.max_documents as u64,
            self.max_cover_spans as u64,
            self.max_partition_bytes as u64,
            self.max_statements as u64,
            self.max_payload_bytes as u64,
            self.max_projection_bytes as u64,
            self.max_decode_bytes as u64,
        ]
    }
}
pub(crate) fn validate_iri(text: &str, limit: usize) -> Result<(), YamlError> {
    if text.len() > limit {
        return Err(YamlError::Limit {
            resource: "identifier bytes",
            limit,
        });
    }
    let mut resident = Resident;
    let mut memory = Memory::new(&mut resident);
    BaseIri::parse_with_memory(text, &mut memory)?;
    Ok(())
}
