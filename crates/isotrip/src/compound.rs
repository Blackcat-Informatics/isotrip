// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and foreign host conversion through the shared intermediate.
use crate::convert::{Cancellation, Error, Preset, Product, Profile};

/// Convert a document to a compound target such as `csv.gz+sidecar`.
/// Plain targets use the useful preset. The report always travels with the result.
/// `bindings` are the declared physical bindings of the request, at most one
/// for each columnar codec. Self-describing inputs supply their own structural columns.
/// The receiver sets the physical ceilings in `limits`. A binding can lower them.
/// # Panics
/// Panics if the embedded distribution is corrupt.
/// # Errors
/// Reject unknown formats or policies and propagate all conversion failures.
/// A second binding for one codec returns a [`TypedRefusal`](crate::convert::TypedRefusal).
/// A registered direction without its operation returns
/// [`Unsupplied`](crate::convert::TypedRefusal::Unsupplied), reported as
/// `E_CAPABILITY` by the command. See [`Engine::convert`](crate::convert::Engine::convert)
/// for other typed failures and [`Refusal`](crate::convert::Refusal).
pub fn transcode(
    from: &str,
    to: &str,
    bytes: &[u8],
    bindings: &[Profile],
    limits: isotrip_format::Amounts,
    stop: &Cancellation,
) -> Result<Product, Error> {
    transcode_with(crate::engine(stop, limits), from, to, bytes, bindings)
}

/// Convert with the receiver's engine, including its local registrations.
/// # Errors
/// Refuse unknown names, conflicting bindings and conversion errors.
/// A withdrawn operation on a known carrier returns
/// [`Unsupplied`](crate::convert::TypedRefusal::Unsupplied), as in [`transcode`].
pub fn transcode_with<'a>(
    mut engine: crate::convert::Engine<'a>,
    from: &str,
    to: &str,
    bytes: &[u8],
    bindings: &'a [Profile],
) -> Result<Product, Error> {
    let (name, policy) = to.split_once('+').unwrap_or((to, "useful"));
    for binding in bindings {
        engine = engine.with_binding(binding)?;
    }
    engine.convert(
        &engine.endpoint(from)?,
        bytes,
        &engine.endpoint(name)?,
        policy.parse::<Preset>()?,
    )
}
