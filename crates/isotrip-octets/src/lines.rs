// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! UTF-8 text as ordered lines, each with its separator. [`framing`] divides
//! and classifies the lines, and this binding charges them, admits what the
//! definition decides and checks the operand.

use crate::{Error, Meter, append};
use isotrip_format::{Feature, LineFraming, Quantity};
use std::ops::Range;
use thin_rust_delimited::{self as framing, LineForm};

/// One line of the input. Its index is its position in the sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line<'a> {
    /// Octet positions of the line in the input.
    pub range: Range<usize>,
    /// The octets at those positions, the separator included.
    pub value: &'a str,
}

/// Divide UTF-8 text into its lines. Empty text has none.
///
/// A leading byte order mark is admitted as [`Feature::ByteOrderMark`] and a
/// last line without a separator as [`Feature::UnterminatedLine`].
///
/// # Errors
/// Refuse a separator out of range, octets that are no UTF-8, a feature that
/// the admission refuses, input, lines (one row each) or the scratch octets of
/// their index above their ceilings, and a cancelled request.
pub(crate) fn split<'a>(
    input: &'a [u8],
    operands: LineFraming,
    meter: &mut Meter<'_>,
) -> Result<Vec<Line<'a>>, Error> {
    operands.check().map_err(Error::Operand)?;
    meter.charge(Quantity::Input, input.len())?;
    let text = std::str::from_utf8(input).map_err(Error::Text)?;
    if framing::leading_mark(text) {
        meter.admit(Feature::ByteOrderMark)?;
    }
    let mut lines = Vec::new();
    for line in framing::lines(text, operands.separator)
        .map_err(|_bad| Error::Framing("invalid separator"))?
    {
        meter.charge(Quantity::Rows, 1)?;
        meter.charge(Quantity::Scratch, size_of::<Line<'_>>())?;
        if line.ending.is_empty() {
            meter.admit(Feature::UnterminatedLine)?;
        }
        lines
            .try_reserve(1)
            .map_err(|_allocation| Error::Limit(Quantity::Scratch))?;
        lines.push(Line {
            range: line.range,
            value: line.value,
        });
    }
    Ok(lines)
}

/// Join ordered lines, each of which holds its own separator.
///
/// A leading byte order mark of the first line is admitted as
/// [`Feature::ByteOrderMark`] and a last line without a separator as
/// [`Feature::UnterminatedLine`].
///
/// # Errors
/// Refuse a separator out of range, lines that [`split`] would divide
/// otherwise (an empty line, a separator before the end of a line, a line
/// without one before the last), a feature that the admission refuses, a
/// product above its ceiling and a cancelled request.
pub(crate) fn join<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    operands: LineFraming,
    meter: &mut Meter<'_>,
) -> Result<Vec<u8>, Error> {
    operands.check().map_err(Error::Operand)?;
    meter.check()?;
    let separator = operands.separator;
    let mut out = Vec::new();
    let mut ended = false;
    for (index, line) in lines.into_iter().enumerate() {
        if index == 0 && framing::leading_mark(line) {
            meter.admit(Feature::ByteOrderMark)?;
        }
        if ended {
            return Err(Error::Framing("a line follows one without a separator"));
        }
        match framing::line_form(line, separator)
            .map_err(|_bad| Error::Framing("invalid separator"))?
        {
            LineForm::Terminated => (),
            LineForm::SeparatorInside => return Err(Error::Framing("a separator inside a line")),
            LineForm::Empty => return Err(Error::Framing("an empty line")),
            LineForm::Unterminated => ended = true,
        }
        meter.charge(Quantity::Product, line.len())?;
        append(&mut out, line.as_bytes(), Quantity::Product)?;
    }
    // Only now is the line without a separator known to be the last.
    if ended {
        meter.admit(Feature::UnterminatedLine)?;
    }
    Ok(out)
}
