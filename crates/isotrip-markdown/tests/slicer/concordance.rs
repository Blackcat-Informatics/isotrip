// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::anchorless_rows::slice_of;
use crate::common::{
    GUIDE, GUIDE_ID, citation_nodes, citation_objects, integer, model, objects, units, v1,
};
use crate::leading_indent::{parses_whole, verse_one_cites};
use crate::support::v;
use isotrip_markdown::{Document, RowDefect};

// --- the concordance, and what it did not lift ----------------------------

#[test]
fn a_row_states_its_own_anchors_beside_its_own_sources_which_the_flat_projection_cannot() {
    let document = model(GUIDE, &v1());
    let rows = document.citations();
    assert_eq!(
        rows.len(),
        6,
        "three data rows, the second table's two, and the anchor-less row of the third; no table's frame is one"
    );
    assert_eq!(rows[0].verses(), (1, 3));
    assert_eq!(rows[0].anchors(), ["reef-shelf", "tide-line"]);
    assert_eq!(rows[0].sources(), ["atlas/outer-reefs.logic.ttl"]);
    assert_eq!(
        rows[1].anchors(),
        ["lagoon-floor", "salt-pan"],
        "prose beside a backticked anchor lifts nothing"
    );
    assert_eq!(
        rows[1].sources(),
        [
            "atlas/inner-lagoon.logic.ttl",
            "atlas/outer-reefs.logic.ttl"
        ],
        "and the row keeps both of its own sources, unmerged"
    );
    // A row names the units it lifted onto, and they are first pieces.
    for row in rows {
        for &(verse, unit) in row.lifted() {
            let unit = document.unit(unit).expect("in range");
            assert_eq!(unit.verse(), Some(verse));
            assert_eq!(unit.continues(), None, "a row lifts onto a first piece");
        }
        assert!(
            document.source()[row.span().start as usize..row.span().end as usize].contains('|')
        );
    }
}

#[test]
fn a_row_whose_verses_are_not_in_this_document_lifts_nothing_here_and_is_not_an_error() {
    // The guide's last row covers 7–9 and the guide stops at 8: the
    // verses that exist lift, the one that does not is reported.
    let document = model(GUIDE, &v1());
    let last = &document.citations()[2];
    assert_eq!(last.verses(), (7, 9));
    assert_eq!(
        last.lifted().iter().map(|&(v, _)| v).collect::<Vec<_>>(),
        vec![7, 8]
    );
    assert_eq!(last.unmatched(), [(9, 9)], "one verse is one run of one");
    assert!(!last.is_unmatched(), "it lifted two of its three verses");
    assert_eq!(
        document.unmatched_citations().count(),
        0,
        "no row of the guide lifted nothing at all"
    );
    assert!(
        document.malformed_rows().is_empty(),
        "a table's header and its |---|---|---| are frame, not defects"
    );

    // A whole row for a canon this document does not carry: still no
    // refusal, still reported, and the neighbouring row still lifts.
    let wider = "# T\n\n1. One.\n\n## Concordance\n\n| Verses | Canon source | Anchors |\n| --- | --- | --- |\n| 1 | `atlas/a.ttl` | `a-one` |\n| 40\u{2013}42 | `atlas/b.ttl` | `b-two` |\n";
    let document = model(wider, &v1());
    assert_eq!(document.citations().len(), 2);
    assert_eq!(document.malformed_rows().len(), 0);
    let unmatched: Vec<(u64, u64)> = document
        .unmatched_citations()
        .map(isotrip_markdown::Citation::verses)
        .collect();
    assert_eq!(unmatched, vec![(40, 42)]);
    assert_eq!(
        document.citations()[1].unmatched(),
        [(40, 42)],
        "a row that lifted nothing states its whole range as one run"
    );
    assert_eq!(
        document.citations()[0].lifted(),
        [(1, 0)],
        "verse 1 is the document's first unit"
    );
    let claims = slice_of(wider, GUIDE_ID, &v1()).expect("slices");
    assert_eq!(
        verse_one_cites(&claims),
        vec![format!("\"a-one\"^^<{}>", v().dt_anchor)],
        "the row that matches lifts exactly as it would alone"
    );
    parses_whole(&claims);
}

/// A row's verse range is two `u64`s the **document** wrote, and a
/// document is not trusted: `1–18446744073709551615` is a row the
/// dialect reads without complaint, and it is not malformed — there is
/// nothing wrong with it to report. So it has to be *answered*, in time
/// proportional to what this document carries rather than to what the
/// row claims. This test returning at all is that proof: a slicer that
/// walked the range verse by verse would never reach its first
/// assertion, and one that listed the misses verse by verse would ask
/// for more memory than exists.
///
/// The neighbouring valid case rides in the same table — an ordinary
/// small range over the same verses — and lifts exactly what it lifts
/// alone. What is bounded here is the walk, not the answer.
#[test]
fn a_row_naming_the_whole_u64_range_answers_in_the_documents_own_terms() {
    let text = "# T\n\n1. One.\n\n2. Two.\n\n4. Four.\n\n## Concordance\n\n\
                | Verses | Canon source | Anchors |\n| --- | --- | --- |\n\
                | 1\u{2013}18446744073709551615 | `atlas/a.ttl` | `a-all` |\n\
                | 2\u{2013}4 | `atlas/b.ttl` | `b-some` |\n";
    let document = model(text, &v1());
    assert!(
        document.malformed_rows().is_empty(),
        "the row reads as a range, and enormous is not malformed"
    );
    assert_eq!(document.citations().len(), 2);

    let whole = &document.citations()[0];
    assert_eq!(
        whole.verses(),
        (1, u64::MAX),
        "the row's own claim, carried out unchanged"
    );
    assert_eq!(
        whole.lifted(),
        [(1, 0), (2, 1), (4, 2)],
        "every verse this document carries inside the range, and nothing else"
    );
    assert_eq!(
        whole.unmatched(),
        [(3, 3), (5, u64::MAX)],
        "the gap it named and the tail past the last verse, as two runs"
    );
    assert!(!whole.is_unmatched(), "it lifted three verses");
    assert_eq!(
        document.unmatched_citations().count(),
        0,
        "neither row lifted nothing at all"
    );

    let small = &document.citations()[1];
    assert_eq!(
        small.lifted(),
        [(2, 1), (4, 2)],
        "the small range lifts exactly what it would lift alone"
    );
    assert_eq!(small.unmatched(), [(3, 3)]);

    // Verse 2 is named by both rows, so the projection still keeps each
    // row's anchor beside that row's own sources.
    let claims = slice_of(text, GUIDE_ID, &v1()).expect("slices");
    let two = *units(&claims)
        .iter()
        .find(|u| integer(u, &v().verse) == Some(2))
        .expect("verse 2");
    assert_eq!(
        objects(two, &v().cites),
        vec![
            format!("\"a-all\"^^<{}>", v().dt_anchor),
            format!("\"b-some\"^^<{}>", v().dt_anchor),
        ]
    );
    parses_whole(&claims);
}

#[test]
fn a_row_too_malformed_to_read_is_reported_as_data_and_the_rows_beside_it_still_lift() {
    let text = "# T\n\n1. One.\n\n2. Two.\n\n## Concordance\n\n\
                | Verses | Canon source | Anchors |\n| --- | --- | --- |\n\
                | 1 | `atlas/a.ttl` | `a-one` |\n\
                | oops | `atlas/b.ttl` | `b-two` |\n\
                | 2 |\n\
                | 2 | `atlas/c.ttl` | `c-two` |\n";
    let document = model(text, &v1());
    let malformed = document.malformed_rows();
    assert_eq!(malformed.len(), 2, "the header and the delimiter are frame");
    assert_eq!(malformed[0].defect(), RowDefect::UnreadableVerseRange);
    assert_eq!(malformed[0].line(), "| oops | `atlas/b.ttl` | `b-two` |");
    assert_eq!(malformed[1].defect(), RowDefect::TooFewCells { found: 1 });
    assert_eq!(malformed[1].line(), "| 2 |");
    for row in malformed {
        assert_eq!(
            row.line(),
            &text[row.span().start as usize..row.span().end as usize]
        );
    }
    // The rows that read still read, and nothing about the emitted
    // claims changed: a malformed row is reported, never refused.
    assert_eq!(document.citations().len(), 2);
    assert_eq!(document.citations()[0].verses(), (1, 1));
    assert_eq!(document.citations()[1].verses(), (2, 2));
    let claims = slice_of(text, GUIDE_ID, &v1()).expect("slices");
    assert_eq!(
        verse_one_cites(&claims),
        vec![format!("\"a-one\"^^<{}>", v().dt_anchor)]
    );
    let two = *units(&claims)
        .iter()
        .find(|u| integer(u, &v().verse) == Some(2))
        .expect("verse 2");
    assert_eq!(
        objects(two, &v().cites),
        vec![format!("\"c-two\"^^<{}>", v().dt_anchor)],
        "the readable row for verse 2 lifts, the malformed ones lift nothing"
    );
    parses_whole(&claims);
}

/// The rows both halves of the containment vector read, written once so
/// that the flat document and the subsectioned one differ in nothing but
/// the heading between the prose and the table.
const NESTED_ROWS: &str = "| Verses | Canon source | Anchors |\n|---|---|---|\n\
                           | 1\u{2013}3 | `atlas/a.ttl` | `alpha` |\n\
                           | 2 | `atlas/b.ttl` | `beta` |\n";

/// One row's claim and its lift, with no node identity in it: the verse
/// range, the sources, the anchors, and the verses it lifted onto.
type LiftedRow = ((u64, u64), Vec<String>, Vec<String>, Vec<u64>);

/// What every row of a document claims and what it lifted: the part of a
/// concordance two differently-spelled documents must agree on.
fn lifted_rows(document: &Document<'_>) -> Vec<LiftedRow> {
    document
        .citations()
        .iter()
        .map(|row| {
            (
                row.verses(),
                row.sources().to_vec(),
                row.anchors().to_vec(),
                row.lifted().iter().map(|&(verse, _)| verse).collect(),
            )
        })
        .collect()
}

/// §4: *inside* the concordance is §1.1's containment, not the innermost
/// section. A concordance organised into subsections — one per volume,
/// one per surveyor — must lift exactly what the same rows lift written
/// flat, because the rows are inside the concordance's span either way.
///
/// The failure this closes is silent, which is why the assertion is
/// equality with the flat twin rather than a count: under the innermost
/// reading every row of the subsectioned document is read as nothing, so
/// it is neither a citation nor a malformed row, and the model states
/// `citations=0 malformed=0 unmatched=0` — a document that looks in every
/// report exactly like one whose concordance was empty.
#[test]
fn a_concordance_with_a_subsection_lifts_exactly_what_the_flat_form_lifts() {
    let verses = "# T\n\n1. One.\n\n2. Two.\n\n3. Three.\n\n## Concordance\n\n";
    let flat = format!("{verses}{NESTED_ROWS}");
    let subsectioned = format!("{verses}### Book one\n\n{NESTED_ROWS}");
    let flat = model(&flat, &v1());
    let subsectioned = model(&subsectioned, &v1());

    assert_eq!(lifted_rows(&subsectioned), lifted_rows(&flat));
    assert_eq!(
        lifted_rows(&flat).len(),
        2,
        "and it is not that both lifted nothing"
    );
    assert_eq!(
        subsectioned.citations()[0].lifted(),
        [(1, 0), (2, 1), (3, 2)],
        "onto the very units the flat document lifts onto"
    );
    assert!(
        subsectioned.malformed_rows().is_empty(),
        "and no row of it was read as a defect either"
    );
    assert_eq!(subsectioned.unmatched_citations().count(), 0);
}

/// The same law at a depth the innermost reading cannot reach even by
/// accident, and with the subsection's own table carrying its own frame.
#[test]
fn a_row_two_levels_under_the_concordance_heading_still_lifts() {
    let text = "# T\n\n1. One.\n\n## Concordance\n\n### Book one\n\n\u{2042} *the first hand*\n\n\
                | Verses | Canon source | Anchors |\n|---|---|---|\n\
                | 1 | `atlas/a.ttl` | `alpha` |\n";
    let document = model(text, &v1());
    assert_eq!(document.citations().len(), 1);
    assert_eq!(document.citations()[0].lifted(), [(1, 0)]);
    assert_eq!(document.citations()[0].anchors(), ["alpha"]);
    assert!(
        document.malformed_rows().is_empty(),
        "the subsection's table carries its own header and delimiter, and both are frame"
    );
    let claims = slice_of(text, GUIDE_ID, &v1()).expect("slices");
    assert_eq!(
        verse_one_cites(&claims),
        vec![format!("\"alpha\"^^<{}>", v().dt_anchor)]
    );
    parses_whole(&claims);
}

/// The neighbouring valid case, and the half of §4 the containment
/// reading must not trade away: a table no concordance section **holds**
/// lifts nothing at all. Containment is what admits a row, so a table
/// before the concordance, a table in the section whose heading closed
/// it, and a table under a subsection of *that* section are all
/// structure — and none of them is a defect either.
#[test]
fn a_table_no_concordance_section_holds_lifts_nothing_and_is_no_defect() {
    let table = |path: &str, anchor: &str| {
        format!(
            "| Verses | Canon source | Anchors |\n|---|---|---|\n| 1 | `{path}` | `{anchor}` |\n\n"
        )
    };
    let text = format!(
        "# T\n\n1. One.\n\n## Tide tables\n\n{}## Concordance\n\n{}## Afterword\n\n{}### Later notes\n\n{}",
        table("atlas/before.ttl", "not-a-citation"),
        table("atlas/a.ttl", "alpha"),
        table("atlas/after.ttl", "nor-this-one"),
        table("atlas/deeper.ttl", "nor-this-one-either"),
    );
    let document = model(&text, &v1());
    assert_eq!(
        document.citations().len(),
        1,
        "only the row a concordance section holds"
    );
    assert_eq!(document.citations()[0].anchors(), ["alpha"]);
    assert!(
        document.malformed_rows().is_empty(),
        "a table elsewhere is structure, and structure is no defect"
    );
    let claims = slice_of(&text, GUIDE_ID, &v1()).expect("slices");
    assert_eq!(
        verse_one_cites(&claims),
        vec![format!("\"alpha\"^^<{}>", v().dt_anchor)],
        "the verse cites what the concordance said and nothing the other tables said"
    );
    parses_whole(&claims);
}

/// §4's cell-escape law: `\|` is a pipe in a cell and never a delimiter,
/// so the cell's value carries the `|` and the row's other cells are
/// read at the columns their author wrote them in.
///
/// Split on every `|` regardless, this row still states three cells, so
/// it still reads as a citation and still lifts onto verse 1 — carrying
/// the wreck of two cells cut in the wrong places, reported by nothing.
/// That is why the assertions are on the values and not on the count.
#[test]
fn an_escaped_pipe_is_a_cell_value_and_never_a_delimiter() {
    let text = "# T\n\n1. One.\n\n2. Two.\n\n## Concordance\n\n\
                | Verses | Canon source | Anchors |\n|---|---|---|\n\
                | 1 | `atlas/a\\|b.ttl` | `alpha` |\n\
                | 2 | `atlas/c.ttl` \\| `atlas/d.ttl` | `beta` (west \\| east) |\n";
    let document = model(text, &v1());
    assert!(
        document.malformed_rows().is_empty(),
        "both rows read as citations, cut at the columns their author wrote"
    );
    let rows = document.citations();
    assert_eq!(rows.len(), 2);

    assert_eq!(rows[0].verses(), (1, 1));
    assert_eq!(
        rows[0].sources(),
        ["atlas/a|b.ttl"],
        "the cell's value carries the literal pipe the author escaped"
    );
    assert_eq!(rows[0].anchors(), ["alpha"], "and the anchor is intact");

    assert_eq!(rows[1].verses(), (2, 2));
    assert_eq!(
        rows[1].sources(),
        ["atlas/c.ttl", "atlas/d.ttl"],
        "a pipe dividing two paths inside one cell keeps both of them in that cell"
    );
    assert_eq!(
        rows[1].anchors(),
        ["beta"],
        "prose carrying a pipe beside a backticked anchor lifts nothing, as prose"
    );

    // And the path travels into the graph with its pipe, on the citation
    // node of the row that wrote it.
    let claims = slice_of(text, GUIDE_ID, &v1()).expect("slices");
    let one = *units(&claims)
        .iter()
        .find(|u| integer(u, &v().verse) == Some(1))
        .expect("verse 1");
    let node = citation_nodes(one);
    assert_eq!(
        citation_objects(one, &node[0], &v().canon_source),
        vec![format!("\"atlas/a|b.ttl\"^^<{}>", v().dt_path)]
    );
    parses_whole(&claims);
}

/// The rest of the escape law, stated by the edges it has to answer:
/// `\\` is a literal backslash and the `|` after it still delimits; a `\`
/// before anything else is content and keeps its backslash; and a `\` at
/// the end of a row's line escapes nothing, so it becomes content of a
/// trailing cell rather than swallowing the row's closing delimiter.
#[test]
fn the_escape_law_answers_an_escaped_backslash_and_a_trailing_one() {
    let text = "# T\n\n1. One.\n\n2. Two.\n\n3. Three.\n\n## Concordance\n\n\
                | Verses | Canon source | Anchors |\n|---|---|---|\n\
                | 1 | `atlas\\\\a.ttl` | `alpha` |\n\
                | 2 | `atlas/b\\nc.ttl` | `beta` |\n\
                | 3 | `atlas/d.ttl` | `gamma` |\\\n";
    let document = model(text, &v1());
    assert!(
        document.malformed_rows().is_empty(),
        "every one of the three reads as a citation"
    );
    let rows = document.citations();
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0].sources(),
        ["atlas\\a.ttl"],
        "`\\\\` is one literal backslash, and the pipe after it still delimited"
    );
    assert_eq!(rows[0].anchors(), ["alpha"]);
    assert_eq!(
        rows[1].sources(),
        ["atlas/b\\nc.ttl"],
        "a backslash before anything else is content, backslash and all"
    );
    assert_eq!(rows[2].verses(), (3, 3));
    assert_eq!(
        rows[2].sources(),
        ["atlas/d.ttl"],
        "a trailing backslash escapes nothing and takes no cell with it"
    );
    assert_eq!(rows[2].anchors(), ["gamma"]);
    assert_eq!(
        rows[2].lifted(),
        [(3, 2)],
        "so the row still lifts onto the verse it names"
    );
    parses_whole(&slice_of(text, GUIDE_ID, &v1()).expect("slices"));
}

#[test]
fn repeated_ranges_are_charged_for_each_matching_verse_before_rendering() {
    use isotrip_markdown::{MarkdownError, SyntaxError, SyntaxLimits, analyze_syntax_with, syntax};
    let mut text = String::from("# T\n\n1. One.\n\n2. Two.\n\n## Concordance\n\n");
    text.push_str("| Verses | Canon source | Anchors |\n| --- | --- | --- |\n");
    let row = "| 1–2 | `atlas/a.ttl` | `first`, `second` |\n";
    text.push_str(&row.repeat(32));
    let scan = syntax(&text, SyntaxLimits::portable()).unwrap();
    let profile = v1();
    let (doc, _) = analyze_syntax_with(GUIDE_ID, &scan, &profile, None, &|| false).unwrap();
    assert_eq!(doc.citations().len(), 32);
    assert!(doc.citations().iter().all(|r| r.lifted().len() == 2));
    let result = analyze_syntax_with(GUIDE_ID, &scan, &profile, Some(128), &|| false);
    let Err(MarkdownError::Syntax(SyntaxError::Limit {
        resource: "quads",
        position,
        ..
    })) = result
    else {
        panic!("wide concordance exceeded the statement ceiling");
    };
    assert!(text[position.byte..].starts_with(row));
}

#[test]
fn a_long_anchor_charges_each_lift_for_its_rendering_and_preimage() {
    use isotrip_markdown::{MarkdownError, SyntaxError, SyntaxLimits, analyze_syntax_with, syntax};
    use std::fmt::Write as _;
    let mut text = String::from("# T\n\n");
    for verse in 1..=32 {
        writeln!(text, "{verse}. Verse.\n").unwrap();
    }
    text.push_str("## Concordance\n\n| Verses | Canon source | Anchors |\n| --- | --- | --- |\n");
    let anchor = "a".repeat(8192);
    writeln!(text, "| 1–32 | `atlas/a.ttl` | `{anchor}` |").unwrap();
    let scan = syntax(&text, SyntaxLimits::portable()).unwrap();
    let profile = v1();
    let (doc, _) = analyze_syntax_with(GUIDE_ID, &scan, &profile, None, &|| false).unwrap();
    assert_eq!(doc.citations()[0].lifted().len(), 32);
    for resource in ["work", "auxiliary bytes"] {
        let mut limits = SyntaxLimits::portable();
        let copies = 32 * anchor.len() * 4;
        if resource == "work" {
            limits.work = scan.work + copies as u64;
        } else {
            limits.auxiliary_bytes = scan.auxiliary_bytes + copies;
        }
        let bounded = syntax(&text, limits).unwrap();
        assert!(matches!(
            analyze_syntax_with(GUIDE_ID, &bounded, &profile, None, &|| false),
            Err(MarkdownError::Syntax(SyntaxError::Limit { resource: actual, .. })) if actual == resource
        ));
    }
}

#[test]
fn a_shared_predicate_counts_an_equal_offset_once() {
    use isotrip_markdown::{SyntaxLimits, analyze_syntax_with, render, syntax};
    let mut profile = v1();
    profile.vocabulary.scalar_start = profile.vocabulary.byte_start.clone();
    let scan = syntax("body", SyntaxLimits::portable()).unwrap();
    let (doc, _) = analyze_syntax_with(GUIDE_ID, &scan, &profile, None, &|| false).unwrap();
    let actual = render(&doc)
        .iter()
        .map(|claim| claim.turtle.lines().count())
        .sum();
    analyze_syntax_with(GUIDE_ID, &scan, &profile, Some(actual), &|| false).unwrap();
}
