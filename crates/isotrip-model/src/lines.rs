// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The operation of lines that the caller of a unit supplies.

use isotrip_core::Interrupt;

/// One line of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line<'a> {
    /// Zero-based position of the line in the text.
    pub index: usize,
    /// Octet position at which the line starts.
    pub start: usize,
    /// Octet position after the line.
    pub end: usize,
    /// The characters between those positions.
    pub value: &'a str,
}

/// The operation that divides a text into lines. The model has none of its own:
/// the caller supplies one in [`UnitOptions`](crate::UnitOptions), with the
/// definition, the ceilings and the stop request that it serves bound into it.
///
/// The statements of a source of the lines profile are regenerated from its
/// lines, so the caller holds the operation to the framing of that profile: a
/// line ends immediately after each line feed and nowhere else, a carriage
/// return before the line feed and a leading byte order mark stay content, and
/// a last line without a line feed is a line. The operation may refuse a
/// text. It never divides one in another way.
pub trait LineOperation: std::fmt::Debug + Sync {
    /// The lines of `text` in order. They cover the text without gap or
    /// overlap, and empty text has none.
    ///
    /// # Errors
    /// Returns a [`LinesError`] and no line when the text is not admitted.
    fn split<'t>(&self, text: &'t str) -> Result<Vec<Line<'t>>, LinesError>;
}

/// Why the lines of a text were not produced. Each cause states its diagnostic
/// code and, for an exclusion, the identity of the definition. The codes in
/// parentheses are those of the host. A reader of the wire reports each of them
/// in the category of the source grammar and keeps the kind in the cause.
#[derive(Debug)]
pub enum LinesError {
    /// The request was cancelled or a ceiling was reached.
    Interrupted(Interrupt),
    /// The framing of the text is corrupt (`E_TYPE`).
    Type(LinesCause),
    /// The definition excludes what the text holds (`E_EXCLUDED`).
    Excluded(LinesCause),
    /// No operation of lines is available (`E_CAPABILITY`).
    Capability(LinesCause),
    /// Several definitions qualify and none is selected (`E_CONFLICT`).
    Conflict(LinesCause),
}

/// The failure that a [`LinesError`] carries.
pub type LinesCause = Box<dyn std::error::Error + Send + Sync>;

impl std::fmt::Display for LinesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Interrupted(value) => std::fmt::Display::fmt(value, f),
            Self::Type(cause)
            | Self::Excluded(cause)
            | Self::Capability(cause)
            | Self::Conflict(cause) => std::fmt::Display::fmt(cause, f),
        }
    }
}

impl std::error::Error for LinesError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Interrupted(value) => Some(value),
            Self::Type(cause)
            | Self::Excluded(cause)
            | Self::Capability(cause)
            | Self::Conflict(cause) => Some(cause.as_ref()),
        }
    }
}
