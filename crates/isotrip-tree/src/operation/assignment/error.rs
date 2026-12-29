// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::Integers;
use purrdf_hash::error::StructuredError;
use purrdf_lex::allocation::StorageError;

/// A source location, measured in bytes with one-based line and scalar column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    /// Zero-based byte offset.
    pub byte: usize,
    /// One-based source line.
    pub line: usize,
    /// One-based Unicode scalar column.
    pub column: usize,
}

/// Why the TOML parser refused its input.
///
/// The original failure stays available through [`std::error::Error::source`]
/// and [`StructuredError`].
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// Original physical allocation or admission refusal from the shared kernel.
    Storage(StorageError),
    /// Invalid UTF-8 at the first unrecognized byte.
    Utf8 {
        /// Byte offset.
        at: usize,
    },
    /// Grammar or table-definition conflict.
    Syntax {
        /// Original location.
        location: Location,
        /// Required production or violated rule.
        expected: &'static str,
    },
    /// A well-formed integer outside the range that the caller admits.
    IntegerRange {
        /// Location of the first byte of the integer.
        location: Location,
        /// The range that the caller admits.
        integers: Integers,
    },
    /// An explicit caller bound was exhausted before more work was retained.
    Limit {
        /// Original location.
        location: Location,
        /// Resource being admitted.
        resource: &'static str,
        /// Caller maximum.
        limit: u64,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(cause) => cause.fmt(f),
            Self::Utf8 { at } => write!(f, "TOML invalid UTF-8 at byte {at}"),
            Self::Syntax { location, expected } => write!(
                f,
                "TOML {}:{} (byte {}): {expected}",
                location.line, location.column, location.byte
            ),
            Self::IntegerRange { location, integers } => write!(
                f,
                "TOML {}:{} (byte {}): integer outside the range of a {}",
                location.line,
                location.column,
                location.byte,
                integers.expected()
            ),
            Self::Limit {
                location,
                resource,
                limit,
            } => write!(
                f,
                "TOML {}:{} (byte {}): {resource} exceeds {limit}",
                location.line, location.column, location.byte
            ),
        }
    }
}

purrdf_hash::error_sources!(Error, Storage);

impl StructuredError for Error {
    purrdf_hash::error_visit! {
        Storage(cause) => "toml-storage" { "cause" => Cause(cause) },
        Utf8 { at } => "toml-utf8" { "at" => ByteCount(*at as u128) },
        Syntax { location, expected } => "toml-syntax" {
            "at" => ByteCount(location.byte as u128), "line" => Unsigned(location.line as u128),
            "column" => Unsigned(location.column as u128), "expected" => Text(expected)
        },
        IntegerRange { location, integers } => "toml-integer-range" {
            "at" => ByteCount(location.byte as u128), "line" => Unsigned(location.line as u128),
            "column" => Unsigned(location.column as u128), "expected" => Text(integers.expected())
        },
        Limit { location, resource, limit } => "toml-limit" {
            "at" => ByteCount(location.byte as u128), "line" => Unsigned(location.line as u128),
            "column" => Unsigned(location.column as u128), "resource" => Code(resource), "limit" => Unsigned(u128::from(*limit))
        },
    }
}

purrdf_lex::variant_from!(Error {
    Storage(StorageError)
});
