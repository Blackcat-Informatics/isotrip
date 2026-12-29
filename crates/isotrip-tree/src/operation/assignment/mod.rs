// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

pub(crate) const TYPED_LIMIT: &str = "toml-typed-limit";
pub(crate) const KEY_DOMAIN: &str = "text TOML map key";

pub(crate) mod cost;
pub(crate) mod emit;
mod error;
pub(crate) mod locate;
pub(crate) mod parse;
mod syntax;
pub use error::{Error, Location};
pub use parse::{Parsed, Retain, parse_bytes};
pub use syntax::{Float, Key, Kind, Node, Scalar, Statement, TableOrigin};

/// The integers that a reader admits and a writer spells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Integers {
    /// The signed 64-bit range.
    #[default]
    Signed,
    /// The signed 64-bit range extended through the unsigned 64-bit maximum.
    Unsigned,
}

impl Integers {
    /// The scalar of an integer within this range.
    pub(crate) fn admit<T>(self, value: T) -> Option<Scalar>
    where
        T: Copy + TryInto<i64> + TryInto<u64>,
    {
        if let Ok(value) = value.try_into() {
            return Some(Scalar::Integer(value));
        }
        match self {
            Self::Signed => None,
            Self::Unsigned => value.try_into().ok().map(Scalar::Unsigned),
        }
    }

    /// What an integer outside this range fails to be.
    pub(crate) const fn expected(self) -> &'static str {
        match self {
            Self::Signed => "signed 64-bit table integer",
            Self::Unsigned => {
                "table integer from the signed minimum to the unsigned 64-bit maximum"
            }
        }
    }
}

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
