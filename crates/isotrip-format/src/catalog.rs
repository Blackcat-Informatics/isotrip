// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Portable names, physical definitions and interpretation bindings.
use super::{Column, Pin};
use isotrip_value::Model;

/// Rendering of an instant in a readable projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
pub enum TimeDisplay {
    /// RFC 3339 with the exact fraction of a second.
    Rfc3339,
    /// Signed milliseconds since the Unix epoch.
    Milliseconds,
}

/// Names assigned to one pinned structural definition.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Model)]
pub struct Registration {
    /// Local spelling in commands and loss records.
    pub name: String,
    /// Additional accepted command spelling, if any.
    pub alternate: Option<String>,
    /// Name used by the interpretation language.
    pub token: String,
    /// Media type carried by a source asset.
    pub media: String,
    /// How a readable record displays a structural instant.
    pub time: TimeDisplay,
    /// The exact physical declaration.
    pub pin: Pin,
}

/// A selected field and the interpretation required to publish it.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct Selected {
    /// Required schema of this column.
    pub column: Column,
    /// Required predicate in the supplied interpretation.
    pub predicate: String,
}

/// Projection from interpreted rows into a primary part and optional witness.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct ProjectionSpec {
    /// The storage definition used to render and read the primary.
    pub target: Pin,
    /// Required fields in output order.
    pub fields: Vec<Selected>,
    /// Required contextual predicate.
    pub property: String,
    /// Exact object of the contextual predicate.
    pub unit: String,
    /// Language of an ordinal witness.
    pub residual: String,
    /// Language of a complete source witness.
    pub archive: String,
}

/// A recovery operation in the interpretation language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
#[model(rename_all = "kebab-case")]
pub enum Method {
    /// The delivered table retains every column.
    Intrinsic,
    /// Join omitted cells by row ordinal.
    Residual,
    /// Reopen the complete retained source.
    Archival,
}

impl Method {
    /// Permission names in the local authority envelope. A supplied contract
    /// maps only the names inside the request.
    pub const PERMISSIONS: [(&'static str, Self); 3] = [
        (Self::Intrinsic.name(), Self::Intrinsic),
        (Self::Residual.name(), Self::Residual),
        (Self::Archival.name(), Self::Archival),
    ];

    /// Permission and evidence spelling in the installed exchange.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Intrinsic => "intrinsic",
            Self::Residual => "residual",
            Self::Archival => "archival",
        }
    }
}

/// A physical transfer or selected projection in the interpretation language.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct Import {
    /// Mapping name in a contract.
    pub name: String,
    /// Registration names of the interpreted endpoints in order.
    pub roots: Vec<String>,
    /// Permitted methods, most preferred first.
    pub methods: Vec<Method>,
    /// Projection for a transfer with a single interpreted endpoint.
    pub projection: Option<ProjectionSpec>,
}

/// One version of a host's collection of physical and logical references.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct Catalog {
    /// Version of the registration grammar.
    pub language: u8,
    /// Names of the table carriers.
    pub carriers: Vec<Registration>,
    /// Mappings and their required interpretations.
    pub imports: Vec<Import>,
}

/// The distribution binds its catalog and every referenced artifact separately.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct Distribution {
    /// Pin of the catalog in the store.
    pub root: Pin,
    /// Pinned, canonical declarations.
    pub store: super::Store,
    /// Carrier of the matrix projection.
    pub matrix: String,
    /// Pin of the definition of the unit of a table in the store.
    pub table: Pin,
    /// Pin of the definition of the losses of a conversion in the store.
    pub losses: Pin,
}
