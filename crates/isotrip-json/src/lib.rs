// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ordered JSON as a queryable RDF 1.2 byte cover.
//!
//! [`analyze`] validates JSON and borrows its lexical spans; [`project`] writes
//! the model directly to the shared IR. [`decode_document`] reads an explicitly
//! selected document, reconstructs its bytes through the kernel cover law, then
//! reparses them to verify every asserted occurrence, path, kind and identity.
//! Object order, duplicate keys, whitespace, escapes and number spellings survive.
//! A profile and vocabulary are always explicit.
//!
//! [`SPEC.md`](https://github.com/Blackcat-Informatics/isotrip/blob/main/crates/isotrip-json/SPEC.md)
//! is the contract of this crate. The crate builds for `wasm32-unknown-unknown`.
//!

#![forbid(unsafe_code)]
//! Lossless ordered JSON to RDF 1.2: queryable occurrences over a verified verbatim byte cover.

mod decode;
mod error;
mod model;
mod profile;
mod project;

pub use decode::{decode_document, decode_with};
pub use error::JsonError;
pub use model::{Document, Kind, SourceDocument, Value};
pub use profile::{Bounds, Profile, STANDARD_NAMESPACE, Vocabulary};
pub use project::{encode, project};

use purrdf_core::{BaseIri, ContentDigest};

/// Validate a source and describe its occurrences without copying source spans.
/// # Errors
/// Reject invalid source identifiers, syntax and exceeded profile bounds.
pub fn analyze<'a>(
    source: SourceDocument<'a>,
    profile: &Profile,
) -> Result<Document<'a>, JsonError> {
    analyze_with(
        source,
        profile,
        profile.traversal()?.as_ref(),
        &isotrip_format::Cancellation::default(),
    )
}

/// Read a document under the selected traversal and the supplied cover extent.
/// # Errors
/// Reject invalid identity, unavailable features, exceeded ceilings and malformed input.
pub fn analyze_with<'a>(
    source: SourceDocument<'a>,
    profile: &Profile,
    binding: &isotrip_tree::Binding,
    stop: &isotrip_format::Cancellation,
) -> Result<Document<'a>, JsonError> {
    BaseIri::parse(source.id).map_err(JsonError::Iri)?;
    let tree = binding.within(profile.bounds()).read(source.bytes, stop)?;
    let digest = ContentDigest::of(source.bytes);
    let id = profile.document_id(source.id, &digest);
    Ok(Document {
        source,
        tree,
        digest,
        id,
        profile_id: profile.identity(),
    })
}
