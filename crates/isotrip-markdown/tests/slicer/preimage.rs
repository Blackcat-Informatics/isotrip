// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::common::{
    GUIDE, GUIDE_ID, citation_nodes, model, reified_terms, sections, slice, units, v1,
};
use crate::support::{SLICE_BASE, v};
use isotrip_markdown::{
    Claim, ClaimKind, DIGEST_ALGORITHM, Span, section_iri, structure_iri, unit_iri,
};
use purrdf_core::ContentDigest;
use purrdf_core::embedding::ChunkingContractId;

// --- §5: the preimage, rebuilt from the specification's own words ---------

/// A length-prefixed preimage exactly as §5 states one: each field
/// preceded by its length as eight bytes little-endian, in the order the
/// section lists them.
///
/// It is spelled out here rather than reached for in the crate. A second
/// implementation has only these words, and an identity the crate agrees
/// with *itself* about is no evidence that the words say what the crate
/// does.
fn spec_preimage(fields: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for field in fields {
        out.extend_from_slice(&(field.len() as u64).to_le_bytes());
        out.extend_from_slice(field);
    }
    out
}

/// §5's node IRI over a content digest already taken:
/// `<node base><kind>:<alg>:<hex>`, the hex being the digest of the
/// seven-field preimage — the kind, the source id, the profile's
/// **chunking** id, the span's two endpoints as eight bytes
/// little-endian each, the digest algorithm tag, and the content digest.
fn spec_node_iri(
    kind: &str,
    contract: &ChunkingContractId,
    span: Span,
    content: &ContentDigest,
) -> String {
    let preimage = spec_preimage(&[
        kind.as_bytes(),
        GUIDE_ID.as_bytes(),
        contract.as_bytes(),
        &span.start.to_le_bytes(),
        &span.end.to_le_bytes(),
        DIGEST_ALGORITHM.as_bytes(),
        content.as_bytes(),
    ]);
    format!(
        "{SLICE_BASE}{kind}:{DIGEST_ALGORITHM}:{}",
        ContentDigest::of(&preimage).to_hex()
    )
}

/// §5 executed: the preimage the specification writes out, rebuilt field
/// by field from its words, mints the very IRIs the slicer emits for a
/// real document — every section, every unit, and a citation.
///
/// This is the vector a second implementation is really held to. The
/// crate's own [`unit_iri`] and `citation_iri` are pinned against the
/// projection elsewhere; both of those would still agree if the *fields*
/// were in another order, or a length prefix were dropped, or the wrong
/// profile id were in position three. Nothing but a preimage built from
/// the specification can tell.
#[test]
fn the_preimage_section_five_states_mints_the_very_ids_the_slicer_emits() {
    let document = model(GUIDE, &v1());
    let claims = slice(GUIDE, &v1());
    let contract = v1().chunking_id();
    let bytes = |span: Span| &GUIDE.as_bytes()[span.start as usize..span.end as usize];

    // A section: the kind `section`, over its *heading span* and that
    // span's bytes.
    let emitted = sections(&claims);
    assert_eq!(emitted.len(), document.sections().len());
    assert!(emitted.len() > 4, "the guide has sections to speak of");
    for (claim, section) in emitted.iter().zip(document.sections()) {
        let span = section.heading_span();
        assert_eq!(
            claim.subject,
            spec_node_iri("section", &contract, span, &ContentDigest::of(bytes(span)))
        );
    }

    // A unit: the kind `unit`, over its own span and its own bytes — and
    // the digest the model carries is the digest of those bytes.
    let emitted = units(&claims);
    assert_eq!(emitted.len(), document.units().len());
    assert!(emitted.len() > 4, "and units to speak of");
    for (claim, unit) in emitted.iter().zip(document.units()) {
        assert_eq!(unit.digest(), ContentDigest::of(bytes(unit.span())));
        assert_eq!(
            claim.subject,
            spec_node_iri("unit", &contract, unit.span(), &unit.digest())
        );
    }

    // A citation: the kind `citation`, over the row's own line span,
    // with the content digest taken over the row's line, the unit's IRI,
    // and the triple terms the node reifies, in the row's own order.
    let row = &document.citations()[0];
    let (verse, unit) = row.lifted()[0];
    let claim = emitted[unit];
    assert_eq!(document.units()[unit].verse(), Some(verse));
    let terms = reified_terms(row, &v1(), &claim.subject);
    let mut fields: Vec<&[u8]> = vec![bytes(row.span()), claim.subject.as_bytes()];
    fields.extend(terms.iter().map(String::as_bytes));
    let content = ContentDigest::of(&spec_preimage(&fields));
    assert!(
        citation_nodes(claim).contains(&spec_node_iri("citation", &contract, row.span(), &content)),
        "the row's node is the one the specification's formula mints"
    );

    // Field 3 is the chunking id, and the specification forbids the
    // contract id there by name. Nothing else would do: the same formula
    // under the wider id mints an IRI this document states nowhere.
    let wider = v1().contract_id();
    assert_ne!(wider.to_hex(), contract.to_hex());
    let first = &document.units()[0];
    let under_wider = spec_node_iri("unit", &wider, first.span(), &first.digest());
    assert!(
        claims.iter().all(|c| !c.turtle.contains(&under_wider)),
        "a node addressed by the emission id is a node this graph does not have"
    );
}

/// §5's length prefix, executed: *no two field sequences share a
/// preimage*, which is a claim about the sequences whose bytes
/// concatenate alike — the only ones that could have collided.
#[test]
fn the_length_prefix_keeps_two_field_sequences_that_concatenate_alike_apart() {
    let contract = v1().chunking_id();
    let mint = |line: &[u8], unit: &str, terms: &[&str]| {
        let terms: Vec<String> = terms.iter().map(|t| (*t).to_owned()).collect();
        isotrip_markdown::citation_iri(&v(), GUIDE_ID, &contract, 0, 4, line, unit, &terms)
    };
    // Unframed, `ab` ++ `c` and `a` ++ `bc` are one string.
    assert_eq!(
        [b"ab".as_slice(), b"c"].concat(),
        [b"a".as_slice(), b"bc"].concat()
    );
    assert_ne!(mint(b"ab", "c", &[]), mint(b"a", "bc", &[]));
    // So are one reified term of two names and two of one.
    assert_ne!(mint(b"row", "u", &["ab"]), mint(b"row", "u", &["a", "b"]));
    // And the formula is still a function of what it is handed.
    assert_eq!(mint(b"ab", "c", &[]), mint(b"ab", "c", &[]));
}

/// The second path to a section's identity, held to the first.
///
/// [`section_iri`] is public surface a consumer mints with, and the
/// projection mints its own section IRIs from a digest it has already
/// taken. They are one formula in the source; nothing but this says they
/// are one answer over a real document, where the *fields* — which span,
/// which bytes — are what the projection chooses and the consumer has to
/// guess.
///
/// The unit half of this equivalence is pinned in `identity`'s own unit
/// tests, and the preimage behind both is pinned from the specification
/// in [`the_preimage_section_five_states_mints_the_very_ids_the_slicer_emits`].
#[test]
fn the_section_iri_a_consumer_mints_is_the_section_iri_the_projection_emits() {
    let document = model(GUIDE, &v1());
    let claims = slice(GUIDE, &v1());
    let contract = v1().chunking_id();
    let emitted = sections(&claims);
    assert_eq!(emitted.len(), document.sections().len());
    assert!(!emitted.is_empty(), "the guide states sections");
    for (claim, section) in emitted.iter().zip(document.sections()) {
        let span = section.heading_span();
        assert_eq!(
            claim.subject,
            section_iri(
                &v(),
                GUIDE_ID,
                &contract,
                span.start,
                span.end,
                &GUIDE.as_bytes()[span.start as usize..span.end as usize]
            ),
            "one formula, one answer"
        );
    }
    // The span is the heading line's and not the section's, which is the
    // part a consumer holding a model has to get right: minting over the
    // whole section names a node this graph does not have.
    let whole = document.sections()[0].span();
    let over_whole = section_iri(
        &v(),
        GUIDE_ID,
        &contract,
        whole.start,
        whole.end,
        &GUIDE.as_bytes()[whole.start as usize..whole.end as usize],
    );
    assert_ne!(emitted[0].subject, over_whole);
    assert!(claims.iter().all(|c| !c.turtle.contains(&over_whole)));
}

/// The same equivalence for the fourth kind: [`structure_iri`] is the
/// public formula a consumer mints with, and since this change the
/// projection mints its own structure IRIs through the very same call
/// — but one call site is one spelling, and only this vector says the
/// fields it fills (which span, which bytes) are the ones a consumer
/// holding a model would choose.
#[test]
fn the_structure_iri_a_consumer_mints_is_the_structure_iri_the_projection_emits() {
    let document = model(GUIDE, &v1());
    let claims = slice(GUIDE, &v1());
    let contract = v1().chunking_id();
    let emitted: Vec<&Claim> = claims
        .iter()
        .filter(|c| c.kind == ClaimKind::Structure)
        .collect();
    assert_eq!(emitted.len(), document.structures().len());
    assert!(
        !emitted.is_empty(),
        "the guide has structure between its units"
    );
    for (claim, span) in emitted.iter().zip(document.structures()) {
        assert_eq!(
            claim.subject,
            structure_iri(
                &v(),
                GUIDE_ID,
                &contract,
                span.start,
                span.end,
                &GUIDE.as_bytes()[span.start as usize..span.end as usize]
            ),
            "one formula, one answer"
        );
    }
    // And the kind is a field of the preimage: the same span of the
    // same bytes under the unit kind is a node this graph never mints.
    let first = document.structures()[0];
    let as_unit = unit_iri(
        &v(),
        GUIDE_ID,
        &contract,
        first.start,
        first.end,
        &GUIDE.as_bytes()[first.start as usize..first.end as usize],
    );
    assert_ne!(emitted[0].subject, as_unit);
    assert!(claims.iter().all(|c| !c.turtle.contains(&as_unit)));
}
