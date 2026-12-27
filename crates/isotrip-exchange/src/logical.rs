// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Preserve the logical JSON evidence for either profile carrier.

use super::{Cancellation, Error, Projection, Result, bounded};
use isotrip_profile::Cell;
use purrdf_lex::json_escape::{JsonEscapes, push_string};
use purrdf_xsd::rfc3339;
use std::fmt::Write as _;

pub(super) fn instant(ms: i64) -> Result<String> {
    rfc3339::format(ms / 1000, 0).map_err(|_bad| Error::Evidence)
}

/// Append `items` to `out` as a compact JSON array, each item written by
/// `item`. Stops at the first error `item` returns.
pub(super) fn array<T>(
    out: &mut String,
    items: impl IntoIterator<Item = T>,
    mut item: impl FnMut(&mut String, T) -> Result<()>,
) -> Result<()> {
    out.push('[');
    for (n, value) in items.into_iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        item(out, value)?;
    }
    out.push(']');
    Ok(())
}

/// Append the logical JSON value of `cell` to `out`: `null`, a string, a
/// coefficient or instant as a string, or an array of strings and `null`s.
pub(super) fn tree(out: &mut String, cell: &Cell) -> Result<()> {
    match cell {
        Cell::Null => out.push_str("null"),
        Cell::Text(text) => push_string(out, text, JsonEscapes::ShortForms),
        Cell::Scaled(n) => {
            let _ = write!(out, "\"{n}\"");
        }
        Cell::Utc(ms) => push_string(out, &instant(*ms)?, JsonEscapes::ShortForms),
        Cell::List(items) => array(out, items, |out, item| {
            match item {
                Some(text) => push_string(out, text, JsonEscapes::ShortForms),
                None => out.push_str("null"),
            }
            Ok(())
        })?,
    }
    Ok(())
}

pub(super) fn rows(view: &Projection, limit: usize, stop: &Cancellation) -> Result<Vec<u8>> {
    let mut out = String::new();
    array(&mut out, view.rows(), |out, row| {
        stop.check()?;
        array(out, row, tree)
    })?;
    bounded(out, limit)
}
