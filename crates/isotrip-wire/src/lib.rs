// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded 0.3 binary fields, physical envelopes, RDF and asset bodies.
//! Framing success alone makes no claim about the logical unit.

pub mod assets;
mod fields;
mod file;
mod frame;
mod payload;
mod rdf;
mod read;
mod write;

pub use fields::{Decoder, Encoder};
pub use file::{FileLimits, Opened, Reader, output::write_unit};
pub use frame::{Envelope, FrameLimits, Mode, Record};
pub use isotrip_core::{Cancellation, Limits};
pub use payload::{Payload, Payloads, Prior, PriorStore, unpack};
pub use purrdf_hash::hex::Lower as Hex;
pub use rdf::index::{PredicateIndex, PredicateView, Relation};
pub use rdf::{BodyLimits, RdfBody, RdfReader, RowLayout, decode_rows, encode_rows};
pub use read::{decode, read};
pub use write::encode;

use isotrip_core::Interrupt;
use purrdf_hash::sha2::Sha256;
use thiserror::Error;

/// Binary §12 diagnostic category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum Code {
    /// Invalid ISOT prefix.
    #[error("E_MAGIC")]
    Magic,
    /// Unsupported revision.
    #[error("E_VERSION")]
    Version,
    /// Unknown or unrequested file mode.
    #[error("E_MODE")]
    Mode,
    /// Reserved header byte set.
    #[error("E_FLAGS")]
    Flags,
    /// Truncated field.
    #[error("E_EOF")]
    Eof,
    /// Stream ended between records before END.
    #[error("E_END")]
    End,
    /// Surplus input.
    #[error("E_TRAILING")]
    Trailing,
    /// Nonminimal or overflowing unsigned integer.
    #[error("E_VARINT")]
    Varint,
    /// Inconsistent length or overflowing range.
    #[error("E_LENGTH")]
    Length,
    /// Malformed UTF-8.
    #[error("E_UTF8")]
    Utf8,
    /// Invalid Archive directory, extent or trailer.
    #[error("E_INDEX")]
    Index,
    /// Archive root mismatch.
    #[error("E_ROOT")]
    Root,
    /// Record, chain, Compact or expected commitment mismatch.
    #[error("E_HASH")]
    Hash,
    /// Unknown kind, misplaced record or invalid key.
    #[error("E_ORDER")]
    Order,
    /// Invalid codec, selector or compression framing.
    #[error("E_CODEC")]
    Codec,
    /// Missing, malformed or substituted prior package.
    #[error("E_PRIOR")]
    Prior,
    /// Invalid tag, component, term role or IRI prefix.
    #[error("E_TERM")]
    Term,
    /// Unavailable, forward or forbidden zero ID.
    #[error("E_REF")]
    Reference,
    /// Invalid unsigned vector or arithmetic overflow.
    #[error("E_VECTOR")]
    Vector,
    /// A PAGE assignment or empty graph declaration is invalid.
    #[error("E_PAGE")]
    Page,
    /// Predicate layout or root disagreement.
    #[error("E_LAYOUT")]
    Layout,
    /// Selected mode cannot carry the requested object.
    #[error("E_SELECTION")]
    Selection,
    /// An explicit graph conflicts with generated graph ownership.
    #[error("E_OWNERSHIP")]
    Ownership,
    /// Invalid type declaration.
    #[error("E_SCHEMA")]
    Schema,
    /// Invalid schema pin, target or association.
    #[error("E_BIND")]
    Bind,
    /// Value outside the declared domain.
    #[error("E_TYPE")]
    Type,
    /// Output changed the requested logical unit.
    #[error("E_EVIDENCE")]
    Evidence,
    /// Invalid asset profile, media or source grammar.
    #[error("E_PROFILE")]
    Profile,
    /// Invalid source manifest, partition or location.
    #[error("E_MAP")]
    Map,
    /// Malformed reversible CSV columns.
    #[error("E_TABLE")]
    Table,
    /// Resource limit or allocation refusal.
    #[error("E_LIMIT")]
    Limit,
    /// Operation cancelled.
    #[error("E_CANCEL")]
    Cancel,
    /// Input transport failure.
    #[error("E_IO")]
    Io,
}

/// Failure at an absolute zero-based byte position. For encoding, the
/// position refers to the tentative output. No prefix is returned.
#[derive(Debug, Error)]
#[error("{code} at byte {offset}")]
pub struct Error {
    /// Stable diagnostic.
    pub code: Code,
    /// First affected field or offending byte, or the end of available input.
    pub offset: usize,
    /// Zero-based record number where known.
    pub record: Option<usize>,
    /// Original transport or underlying storage or RDF failure, if present.
    #[source]
    pub source: Option<std::io::Error>,
}

impl Code {
    fn at(self, offset: usize) -> Error {
        Error {
            code: self,
            offset,
            record: None,
            source: None,
        }
    }
}

impl Error {
    fn in_record(mut self, index: usize) -> Self {
        self.record = Some(index);
        self
    }

    fn interrupt(error: Interrupt, offset: usize) -> Self {
        match error {
            Interrupt::Cancelled => Code::Cancel,
            Interrupt::Items | Interrupt::Bytes => Code::Limit,
        }
        .at(offset)
    }
}

/// Hash the concatenation of byte slices with SHA-256, without a join buffer.
///
/// # Errors
/// Returns `E_CANCEL` at a chunk boundary if cancellation is requested or
/// `E_LENGTH` when the SHA-256 bit count cannot fit in 64 bits.
pub fn hash(parts: &[&[u8]], stop: &Cancellation) -> Result<[u8; 32], Error> {
    let mut digest = Sha256::new();
    let mut offset = 0usize;
    for part in parts {
        checkpoint(stop, offset)?;
        for chunk in part.chunks(65536) {
            checkpoint(stop, offset)?;
            offset = offset
                .checked_add(chunk.len())
                .filter(|&n| n as u64 <= u64::MAX / 8)
                .ok_or_else(|| Code::Length.at(offset))?;
            digest.update(chunk);
        }
    }
    checkpoint(stop, offset)?;
    Ok(digest.finalize())
}

fn checkpoint(stop: &Cancellation, offset: usize) -> Result<(), Error> {
    stop.check()
        .map_err(|error| Error::interrupt(error, offset))
}

#[cfg(test)]
mod tests;
