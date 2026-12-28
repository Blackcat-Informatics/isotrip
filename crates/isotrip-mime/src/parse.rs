// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Attach an occurrence tree to the source identity and exact physical cover.
use crate::{Document, MimeError, Profile, SourceDocument};
use isotrip_format::Cancellation;
use isotrip_parts::Binding;
use purrdf_core::{BaseIri, cover::CoverBuilder};

/// Admit a source under the installed transfer rules and explicit profile bounds.
/// # Errors
/// Refuse an invalid source, resource excess or invalid cover.
/// # Panics
/// Panics if the embedded part registration is invalid.
pub fn analyze<'a>(
    source: SourceDocument<'a>,
    profile: &Profile,
) -> Result<Document<'a>, MimeError> {
    analyze_with(
        source,
        profile,
        &Binding::for_cover(profile.limits()),
        &Cancellation::default(),
    )
}

/// Read the original message using a selected registration and preserve its defects.
/// # Errors
/// Refuse a mismatched profile, invalid IRI, unavailable or excluded operation,
/// resource excess, cancellation or failure to establish the exact cover.
pub fn analyze_with<'a>(
    source: SourceDocument<'a>,
    profile: &Profile,
    binding: &Binding,
    stop: &Cancellation,
) -> Result<Document<'a>, MimeError> {
    #[cfg(test)]
    crate::ownership_tests::record_analysis(source.bytes.len());
    BaseIri::parse(source.id)?;
    binding
        .check_extent(profile.limits())
        .map_err(MimeError::Binding)?;
    let mut emitter = CoverBuilder::new(source.bytes);
    let tree = binding.scan(
        source.bytes,
        stop,
        |error| match error {
            isotrip_parts::Error::Limit(resource, limit, actual) => MimeError::Limit {
                resource,
                limit,
                actual,
            },
            e => MimeError::Binding(e),
        },
        |range| {
            emitter.emit(range, None)?;
            Ok(())
        },
    )?;
    let cover = emitter.finish()?;
    let id = profile.document_id(source.id, cover.source_digest());
    Ok(Document {
        source,
        cover,
        id,
        profile_id: profile.identity(),
        quad_limit: binding.ceiling(isotrip_format::Quantity::Quads),
        tree,
    })
}
