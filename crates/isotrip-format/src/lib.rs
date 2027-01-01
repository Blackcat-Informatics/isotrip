// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Structural values, checked declarations and operation contracts.
//! An application supplies its own capabilities and authorized definitions.

mod contract;
pub use contract::{
    ContractFields, ContractPlan, ContractSpec, ExchangeAction, ExchangeDocuments, ProtocolSpec,
    RecordChoice, RecordPlan,
};
mod table;
pub use table::{CellText, ColumnProperty, ListText, Omission, TableAsset, TablePlan, TableSpec};
mod losses;
pub use losses::{ConversionLoss, Distinction, LossPlan, LossRule, LossSpec, LossTarget};
mod catalog;
pub use catalog::{
    Catalog, Distribution, Import, Method, ProjectionSpec, Registration, Selected, TimeDisplay,
};
mod dataset;
pub use dataset::{DATASET, DatasetBinding, DatasetUse, Graphs};
mod documents;
pub use documents::{DOCUMENTS, DocumentBinding, DocumentRules, StreamExtent};
mod events;
mod image;
pub use events::{EVENTS, EventBinding, EventRules, MemberLayout, Presence, RecordFraming};
pub use image::{FieldTerm, IMAGE, ImageBinding, TermForm, TermSpelling};
mod evidence;
mod expression;
mod host;
mod limits;
mod matrix;
pub use matrix::{MATRIX, MatrixBinding, MatrixMapping, Recovery};
mod octets;
mod unit;
pub use unit::{AssetContent, AssetRule, EnvelopeHeaders, EnvelopeNames, UNIT, UnitBinding};
mod outline;
pub use outline::{BlockRules, HeadingRules, OUTLINE, OutlineBinding, OutlineRules};
mod parts;
pub use parts::{PARTS, PartBinding, PartExtent, TransferRule};
mod portable;
mod stored;
pub use evidence::{Evidence, Residual};
pub use expression::{Domain, Expression, Integer, Refusal, Spelled, Value};
pub use host::{Directions, Tables, Traversals};
pub use octets::{LineFraming, LinesBinding, MemberSequence, OctetsBinding};
pub use portable::{bounded, canonical, stated, unpack, unpack_with};
mod shipped;
pub use shipped::{
    BINDINGS, LINES, Library, OCTETS, ROWS, TREE, catalog, definition, matrix_binding, records,
    tree_definition,
};
mod definition;
pub use definition::*;
#[cfg(test)]
mod tests;

pub use isotrip_core::Cancellation;
pub use limits::{Amounts, Quantity};
use std::{collections::BTreeMap, sync::Arc};

/// Exact SHA-256 commitment to one byte sequence.
pub type Digest = [u8; 32];

/// Declaration identity with a canonical positive decimal revision.
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, isotrip_value::Model)]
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

/// A validated registration from a pinned catalog.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Alias {
    registration: Arc<Registration>,
}

impl std::ops::Deref for Alias {
    type Target = Registration;
    fn deref(&self) -> &Registration {
        &self.registration
    }
}

/// A structural column, with no implicit domain claims.
#[derive(Debug, Clone, Eq, PartialEq, isotrip_value::Model)]
pub struct Column {
    /// Storage name.
    pub name: String,
    /// Whether the column admits null.
    pub nullable: bool,
    /// Representation of a non-null value.
    pub kind: Kind,
}

/// Direction of a registered operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Read from storage.
    Read,
    /// Write to storage.
    Write,
    /// Resolve changes on a source and reopen the edited product.
    Edit,
}

/// Admission of a logical binding. Physical adapters check their own variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// Exact carrier named in the declaration.
    pub codec: Alias,
    /// Supported direction.
    pub direction: Direction,
}

/// Source bytes and independently selected commitment under one logical carrier.
#[derive(Clone, Debug)]
pub struct Source<'a> {
    /// Actual complete input.
    pub bytes: &'a [u8],
    /// Required digest over exactly these bytes.
    pub digest: Digest,
    /// Selected registered binding.
    pub codec: Alias,
}

impl<'a> Source<'a> {
    /// Commit to the supplied bytes when the input has no independent digest.
    /// Use the original commitment for verification against an external source.
    #[must_use]
    pub fn from_bytes(codec: Alias, bytes: &'a [u8]) -> Self {
        Self {
            codec,
            bytes,
            digest: thin_rust_sha2::Sha256::digest(bytes),
        }
    }
}

/// Effective registered type. An outer nullable wrapper belongs to the field.
#[derive(Clone, Debug, PartialEq, Eq, isotrip_value::Model)]
pub enum Kind {
    /// Unicode scalar sequence.
    Text,
    /// Exact text label from this declaration.
    Enum(Vec<String>),
    /// Inclusive coefficient interval after specialization.
    Scaled {
        /// Number of fractional decimal places.
        scale: u8,
        /// Smallest permitted coefficient.
        low: i32,
        /// Largest permitted coefficient.
        high: i32,
    },
    /// UTC time in milliseconds. A profile declaration admits only whole seconds
    /// of it, while a column read from a file can hold any millisecond.
    Utc,
    /// Ordered list of nullable text.
    List,
    /// UTC time at any millisecond.
    Instant,
    /// Any other type. The cell is [`Cell::Text`] with the canonical tree of
    /// the value, which [`Expression::check`] reads.
    Tree(Expression),
}

/// One cell in declaration order. A null and an empty list are distinct.
#[derive(Clone, Debug, PartialEq, Eq, isotrip_value::Model)]
pub enum Cell {
    /// Null cell in a nullable field.
    Null,
    /// Exact text, an enum label or the canonical tree of a value.
    Text(String),
    /// Signed coefficient at the field's scale.
    Scaled(i32),
    /// Signed Unix milliseconds.
    Utc(i64),
    /// Ordered, potentially repeated, nullable values.
    List(Vec<Option<String>>),
}

/// One cell per field without record wrappers.
pub type Row = Vec<Cell>;
/// Rows in physical source order.
pub type Table = Vec<Row>;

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
    /// The selected definition excludes this physical representation.
    Excluded,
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

impl Code {
    /// Stable identifier for structured diagnostics.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Schema => "E_SCHEMA",
            Self::Bind => "E_BIND",
            Self::Conflict => "E_CONFLICT",
            Self::Capability => "E_CAPABILITY",
            Self::Excluded => "E_EXCLUDED",
            Self::Type => "E_TYPE",
            Self::Constraint => "E_CONSTRAINT",
            Self::Limit => "E_LIMIT",
            Self::Cancel => "E_CANCEL",
            Self::Evidence => "E_EVIDENCE",
        }
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(self.name())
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
        Some(self.source.as_deref()?)
    }
}

impl Error {
    /// Keep the underlying diagnostic with its original source location.
    #[must_use]
    pub fn caused(mut self, source: impl std::error::Error + Send + Sync + 'static) -> Self {
        self.source = Some(Box::new(source));
        self
    }
}

/// Physical contract borrowed from a checked interpretation.
/// All members describe the same compiled root and remain fixed during execution.
#[derive(Debug, Clone)]
pub struct TableBinding<'a> {
    /// Declaration responsible for a physical diagnostic.
    pub root: &'a Pin,
    /// Selected storage binding.
    pub codec: Alias,
    /// Authorized directions.
    pub directions: &'a [Direction],
    /// Effective receiver ceilings.
    pub limits: &'a Amounts,
    /// Ordered structural schema accepted by the binding.
    pub columns: &'a [Column],
}

/// Host interpretation of a table. The codec sees only structural columns.
pub trait Interpretation {
    /// The checked result, owned by the host.
    type View;

    /// Borrow the physical contract that governs this interpretation.
    fn binding(&self) -> TableBinding<'_>;

    /// Authenticate the source before decoding and return the checked projector.
    /// # Errors
    /// Reject unauthorized directions, mismatched commitments and interrupted operations.
    fn authorize<'a>(
        &'a self,
        source: Source<'a>,
        support: bool,
        stop: &'a Cancellation,
    ) -> Result<impl FnOnce(Table) -> Result<Self::View, Error> + 'a, Error>;

    /// Validate the independently reopened rows before releasing the output.
    /// # Errors
    /// Reject invalid rows, unmet obligations, exhausted resources and cancellation.
    fn verify_rows(
        &self,
        rows: Table,
        bytes: usize,
        support: bool,
        stop: &Cancellation,
    ) -> Result<(), Error>;
}
