// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and foreign host conversion through the shared intermediate.
use crate::convert::{Cancellation, Engine, Error, Preset, Product};

/// Convert a document to a compound target such as `csv.gz+sidecar`.
/// Plain targets use the useful preset. The report always travels with the result.
/// # Errors
/// Reject unknown formats or policies and propagate all conversion failures.
pub fn transcode(
    from: &str,
    to: &str,
    bytes: &[u8],
    stop: &Cancellation,
) -> Result<Product, Error> {
    let (name, policy) = to.split_once('+').unwrap_or((to, "useful"));
    Engine { stop }.convert(
        &from.parse()?,
        bytes,
        &name.parse()?,
        policy.parse::<Preset>()?,
    )
}
