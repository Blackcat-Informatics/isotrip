// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::anchorless_rows::{THREE, slice_of};
use crate::common::{CANON_BASE, GUIDE_ID, v1};
use crate::leading_indent::{cited, parses_whole, under_canon, verse_one_cites};
use isotrip_markdown::MarkdownError;

// --- the two forbidden sets, and the boundary that closes the gap ---------

/// The C1 control block, which the crate's own character rule does not
/// name and the canonical writer would escape: the gap between the two
/// forbidden sets, closed by the IRI law before a byte of output exists.
const C1_CONTROLS: [char; 3] = ['\u{80}', '\u{85}', '\u{9f}'];

/// U+00A0, the first code point of RFC-3987 `ucschar`: one past the end
/// of C1, and the neighbour that proves the boundary above is the IRI
/// grammar's and not a blacklist's.
const FIRST_UCSCHAR: char = '\u{a0}';

/// The two "forbidden" sets in this crate are not the same set, and the
/// difference is closed by a boundary neither of them states.
///
/// The crate's own character rule refuses the reserved delimiters, the
/// space and the C0 controls. `purrdf-core`'s canonical writer escapes
/// every control — C0, the DEL, **and** the C1 block (U+0080–U+009F),
/// which the character rule never mentions. Nothing would stop a C1
/// character reaching the writer except that `ucschar` opens at U+00A0,
/// so the IRI law refuses C1 at every seam that takes a caller's IRI.
/// That is a fact about a third law, and this is what states it: the C1
/// refusals are **malformed** — the IRI law's finding, carried — and
/// never the crate's own character refusal, and U+00A0 one code point
/// later is admitted everywhere.
#[test]
fn a_c1_control_in_a_caller_iri_is_refused_by_the_iri_law_and_the_first_ucschar_still_mints() {
    for c1 in C1_CONTROLS {
        // The source id.
        let id = format!("https://example.org/doc{c1}");
        match slice_of(THREE, &id, &v1()).expect_err("no IRI, no document") {
            MarkdownError::MalformedSourceId { id: named, cause } => {
                assert_eq!(named, id);
                assert_eq!(cause.diagnostic_code(), "iri-disallowed-char");
            }
            other => panic!("{c1:?} is no IRI character, and the law must say so: {other:?}"),
        }
        // A vocabulary field.
        let mut broken = v1();
        broken.vocabulary.cites = format!("urn:test:cites{c1}");
        match slice_of(THREE, GUIDE_ID, &broken).expect_err("no IRI, no term") {
            MarkdownError::MalformedVocabulary { field, cause, .. } => {
                assert_eq!(field, "cites");
                assert_eq!(cause.diagnostic_code(), "iri-disallowed-char");
            }
            other => panic!("{c1:?} states no term: {other:?}"),
        }
        // A declared canon base.
        let base = format!("https://example.org/canon{c1}#");
        match slice_of(&cited("a-one"), GUIDE_ID, &under_canon(&base)).expect_err("no IRI, no base")
        {
            MarkdownError::MalformedCanonBase { base: named, cause } => {
                assert_eq!(named, base);
                assert_eq!(cause.diagnostic_code(), "iri-disallowed-char");
            }
            other => panic!("{c1:?} is no base to mint under: {other:?}"),
        }
        // And an anchor, which mints its IRI by concatenation and is
        // walked against the same law. The character sits *inside* the
        // anchor: a cell's value is trimmed (§4), and two of these three
        // are Unicode whitespace, so at an edge they would be gone
        // before the lift ever saw them.
        let anchor = format!("a{c1}b");
        assert_eq!(
            slice_of(&cited(&anchor), GUIDE_ID, &under_canon(CANON_BASE)),
            Err(MarkdownError::InvalidAnchor {
                anchor,
                verses: (1, 1),
            })
        );
    }

    // The neighbour, one code point later, at every one of those seams:
    // U+00A0 is `ucschar`, so it is an IRI character, and it mints.
    let id = format!("https://example.org/doc{FIRST_UCSCHAR}");
    let claims = slice_of(THREE, &id, &v1()).expect("the first ucschar is an IRI character");
    assert_eq!(claims[0].subject, id);
    let mut widened = v1();
    widened.vocabulary.cites = format!("urn:test:cites{FIRST_UCSCHAR}");
    assert_eq!(widened.vocabulary.validate(), Ok(()));
    let base = format!("https://example.org/canon{FIRST_UCSCHAR}#");
    let anchor = format!("a{FIRST_UCSCHAR}one");
    let claims = slice_of(&cited(&anchor), GUIDE_ID, &under_canon(&base)).expect("slices");
    assert_eq!(verse_one_cites(&claims), vec![format!("<{base}{anchor}>")]);

    // And what a `ucschar` anchor mints is readable Turtle. This leg
    // carries U+00A1 rather than U+00A0, because it asks a different
    // question of a different law: the lexer this suite re-reads claims
    // with ends an IRI reference at Unicode whitespace, and U+00A0 is
    // Unicode whitespace. What the IRI law admits into a graph and what
    // a lexer reads back out of one are two questions, and only the
    // first is this crate's.
    let anchor = "a\u{a1}one";
    let claims = slice_of(&cited(anchor), GUIDE_ID, &under_canon(CANON_BASE)).expect("slices");
    assert_eq!(
        verse_one_cites(&claims),
        vec![format!("<{CANON_BASE}{anchor}>")]
    );
    parses_whole(&claims);

    // The eager rule really is the narrower of the two: it names none of
    // the characters above, which is why the IRI law is the one that
    // answers for them.
    for c in C1_CONTROLS.into_iter().chain([FIRST_UCSCHAR, '\u{7f}']) {
        let id = format!("https://example.org/doc{c}");
        assert!(
            !matches!(
                slice_of(THREE, &id, &v1()),
                Err(MarkdownError::InvalidSourceId { .. })
            ),
            "{c:?} is refused by the IRI law or not at all"
        );
    }
}
