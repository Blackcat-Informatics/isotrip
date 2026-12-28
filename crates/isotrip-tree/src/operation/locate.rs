// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Original document addresses shared by assignment and stream operations.
use std::{borrow::Cow, ops::Range};

#[derive(Clone, Copy)]
pub(crate) enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

pub(crate) enum Fault {
    Selection,
    Compound,
    Limit,
}

/// A scalar token or a position for a new mapping entry in the source.
#[derive(Debug)]
pub(crate) enum Location<'a> {
    /// Complete byte range, including any string delimiters.
    Token(Range<usize>),
    /// An unbraced flow pair that needs braces around both fields.
    FlowPair(Range<usize>),
    /// An insertion and its carrier-specific punctuation.
    Member {
        /// Byte position of the new entry.
        at: usize,
        /// Carrier syntax before the new field name.
        prefix: Cow<'a, str>,
        /// Punctuation between key and scalar.
        separator: &'static str,
        /// Punctuation after the scalar.
        suffix: &'static str,
        /// Indentation of the following source line.
        indent: Cow<'a, str>,
    },
}

/// Line ending of the first source line, defaulting to LF.
#[must_use]
pub(crate) fn newline(source: &str) -> &'static str {
    match source.find(['\r', '\n']).map(|at| &source.as_bytes()[at..]) {
        Some([b'\r', b'\n', ..]) => "\r\n",
        Some([b'\r', ..]) => "\r",
        _ => "\n",
    }
}
