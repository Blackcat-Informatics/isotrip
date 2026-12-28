// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! TOML 1.1 authoring as a typed, ordered source model and verified RDF 1.2 cover.
//! The parser, its syntax nodes and the typed reading and writing of TOML are
//! the module [`isotrip_tree::assignment`]; this package builds the source model,
//! its projection to a dataset and the edit path on them.
//! Models borrow original UTF-8 bytes; decoded scalar values remain distinct
//! from their spelling. Tables and containers occupy a flat arena, including
//! implicit tables and individual array-of-table elements. Parsing, projection,
//! reconstruction and destruction do not recurse through nested containers.
//! A profile, vocabulary and source selection are explicit.
//!
//! [`SPEC.md`](https://github.com/Blackcat-Informatics/isotrip/blob/main/crates/isotrip-toml/SPEC.md)
//! is the contract of this crate. The crate builds for `wasm32-unknown-unknown`.
//!

#![forbid(unsafe_code)]
//! Lossless TOML 1.1 model and verified RDF 1.2 byte-cover codec.

mod codec;
mod identity;
mod model;
mod profile;

pub use codec::{decode_document, encode, project};
pub use model::{Document, SourceDocument};
pub use profile::{Profile, SPECIFICATION_VERSION, STANDARD_NAMESPACE, Vocabulary};

use purrdf_core::{BaseIri, ContentDigest};

/// Original typed failure from grammar, resource, profile or RDF reconstruction.
#[derive(Debug)]
#[non_exhaustive]
pub enum TomlError {
    /// A limit, exclusion or operation refusal from the selected document traversal.
    Binding(isotrip_tree::Error),
    /// The TOML parser refused the source: a physical storage refusal while
    /// parsing, invalid UTF-8, a grammar or table-definition conflict, or an
    /// exhausted bound.
    Parse(isotrip_tree::assignment::Error),
    /// Original physical allocation or admission refusal from the shared
    /// kernel while building the RDF product or its cover.
    Storage(purrdf_lex::allocation::StorageError),
    /// Invalid profile or vocabulary configuration.
    Profile(&'static str),
    /// A source/vocabulary identifier is not an absolute IRI.
    Iri(purrdf_core::IriError),
    /// The native RDF builder refused a term or statement.
    Rdf(purrdf_core::RdfDiagnostic),
    /// The shared byte-cover law refused reconstruction.
    Cover(purrdf_core::cover::ReconstructError),
    /// Missing, conflicting or forged document metadata.
    Metadata(&'static str),
}

impl std::fmt::Display for TomlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(cause) => cause.fmt(f),
            Self::Binding(cause) => cause.fmt(f),
            Self::Storage(cause) => cause.fmt(f),
            Self::Profile(reason) => write!(f, "TOML profile: {reason}"),
            Self::Iri(cause) => cause.fmt(f),
            Self::Rdf(cause) => cause.fmt(f),
            Self::Cover(cause) => cause.fmt(f),
            Self::Metadata(reason) => write!(f, "TOML document metadata: {reason}"),
        }
    }
}

purrdf_hash::error_sources!(TomlError, Binding, Parse, Storage, Iri, Rdf, Cover);

impl purrdf_hash::error::StructuredError for TomlError {
    fn visit<'error>(&'error self, visitor: &mut dyn purrdf_hash::error::ErrorVisitor<'error>) {
        use purrdf_hash::error::ErrorValue;
        match self {
            Self::Binding(cause) => {
                visitor.variant("toml-traversal");
                visitor.value(Some("code"), ErrorValue::Code(cause.code().name()));
            }
            Self::Parse(cause) => cause.visit(visitor),
            Self::Storage(cause) => {
                visitor.variant("toml-storage");
                visitor.value(Some("cause"), ErrorValue::Cause(cause));
            }
            Self::Profile(reason) => {
                visitor.variant("toml-profile");
                visitor.value(Some("reason"), ErrorValue::Text(reason));
            }
            Self::Iri(cause) => {
                visitor.variant("toml-iri");
                visitor.value(Some("cause"), ErrorValue::Cause(cause));
            }
            Self::Rdf(cause) => {
                visitor.variant("toml-rdf");
                visitor.value(Some("cause"), ErrorValue::Cause(cause));
            }
            Self::Cover(cause) => {
                visitor.variant("toml-cover");
                visitor.value(Some("cause"), ErrorValue::Cause(cause));
            }
            Self::Metadata(reason) => {
                visitor.variant("toml-metadata");
                visitor.value(Some("reason"), ErrorValue::Text(reason));
            }
        }
    }
}

purrdf_lex::variant_from!(TomlError {
    Binding(isotrip_tree::Error),
    Parse(isotrip_tree::assignment::Error),
    Storage(purrdf_lex::allocation::StorageError),
    Iri(purrdf_core::IriError), Rdf(purrdf_core::RdfDiagnostic),
    Cover(purrdf_core::cover::ReconstructError)
});

/// Read the selected document traversal under a cancellation token.
/// # Errors
/// Reject invalid identifiers, grammar failures, exhausted ceilings and unavailable features.
pub fn analyze<'a>(
    source: SourceDocument<'a>,
    profile: &Profile,
    stop: &isotrip_format::Cancellation,
) -> Result<Document<'a>, TomlError> {
    profile.admit_identifier(source.id)?;
    BaseIri::parse(source.id)?;
    let isotrip_tree::documents::Source::Assignments(text, (nodes, statements, keys)) = profile
        .binding
        .read(source.bytes, stop)
        .map_err(|error| match error {
            isotrip_tree::Error::Assignment(cause) => TomlError::Parse(cause),
            other => TomlError::Binding(other),
        })?
    else {
        return Err(TomlError::Profile("expected table assignments"));
    };
    let digest = ContentDigest::of(source.bytes);
    let id = profile.document_id(source.id, digest);
    profile.admit_identifier(&id)?;
    Ok(Document {
        source,
        text,
        nodes,
        statements,
        keys,
        digest,
        id,
        profile: profile.identity(),
        binding: profile.binding.clone(),
    })
}
