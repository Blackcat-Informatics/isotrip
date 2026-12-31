// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded 0.3 binary fields, physical envelopes, RDF and asset bodies.
//! Framing success alone makes no claim about the logical unit.

pub mod assets;
mod definition;
mod fields;
mod file;
mod frame;
mod payload;
mod rdf;
mod read;
mod write;

pub use definition::{SelectedUnit, UnitFile, registry};
pub use fields::{Decoder, Encoder};
pub use file::{FileLimits, Opened, Reader, output::write_unit};
pub use frame::{Envelope, FrameLimits, Mode, Record};
pub use isotrip_core::{Cancellation, Limits};
pub use payload::{Payload, Payloads, Prior, PriorStore, unpack};
pub use rdf::index::{PredicateIndex, PredicateView, Relation};
pub use rdf::{BodyLimits, RdfBody, RdfReader, RowLayout, decode_rows, encode_rows};
pub use read::{decode, read};
pub use thin_rust_hex::Lower as Hex;
pub use write::encode;

use isotrip_core::Interrupt;
use thin_rust_sha2::Sha256;

/// The largest body of a Compact envelope, in octets.
const COMPACT_LIMIT: usize = 64 * 1024;

/// Octets of input that one SHA-256 update takes, so that a cancellation is seen between them.
const HASH_CHUNK: usize = 64 * 1024;

/// Binary §12 diagnostic category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// Invalid ISOT prefix.
    Magic,
    /// Unsupported revision.
    Version,
    /// Unknown or unrequested file mode.
    Mode,
    /// Reserved header byte set.
    Flags,
    /// Truncated field.
    Eof,
    /// Stream ended between records before END.
    End,
    /// Surplus input.
    Trailing,
    /// Nonminimal or overflowing unsigned integer.
    Varint,
    /// Inconsistent length or overflowing range.
    Length,
    /// Malformed UTF-8.
    Utf8,
    /// Invalid Archive directory, extent or trailer.
    Index,
    /// Archive root mismatch.
    Root,
    /// Record, chain, Compact or expected commitment mismatch.
    Hash,
    /// Unknown kind, misplaced record or invalid key.
    Order,
    /// Invalid codec, selector or compression framing.
    Codec,
    /// Missing, malformed or substituted prior package.
    Prior,
    /// Invalid tag, component, term role or IRI prefix.
    Term,
    /// Unavailable, forward or forbidden zero ID.
    Reference,
    /// Invalid unsigned vector or arithmetic overflow.
    Vector,
    /// A PAGE assignment or empty graph declaration is invalid.
    Page,
    /// Predicate layout or root disagreement.
    Layout,
    /// Selected mode cannot carry the requested object.
    Selection,
    /// The registered definition excludes this body encoding.
    Excluded,
    /// The receiver lacks the operation for this body encoding.
    Capability,
    /// An explicit graph conflicts with generated graph ownership.
    Ownership,
    /// Invalid type declaration.
    Schema,
    /// Invalid schema pin, target or association.
    Bind,
    /// Value outside the declared domain.
    Type,
    /// Output changed the requested logical unit.
    Evidence,
    /// Invalid asset profile, media or source grammar.
    Profile,
    /// Invalid source manifest, partition or location.
    Map,
    /// Malformed reversible CSV columns.
    Table,
    /// Resource limit or allocation refusal.
    Limit,
    /// Operation cancelled.
    Cancel,
    /// Input transport failure.
    Io,
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Magic => f.write_str("E_MAGIC"),
            Self::Version => f.write_str("E_VERSION"),
            Self::Mode => f.write_str("E_MODE"),
            Self::Flags => f.write_str("E_FLAGS"),
            Self::Eof => f.write_str("E_EOF"),
            Self::End => f.write_str("E_END"),
            Self::Trailing => f.write_str("E_TRAILING"),
            Self::Varint => f.write_str("E_VARINT"),
            Self::Length => f.write_str("E_LENGTH"),
            Self::Utf8 => f.write_str("E_UTF8"),
            Self::Index => f.write_str("E_INDEX"),
            Self::Root => f.write_str("E_ROOT"),
            Self::Hash => f.write_str("E_HASH"),
            Self::Order => f.write_str("E_ORDER"),
            Self::Codec => f.write_str("E_CODEC"),
            Self::Prior => f.write_str("E_PRIOR"),
            Self::Term => f.write_str("E_TERM"),
            Self::Reference => f.write_str("E_REF"),
            Self::Vector => f.write_str("E_VECTOR"),
            Self::Page => f.write_str("E_PAGE"),
            Self::Layout => f.write_str("E_LAYOUT"),
            Self::Selection => f.write_str("E_SELECTION"),
            Self::Excluded => f.write_str("E_EXCLUDED"),
            Self::Capability => f.write_str("E_CAPABILITY"),
            Self::Ownership => f.write_str("E_OWNERSHIP"),
            Self::Schema => f.write_str("E_SCHEMA"),
            Self::Bind => f.write_str("E_BIND"),
            Self::Type => f.write_str("E_TYPE"),
            Self::Evidence => f.write_str("E_EVIDENCE"),
            Self::Profile => f.write_str("E_PROFILE"),
            Self::Map => f.write_str("E_MAP"),
            Self::Table => f.write_str("E_TABLE"),
            Self::Limit => f.write_str("E_LIMIT"),
            Self::Cancel => f.write_str("E_CANCEL"),
            Self::Io => f.write_str("E_IO"),
        }
    }
}

impl std::error::Error for Code {}

/// Failure at an absolute zero-based byte position. For encoding, the
/// position refers to the tentative output. No prefix is returned.
#[derive(Debug)]

pub struct Error {
    /// Stable diagnostic.
    pub code: Code,
    /// First affected field or offending byte, or the end of available input.
    pub offset: usize,
    /// Zero-based record number where known.
    pub record: Option<usize>,
    /// Original transport or underlying storage or RDF failure, if present.
    pub source: Option<std::io::Error>,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at byte {}", self.code, self.offset)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|e| e as &(dyn std::error::Error + 'static))
    }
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
    /// The refusal of the unit admission that this error reports, with its
    /// kind and asset. `None` when the failure did not come from admitting the
    /// unit, and for an interrupt, which only [`code`](Self::code) states.
    #[must_use]
    pub fn unit(&self) -> Option<&isotrip_model::UnitError> {
        self.source.as_ref()?.get_ref()?.downcast_ref()
    }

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
        for chunk in part.chunks(HASH_CHUNK) {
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

fn debit(remaining: &mut usize, n: usize, at: usize) -> Result<(), Error> {
    *remaining = remaining.checked_sub(n).ok_or_else(|| Code::Limit.at(at))?;
    Ok(())
}

fn checkpoint(stop: &Cancellation, offset: usize) -> Result<(), Error> {
    stop.check()
        .map_err(|error| Error::interrupt(error, offset))
}

#[cfg(test)]
mod tests;
