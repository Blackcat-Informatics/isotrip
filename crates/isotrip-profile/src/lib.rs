// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Offline interpretation of `isotrip-profile-1` over registered logical tables.
//! No publication, retrieval, physical file decoding or implicit vocabulary loading.

mod compile;
mod execute;
mod grammar;
mod limits;
mod rdf;
mod resolve;
mod rule;
mod value;

use std::{collections::BTreeMap, sync::Arc};

pub use execute::{Assessment, Fact, Input, Projection, Source, State};
pub use isotrip_core::Cancellation;
pub use limits::{Amounts, Quantity};
pub use value::{Cell, Field, Kind, Row, Table};

use limits::Meter;
use purrdf_lex::json::Value as Json;

/// Exact SHA-256 commitment to one byte sequence.
pub type Digest = [u8; 32];

/// Declaration identity with a canonical positive decimal revision.
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd)]
pub struct Pin {
    /// Absolute publisher IRI.
    pub id: String,
    /// Revision in the publisher's namespace.
    pub revision: String,
    /// Digest of the exact declaration bytes.
    pub digest: Digest,
}

/// Caller-authorized declarations only. No network fallback exists.
pub type Store = BTreeMap<Pin, Vec<u8>>;

/// Registered logical carrier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// Parquet file.
    Parquet,
    /// Arrow IPC stream.
    ArrowIpc,
}

/// Direction of a registered operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Read ordered cells and generate RDF.
    Read,
    /// Recover ordered cells from RDF.
    Write,
}

/// Admission of a logical binding. Physical adapters check their own variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    /// Exact carrier named in the declaration.
    pub codec: Codec,
    /// Supported direction.
    pub direction: Direction,
}

/// Verified declaration in postorder.
#[derive(Debug)]
pub struct Dependency {
    /// Verified identity.
    pub pin: Pin,
    /// Indices of direct imports in the closure, including repeated edges.
    pub imports: Vec<usize>,
}

/// Declaration-level location of a merged assignment or set entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// Index in the verified closure.
    pub declaration: usize,
    /// JSON Pointer within that declaration.
    pub pointer: String,
}

/// One distinct contribution, in language order.
#[derive(Debug)]
pub struct Contribution {
    /// Member of the profile language.
    pub member: &'static str,
    /// Decoded assignment, or a single tuple of a set-valued member.
    pub value: Json,
    /// All occurrences in dependency order.
    pub origins: Vec<Origin>,
}

/// A compiled root. Immutable after all dependencies and contracts check.
#[derive(Debug)]
pub struct Profile {
    closure: Arc<[Dependency]>,
    contributions: Arc<[Contribution]>,
    vocabulary: Option<Digest>,
    limits: Amounts,
    charges: Amounts,
    codec: Codec,
    directions: Vec<Direction>,
    base: String,
    fields: Arc<[Field]>,
    key: usize,
    facts: Vec<rule::Constant>,
    checks: Vec<rule::Check>,
    rule: Option<rule::Sum>,
}

impl Profile {
    /// Verified postorder with the independently selected root last.
    #[must_use]
    pub fn closure(&self) -> &[Dependency] {
        &self.closure
    }

    /// Exact merged assignments and sets, including definitions and original bounds.
    #[must_use]
    pub fn contributions(&self) -> &[Contribution] {
        &self.contributions
    }

    /// Pin to additional vocabulary interpretation. None means opaque constants.
    #[must_use]
    pub const fn vocabulary(&self) -> Option<Digest> {
        self.vocabulary
    }

    /// Exact carrier of this root.
    #[must_use]
    pub const fn codec(&self) -> Codec {
        self.codec
    }

    /// Enabled directions of this root.
    #[must_use]
    pub fn directions(&self) -> &[Direction] {
        &self.directions
    }

    /// Checked storage schema, including effective restrictions.
    #[must_use]
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    /// Index of the non-nullable text key.
    #[must_use]
    pub const fn key(&self) -> usize {
        self.key
    }

    /// Inclusive ceilings, fixed before resolution.
    #[must_use]
    pub const fn limits(&self) -> &Amounts {
        &self.limits
    }

    /// Recorded compilation costs.
    #[must_use]
    pub const fn charges(&self) -> &Amounts {
        &self.charges
    }

    fn root(&self) -> &Pin {
        &self.closure[self.closure.len() - 1].pin
    }

    fn require(&self, binding: Binding, meter: &Meter<'_>) -> Result<()> {
        if self.codec != binding.codec || !self.directions.contains(&binding.direction) {
            return Err(meter.error(Code::Capability, "unregistered codec or direction"));
        }
        Ok(())
    }
}

/// First refusing phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Pin, identity, graph or syntax check.
    Resolution,
    /// Composition and static typing.
    Composition,
    /// Selection of an authorized storage operation.
    Capability,
    /// Source binding, schema and cell checks.
    Admission,
    /// Key and row constraints.
    Validation,
    /// One-pass support assessment.
    Inference,
    /// Graph generation.
    Projection,
    /// Inverse and evidence checks.
    Inverse,
}

/// Language 1 diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// Invalid syntax or static reference.
    Schema,
    /// Missing, malformed or inconsistent pin or source.
    Bind,
    /// Incompatible assignments or restrictions.
    Conflict,
    /// Unavailable carrier or operation.
    Capability,
    /// Invalid cell or storage shape.
    Type,
    /// Failed validation or required support.
    Constraint,
    /// Resource limit.
    Limit,
    /// Interrupted by the caller.
    Cancel,
    /// Failed reconstruction or comparison.
    Evidence,
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Schema => f.write_str("E_SCHEMA"),
            Self::Bind => f.write_str("E_BIND"),
            Self::Conflict => f.write_str("E_CONFLICT"),
            Self::Capability => f.write_str("E_CAPABILITY"),
            Self::Type => f.write_str("E_TYPE"),
            Self::Constraint => f.write_str("E_CONSTRAINT"),
            Self::Limit => f.write_str("E_LIMIT"),
            Self::Cancel => f.write_str("E_CANCEL"),
            Self::Evidence => f.write_str("E_EVIDENCE"),
        }
    }
}

impl std::error::Error for Code {}

/// Address within one declaration or operation.
#[derive(Debug, Clone, Default)]
pub struct Location {
    /// JSON Pointer when processing a declaration.
    pub pointer: Option<String>,
    /// Zero-based row, if known.
    pub row: Option<usize>,
    /// Zero-based column, if known.
    pub field: Option<usize>,
    /// Evaluated rule, if applicable.
    pub rule: Option<String>,
    /// Resource that was exhausted.
    pub limit: Option<Quantity>,
}

/// A refused operation. No tentative plan or dataset accompanies a failure.
#[derive(Debug)]

pub struct Error {
    /// Machine-readable failure.
    pub code: Code,
    /// Earliest failing phase.
    pub phase: Phase,
    /// Declaration responsible for the operation or clause.
    pub pin: Arc<Pin>,
    /// Address of this refusal.
    pub location: Box<Location>,
    /// Violated invariant.
    pub reason: &'static str,
    /// Underlying parser, builder or comparison error.
    pub source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} in {:?} at {:?} {:?}: {}",
            self.code, self.phase, self.pin, self.location, self.reason
        )
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|e| e as &(dyn std::error::Error + 'static))
    }
}

impl Error {
    fn caused(mut self, source: impl std::error::Error + Send + Sync + 'static) -> Self {
        self.source = Some(Box::new(source));
        self
    }
}

type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests;
