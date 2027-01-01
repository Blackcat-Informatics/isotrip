// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exact Profile U §U.6 domains, values and bidirectional typed interchange.

mod atom;
mod binding;
mod domain;
mod tree;
mod value;

pub use atom::{instant, utc};
pub use binding::Binding;
pub use domain::{Cardinality, Declaration, Domain, Field, Mapping};
pub use isotrip_core::{Budget, Cancellation, Interrupt, Limits};
pub use purrdf_xsd::exact::{Integer, Rational};
pub use value::{Typed, Value};

use std::{cell::Cell, fmt};

use purrdf_lex::{
    allocation::{Ceiling, Memory, Resident},
    json::{self, ErrorKind, Value as Json},
    json_escape::{JsonEscapeErrorKind, try_escape_body},
};
use thin_rust_hex as hex;
use thin_rust_sha2::Sha256;

/// Stable §U.6 identifier shared with generated binding graphs.
pub const MAPPING: &str = "https://isotrip.dev/0.2/gpd-2007-v1";
const TOKEN: &str = "gpd-2007-v1";
/// The refusal of a document that nests deeper than any admitted type.
const NESTING: &str = "JSON";

/// A refused operation yields no typed result.
#[derive(Debug)]
pub enum Error {
    /// Invalid declaration, edition or wrapper.
    Schema(&'static str),
    /// Wrong source, association or digest.
    Bind(&'static str),
    /// Invalid lexical form, domain member or constructor.
    Type(&'static str),
    /// Invalid source JSON.
    Profile(json::Error),
    /// Invalid source encoding.
    Utf8(std::str::Utf8Error),
    /// A parser, numeric, depth or allocation ceiling was reached.
    Limit(&'static str),
    /// The shared budget refused progress.
    Interrupted(Interrupt),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Schema(value) => write!(f, "E_SCHEMA: {value}"),
            Self::Bind(value) => write!(f, "E_BIND: {value}"),
            Self::Type(value) => write!(f, "E_TYPE: {value}"),
            Self::Profile(value) => write!(f, "E_PROFILE: {value}"),
            Self::Utf8(value) => write!(f, "E_UTF8: {value}"),
            Self::Limit(value) => write!(f, "E_LIMIT: {value}"),
            Self::Interrupted(e) => std::fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Profile(e) => Some(e),
            Self::Utf8(e) => Some(e),
            Self::Interrupted(e) => std::error::Error::source(e),
            _ => None,
        }
    }
}
impl From<std::str::Utf8Error> for Error {
    fn from(value: std::str::Utf8Error) -> Self {
        Self::Utf8(value)
    }
}
impl From<Interrupt> for Error {
    fn from(value: Interrupt) -> Self {
        Self::Interrupted(value)
    }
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
    holding: bool,
    widest: Cell<usize>,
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
        Self {
            budget,
            bounds,
            holding: false,
            widest: Cell::new(0),
        }
    }

    /// The least digit ceiling that admits every number this engine admitted.
    #[must_use]
    pub fn widest(&self) -> usize {
        self.widest.get()
    }

    /// Also charge the heap of each parsed document, value and rendered tree
    /// to the byte budget before it is allocated, and one item for each label
    /// that a search can compare.
    #[must_use]
    pub const fn holding(mut self) -> Self {
        self.holding = true;
        self
    }

    fn visit(&mut self) -> Result<()> {
        Ok(self.budget.charge(1, 0)?)
    }

    /// Admit storage for `count` elements of `T` in an engine that charges its heap.
    fn hold<T>(&mut self, count: usize) -> Result<()> {
        if self.holding {
            let bytes = count.checked_mul(size_of::<T>()).ok_or(Interrupt::Bytes)?;
            self.budget.charge(0, bytes)?;
        }
        Ok(())
    }

    /// Admit storage for `count` nodes of a rendered tree.
    fn hold_tree(&mut self, count: usize) -> Result<()> {
        self.hold::<Json>(count)
    }

    /// Admit a search among `count` labels in an engine that charges them.
    fn search(&mut self, count: usize) -> Result<()> {
        if self.holding {
            self.budget.charge(count, 0)?;
        }
        Ok(())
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
        let mut ceiling = Ceiling(if self.holding {
            self.budget.remaining().bytes
        } else {
            usize::MAX
        });
        let mut memory = Memory::new(&mut ceiling);
        let mut progress = Progress(self.budget);
        let mut reader = json::Reader::new_observed(text, limits, &mut progress);
        let value = reader
            .read_value_with_memory(&mut memory)
            .and_then(|value| {
                reader.finish_with_memory(&mut memory)?;
                Ok(value)
            })
            .map_err(|error| match error.kind() {
                ErrorKind::Interrupted => Error::Interrupted(Interrupt::Cancelled),
                ErrorKind::Values { .. } => Error::Interrupted(Interrupt::Items),
                ErrorKind::Storage(_) | ErrorKind::Escape(JsonEscapeErrorKind::Storage(_)) => {
                    Error::Interrupted(Interrupt::Bytes)
                }
                ErrorKind::Depth { .. } | ErrorKind::StringBytes { .. } => Error::Limit(NESTING),
                ErrorKind::DuplicateMember => invalid.unwrap_or(Error::Type("duplicate member")),
                _ => invalid.unwrap_or(Error::Profile(error)),
            })?;
        let held = memory.admitted_bytes();
        self.hold::<u8>(held)?;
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

/// Append `text` between quotation marks, as a type expression spells a name.
/// Write a label as the compact writer does, without storing it.
fn quote(out: &mut impl fmt::Write, text: &str) -> fmt::Result {
    out.write_char('"')?;
    try_escape_body(text, json::Format::COMPACT.escapes, |part| {
        out.write_str(part)
    })?;
    out.write_char('"')
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes))
}

#[cfg(test)]
mod tests;
