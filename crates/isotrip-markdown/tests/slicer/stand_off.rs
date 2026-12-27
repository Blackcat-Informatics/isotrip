// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::common::{GUIDE, GUIDE_ID, TITLE, model, sections, slice, small, units, v1};
use crate::support::v;
use isotrip_markdown::{CONTEXT_BYTES, Span, SpanRelation, Unit, render, unit_iri};
use purrdf_core::ContentDigest;

// --- the typed stand-off model -------------------------------------------

#[test]
fn analyzing_then_rendering_is_slicing_and_the_model_counts_what_the_claims_state() {
    for profile in [&v1(), &small()] {
        let document = model(GUIDE, profile);
        let claims = slice(GUIDE, profile);
        assert_eq!(render(&document), claims, "one law, two doors");
        assert_eq!(document.id(), GUIDE_ID);
        assert_eq!(document.source(), GUIDE);
        assert_eq!(document.byte_length(), GUIDE.len() as u64);
        assert_eq!(document.title(), Some(TITLE));
        assert_eq!(document.sections().len(), sections(&claims).len());
        assert_eq!(document.units().len(), units(&claims).len());
        // Every claim's span is its node's span in the model, in order.
        let section_spans: Vec<Option<(u64, u64)>> = document
            .sections()
            .iter()
            .map(|s| Some((s.span().start, s.span().end)))
            .collect();
        assert_eq!(
            sections(&claims).iter().map(|c| c.span).collect::<Vec<_>>(),
            section_spans
        );
        let unit_spans: Vec<Option<(u64, u64)>> = document
            .units()
            .iter()
            .map(|u| Some((u.span().start, u.span().end)))
            .collect();
        assert_eq!(
            units(&claims).iter().map(|c| c.span).collect::<Vec<_>>(),
            unit_spans
        );
        // The digest the model carries is the one the identity is minted
        // from, so a consumer re-derives an IRI without re-hashing.
        for (unit, claim) in document.units().iter().zip(units(&claims)) {
            assert_eq!(unit.digest(), ContentDigest::of(unit.quote().as_bytes()));
            assert_eq!(
                claim.subject,
                unit_iri(
                    &v(),
                    GUIDE_ID,
                    &profile.chunking_id(),
                    unit.span().start,
                    unit.span().end,
                    unit.quote().as_bytes()
                )
            );
        }
    }
}

#[test]
fn the_lattice_answers_which_unit_holds_a_byte_which_units_a_range_touches_and_what_sits_under_a_section()
 {
    let document = model(GUIDE, &v1());
    let verse = |n: u64| {
        document
            .units()
            .iter()
            .find(|u| u.verse() == Some(n))
            .expect("a verse")
    };

    // A byte of a unit is that unit's; a byte of a heading line, or of
    // the newline that ends a unit, is no unit's.
    let one = verse(1);
    assert_eq!(document.unit_at(one.span().start), Some(one));
    assert_eq!(document.unit_at(one.span().end - 1), Some(one));
    assert_eq!(document.unit_at(one.span().end), None, "the line's newline");
    assert_eq!(document.unit_at(0), None, "the title's heading line");
    assert_eq!(document.unit_at(document.byte_length()), None);
    let concordance = &document.sections()[5];
    assert_eq!(
        document.unit_at(concordance.heading_span().start),
        None,
        "a heading is a section, never a unit"
    );

    // Intersection, not containment, and an empty range touches nothing.
    let two = verse(2);
    assert_eq!(
        document
            .covering(Span::new(one.span().start, two.span().end))
            .map(Unit::verse)
            .collect::<Vec<_>>(),
        vec![Some(1), Some(2)]
    );
    assert_eq!(
        document
            .covering(Span::new(one.span().start + 1, one.span().start + 2))
            .count(),
        1,
        "a range inside one unit touches that one"
    );
    assert_eq!(document.covering(Span::new(4, 4)).count(), 0);
    assert_eq!(
        document.covering(document.span()).count(),
        document.units().len()
    );

    // Containment, so a nested subsection's units are under its
    // ancestors too — which is exactly where it differs from the
    // innermost section a unit records.
    let title = &document.sections()[0];
    assert_eq!(title.span(), document.span());
    assert_eq!(
        document.units_under(title).count(),
        document.units().len(),
        "the title holds the whole document"
    );
    let notes = &document.sections()[3];
    assert_eq!(notes.heading(), "Field notes");
    assert_eq!(
        document.units_under(notes).count(),
        5,
        "its own paragraph, the Tide tables paragraph, and verses 6, 7 and 8"
    );
    assert_eq!(
        document
            .units()
            .iter()
            .filter(|u| u.section() == Some(3))
            .count(),
        1,
        "membership is the innermost section, and it is not containment"
    );
    let tables = &document.sections()[4];
    assert_eq!(document.units_under(tables).count(), 4);
    assert_eq!(
        document.units_under(&document.sections()[5]).count(),
        3,
        "the concordance prose and each subsection's prose; no table row is a unit"
    );
    for subsection in 6..=7 {
        assert_eq!(
            document
                .units_under(&document.sections()[subsection])
                .count(),
            1,
            "the subsection's own prose"
        );
    }

    // The section tree, read off the levels.
    assert_eq!(title.children(), &[1, 2, 3, 5]);
    assert_eq!(notes.children(), &[4]);
    assert_eq!(tables.children(), [0_usize; 0]);
    assert_eq!(
        document.sections()[5].children(),
        &[6, 7],
        "the concordance holds both of its subsections"
    );
    assert_eq!(
        document
            .child_sections(title)
            .map(|s| s.heading().to_owned())
            .collect::<Vec<_>>(),
        vec![
            "the outer reefs".to_owned(),
            "the inner lagoon".to_owned(),
            "Field notes".to_owned(),
            "Concordance".to_owned()
        ]
    );
    for section in document.sections() {
        assert!(
            title.span().contains_span(section.span()),
            "every section is under the document's own span"
        );
        if let Some(parent) = section.parent() {
            assert!(
                document.sections()[parent]
                    .span()
                    .contains_span(section.span()),
                "a child is contained in its parent"
            );
        }
    }
}

#[test]
fn where_a_split_overlaps_two_pieces_cover_a_byte_and_the_earlier_one_answers_for_it() {
    let document = model(GUIDE, &small());
    let (index, continuation) = document
        .units()
        .iter()
        .enumerate()
        .find(|(_, u)| u.continues().is_some())
        .expect("the fixture splits under the small bound");
    let previous = document
        .unit(continuation.continues().expect("a previous piece"))
        .expect("in range");
    let byte = continuation.span().start;
    assert!(previous.span().contains(byte), "the overlap reaches back");
    assert_eq!(
        document
            .covering(Span::new(byte, byte + 1))
            .map(Unit::ordinal)
            .collect::<Vec<_>>(),
        vec![previous.ordinal(), index as u64],
        "both pieces cover it"
    );
    assert_eq!(
        document.unit_at(byte),
        Some(previous),
        "and the earlier piece is the one unit_at answers with"
    );
    assert_eq!(
        previous.span().relation(continuation.span()),
        SpanRelation::Overlaps,
        "pieces of one unit overlap; they do not nest"
    );
}

#[test]
fn a_units_scalar_span_counts_scalars_where_its_byte_span_counts_bytes() {
    let text = "# T\u{ed}tulo\n\n\u{2042} *el camino*\n\n1. \u{201c}Quoted\u{201d} \u{2013} \u{4e2d} \u{1f41a} and \u{2042} inside.\n\n2. Tail\n";
    let document = model(text, &v1());
    let first = &document.units()[0];
    // Counted by hand: `# Título` is 8 scalars and 9 bytes, the blank
    // line and the marker line another 17 scalars and 19 bytes.
    assert_eq!(first.span(), Span::new(28, 72));
    assert_eq!(first.scalar_span(), Span::new(25, 56));
    assert_eq!(first.quote().chars().count(), 31);
    assert_eq!(first.quote().len(), 44);
    for unit in document.units() {
        let (start, end) = (unit.span().start as usize, unit.span().end as usize);
        assert_eq!(
            unit.scalar_span(),
            Span::new(
                text[..start].chars().count() as u64,
                text[..end].chars().count() as u64
            )
        );
        assert_eq!(
            unit.scalar_span().len(),
            unit.quote().chars().count() as u64,
            "the span's own length is its scalar count"
        );
        assert!(unit.scalar_span().len() <= unit.span().len());
    }
    // A leading byte order mark is one scalar of the document, counted,
    // exactly as it is three bytes of it, counted.
    let marked = format!("\u{feff}{text}");
    let with_mark = model(&marked, &v1());
    for (plain, marked) in document.units().iter().zip(with_mark.units()) {
        assert_eq!(marked.span().start, plain.span().start + 3);
        assert_eq!(marked.scalar_span().start, plain.scalar_span().start + 1);
    }
}

/// Ten four-byte scalars, a short unit, then ten more: the shape that
/// puts a scalar boundary across the context bound on both sides.
fn shells() -> String {
    let shells = "\u{1f41a}".repeat(10);
    format!("{shells}\n\nmiddle unit.\n\n{shells}\n")
}

#[test]
fn a_content_anchor_quotes_a_unit_exactly_and_snaps_its_context_to_scalars_and_to_the_documents_edges()
 {
    let text = shells();
    let document = model(&text, &v1());
    let units = document.units();
    assert_eq!(units.len(), 3);

    let middle = &units[1];
    assert_eq!(middle.quote(), "middle unit.");
    let anchor = middle.anchor();
    assert_eq!(anchor.exact(), middle.quote());
    assert_eq!(anchor.prefix(), middle.prefix());
    assert_eq!(anchor.suffix(), middle.suffix());
    // 32 bytes back from the unit's start lands inside a four-byte
    // scalar, so the prefix snaps forward and comes back short.
    assert_eq!(
        middle.prefix(),
        format!("{}\n\n", "\u{1f41a}".repeat(7)),
        "the context begins at a scalar boundary, never inside one"
    );
    assert_eq!(middle.prefix().len(), 30);
    assert_eq!(
        middle.suffix(),
        format!("\n\n{}", "\u{1f41a}".repeat(7)),
        "and ends at one"
    );
    assert_eq!(middle.suffix().len(), 30);

    // The document's own edges bound the context before the byte count
    // does: nothing precedes the first unit, and one newline follows the
    // last.
    assert_eq!(units[0].prefix(), "");
    assert_eq!(units[0].anchor().prefix(), "");
    assert_eq!(units[2].suffix(), "\n");
    // And an anchor is deterministic, bounded, and always text.
    for unit in units {
        assert!(unit.prefix().len() <= CONTEXT_BYTES);
        assert!(unit.suffix().len() <= CONTEXT_BYTES);
        let start = unit.span().start as usize;
        let end = unit.span().end as usize;
        assert_eq!(&text[start - unit.prefix().len()..start], unit.prefix());
        assert_eq!(&text[end..end + unit.suffix().len()], unit.suffix());
        assert_eq!(
            unit.anchor(),
            model(&text, &v1()).units()[unit.ordinal() as usize].anchor()
        );
    }
    // Two identical paragraphs share their quote and differ in context:
    // that is what the context is for.
    let twins = "# B\n\nSame words here.\n\nSame words here.\n";
    let twinned = model(twins, &v1());
    let (a, b) = (&twinned.units()[0], &twinned.units()[1]);
    assert_eq!(a.quote(), b.quote());
    assert_ne!(a.anchor(), b.anchor());
    assert_eq!(a.prefix(), "# B\n\n");
    assert_eq!(b.prefix(), "# B\n\nSame words here.\n\n");
}
