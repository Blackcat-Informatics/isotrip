// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::anchorless_rows::slice_of;
use crate::common::{CANON_BASE, GUIDE_ID, model};
use crate::leading_indent::{CANON_PATH_BASE, cited, parses_whole, under_canon, verse_one_cites};
use crate::support::v;
use isotrip_markdown::{MarkdownError, render};
use purrdf_core::{BaseIri, parse_iri};

// --- §4.3: the anchor lift, executed --------------------------------------

/// A document whose only concordance row names a verse this document
/// does **not** carry: the row §4.2 admits, and whose anchors §4.3 walks
/// all the same.
fn cited_elsewhere(anchor: &str) -> String {
    format!(
        "# T\n\n1. One line.\n\n## Concordance\n\n\
         | Verses | Canon source | Anchors |\n| --- | --- | --- |\n\
         | 9 | `atlas/x.logic.ttl` | `{anchor}` |\n"
    )
}

/// §4.3 executed: the lift is **concatenation** and never RFC-3986
/// resolution, its containment test is relativization, and it is asked
/// of every anchor of the table rather than of the anchors that happen
/// to lift here.
///
/// The first of those is a clause a reading of the code cannot settle,
/// because under most bases the two answers coincide. Under the
/// fragment base the goldens are minted under they do not: resolution
/// throws the fragment away and lands somewhere else entirely, so the
/// two answers are written out side by side here and the graph is held
/// to the one the law names.
#[test]
fn the_anchor_lift_concatenates_never_resolves_and_walks_every_row_of_the_table() {
    // Concatenation, stated as the IRI the graph carries.
    let claims = slice_of(&cited("tide-line"), GUIDE_ID, &under_canon(CANON_BASE)).expect("slices");
    let minted = format!("{CANON_BASE}tide-line");
    assert_eq!(verse_one_cites(&claims), vec![format!("<{minted}>")]);
    assert_eq!(minted, "https://example.org/canon#tide-line");

    // Resolution is the other answer, and it is not this one: RFC-3986
    // dissolves the base's `#` and the anchor lands outside the canon
    // altogether.
    let base = BaseIri::parse(CANON_BASE).expect("an absolute base");
    let resolved = base.resolve("tide-line").expect("it resolves");
    assert_eq!(resolved.as_str(), "https://example.org/tide-line");
    assert_ne!(resolved.as_str(), minted, "concatenation, never resolution");

    // And the containment test is relativization, which is the only rule
    // that answers for a fragment base at all: the minted IRI has a
    // relative spelling against it, and that is what admits it.
    let parsed = parse_iri(&minted).expect("an IRI");
    assert_eq!(base.relativize(&parsed), Some("#tide-line".to_owned()));

    // Every anchor of the table is walked, and not only those whose
    // verses this document carries: verse 9 is nowhere in this document,
    // and its row's anchor is refused where it is written.
    for anchor in ["two words", "../x"] {
        assert_eq!(
            slice_of(
                &cited_elsewhere(anchor),
                GUIDE_ID,
                &under_canon(CANON_PATH_BASE)
            ),
            Err(MarkdownError::InvalidAnchor {
                anchor: anchor.to_owned(),
                verses: (9, 9),
            }),
            "a row that lifts nothing here still names the anchor it wrote"
        );
    }
    // The neighbouring row — the same verse this document does not
    // carry, with a lawful anchor — is no refusal at all. It lifts
    // nothing, it is reported as data, and nothing cites it.
    let lawful = cited_elsewhere("far-shore");
    let document = model(&lawful, &under_canon(CANON_PATH_BASE));
    let unmatched: Vec<(u64, u64)> = document
        .unmatched_citations()
        .map(isotrip_markdown::Citation::verses)
        .collect();
    assert_eq!(unmatched, vec![(9, 9)], "reported, never refused");
    let claims = render(&document);
    assert!(
        claims
            .iter()
            .all(|claim| !claim.turtle.contains(&v().cites)),
        "a row that lifted nothing states no edge"
    );
    parses_whole(&claims);
}
