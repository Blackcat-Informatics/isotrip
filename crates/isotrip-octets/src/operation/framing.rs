// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Text divided into lines at a separator, each line keeping its separator,
//! and the rules by which lines are joined so that they divide the same way
//! again. Every other character, a carriage return and a leading mark
//! included, is content.

use std::ops::Range;

/// The leading mark: the character U+FEFF at the start of a text.
const MARK: char = '\u{feff}';

/// Whether `text` begins with the leading mark.
#[must_use]
pub(crate) fn leading_mark(text: &str) -> bool {
    text.starts_with(MARK)
}

/// One line of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FramedLine<'a> {
    /// The octet positions of the line in the text.
    pub(crate) range: Range<usize>,
    /// The characters at those positions, the separator included.
    pub(crate) value: &'a str,
    /// Whether the line ends with the separator. Only the last line can lack it.
    pub(crate) terminated: bool,
}

/// The lines of `text` in order, each ending after its separator. Empty text
/// has none, and a text that does not end with the separator ends with an
/// unterminated line. The ranges cover the text without gap or overlap. This
/// allocates nothing.
pub(crate) fn split(text: &str, separator: char) -> impl Iterator<Item = FramedLine<'_>> + '_ {
    let mut start = 0;
    text.split_inclusive(separator).map(move |value| {
        let end = start + value.len();
        let line = FramedLine {
            range: start..end,
            value,
            terminated: value.ends_with(separator),
        };
        start = end;
        line
    })
}

/// How one line to be written stands to the separator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineForm {
    /// The separator stands once, at the end.
    Terminated,
    /// No separator stands in the line, which is not empty. Only a last line
    /// may have this form.
    Unterminated,
    /// A separator stands before the end, so the line would divide in two.
    SeparatorInside,
    /// The line is empty, so it would not divide out again.
    Empty,
}

/// The form of `line` against `separator`. A sequence of lines joins into a
/// text that [`split`] divides into the same lines exactly when every line is
/// `Terminated`, except that the last may be `Unterminated`.
#[must_use]
pub(crate) fn form(line: &str, separator: char) -> LineForm {
    match line.find(separator) {
        Some(at) if at + separator.len_utf8() == line.len() => LineForm::Terminated,
        Some(_) => LineForm::SeparatorInside,
        None if line.is_empty() => LineForm::Empty,
        None => LineForm::Unterminated,
    }
}
