// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and foreign host conversion through the shared intermediate.
use crate::convert::{Cancellation, Error, Preset, Product, Profile};

/// Convert a document to a compound target such as `csv.gz+sidecar`.
/// Plain targets use the useful preset. The report always travels with the result.
/// `bindings` are the declared physical bindings of the request, at most one
/// for each columnar codec. Arrow IPC and every typed write need one.
/// # Errors
/// Reject unknown formats or policies and propagate all conversion failures.
/// A second binding for one codec returns a
/// [`TypedRefusal`](crate::convert::TypedRefusal); `Engine::convert` states
/// when a conversion returns it or a [`Refusal`](crate::convert::Refusal).
pub fn transcode(
    from: &str,
    to: &str,
    bytes: &[u8],
    bindings: &[Profile],
    stop: &Cancellation,
) -> Result<Product, Error> {
    let (name, policy) = to.split_once('+').unwrap_or((to, "useful"));
    let mut engine = crate::engine(stop);
    for binding in bindings {
        engine = engine.with_binding(binding)?;
    }
    engine.convert(
        &from.parse()?,
        bytes,
        &name.parse()?,
        policy.parse::<Preset>()?,
    )
}
