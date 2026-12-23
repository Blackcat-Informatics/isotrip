// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Preserve the logical JSON evidence for either profile carrier.

use super::{Cancellation, Error, Projection, Result, Value, encode, json};
use isotrip_profile::Cell;
use purrdf_xsd::rfc3339;

pub(super) fn instant(ms: i64) -> Result<String> {
    rfc3339::format(ms / 1000, 0).map_err(|_bad| Error::Evidence)
}

pub(super) fn tree(cell: &Cell) -> Result<Value> {
    Ok(match cell {
        Cell::Null => Value::Null,
        Cell::Text(t) => json!(t),
        Cell::Scaled(n) => json!(n.to_string()),
        Cell::Utc(ms) => json!(instant(*ms)?),
        Cell::List(items) => json!(items),
    })
}

pub(super) fn rows(view: &Projection, stop: &Cancellation) -> Result<Vec<u8>> {
    let mut rows = Vec::new();
    for row in view.rows() {
        stop.check()?;
        rows.push(row.iter().map(tree).collect::<Result<Vec<_>>>()?);
    }
    encode(&rows)
}
