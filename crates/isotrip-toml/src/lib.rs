// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! TOML 1.1 authoring as a typed, ordered source model and verified RDF 1.2 cover.
//! The parser, its syntax nodes and the typed reading and writing of TOML are
//! the module [`isotrip_value::toml`]; this package builds the source model,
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
mod edit;
mod model;
mod profile;

pub use codec::{decode_document, encode, project};
pub use model::{Document, SourceDocument};
pub use profile::{Profile, SPECIFICATION_VERSION, STANDARD_NAMESPACE, Vocabulary};

use isotrip_value::toml::{Retain, parse_bytes};
use purrdf_core::{BaseIri, ContentDigest};

/// Original typed failure from grammar, resource, profile or RDF reconstruction.
#[derive(Debug)]
#[non_exhaustive]
pub enum TomlError {
    /// The TOML parser refused the source: a physical storage refusal while
    /// parsing, invalid UTF-8, a grammar or table-definition conflict, or an
    /// exhausted bound.
    Parse(isotrip_value::toml::Error),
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
            Self::Storage(cause) => cause.fmt(f),
            Self::Profile(reason) => write!(f, "TOML profile: {reason}"),
            Self::Iri(cause) => cause.fmt(f),
            Self::Rdf(cause) => cause.fmt(f),
            Self::Cover(cause) => cause.fmt(f),
            Self::Metadata(reason) => write!(f, "TOML document metadata: {reason}"),
        }
    }
}

purrdf_hash::error_sources!(TomlError, Parse, Storage, Iri, Rdf, Cover);

impl purrdf_hash::error::StructuredError for TomlError {
    fn visit<'error>(&'error self, visitor: &mut dyn purrdf_hash::error::ErrorVisitor<'error>) {
        use purrdf_hash::error::ErrorValue;
        match self {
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
    Parse(isotrip_value::toml::Error),
    Storage(purrdf_lex::allocation::StorageError),
    Iri(purrdf_core::IriError), Rdf(purrdf_core::RdfDiagnostic),
    Cover(purrdf_core::cover::ReconstructError)
});

/// Validate TOML and retain its typed occurrences under an explicit profile.
/// # Errors
/// Reject invalid source identifiers, syntax and exceeded profile bounds.
pub fn analyze<'a>(
    source: SourceDocument<'a>,
    profile: &Profile,
) -> Result<Document<'a>, TomlError> {
    BaseIri::parse(source.id)?;
    let (text, (nodes, statements, keys)) =
        parse_bytes(source.bytes, profile.bounds(), Retain::Source)?;
    let digest = ContentDigest::of(source.bytes);
    let id = profile.document_id(source.id, digest);
    Ok(Document {
        source,
        text,
        nodes,
        statements,
        keys,
        digest,
        id,
        profile: profile.identity(),
    })
}
