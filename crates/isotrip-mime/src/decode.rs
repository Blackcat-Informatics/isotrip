// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Closed metadata validation before any reconstructed bytes escape.

use std::collections::BTreeSet;

use purrdf_core::{
    ContentDigest, DatasetView, GraphMatch, TermRef,
    cover::{ByteSpan, reconstruct_bytes},
    datatype::{XSD_HEX_BINARY, XSD_INTEGER, XSD_STRING},
    ir::{RdfDataset, TermId},
};

use crate::{
    MimeError, Profile, SourceDocument, analyze_with, check, error::metadata, project_with,
};
use isotrip_format::Cancellation;
use isotrip_parts::Binding;

/// Selected document rows of one dataset under the caller's vocabulary.
#[derive(Clone, Copy)]
struct Selection<'a> {
    stop: &'a Cancellation,
    dataset: &'a RdfDataset,
    document: &'a str,
    profile: &'a Profile,
}

impl<'a> Selection<'a> {
    fn is_iri(self, id: TermId, iri: &str) -> bool {
        matches!(self.dataset.resolve(id), TermRef::Iri(found) if found == iri)
    }

    /// The only default-graph value of `field`. The subject-predicate probe
    /// searches the frozen row order, so it builds no index in the dataset.
    fn one(self, subject: &str, field: &'static str) -> Result<TermRef<'a>, MimeError> {
        let predicate = self.profile.vocabulary().iri(field);
        let mut rows = self
            .dataset
            .term_id_by_iri(subject)
            .zip(self.dataset.term_id_by_iri(predicate))
            .into_iter()
            .flat_map(|(subject, predicate)| {
                DatasetView::quads_for_subject_predicate(
                    self.dataset,
                    subject,
                    predicate,
                    None,
                    GraphMatch::Default,
                )
            });
        match (rows.next(), rows.next()) {
            (Some(row), None) => Ok(self.dataset.resolve(row.o)),
            _ => Err(metadata(subject, field)),
        }
    }

    fn literal(
        self,
        subject: &str,
        field: &'static str,
        expected: &str,
    ) -> Result<&'a str, MimeError> {
        match self.one(subject, field)? {
            TermRef::Literal {
                lexical,
                datatype,
                language: None,
                direction: None,
            } if self.is_iri(datatype, expected) => Ok(lexical),
            _ => Err(metadata(subject, field)),
        }
    }

    fn number(self, subject: &str, field: &'static str) -> Result<u64, MimeError> {
        let spelling = self.literal(subject, field, XSD_INTEGER)?;
        // `u64` parsing admits a plus sign and leading zeros, which the
        // canonical spelling excludes.
        let canonical =
            !spelling.starts_with('+') && (spelling == "0" || !spelling.starts_with('0'));
        spelling
            .parse()
            .ok()
            .filter(|_| canonical)
            .ok_or_else(|| metadata(subject, field))
    }

    /// Reassemble the source from its span occurrences, read in IRI order.
    fn covered_bytes(self, length: u64, digest: &ContentDigest) -> Result<Vec<u8>, MimeError> {
        let prefix = format!("{}/span/", self.document);
        let mut subjects = BTreeSet::new();
        let mut previous = None;
        for quad in self.dataset.quads() {
            check(self.stop)?;
            // Frozen rows are ordered by subject, so equal subjects are adjacent.
            if previous.replace(quad.s) == Some(quad.s) {
                continue;
            }
            if let TermRef::Iri(iri) = self.dataset.resolve(quad.s)
                && iri.starts_with(&prefix)
            {
                subjects.insert(iri);
            }
        }
        let mut payloads = Vec::new();
        let mut ranges = Vec::new();
        let mut remaining = length;
        for subject in subjects {
            check(self.stop)?;
            let start = self.number(subject, "byteStart")?;
            let end = self.number(subject, "byteEnd")?;
            let spelling = self.literal(subject, "verbatim", XSD_HEX_BINARY)?;
            let size = end
                .checked_sub(start)
                .filter(|v| {
                    *v <= remaining
                        && end <= length
                        && v.checked_mul(2) == Some(spelling.len() as u64)
                })
                .ok_or_else(|| metadata(subject, "verbatim"))?;
            remaining -= size;
            let bytes = thin_rust_hex::decode_canonical(spelling)
                .map_err(|_invalid| metadata(subject, "verbatim"))?;
            payloads.push(bytes);
            ranges.push((start, end));
        }
        let spans: Vec<_> = ranges
            .iter()
            .zip(&payloads)
            .map(|(&(start, end), bytes)| ByteSpan {
                byte_start: start,
                byte_end: end,
                bytes,
                continues: None,
            })
            .collect();
        Ok(reconstruct_bytes(length, digest, &spans)?)
    }

    fn owns(self, id: TermId) -> bool {
        matches!(self.dataset.resolve(id), TermRef::Iri(iri)
            if iri
                .strip_prefix(self.document)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
    }

    /// Whether the projection states this row. The projection emits only IRIs
    /// and literals without a language, so any other term has no counterpart.
    fn projected(self, expected: &RdfDataset, row: [TermId; 3]) -> bool {
        let [subject, predicate, object] = row.map(|id| match self.dataset.resolve(id) {
            TermRef::Literal {
                lexical,
                datatype,
                language: None,
                direction: None,
            } => {
                let TermRef::Iri(datatype) = self.dataset.resolve(datatype) else {
                    return None;
                };
                expected.term_id_by_literal(lexical, datatype, None, None)
            }
            TermRef::Iri(iri) => expected.term_id_by_iri(iri),
            _ => None,
        });
        let (Some(subject), Some(predicate), Some(_)) = (subject, predicate, object) else {
            return false;
        };
        DatasetView::quads_for_subject_predicate(
            expected,
            subject,
            predicate,
            object,
            GraphMatch::Default,
        )
        .next()
        .is_some()
    }

    /// Require the selected rows to be exactly the rows of `expected`, which
    /// holds this document alone. Membership, reifier and annotation refusals
    /// take precedence over a differing row.
    fn verify(self, expected: &RdfDataset) -> Result<(), MimeError> {
        let refuse = |field| Err(metadata(self.document, field));
        let membership = self
            .dataset
            .term_id_by_iri(self.profile.vocabulary().iri("document"))
            .zip(self.dataset.term_id_by_iri(self.document));
        let mut matched = 0;
        let mut differs = false;
        for quad in self.dataset.quads() {
            check(self.stop)?;
            let owned = self.owns(quad.s);
            if !owned && membership != Some((quad.p, quad.o)) {
                continue;
            }
            if quad.g.is_some() || !owned {
                return refuse("document membership");
            }
            differs = differs || !self.projected(expected, [quad.s, quad.p, quad.o]);
            matched += 1;
        }
        // Reification/annotation is outside the closed MIME representation, so an
        // asserted extension cannot silently stand in for its occurrence metadata.
        if self
            .dataset
            .reifiers()
            .any(|(reifier, _)| self.owns(reifier))
        {
            return refuse("reifier");
        }
        if self
            .dataset
            .annotations()
            .any(|(subject, _, _)| self.owns(subject))
        {
            return refuse("annotation");
        }
        // Rows are distinct in both datasets, so equal counts make the
        // inclusion an equality.
        if differs || matched != expected.quad_count() {
            return refuse("occurrence metadata");
        }
        Ok(())
    }
}

/// Rebuild a selected message from RDF, prove its shared cover identity, then
/// reparse and compare every asserted occurrence and metadata fact. Other
/// document namespaces may coexist; invented, omitted or conflicting selected
/// metadata refuses the entire result. No partial source bytes are returned.
///
/// # Errors
/// Returns typed metadata, profile, cover, caller-resource or RDF refusals.
pub fn decode_document(
    dataset: &RdfDataset,
    document: &str,
    profile: &Profile,
) -> Result<Vec<u8>, MimeError> {
    decode_with(
        dataset,
        document,
        profile,
        &Binding::for_cover(profile.limits()),
        &Cancellation::default(),
    )
}

/// Verify the exact source, every part and its metadata under the supplied registration.
/// # Errors
/// Refuse invalid evidence, resource excess, interruption, a missing operation or an exclusion.
pub fn decode_with(
    dataset: &RdfDataset,
    document: &str,
    profile: &Profile,
    binding: &Binding,
    stop: &Cancellation,
) -> Result<Vec<u8>, MimeError> {
    check(stop)?;
    binding
        .check_extent(profile.limits())
        .map_err(MimeError::Binding)?;
    let selection = Selection {
        stop,
        dataset,
        document,
        profile,
    };
    let TermRef::Iri(source) = selection.one(document, "source")? else {
        return Err(metadata(document, "source"));
    };
    let declared_profile = selection.literal(document, "profile", XSD_STRING)?;
    // Only the lowercase spelling names the profile.
    if thin_rust_hex::decode_32_canonical(declared_profile).as_ref()
        != Some(profile.identity().as_bytes())
    {
        return Err(MimeError::DeclaredProfile {
            expected: profile.identity(),
            declared: declared_profile.to_owned(),
        });
    }
    let digest = selection.literal(document, "sourceDigest", XSD_STRING)?;
    let digest =
        ContentDigest::from_hex(digest).ok_or_else(|| metadata(document, "sourceDigest"))?;
    let length = selection.number(document, "byteLength")?;
    if let Some(limit) = profile
        .limits()
        .source_bytes
        .filter(|&limit| length > limit)
    {
        return Err(MimeError::Limit {
            resource: "source bytes",
            limit,
            actual: length,
        });
    }
    binding
        .check_cover(length)
        .map_err(|e| MimeError::Binding(isotrip_parts::Error::Contract(e)))?;
    let bytes = selection.covered_bytes(length, &digest)?;
    let model = analyze_with(
        SourceDocument {
            id: source,
            bytes: &bytes,
        },
        profile,
        binding,
        stop,
    )?;
    if model.id() != document {
        return Err(metadata(document, "document identity"));
    }
    selection.verify(project_with(&model, profile, stop)?.as_ref())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use purrdf_core::{
        RdfLiteral, TermRef,
        ir::{RdfDataset, RdfDatasetBuilder, TermId},
    };

    use crate::{
        MimeError, SourceDocument, analyze, decode_document, ownership_tests::profile, project,
    };

    const MESSAGE: &[u8] = b"Subject: test\r\n\r\nbody\r\n";

    /// Copy one projected term, spelling a literal through `spell`.
    fn copied(
        from: &RdfDataset,
        to: &mut RdfDatasetBuilder,
        id: TermId,
        spell: &dyn Fn(&str) -> String,
    ) -> TermId {
        match from.resolve(id) {
            TermRef::Iri(iri) => to.intern_iri(iri).unwrap(),
            TermRef::Literal {
                lexical, datatype, ..
            } => {
                let TermRef::Iri(datatype) = from.resolve(datatype) else {
                    panic!("a literal datatype is an IRI");
                };
                to.intern_literal(RdfLiteral::typed(spell(lexical), datatype))
                    .unwrap()
            }
            _ => panic!("the projection holds IRIs and literals"),
        }
    }

    /// The selected rows are exactly the rows the projection states. One row
    /// more or one row fewer is refused as occurrence metadata.
    #[test]
    fn an_extra_or_a_missing_row_is_refused_as_occurrence_metadata() {
        let profile = profile();
        let source = SourceDocument {
            id: "urn:example:message",
            bytes: MESSAGE,
        };
        let model = analyze(source, &profile).unwrap();
        let projected = project(&model, &profile).unwrap();
        let rows: Vec<_> = projected.quads().collect();
        // A row the cover checks do not read: neither the document's nor a span's.
        let unread = rows
            .iter()
            .position(|row| {
                matches!(projected.resolve(row.s), TermRef::Iri(iri)
                    if iri != model.id() && !iri.contains("/span/"))
            })
            .unwrap();
        for (missing, extra) in [(Some(unread), false), (None, true)] {
            let mut forged = RdfDatasetBuilder::new();
            for (index, row) in rows.iter().enumerate() {
                if missing == Some(index) {
                    continue;
                }
                let [s, p, o] = [row.s, row.p, row.o]
                    .map(|id| copied(&projected, &mut forged, id, &|text| text.to_owned()));
                forged.push_quad(s, p, o, None).unwrap();
            }
            if extra {
                let document = forged.intern_iri(model.id()).unwrap();
                let other = forged.intern_iri("https://example.org/other").unwrap();
                forged.push_quad(document, other, document, None).unwrap();
            }
            let refused = decode_document(&forged.freeze().unwrap(), model.id(), &profile);
            assert!(
                matches!(
                    refused,
                    Err(MimeError::Metadata {
                        field: "occurrence metadata",
                        ..
                    })
                ),
                "{refused:?}"
            );
        }
    }

    /// Only the lowercase digest the projection writes names the profile. Any
    /// other spelling is another profile, refused before the rows are compared,
    /// and the refusal keeps that spelling.
    #[test]
    fn a_profile_digest_in_another_case_is_a_profile_mismatch() {
        let profile = profile();
        let source = SourceDocument {
            id: "urn:example:message",
            bytes: MESSAGE,
        };
        let model = analyze(source, &profile).unwrap();
        let projected = project(&model, &profile).unwrap();
        assert_eq!(
            decode_document(&projected, model.id(), &profile).unwrap(),
            MESSAGE
        );

        let written = profile.identity().to_hex();
        let upper = written.to_uppercase();
        assert_ne!(written, upper);
        let spell = |text: &str| {
            if text == written {
                upper.clone()
            } else {
                text.to_owned()
            }
        };
        let mut forged = RdfDatasetBuilder::new();
        for quad in projected.quads() {
            let [s, p, o] =
                [quad.s, quad.p, quad.o].map(|id| copied(&projected, &mut forged, id, &spell));
            forged.push_quad(s, p, o, None).unwrap();
        }
        let forged = forged.freeze().unwrap();
        assert!(matches!(
            decode_document(&forged, model.id(), &profile),
            Err(MimeError::DeclaredProfile { expected, declared })
                if expected == profile.identity() && declared == upper
        ));
    }
}
