// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Offline interpretation of `isotrip-profile-1` over registered logical tables.
//! No publication, retrieval, physical file decoding or implicit vocabulary loading.

mod compile;
mod engine;
mod execute;
mod grammar;
mod limits;
mod rdf;
mod resolve;
mod rule;
mod value;

use std::{collections::BTreeMap, sync::Arc};

pub use execute::{Assessment, Fact, Input, Projection, State};
pub use isotrip_core::Cancellation;
pub use isotrip_format::{
    Alias, Amounts, Binding, Cell, Code, Digest, Direction, Error, Kind, Location, Phase, Pin,
    Quantity, Row, Source, Store, Table,
};
pub use value::{Field, display_column};

use limits::Meter;
use purrdf_lex::json::Value as Json;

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
    codec: Alias,
    directions: Vec<Direction>,
    base: String,
    fields: Arc<[Field]>,
    columns: Vec<isotrip_format::Column>,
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
    pub fn codec(&self) -> Alias {
        self.codec.clone()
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

    fn require(&self, codec: &Alias, direction: Direction, meter: &Meter<'_>) -> Result<()> {
        if &self.codec != codec || !self.directions.contains(&direction) {
            return Err(meter.error(Code::Capability, "unregistered codec or direction"));
        }
        Ok(())
    }
}

type Result<T> = std::result::Result<T, Error>;

impl isotrip_format::Interpretation for Profile {
    type View = Projection;

    fn binding(&self) -> isotrip_format::TableBinding<'_> {
        isotrip_format::TableBinding {
            root: self.root(),
            codec: self.codec.clone(),
            directions: &self.directions,
            limits: &self.limits,
            columns: &self.columns,
        }
    }

    fn authorize<'a>(
        &'a self,
        source: Source<'a>,
        support: bool,
        stop: &'a Cancellation,
    ) -> Result<impl FnOnce(Table) -> Result<Projection> + 'a> {
        let length = source.bytes.len();
        let checked = self.open(source, stop)?;
        Ok(move |rows| checked.project(rows, length, support))
    }

    fn verify_rows(
        &self,
        rows: Table,
        bytes: usize,
        support: bool,
        stop: &Cancellation,
    ) -> Result<()> {
        self.validate_output(rows, bytes, support, stop).map(drop)
    }
}

#[cfg(test)]
mod tests;
