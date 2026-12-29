// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The ordered, typed source model that the TOML parser retains.

use std::ops::Range;

/// A decoded key and the exact quoted/bare token that authored it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    /// Unicode key identity, without quoting or escapes.
    pub decoded: String,
    /// Exact source token byte range.
    pub span: Range<usize>,
}

/// TOML floating-point values preserve infinity and signed NaN distinctly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Float {
    /// IEEE 754 double precision, including signed zero.
    Finite(f64),
    /// Infinity with its authored sign.
    Infinity {
        /// Whether the sign is negative.
        negative: bool,
    },
    /// Not-a-number with its authored sign.
    Nan {
        /// Whether the sign is negative.
        negative: bool,
    },
}

/// Typed scalar semantics. Temporal values retain their complete precision and
/// local/offset distinction; normalized spelling supplies omitted seconds.
#[derive(Clone, Debug, PartialEq)]
pub enum Scalar {
    /// Decoded Unicode text.
    String(String),
    /// Signed 64-bit integer.
    Integer(i64),
    /// Integer above the signed 64-bit maximum, read under [`Integers::Unsigned`].
    ///
    /// [`Integers::Unsigned`]: super::Integers::Unsigned
    Unsigned(u64),
    /// Floating-point value, never coerced to JSON or text.
    Float(Float),
    /// Boolean.
    Boolean(bool),
    /// Validated offset date and time.
    OffsetDateTime(String),
    /// Validated local date and time, without a fabricated timezone.
    LocalDateTime(String),
    /// Validated local date.
    LocalDate(String),
    /// Validated local time, without a fabricated date or timezone.
    LocalTime(String),
}

/// How a table entered the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableOrigin {
    /// Unnamed document root.
    Root,
    /// Parent implied by a table header.
    Implicit,
    /// An explicit single-bracket declaration.
    Explicit,
    /// A table defined by a dotted assignment.
    Dotted,
    /// Curly-brace table, closed against later external extension.
    Inline,
    /// One element introduced by a double-bracket declaration.
    ArrayElement,
}

/// Semantic node kind. Containers hold only arena indices, so drop is flat.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Scalar semantics with separate source spelling.
    Scalar(Scalar),
    /// Table declaration category.
    Table(TableOrigin),
    /// Ordinary array.
    Array,
    /// Array whose elements are declared by double-bracket headers.
    ArrayOfTables,
}

/// One stable occurrence in the flat document arena.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Kind and decoded scalar value.
    pub kind: Kind,
    /// First authored token/value range; implicit nodes cover their key token.
    pub span: Range<usize>,
    /// Key identity/token, absent for root and array elements.
    pub key: Option<Key>,
    /// Parent arena index; absent only for the root.
    pub parent: Option<usize>,
    /// Zero-based position among this parent's immediate children.
    pub ordinal: usize,
    /// Child indices in insertion order.
    pub children: Vec<usize>,
    /// Absolute escaped address; array elements include their ordinal.
    pub path: String,
    pub(crate) depth: u32,
    /// Whether the table is closed against later external extension.
    pub sealed: bool,
}

/// An authored declaration or assignment in source order. Promoting an implicit
/// table never invents a second semantic table or loses its later declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// Exact statement bytes, excluding trailing comment/newline.
    pub span: Range<usize>,
    /// Original key/header path tokens in spelling order.
    pub keys: Vec<Key>,
    /// Arena index of the assigned value or declared table element.
    pub node: usize,
    /// Whether this statement is a table header.
    pub header: bool,
}
