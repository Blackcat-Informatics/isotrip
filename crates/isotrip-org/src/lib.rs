// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Lossless Org syntax under an explicit vocabulary and bounds.
//!
//! [`SPEC.md`](https://github.com/Blackcat-Informatics/isotrip/blob/main/crates/isotrip-org/SPEC.md)
//! is the contract of this crate. The crate builds for `wasm32-unknown-unknown`.
//!

#![forbid(unsafe_code)]
//! Lossless Org document cover, RDF 1.2 projection and checked authoring.

mod identity;
const TAGS: heading::TagClasses = heading::TagClasses::new(purrdf_regex::unicode::CATEGORIES);
pub use heading::{Edit, EditFault, Kind, Limits, NewLine, Node};
use isotrip_format::{Cancellation, Code, Direction, HeadingRules, Quantity};
use isotrip_outline::heading;
mod error;
mod graph;

pub use error::{GraphFault, IdentityFault, ProfileFault};
pub use graph::{author, decode_document, project};
use purrdf_core::{BaseIri, ContentDigest};
use purrdf_lex::allocation::{Memory, Resident};
/// Original refusal and its context. No document text is included in diagnostics.
#[derive(Debug)]
#[non_exhaustive]
pub enum OrgError {
    /// A bound source traversal refused the operation.
    Binding(Code),
    /// An invalid absolute identifier.
    Iri(purrdf_core::IriError),
    /// The native dataset rejected a term or statement.
    Rdf(purrdf_core::RdfDiagnostic),
    /// The shared byte cover failed to reconstruct.
    Cover(purrdf_core::cover::ReconstructError),
    /// The allocation account refused growth.
    Storage(purrdf_lex::allocation::StorageError),
    /// The source is not UTF-8; the native cause carries the valid prefix
    /// length and the length of the invalid sequence.
    Utf8(std::str::Utf8Error),
    /// A carrier integer field does not parse as an unsigned 32-bit integer;
    /// the local field name and the native cause (syntax or range).
    Integer(&'static str, std::num::ParseIntError),
    /// Invalid configuration.
    Profile(ProfileFault),
    /// Resource and inclusive maximum.
    Limit(&'static str, usize),
    /// Invalid carrier graph or authored draft.
    Graph(GraphFault),
    /// An authored ID does not identify one heading.
    Identity(IdentityFault),
    /// Revision differs from the caller's base.
    Stale,
    /// Occurrence and violated edit constraint.
    Edit(usize, EditFault),
}

impl std::fmt::Display for OrgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Binding(code) => code.fmt(f),
            Self::Iri(e) => e.fmt(f),
            Self::Rdf(e) => e.fmt(f),
            Self::Cover(e) => e.fmt(f),
            Self::Storage(e) => e.fmt(f),
            Self::Utf8(e) => write!(f, "invalid Org UTF-8 at byte {}", e.valid_up_to()),
            Self::Integer(field, e) => write!(f, "invalid Org integer field {field}: {e}"),
            Self::Profile(fault) => write!(f, "invalid Org profile: {fault}"),
            Self::Limit(resource, limit) => write!(f, "Org {resource} exceeds {limit}"),
            Self::Graph(fault) => write!(f, "invalid Org graph: {fault}"),
            Self::Identity(fault) => write!(f, "Org ID does not identify one heading: {fault}"),
            Self::Stale => f.write_str("Org revision changed"),
            Self::Edit(at, fault) => write!(f, "Org occurrence {at}: {fault}"),
        }
    }
}

purrdf_hash::error_sources!(
    OrgError,
    patterns Self::Iri(e) => e,
    Self::Rdf(e) => e,
    Self::Cover(e) => e,
    Self::Storage(e) => e,
    Self::Utf8(e) => e,
    Self::Integer(_, e) => e,
);
purrdf_lex::variant_from!(OrgError {
    Iri(purrdf_core::IriError), Rdf(purrdf_core::RdfDiagnostic),
    Cover(purrdf_core::cover::ReconstructError), Storage(purrdf_lex::allocation::StorageError)
});

impl purrdf_hash::error::StructuredError for OrgError {
    purrdf_hash::error_visit! {
        Binding(_code) => "org-binding" {},
        Iri(e) => "org-iri" { "cause" => Cause(e) },
        Rdf(e) => "org-rdf" { "cause" => Cause(e) },
        Cover(e) => "org-cover" { "cause" => Cause(e) },
        Storage(e) => "org-storage" { "cause" => Cause(e) },
        Utf8(e) => "org-utf8" { "cause" => Cause(e) },
        Integer(field, e) => "org-integer" { "field" => Code(field), "cause" => Cause(e) },
        Profile(fault) => "org-profile" { "fault" => Record(fault) },
        Limit(resource, limit) => "org-limit" { "resource" => Code(resource), "limit" => Unsigned(*limit as u128) },
        Graph(fault) => "org-graph" { "fault" => Record(fault) },
        Identity(fault) => "org-identity" { "fault" => Record(fault) },
        Stale => "org-stale" {},
        Edit(at, fault) => "org-edit" { "at" => Unsigned(*at as u128), "fault" => Record(fault) },
    }
}

/// Version one binds the vocabulary, TODO vocabulary and resource limits.
#[derive(Debug)]
pub struct Profile<'a> {
    base: &'a str,
    traversal: Traversal<'a>,
    limits: Limits,
    identity: ContentDigest,
    source_id_bytes: usize,
}

#[derive(Debug)]
enum Traversal<'a> {
    Standalone(&'a [&'a str]),
    Selected(isotrip_outline::Headings<'a>),
}

impl<'a> Profile<'a> {
    /// Select a namespace ending in slash or hash and ordered, case-sensitive TODO words.
    ///
    /// # Errors
    /// [`OrgError::Profile`] names the cause: an overlong namespace, a namespace
    /// without a slash or hash ending, too many words, a zero limit, or an
    /// empty, overlong, whitespace-bearing or repeated word. A namespace that
    /// is not an absolute IRI returns [`OrgError::Iri`].
    pub fn new(base: &'a str, tasks: &'a [&'a str], limits: Limits) -> Result<Self, OrgError> {
        Self::checked(
            base,
            Traversal::Standalone(tasks),
            limits,
            isotrip_outline::heading_rules(),
        )
    }

    /// Bind a projection to the selected heading traversal and its resource account.
    /// # Errors
    /// Refuse invalid vocabulary, cancellation or a missing heading reader.
    pub fn selected(
        binding: &'a isotrip_outline::Binding,
        stop: &'a Cancellation,
    ) -> Result<Self, OrgError> {
        let controls = binding.controls().map_err(OrgError::Binding)?;
        let isotrip_format::OutlineRules::Headings(h) = &controls.rules else {
            return Err(OrgError::Binding(Code::Bind));
        };
        let pass = binding.headings(&TAGS, stop).map_err(OrgError::Binding)?;
        Self::checked(
            &controls.namespace,
            Traversal::Selected(pass),
            Limits {
                bytes: h.bytes,
                nodes: h.nodes,
                depth: h.depth,
            },
            h,
        )
    }

    fn checked(
        base: &'a str,
        traversal: Traversal<'a>,
        limits: Limits,
        h: &HeadingRules,
    ) -> Result<Self, OrgError> {
        let tasks = match &traversal {
            Traversal::Standalone(words) => *words,
            Traversal::Selected(pass) => pass.selection().1,
        };
        let fault = |f| Err(OrgError::Profile(f));
        if base.len() > h.namespace_bytes as usize {
            return fault(ProfileFault::NamespaceLength);
        }
        if !base.ends_with(['/', '#']) {
            return fault(ProfileFault::NamespaceSuffix);
        }
        if tasks.len() > h.task_count as usize {
            return fault(ProfileFault::TaskCount);
        }
        for (name, value) in [
            ("bytes", limits.bytes),
            ("nodes", limits.nodes),
            ("depth", limits.depth),
        ] {
            if value == 0 {
                return fault(ProfileFault::ZeroLimit(name));
            }
        }
        BaseIri::parse(base)?;
        for (i, word) in tasks.iter().enumerate() {
            if word.is_empty() {
                return fault(ProfileFault::TaskEmpty(i));
            }
            if word.len() > h.task_bytes as usize {
                return fault(ProfileFault::TaskLength(i));
            }
            if word.contains([' ', '\t', '\r', '\n']) {
                return fault(ProfileFault::TaskWhitespace(i));
            }
            if tasks[..i].contains(word) {
                return fault(ProfileFault::TaskDuplicate(i));
            }
        }
        Ok(Self {
            base,
            limits,
            identity: ContentDigest::from_raw(identity::profile(
                base,
                tasks,
                [limits.bytes, limits.nodes, limits.depth],
            )),
            source_id_bytes: h.source_id_bytes as usize,
            traversal,
        })
    }
}

/// Immutable source and flat, ordered occurrence arena.
#[derive(Debug)]
pub struct Document<'a> {
    source: &'a str,
    scan: heading::Document<'a>,
    profile: ContentDigest,
    binding: Option<isotrip_outline::Binding>,
    id: String,
    digest: ContentDigest,
}

impl Document<'_> {
    /// Content-addressed revision IRI. The source IRI survives edits.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
    /// Ordered lines and details.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        self.scan.view().1
    }
    /// Original spelling for an in-bounds ordinal.
    #[must_use]
    #[expect(
        clippy::string_slice,
        reason = "The scanner uses byte offsets of ASCII delimiters and complete UTF-8 line spans."
    )]
    pub fn spelling(&self, index: usize) -> Option<&str> {
        self.nodes()
            .get(index)
            .map(|node| &self.scan.view().0[node.span.clone()])
    }
    /// Resolve one authored ID to its heading.
    ///
    /// # Errors
    /// [`OrgError::Identity`] with [`IdentityFault::Empty`] for an empty ID,
    /// `Missing` when no property carries it, `Repeated` when several do and
    /// `Unowned` when the one property is in the zeroth section.
    #[expect(
        clippy::string_slice,
        reason = "The scanner uses byte offsets of ASCII delimiters and complete UTF-8 line spans."
    )]
    pub fn heading(&self, id: &str) -> Result<usize, OrgError> {
        let fault = |f| Err(OrgError::Identity(f));
        if id.is_empty() {
            return fault(IdentityFault::Empty);
        }
        let mut hits = self
            .nodes()
            .iter()
            .filter(|n| n.kind == Kind::Id && &self.scan.view().0[n.span.clone()] == id);
        let Some(first) = hits.next() else {
            return fault(IdentityFault::Missing);
        };
        if hits.next().is_some() {
            return fault(IdentityFault::Repeated);
        }
        let mut index = first.parent;
        while let Some(i) = index {
            if self.nodes()[i].kind == Kind::Heading {
                return Ok(i);
            }
            index = self.nodes()[i].parent;
        }
        // The property sits in the zeroth section, above every heading.
        fault(IdentityFault::Unowned)
    }
}

/// Parse UTF-8 without executing Org constructs or reading external state.
///
/// # Errors
/// Rejects invalid or overlong source IRIs, invalid encoding, exhausted limits
/// and storage refusals. Unrecognized syntax retains its exact bytes.
pub fn analyze<'a>(
    source: &'a str,
    bytes: &'a [u8],
    profile: &Profile<'_>,
) -> Result<Document<'a>, OrgError> {
    if source.len() > profile.source_id_bytes {
        return Err(OrgError::Limit("source IRI", profile.source_id_bytes));
    }
    BaseIri::parse(source)?;
    let max = profile.with_scan(|p| Ok(p.limits.bytes as usize))?;
    if bytes.len() > max {
        return Err(OrgError::Limit("bytes", max));
    }
    let text = std::str::from_utf8(bytes).map_err(OrgError::Utf8)?;
    let scan = profile.with_scan(|rules| heading::analyze(text, rules))?;
    let digest = ContentDigest::of(bytes);
    let revision = ContentDigest::from_raw(identity::document(
        source,
        profile.identity.as_bytes(),
        digest.as_bytes(),
    ));
    let id = Memory::new(&mut Resident).format(&format_args!("urn:purrdf:org:{revision}"))?;
    Ok(Document {
        source,
        scan,
        digest,
        id,
        profile: profile.identity,
        binding: profile.binding().cloned(),
    })
}

impl Profile<'_> {
    fn binding(&self) -> Option<&isotrip_outline::Binding> {
        match &self.traversal {
            Traversal::Selected(pass) => Some(pass.selection().0),
            Traversal::Standalone(_) => None,
        }
    }

    fn charge(&self, work: usize) -> Result<(), OrgError> {
        self.with_scan(|p| (p.check)(work, None))
    }

    fn graph_limits(&self) -> Result<(usize, usize), OrgError> {
        self.with_scan(|p| {
            Ok((
                (p.limits.bytes as usize).min(p.product),
                p.limits.nodes as usize,
            ))
        })
    }

    fn check_quads(&self, count: usize) -> Result<(), OrgError> {
        if let Some(binding) = self.binding() {
            let max = binding.limits()[Quantity::Quads];
            if count > max {
                return Err(OrgError::Limit("quads", max));
            }
        }
        self.charge(count)
    }

    fn with_scan<T>(
        &self,
        run: impl FnOnce(&heading::Profile<'_>) -> Result<T, heading::Error>,
    ) -> Result<T, OrgError> {
        use heading::Error as E;
        let result = match &self.traversal {
            Traversal::Selected(pass) => pass.run(run),
            Traversal::Standalone(tasks) => run(&heading::Profile {
                limits: self.limits,
                product: self.limits.bytes as usize,
                tags: &TAGS,
                scratch: usize::MAX,
                tasks,
                check: &|_, _| Ok(()),
            }),
        };
        result.map_err(|e| match e {
            E::Storage(cause) => OrgError::Storage(cause),
            E::Limit(key, max) => OrgError::Limit(key, max),
            E::Edit(i, fault) => OrgError::Edit(i, fault),
            E::Cancel => OrgError::Binding(Code::Cancel),
            E::Excluded => OrgError::Binding(Code::Excluded),
        })
    }
}

impl Document<'_> {
    fn admit(&self, profile: &Profile<'_>) -> Result<(), OrgError> {
        if self.profile != profile.identity {
            return Err(OrgError::Stale);
        }
        match (&self.binding, profile.binding()) {
            (None, None) => Ok(()),
            (Some(original), Some(current)) => {
                if original
                    .plan(Direction::Read)
                    .map_err(OrgError::Binding)?
                    .pin()
                    != current
                        .plan(Direction::Read)
                        .map_err(OrgError::Binding)?
                        .pin()
                {
                    return Err(OrgError::Stale);
                }
                if original.limits() != current.limits() {
                    profile.with_scan(|p| heading::analyze(self.scan.view().0, p).map(drop))?;
                }
                profile.charge(0)
            }
            _ => Err(OrgError::Stale),
        }
    }

    /// Apply typed changes to an original revision and reparse the complete result.
    /// # Errors
    /// Reject a stale revision, protected or overlapping changes and altered
    /// surrounding structure. Propagate traversal and resource refusals.
    pub fn edit(
        &self,
        base: &str,
        edits: &[Edit<'_>],
        profile: &Profile<'_>,
    ) -> Result<String, OrgError> {
        if base != self.id {
            return Err(OrgError::Stale);
        }
        self.admit(profile)?;
        if let Some(binding) = profile.binding() {
            binding
                .plan(isotrip_format::Direction::Edit)
                .map_err(OrgError::Binding)?;
        }
        profile.with_scan(|rules| self.scan.edit(edits, rules))
    }
}

/// Render a fresh source from typed lines with LF endings.
/// # Errors
/// Refuse a withdrawn writer, invalid line text, changed line types or exhausted limits.
pub fn author_lines(lines: &[NewLine<'_>], profile: &Profile<'_>) -> Result<String, OrgError> {
    if let Some(binding) = profile.binding() {
        binding
            .plan(isotrip_format::Direction::Write)
            .map_err(OrgError::Binding)?;
        binding
            .plan(isotrip_format::Direction::Read)
            .and_then(|p| p.feature(isotrip_format::Feature::Draft))
            .map_err(OrgError::Binding)?;
    }
    profile.with_scan(|rules| heading::author(lines, rules))
}
