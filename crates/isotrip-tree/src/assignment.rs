// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed TOML 1.1 for application models: the parser that retains an ordered
//! source model, and the reader and writer of model events.
//!
//! This module names no dataset and no RDF package. A program that reads its
//! settings from a TOML file into a derived structure needs the model, the
//! derive and this module. The conversion of a TOML document to an RDF dataset
//! is the package `isotrip-toml`, which builds on [`parse_bytes`].
//!
//! A document maps to a record or text-keyed map. The original TOML table
//! declarations and comments do not choose the application's model shape.
//! Missing keys are absent fields, which the application mapping can default
//! to `None`. Encoding a missing option omits its record field. TOML has
//! no null spelling for a map entry, an array element or a present option.
//!
//! Enums use the external representation of
//! [`ExternalEnumWriter`](isotrip_value::ExternalEnumWriter): a unit variant is
//! its name as a string, and any other variant is a table with one key, the
//! variant name, whose value is the payload. A document root is a table, so a
//! root enum value must be a variant with a payload.
//!
//! Fresh output uses deterministic key order. It preserves semantic table and
//! array values rather than their source presentation.

use purrdf_hash::error::{ErrorValue, ErrorVisitor, StructuredError};
use purrdf_lex::allocation::{Ceiling, Memory, StorageError};

use isotrip_value::{Codec, ModelError, ModelPath, Sink};

use crate::operation::assignment::{cost, emit, parse};
pub(crate) mod read;
mod temporal;
mod write;

/// The model state of one document with the account that admits its storage.
mod store {
    use purrdf_lex::allocation::{Ceiling, Memory};

    use super::Account;
    use isotrip_value::DocumentStorage;

    /// A reader's nodes or a writer's tree, with the account that admits the
    /// allocations of the state and of the enum adapter around it against
    /// the model-byte ceiling of the codec's bounds.
    #[derive(Debug)]
    pub struct Accounted<T> {
        pub(super) account: Account,
        pub(super) state: T,
    }

    impl<T> DocumentStorage for Accounted<T> {
        type Admission = Ceiling;

        fn document_memory<R, E>(
            &mut self,
            body: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<R, E>,
        ) -> Result<R, E> {
            self.account.memory(body)
        }
    }
}

use store::Accounted;

pub use crate::operation::assignment::{
    Bounds, Error, Integers, Location, Parsed, Retain, parse_bytes,
};
pub use crate::operation::assignment::{Float, Key, Kind, Node, Scalar, Statement, TableOrigin};
pub use read::Reader;
pub use temporal::{LocalDate, LocalDateTime, LocalTime, OffsetDateTime};
pub use write::Writer;

impl From<&isotrip_format::DocumentBinding> for Bounds {
    fn from(extent: &isotrip_format::DocumentBinding) -> Self {
        Self {
            max_source_bytes: u64::from(extent.bytes),
            max_nodes: extent.nodes,
            max_depth: extent.depth,
            max_model_bytes: u64::from(extent.model_bytes),
        }
    }
}

impl Bounds {
    /// Installed limits of the assignment traversal.
    #[must_use]
    pub fn standard() -> Self {
        crate::documents::assignments().into()
    }
}

/// A TOML codec with explicit limits and no source identifier or vocabulary.
///
/// The codec keeps integers within the signed 64-bit range. An application
/// whose fields need the whole range of `u64` selects it with
/// [`Assignment::integers`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Assignment {
    bounds: Bounds,
    integers: Integers,
}

impl Assignment {
    /// Construct a codec with these input and output limits.
    #[must_use]
    pub const fn new(bounds: Bounds) -> Self {
        Self {
            bounds,
            integers: Integers::Signed,
        }
    }

    /// Read and write the integers of this range.
    #[must_use]
    pub const fn integers(mut self, integers: Integers) -> Self {
        self.integers = integers;
        self
    }
}

impl Default for Assignment {
    fn default() -> Self {
        Self::new(Bounds::standard())
    }
}

impl Codec for Assignment {
    type Reader<'codec, 'de> = Reader;
    type Writer<'codec, 'out, S: Sink + ?Sized + 'out> = Writer<'out, S>;

    fn reader(&self, input: &[u8]) -> Result<Reader, ModelError> {
        let (_, (nodes, _, _)) = parse_bytes(input, self.bounds, self.integers, Retain::Nodes)
            .map_err(|cause| ModelError::malformed(&ModelPath::root(), "table document", cause))?;
        Ok(read::reader(nodes, self.bounds.max_model_bytes))
    }

    fn writer<'out, S: Sink + ?Sized + 'out>(
        &self,
        sink: &'out mut S,
    ) -> Result<Writer<'out, S>, ModelError> {
        Ok(write::writer(sink, self.bounds, self.integers))
    }
}

use emit::Account;

impl Account {
    fn admit<T>(
        &mut self,
        path: &ModelPath<'_>,
        use_memory: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<T, StorageError>,
    ) -> Result<T, ModelError> {
        self.memory(use_memory)
            .map_err(|cause| ModelError::storage(path, cause))
    }
}

#[derive(Debug)]
pub(crate) struct Limit {
    resource: &'static str,
    maximum: u64,
}

impl std::fmt::Display for Limit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "table {} exceeds {}", self.resource, self.maximum)
    }
}

impl std::error::Error for Limit {}

impl StructuredError for Limit {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant(crate::operation::assignment::TYPED_LIMIT);
        visitor.value(Some("resource"), ErrorValue::Code(self.resource));
        visitor.value(
            Some("maximum"),
            ErrorValue::Unsigned(u128::from(self.maximum)),
        );
    }
}

fn limit(path: &ModelPath<'_>, resource: &'static str, maximum: u64) -> ModelError {
    ModelError::malformed(
        path,
        "table model within its limits",
        Limit { resource, maximum },
    )
}
