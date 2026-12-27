// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::common::{model, v1};
use isotrip_markdown::Span;

// --- §2: the dialect grammar, executed rather than quoted -----------------

/// Every section a text states: its level, its heading text, and whether
/// a movement marker opened it.
fn section_shape(text: &str) -> Vec<(u32, String, bool)> {
    model(text, &v1())
        .sections()
        .iter()
        .map(|s| (s.level(), s.heading().to_owned(), s.is_movement()))
        .collect()
}

/// Every unit a text states, as its verse number and its verbatim quote.
fn unit_shape(text: &str) -> Vec<(Option<u64>, String)> {
    model(text, &v1())
        .units()
        .iter()
        .map(|u| (u.verse(), u.quote().to_owned()))
        .collect()
}

/// The verbatim quote of every unit a text states.
fn unit_quotes(text: &str) -> Vec<String> {
    unit_shape(text).into_iter().map(|(_, q)| q).collect()
}

/// §2 of the specification, asked of the slicer instead of read: every
/// recognition rule the dialect grammar states, executed against real
/// slicing, each beside the **neighbouring** line it must not read.
///
/// A false grammar clause is the costliest kind of false clause, because
/// a wrong reading here still produces output: a heading read as prose
/// is a paragraph, a verse read as prose is a paragraph, and nothing
/// refuses, nothing is empty, and no consumer learns. So each rule is
/// asked in both directions — the line the clause admits, and the
/// nearest line it does not.
#[test]
fn the_dialect_grammar_of_section_two_recognizes_exactly_what_it_states() {
    // §2.1 — one to six hashes and then a space open a heading whose
    // level is the number of hashes, and the heading line is the content
    // of no unit.
    for hashes in 1..=6_usize {
        let text = format!("{} T\n", "#".repeat(hashes));
        assert_eq!(
            section_shape(&text),
            vec![(hashes as u32, "T".to_owned(), false)],
            "{hashes} hashes open a heading at level {hashes}"
        );
        assert!(unit_quotes(&text).is_empty(), "a heading is no unit");
    }
    // Seven or more open none at all, and the line is ordinary prose.
    for hashes in 7..=9_usize {
        let text = format!("{} T\n", "#".repeat(hashes));
        assert!(section_shape(&text).is_empty(), "{hashes} hashes");
        assert_eq!(
            unit_quotes(&text),
            vec![format!("{} T", "#".repeat(hashes))],
            "and the line falls into a paragraph, marker and all"
        );
    }
    // Hashes running straight into text open none either: the space (or
    // the tab) is the mark.
    assert!(
        section_shape("#T\n").is_empty(),
        "hashes running into text open no heading"
    );
    assert_eq!(unit_quotes("#T\n"), vec!["#T".to_owned()]);
    // The title is the rest of the marker text, trimmed, with trailing
    // hashes removed and trimmed again — and an empty title is a title.
    assert_eq!(
        section_shape("##   Marrow   ##  \n"),
        vec![(2, "Marrow".to_owned(), false)]
    );
    assert_eq!(section_shape("## \n"), vec![(2, String::new(), false)]);

    // §2 — the terminating newline is part of no line, so a section's
    // heading span is its opening line alone, which is the span §5 mints
    // its identity over.
    let text = "## Marrow\n\n1. One.\n";
    let document = model(text, &v1());
    assert_eq!(document.sections()[0].heading_span(), Span::new(0, 9));
    assert_eq!(&text[0..9], "## Marrow");

    // §2.1 — a movement marker is U+2042 and then a space; its name is
    // the rest, trimmed, with one surrounding `*` or `_` pair removed;
    // and it sits one level under the nearest *heading*, so consecutive
    // movements are siblings rather than a descending chain.
    let movements = "# H\n\n\u{2042} *a*\n\n\u{2042} _b_\n";
    assert_eq!(
        section_shape(movements),
        vec![
            (1, "H".to_owned(), false),
            (2, "a".to_owned(), true),
            (2, "b".to_owned(), true),
        ]
    );
    let walked = model(movements, &v1());
    assert_eq!(walked.sections()[1].parent(), Some(0));
    assert_eq!(
        walked.sections()[2].parent(),
        Some(0),
        "a movement is no parent of the movement after it"
    );
    // Without the space it opens nothing, and the marker stays in the
    // text where the author wrote it.
    assert!(
        section_shape("\u{2042}*a*\n").is_empty(),
        "the space after the marker is the mark"
    );
    assert_eq!(unit_quotes("\u{2042}*a*\n"), vec!["\u{2042}*a*".to_owned()]);

    // §2.2 — digits, a `.` and a space open a verse; the same digits
    // without the space open none, and the line is prose.
    assert_eq!(
        unit_shape("12. Hear this.\n"),
        vec![(Some(12), "12. Hear this.".to_owned())]
    );
    assert_eq!(
        unit_shape("12.Hear this.\n"),
        vec![(None, "12.Hear this.".to_owned())]
    );

    // §2.2 — a blank line, a horizontal rule and a table row each close
    // the open unit and are part of no unit.
    for separator in ["", "***", "- - -", "| a |"] {
        assert_eq!(
            unit_quotes(&format!("one\n{separator}\ntwo\n")),
            vec!["one".to_owned(), "two".to_owned()],
            "{separator:?} closes the unit and joins none"
        );
    }
    // Unspaced dashes immediately after a paragraph are Setext underlines.
    for underline in ["---", "-----", "  ---  ", "--"] {
        let source = format!("one\n{underline}\ntwo\n");
        assert_eq!(unit_quotes(&source), vec!["two".to_owned()]);
        assert_eq!(section_shape(&source), vec![(2, "one".to_owned(), false)]);
    }
    // Neighbours that form neither a rule nor a Setext underline stay prose.
    for content in ["**", "-*-", "----x"] {
        assert_eq!(
            unit_quotes(&format!("one\n{content}\ntwo\n")),
            vec![format!("one\n{content}\ntwo")],
            "{content:?} is ordinary content"
        );
    }

    // §2.1 — the document's title is the first heading that is not a
    // movement, so a movement before it is no title.
    assert_eq!(
        model("\u{2042} *m*\n\n# H\n\n## Deeper\n", &v1()).title(),
        Some("H")
    );
}
