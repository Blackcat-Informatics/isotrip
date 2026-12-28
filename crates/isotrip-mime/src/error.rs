// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use purrdf_core::{
    IriError, RdfDiagnostic,
    cover::{EmitError, ReconstructError},
};

use crate::TransferFailure;
/// A declared-resource, profile, cover, RDF or deterministic decoding refusal.
/// Malformed message structure is ordinarily represented as a typed occurrence.
#[derive(Debug)]
#[non_exhaustive]
pub enum MimeError {
    /// Refusal by the registered part traversal.
    Binding(isotrip_parts::Error),
    /// Logical capacity or physical storage refused RDF construction.
    Storage(purrdf_lex::allocation::StorageError),
    /// Invalid absolute source or vocabulary IRI.
    Iri(IriError),
    /// The selected profile name is empty.
    EmptyProfile,
    /// The original namespace lacks the required separator.
    Namespace(String),
    /// The original local name is outside the vocabulary.
    UnknownTerm(String),
    /// The caller's declared maximum was exceeded.
    Limit {
        /// Resource whose observed use exceeded the explicit maximum.
        resource: &'static str,
        /// Original caller-declared maximum.
        limit: u64,
        /// Observed use in the same units.
        actual: u64,
    },
    /// A projection was requested under a different profile.
    ProfileMismatch {
        /// Expected profile identity.
        expected: purrdf_core::ContentDigest,
        /// Original document identity for the selected profile.
        actual: purrdf_core::ContentDigest,
    },
    /// An encoded profile identifier differs from the selected profile.
    DeclaredProfile {
        /// Expected profile identity.
        expected: purrdf_core::ContentDigest,
        /// Original RDF lexical form.
        declared: String,
    },
    /// The shared emitter refused the producer's partition.
    Emit(EmitError),
    /// The one cover decoder refused the asserted bytes.
    Cover(ReconstructError),
    /// The IR refused a term or statement.
    Rdf(RdfDiagnostic),
    /// Selected RDF document has inconsistent, missing or invented metadata.
    Metadata {
        /// Selected document or occurrence IRI.
        subject: String,
        /// Metadata field or closed representation invariant that failed.
        field: &'static str,
    },
    /// The requested part occurrence does not exist.
    UnknownPart(usize),
    /// Exact transfer decoding is undefined or malformed; no partial payload escapes.
    Transfer {
        /// Original part occurrence index.
        part: usize,
        /// Absolute source byte where decoding failed.
        at: usize,
        /// Original transfer failure.
        cause: TransferFailure,
    },
}

impl purrdf_hash::error::StructuredError for MimeError {
    purrdf_hash::error_visit! {
        Binding(e) => "part-traversal" {"code"=>Code(e.code().name())},
        Storage(cause) => "mime-storage" { "cause" => Cause(cause) },
        Iri(cause) => "mime-iri" { "cause" => Cause(cause) },
        EmptyProfile => "mime-profile-empty" {},
        Namespace(base) => "mime-profile-namespace" {"base"=>Iri(base)},
        UnknownTerm(local) => "mime-profile-term" {"local"=>Text(local)},
        Limit { resource, limit,actual } => "mime-limit" {"actual"=>Unsigned(u128::from(*actual)), "resource" => Code(resource), "limit" => Unsigned(u128::from(*limit)) },
        ProfileMismatch {expected,actual} => "mime-profile-mismatch" {"expected"=>Record(expected),"actual"=>Record(actual)},
        DeclaredProfile {expected,declared}=>"mime-profile-declared"{"expected"=>Record(expected),"declared"=>Text(declared)},
        Emit(cause) => "mime-emit" { "cause" => Cause(cause) },
        Cover(cause) => "mime-cover" { "cause" => Cause(cause) },
        Rdf(cause) => "mime-rdf" { "cause" => Cause(cause) },
        Metadata { subject, field } => "mime-metadata" { "subject" => Text(subject), "field" => Code(field) },
        UnknownPart(part) => "mime-unknown-part" { "part" => Unsigned(*part as u128) },
        Transfer { part, at, cause } => "mime-transfer" { "part" => Unsigned(*part as u128), "at" => ByteCount(*at as u128), "reason" => Text(cause.reason()),"cause"=>Cause(cause) },
    }
}

impl std::fmt::Display for MimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(error) => write!(f, "MIME storage: {error}"),
            Self::Iri(error) => write!(f, "MIME IRI: {error}"),
            Self::EmptyProfile => f.write_str("MIME profile: profile name is empty"),
            Self::Binding(e) => e.fmt(f),
            Self::Namespace(_) => f.write_str("MIME profile: vocabulary must end in # or /"),
            Self::UnknownTerm(_) => f.write_str("MIME profile: unknown vocabulary term"),
            Self::Limit {
                resource, limit, ..
            } => {
                write!(f, "MIME {resource} exceeds caller limit {limit}")
            }
            Self::ProfileMismatch { .. } | Self::DeclaredProfile { .. } => {
                f.write_str("MIME profile identity differs")
            }
            Self::Emit(error) => write!(f, "MIME emission: {error}"),
            Self::Cover(error) => write!(f, "MIME cover: {error}"),
            Self::Rdf(error) => write!(f, "MIME RDF: {error}"),
            Self::Metadata { subject, field } => write!(f, "MIME node {subject}: invalid {field}"),
            Self::UnknownPart(part) => write!(f, "MIME part {part} does not exist"),
            Self::Transfer { part, at, cause } => {
                write!(f, "MIME part {part}, byte {at}: {cause}")
            }
        }
    }
}

impl std::error::Error for MimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Binding(e) => Some(e),
            Self::Transfer { cause, .. } => Some(cause),
            Self::Storage(error) => Some(error),
            Self::Iri(error) => Some(error),
            Self::Emit(error) => Some(error),
            Self::Cover(error) => Some(error),
            Self::Rdf(error) => Some(error),
            _ => None,
        }
    }
}

purrdf_lex::variant_from!(MimeError {
    Storage(purrdf_lex::allocation::StorageError), Iri(IriError), Emit(EmitError), Cover(ReconstructError), Rdf(RdfDiagnostic)
});

pub(crate) fn metadata(subject: &str, field: &'static str) -> MimeError {
    MimeError::Metadata {
        subject: subject.to_owned(),
        field,
    }
}
