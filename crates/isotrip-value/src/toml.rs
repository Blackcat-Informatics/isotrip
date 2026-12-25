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
//! [`ExternalEnumWriter`](crate::ExternalEnumWriter): a unit variant is
//! its name as a string, and any other variant is a table with one key, the
//! variant name, whose value is the payload. A document root is a table, so a
//! root enum value must be a variant with a payload.
//!
//! Fresh output uses deterministic key order. It preserves semantic table and
//! array values rather than their source presentation.

use purrdf_hash::error::{ErrorValue, ErrorVisitor, StructuredError};
use purrdf_lex::allocation::{Ceiling, Memory, StorageError};

use crate::{Codec, ModelError, ModelPath, Sink};

mod cost;
mod error;
mod parse;
mod read;
mod syntax;
mod temporal;
mod write;

/// The model state of one document with the account that admits its storage.
mod store {
    use purrdf_lex::allocation::{Ceiling, Memory};

    use super::Account;
    use crate::DocumentStorage;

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

pub use error::{Error, Location};
pub use parse::{Parsed, Retain, parse_bytes};
pub use read::Reader;
pub use syntax::{Float, Key, Kind, Node, Scalar, Statement, TableOrigin};
pub use temporal::{LocalDate, LocalDateTime, LocalTime, OffsetDateTime};
pub use write::Writer;

/// Explicit portable resource contract. A profile that identifies a parse
/// states these bounds as part of its identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// Maximum original source bytes.
    pub max_source_bytes: u64,
    /// Maximum semantic nodes and, separately, authored statements.
    pub max_nodes: u32,
    /// Maximum semantic nesting including dotted keys and array elements.
    pub max_depth: u32,
    /// Maximum retained model/path/key/scalar work in bytes.
    pub max_model_bytes: u64,
}

impl Bounds {
    /// Explicit standard contract: 16 MiB input, one million nodes, depth 256,
    /// and 256 MiB model admission. No parser uses native recursive descent.
    #[must_use]
    pub const fn standard() -> Self {
        Self {
            max_source_bytes: 16 * 1024 * 1024,
            max_nodes: 1_048_576,
            max_depth: 256,
            max_model_bytes: 256 * 1024 * 1024,
        }
    }
}

/// A TOML codec with explicit limits and no source identifier or vocabulary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Toml {
    bounds: Bounds,
}

impl Toml {
    /// Construct a codec with these input and output limits.
    #[must_use]
    pub const fn new(bounds: Bounds) -> Self {
        Self { bounds }
    }
}

impl Default for Toml {
    fn default() -> Self {
        Self::new(Bounds::standard())
    }
}

impl Codec for Toml {
    type Reader<'codec, 'de> = Reader;
    type Writer<'codec, 'out, S: Sink + ?Sized + 'out> = Writer<'out, S>;

    fn reader(&self, input: &[u8]) -> Result<Reader, ModelError> {
        let (_, (nodes, _, _)) = parse_bytes(input, self.bounds, Retain::Nodes)
            .map_err(|cause| ModelError::malformed(&ModelPath::root(), "TOML document", cause))?;
        Ok(read::reader(nodes, self.bounds.max_model_bytes))
    }

    fn writer<'out, S: Sink + ?Sized + 'out>(
        &self,
        sink: &'out mut S,
    ) -> Result<Writer<'out, S>, ModelError> {
        Ok(write::writer(sink, self.bounds))
    }
}

#[derive(Debug)]
struct Account {
    ceiling: Ceiling,
    live: usize,
}

impl Account {
    fn new(maximum: u64) -> Self {
        Self {
            ceiling: Ceiling(usize::try_from(maximum).unwrap_or(usize::MAX)),
            live: 0,
        }
    }

    /// A copy with the same ceiling and live bytes, for a measuring pass.
    fn fork(&self) -> Self {
        Self {
            ceiling: Ceiling(self.ceiling.0),
            live: self.live,
        }
    }

    fn memory<T, E>(
        &mut self,
        use_memory: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut memory = Memory::resume(&mut self.ceiling, self.live);
        let result = use_memory(&mut memory);
        self.live = memory.admitted_bytes();
        result
    }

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
struct Limit {
    resource: &'static str,
    maximum: u64,
}

impl std::fmt::Display for Limit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TOML {} exceeds {}", self.resource, self.maximum)
    }
}

impl std::error::Error for Limit {}

impl StructuredError for Limit {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("toml-typed-limit");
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
        "TOML model within its limits",
        Limit { resource, maximum },
    )
}
