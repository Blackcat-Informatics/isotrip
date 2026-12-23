// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exact Profile U §U.6 domains, values and bidirectional typed interchange.

mod atom;
mod binding;
mod domain;
mod value;

pub use atom::utc;
pub use binding::Binding;
pub use domain::{Cardinality, Declaration, Domain, Field, Mapping};
pub use isotrip_core::{Budget, Cancellation, Interrupt, Limits};
pub use purrdf_xsd::exact::{Integer, Rational};
pub use value::{Typed, Value};

use purrdf_hash::{hex, sha2::Sha256};
use purrdf_lex::{
    allocation::{Memory, Resident},
    json::{self, Value as Json},
    json_escape::JsonEscapeErrorKind,
};
use thiserror::Error;

/// Stable §U.6 identifier shared with generated binding graphs.
pub const MAPPING: &str = "https://isotrip.dev/0.2/gpd-2007-v1";
const TOKEN: &str = "gpd-2007-v1";

/// A refused operation yields no typed result.
#[derive(Debug, Error)]
pub enum Error {
    /// Invalid declaration, edition or wrapper.
    #[error("E_SCHEMA: {0}")]
    Schema(&'static str),
    /// Wrong source, association or digest.
    #[error("E_BIND: {0}")]
    Bind(&'static str),
    /// Invalid lexical form, domain member or constructor.
    #[error("E_TYPE: {0}")]
    Type(&'static str),
    /// Invalid source JSON.
    #[error("E_PROFILE: {0}")]
    Profile(#[source] json::Error),
    /// Invalid source encoding.
    #[error("E_UTF8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    /// A parser, numeric, depth or allocation ceiling was reached.
    #[error("E_LIMIT: {0}")]
    Limit(&'static str),
    /// The shared budget refused progress.
    #[error(transparent)]
    Interrupted(#[from] Interrupt),
}

type Result<T> = std::result::Result<T, Error>;

/// Per-field ceilings in addition to the shared byte and item budget.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    /// Maximum digits per numeric component, before reduction and after rendering.
    pub digits: usize,
    /// Maximum nested declarations, counting the root. The implementation caps this at 64.
    pub depth: usize,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            digits: 4096,
            depth: 64,
        }
    }
}

/// One operation's shared account. All dependent parses, typed nodes,
/// rendered bytes and inverse rechecks draw from this budget.
#[derive(Debug)]
pub struct Engine<'a, 'stop> {
    budget: &'a mut Budget<'stop>,
    bounds: Bounds,
}

struct Progress<'a, 'stop>(&'a mut Budget<'stop>);

impl json::ReadObserver for Progress<'_, '_> {
    fn advance(&mut self, _bytes: usize) -> bool {
        self.0.charge(0, 0).is_ok()
    }
}

impl<'a, 'stop> Engine<'a, 'stop> {
    /// Bind a caller's remaining budget and numeric and structural limits.
    pub fn new(budget: &'a mut Budget<'stop>, mut bounds: Bounds) -> Self {
        bounds.depth = bounds.depth.min(64);
        Self { budget, bounds }
    }

    fn visit(&mut self) -> Result<()> {
        Ok(self.budget.charge(1, 0)?)
    }

    fn parse(&mut self, bytes: &[u8], invalid: Option<Error>) -> Result<Json> {
        self.budget.charge(0, bytes.len())?;
        let limits = json::Limits {
            max_depth: 2 * self.bounds.depth + 2,
            max_values: self.budget.remaining().items as u64,
            unique_members: true,
            ..json::Limits::DEFAULT
        };
        let text = str::from_utf8(bytes)?;
        let mut progress = Progress(self.budget);
        let mut reader = json::Reader::new_observed(text, limits, &mut progress);
        let value = reader
            .read_value()
            .and_then(|value| {
                reader.finish()?;
                Ok(value)
            })
            .map_err(|error| match error.kind() {
                json::ErrorKind::Interrupted => Error::Interrupted(Interrupt::Cancelled),
                json::ErrorKind::Depth { .. }
                | json::ErrorKind::Values { .. }
                | json::ErrorKind::StringBytes { .. }
                | json::ErrorKind::Storage(_)
                | json::ErrorKind::Escape(JsonEscapeErrorKind::Storage(_)) => Error::Limit("JSON"),
                json::ErrorKind::DuplicateMember => {
                    invalid.unwrap_or(Error::Type("duplicate member"))
                }
                _ => invalid.unwrap_or(Error::Profile(error)),
            })?;
        self.charge_json(&value)?;
        Ok(value)
    }

    // Parser depth is capped before traversal. Debit every occurrence,
    // including wrapper and slot arrays that are absent in the value domain.
    fn charge_json(&mut self, value: &Json) -> Result<()> {
        self.visit()?;
        match value {
            Json::Array(items) => items.iter().try_for_each(|item| self.charge_json(item)),
            Json::Object(object) => object.values().try_for_each(|item| self.charge_json(item)),
            _ => Ok(()),
        }
    }

    fn write(&mut self, value: &Json) -> Result<String> {
        self.budget.charge(0, 0)?;
        let out = json::write_bounded_with_memory(
            value,
            json::Format::COMPACT,
            self.budget.remaining().bytes as u64,
            &mut Memory::new(&mut Resident),
        )
        .map_err(|_limit| Error::Limit("JSON output"))?;
        self.budget.charge(0, out.len())?;
        Ok(out)
    }
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes))
}

#[cfg(test)]
mod tests;
