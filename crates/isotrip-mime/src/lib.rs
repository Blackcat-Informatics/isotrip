// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Lossless MIME-to-RDF over unchanged caller-owned octets and the kernel's
//! single byte-cover law. Select a [`Profile`] explicitly, [`analyze`] original
//! bytes, [`project`] ordered occurrences, and [`decode_document`] only after
//! complete cover and metadata validation. Invalid message syntax is retained
//! as typed [`Problem`] occurrences; repairs and charset guesses are never
//! substituted for source bytes. Flat parts and iterative parsing impose no
//! compiled depth/count/size ceiling. Every resource maximum is caller policy.
//!
//! [`SPEC.md`](https://github.com/Blackcat-Informatics/isotrip/blob/main/crates/isotrip-mime/SPEC.md)
//! is the contract of this crate. The crate builds for `wasm32-unknown-unknown`.
//!

mod decode;
mod error;
mod identity;
mod model;
mod parse;
mod profile;
mod project;

#[cfg(test)]
mod ownership_tests;

pub use decode::{decode_document, decode_with};
pub use error::MimeError;
pub use isotrip_parts::{
    Base64Refusal, Header, MediaType, Part, Problem, ProblemKind, Structure, StructureKind,
    TransferEncoding, TransferFailure,
};
pub use model::{DecodedAttachment, Document, SourceDocument};
pub use parse::{analyze, analyze_with};
pub use profile::{Limits, Profile, STANDARD_NAMESPACE, Vocabulary};
pub use project::{project, project_with};

fn check(stop: &isotrip_format::Cancellation) -> Result<(), MimeError> {
    stop.check().map_err(|_cancelled| {
        MimeError::Binding(isotrip_parts::Error::Contract(isotrip_format::Code::Cancel))
    })
}
