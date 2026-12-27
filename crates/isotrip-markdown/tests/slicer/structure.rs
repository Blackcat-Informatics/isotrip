// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::common::{
    CANON_BASE, GUIDE, GUIDE_ID, TITLE, citation_nodes, citation_objects, citation_triples,
    integer, model, object, objects, pairs, plain_value, reified_terms, sections, slice, small,
    split_chains_before_a_heading, unescape, units, v1,
};
use crate::leading_indent::parses_whole;
use crate::support::{SLICE_BASE, v};
use isotrip_markdown::{Claim, ClaimKind, unit_iri};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn the_same_bytes_and_profile_slice_to_byte_identical_claims() {
    let a = slice(GUIDE, &v1());
    let b = slice(GUIDE, &v1());
    assert_eq!(a, b);
    assert_eq!(a[0].kind, ClaimKind::Document);
    assert_eq!(a[0].subject, GUIDE_ID);
}

#[test]
fn every_heading_and_movement_starts_a_section_with_its_level_ordinal_parent_and_span() {
    let claims = slice(GUIDE, &v1());
    let sections = sections(&claims);
    assert_eq!(
        sections.len(),
        8,
        "title, two movements, field notes, tide tables, concordance, and the concordance's two subsections"
    );
    let title = sections[0];
    assert_eq!(
        object(title, isotrip_markdown::RDF_TYPE).as_deref(),
        Some(&*format!("<{}>", v().section_class))
    );
    assert_eq!(integer(title, &v().level), Some(1));
    assert_eq!(integer(title, &v().ordinal), Some(0));
    assert_eq!(object(title, &v().parent), None);
    assert_eq!(title.span, Some((0, GUIDE.len() as u64)));
    assert_eq!(
        object(title, &v().heading).as_deref(),
        Some(&*format!("\"{TITLE}\"")),
        "the heading's words are the section's one plain literal"
    );
    // Two movement markers under one heading are siblings, not nested.
    for (i, movement) in sections[1..3].iter().enumerate() {
        assert_eq!(
            object(movement, isotrip_markdown::RDF_TYPE).as_deref(),
            Some(&*format!("<{}>", v().movement_class))
        );
        assert_eq!(integer(movement, &v().level), Some(2));
        assert_eq!(integer(movement, &v().ordinal), Some(i as u64 + 1));
        assert_eq!(
            object(movement, &v().parent).as_deref(),
            Some(&*format!("<{}>", title.subject))
        );
        let (start, end) = movement.span.expect("span");
        assert!(
            start == 0 || GUIDE.as_bytes()[start as usize - 1] == b'\n',
            "a section's span opens at its line's first byte, leading run and all"
        );
        assert!(
            GUIDE[start as usize..]
                .trim_start_matches(' ')
                .starts_with('\u{2042}'),
            "and the marker is read behind the leading run the law admits"
        );
        let next = sections[i + 2].span.expect("span").0;
        assert_eq!(end, next, "a movement ends where the next section begins");
    }
    let notes = sections[3];
    assert_eq!(
        object(notes, isotrip_markdown::RDF_TYPE).as_deref(),
        Some(&*format!("<{}>", v().section_class))
    );
    assert_eq!(integer(notes, &v().level), Some(2));
    assert_eq!(
        object(notes, &v().parent).as_deref(),
        Some(&*format!("<{}>", title.subject))
    );
    let tables = sections[4];
    assert_eq!(integer(tables, &v().level), Some(3));
    assert_eq!(integer(tables, &v().ordinal), Some(4));
    assert_eq!(
        object(tables, &v().parent).as_deref(),
        Some(&*format!("<{}>", notes.subject)),
        "a deeper heading nests under the one in force"
    );
    assert_eq!(
        notes.span.map(|s| s.1),
        sections[5].span.map(|s| s.0),
        "a heading ends where the next heading at its level begins"
    );
    let concordance = sections[5];
    assert_eq!(integer(concordance, &v().level), Some(2));
    assert_eq!(
        object(concordance, &v().heading).as_deref(),
        Some("\"Concordance\"")
    );
    assert_eq!(concordance.span.map(|s| s.1), Some(GUIDE.len() as u64));
    // The concordance's own subsections are deeper, so they nest under
    // the concordance rather than closing it — and the concordance's
    // span still holds every row of both.
    let beds = sections[6];
    let unnamed = sections[7];
    for subsection in [beds, unnamed] {
        assert_eq!(integer(subsection, &v().level), Some(3));
        assert_eq!(
            object(subsection, &v().parent).as_deref(),
            Some(&*format!("<{}>", concordance.subject))
        );
    }
    assert_eq!(
        beds.span.map(|s| s.1),
        unnamed.span.map(|s| s.0),
        "a subsection ends where its sibling at the same level begins"
    );
    assert_eq!(unnamed.span.map(|s| s.1), Some(GUIDE.len() as u64));
}

#[test]
fn every_numbered_verse_is_one_unit_carrying_its_number() {
    let claims = slice(GUIDE, &v1());
    let numbers: Vec<u64> = units(&claims)
        .iter()
        .filter_map(|u| integer(u, &v().verse))
        .collect();
    assert_eq!(numbers, (1..=8).collect::<Vec<_>>());
    let first = units(&claims)
        .into_iter()
        .find(|u| integer(u, &v().verse) == Some(1))
        .expect("verse 1");
    let text = unescape(&object(first, &v().text).expect("text"));
    assert!(text.starts_with("1. The outer reefs lie a half day north"));
    assert!(text.ends_with("the water draws off the shelf."));
}

#[test]
fn the_lineage_is_the_heading_stack_in_force_at_the_unit() {
    let claims = slice(GUIDE, &v1());
    let all = units(&claims);
    let headnote = all[0];
    assert_eq!(
        object(headnote, &v().lineage).as_deref(),
        Some(&*format!("\"{TITLE}\"^^<{}>", v().dt_lineage))
    );
    let verse_1 = all
        .iter()
        .find(|u| integer(u, &v().verse) == Some(1))
        .expect("verse 1");
    assert_eq!(
        object(verse_1, &v().lineage).as_deref(),
        Some(&*format!(
            "\"{TITLE} > the outer reefs\"^^<{}>",
            v().dt_lineage
        ))
    );
    assert_eq!(
        object(verse_1, &v().in_section).as_deref(),
        Some(&*format!("<{}>", sections(&claims)[1].subject))
    );
    let verse_6 = all
        .iter()
        .find(|u| integer(u, &v().verse) == Some(6))
        .expect("verse 6");
    assert_eq!(
        object(verse_6, &v().lineage).as_deref(),
        Some(&*format!(
            "\"{TITLE} > Field notes > Tide tables\"^^<{}>",
            v().dt_lineage
        ))
    );
    assert_eq!(
        object(verse_6, &v().in_section).as_deref(),
        Some(&*format!("<{}>", sections(&claims)[4].subject)),
        "the innermost heading in force, not its parent"
    );
}

#[test]
fn every_unit_literal_is_the_verbatim_span_and_the_only_plain_literal() {
    for profile in [&v1(), &small()] {
        let claims = slice(GUIDE, profile);
        for unit in units(&claims) {
            let (start, end) = unit.span.expect("span");
            let text = unescape(&object(unit, &v().text).expect("text"));
            assert_eq!(text, &GUIDE[start as usize..end as usize]);
            let plain = pairs(unit)
                .iter()
                .filter(|(_, o)| o.starts_with('"') && !o.contains("\"^^<"))
                .count();
            assert_eq!(plain, 1, "{}", unit.subject);
            assert_eq!(integer(unit, &v().byte_start), Some(start));
            assert_eq!(integer(unit, &v().byte_end), Some(end));
            assert_eq!(
                unit.subject,
                unit_iri(
                    &v(),
                    GUIDE_ID,
                    &profile.chunking_id(),
                    start,
                    end,
                    text.as_bytes()
                )
            );
        }
    }
}

#[test]
fn an_oversize_unit_splits_at_the_bound_on_a_boundary_and_continues_from_the_snapped_overlap() {
    let claims = slice(GUIDE, &small());
    let all = units(&claims);
    let by_subject: BTreeMap<&str, &Claim> = all.iter().map(|u| (u.subject.as_str(), *u)).collect();
    let mut continued = 0;
    let mut bound_inside_a_scalar = 0;
    for unit in &all {
        let (start, end) = unit.span.expect("span");
        let (start, end) = (start as usize, end as usize);
        assert!(GUIDE.is_char_boundary(start) && GUIDE.is_char_boundary(end));
        assert!(
            end - start <= small().max_bytes,
            "no piece is over the bound, line or no line: {}",
            unit.subject
        );
        let Some(prev) = object(unit, &v().continues) else {
            continue;
        };
        continued += 1;
        let prev = by_subject[prev.trim_start_matches('<').trim_end_matches('>')];
        let (p_start, p_end) = prev.span.expect("span");
        assert!(
            start > p_start as usize && start < p_end as usize,
            "overlaps the previous piece"
        );
        // The bound is a byte count, never a character: a four-byte
        // scalar sitting across it changes nothing about the cut.
        if !GUIDE.is_char_boundary(p_start as usize + small().max_bytes) {
            bound_inside_a_scalar += 1;
        }
        let candidate = p_end as usize - small().overlap;
        assert!(start <= candidate, "reaches back at least the overlap");
        assert_eq!(
            GUIDE.as_bytes()[start - 1],
            b'\n',
            "snapped to a line start"
        );
        assert!(
            !GUIDE.as_bytes()[start..candidate].contains(&b'\n'),
            "snapped to the nearest line start at or before the candidate"
        );
        assert_eq!(
            object(unit, &v().in_section),
            object(prev, &v().in_section),
            "never crosses a heading"
        );
        assert_eq!(object(unit, &v().verse), object(prev, &v().verse));
    }
    assert!(
        continued > 0,
        "the fixture has oversize units under the small bound"
    );
    assert!(
        bound_inside_a_scalar > 0,
        "the fixture puts a four-byte scalar across a cut bound"
    );

    // A unit that runs in pieces right up to a heading: each piece
    // carries the section and the verse of the piece before it, and the
    // heading opens the next section at the ordinal it would have held
    // had the unit never split.
    let mut before_a_heading = Vec::new();
    for (chain, heading) in split_chains_before_a_heading(&claims) {
        for piece in &chain {
            assert_eq!(
                object(piece, &v().in_section),
                object(chain[0], &v().in_section),
                "every piece sits in the section the unit opened in"
            );
            assert_eq!(object(piece, &v().verse), object(chain[0], &v().verse));
            assert_ne!(
                object(piece, &v().in_section).as_deref(),
                Some(&*format!("<{}>", heading.subject)),
                "no piece falls forward into the section the heading opens"
            );
        }
        before_a_heading.push((
            plain_value(heading, &v().heading).expect("a heading"),
            integer(heading, &v().ordinal).expect("an ordinal"),
            integer(heading, &v().level).expect("a level"),
            chain.len(),
        ));
    }
    assert_eq!(
        before_a_heading,
        vec![
            ("Field notes".to_owned(), 3_u64, 2_u64, 2_usize),
            // Four pieces, not three: the paragraph before this heading
            // carries the sheet's own four-space-indented margin line,
            // which is content rather than a heading and lengthens the
            // unit the split then cuts.
            ("Tide tables".to_owned(), 4, 3, 4),
            ("Concordance".to_owned(), 5, 2, 5),
            // The prose of the beds subsection runs just past the small
            // bound, so it is two pieces where the heading of the next
            // subsection closes it.
            ("Heads the chart leaves unnamed".to_owned(), 7, 3, 2),
        ],
        "a split leaves the sections of the document at the ordinals and levels they already held"
    );

    let whole = slice(GUIDE, &v1());
    assert!(
        units(&whole)
            .iter()
            .all(|u| object(u, &v().continues).is_none())
    );
}

#[test]
fn a_stretch_with_no_newline_cuts_at_a_scalar_boundary_and_never_inside_one() {
    let bytes = GUIDE.as_bytes();
    let mut cut_mid_line = 0;
    let mut pulled_back_off_a_four_byte_scalar = 0;
    for max_bytes in 48..=64 {
        let mut tight = v1();
        tight.max_bytes = max_bytes;
        tight.overlap = 0;
        let claims = slice(GUIDE, &tight);
        let all = units(&claims);
        let by_subject: BTreeMap<&str, &Claim> =
            all.iter().map(|u| (u.subject.as_str(), *u)).collect();
        for unit in &all {
            let (start, end) = unit.span.expect("span");
            let (start, end) = (start as usize, end as usize);
            assert!(GUIDE.is_char_boundary(start) && GUIDE.is_char_boundary(end));
            assert_eq!(
                unescape(&object(unit, &v().text).expect("text")),
                &GUIDE[start..end]
            );
            assert!(end - start <= max_bytes, "no piece is over the bound");
            let Some(prev) = object(unit, &v().continues) else {
                continue;
            };
            let prev = by_subject[prev.trim_start_matches('<').trim_end_matches('>')];
            let (p_start, p_end) = prev.span.expect("span");
            let (p_start, p_end) = (p_start as usize, p_end as usize);
            assert_eq!(
                start,
                if bytes[p_end] == b'\n' {
                    p_end + 1
                } else {
                    p_end
                },
                "with no overlap a piece resumes at the cut"
            );
            if bytes[start - 1] == b'\n' {
                continue;
            }
            cut_mid_line += 1;
            let bound = p_start + max_bytes;
            assert!(p_end <= bound, "the cut is at or before the bound");
            if !GUIDE.is_char_boundary(bound) {
                let scalar = GUIDE[p_end..].chars().next().expect("a scalar at the cut");
                assert!(
                    p_end + scalar.len_utf8() > bound,
                    "the cut is the boundary the bound fell inside"
                );
                if scalar.len_utf8() == 4 {
                    pulled_back_off_a_four_byte_scalar += 1;
                }
            }
        }
    }
    assert!(
        cut_mid_line > 0,
        "the fixture has lines longer than the tight bound"
    );
    assert!(
        pulled_back_off_a_four_byte_scalar > 0,
        "a four-byte scalar straddles a cut bound and the cut falls back off it"
    );
}

#[test]
fn multi_byte_text_keeps_its_boundaries_and_its_characters() {
    let text = "# T\u{ed}tulo\n\n\u{2042} *el camino*\n\n1. \u{201c}Quoted\u{201d} \u{2013} \u{4e2d} \u{1f41a} and \u{2042} inside.\n\n2. Tail\n";
    let claims = slice(text, &v1());
    let s = sections(&claims);
    assert_eq!(
        object(s[0], &v().heading).as_deref(),
        Some("\"T\u{ed}tulo\"")
    );
    assert_eq!(object(s[1], &v().heading).as_deref(), Some("\"el camino\""));
    let u = units(&claims);
    assert_eq!(
        unescape(&object(u[0], &v().text).expect("text")),
        "1. \u{201c}Quoted\u{201d} \u{2013} \u{4e2d} \u{1f41a} and \u{2042} inside."
    );
    let mut tiny = v1();
    tiny.max_bytes = 5;
    tiny.overlap = 0;
    for unit in units(&slice(text, &tiny)) {
        let (start, end) = unit.span.expect("span");
        assert!(text.is_char_boundary(start as usize) && text.is_char_boundary(end as usize));
        assert_eq!(
            unescape(&object(unit, &v().text).expect("text")),
            &text[start as usize..end as usize]
        );
    }
}

#[test]
fn a_concordance_table_lifts_into_citations_with_and_without_a_canon_base() {
    let claims = slice(GUIDE, &v1());
    let all = units(&claims);
    let verse = |n: u64| {
        *all.iter()
            .find(|u| integer(u, &v().verse) == Some(n))
            .expect("verse")
    };
    let anchor = |name: &str| format!("\"{name}\"^^<{}>", v().dt_anchor);
    let path = |name: &str| format!("\"{name}\"^^<{}>", v().dt_path);
    // Row `1–3` names two anchors and one source for each verse it covers.
    for n in [1, 2] {
        assert_eq!(
            objects(verse(n), &v().cites),
            vec![anchor("reef-shelf"), anchor("tide-line")]
        );
        assert!(
            object(verse(n), &v().canon_source).is_none(),
            "a source path annotates the row's citation node, never the unit"
        );
    }
    let one = citation_nodes(verse(1));
    assert_eq!(one.len(), 1, "one row lifted onto verse 1");
    assert_eq!(
        citation_objects(verse(1), &one[0], &v().canon_source),
        vec![path("atlas/outer-reefs.logic.ttl")]
    );
    // Verse 2 is covered by `1–3` and by the row that names a sheet and
    // no anchor: two rows, so two nodes, and only one of them reifies.
    let two = citation_nodes(verse(2));
    assert_eq!(two.len(), 2, "two rows lifted onto verse 2");
    let mut paths_of_two: Vec<String> = two
        .iter()
        .flat_map(|node| citation_objects(verse(2), node, &v().canon_source))
        .collect();
    paths_of_two.sort();
    assert_eq!(
        paths_of_two,
        vec![
            path("atlas/outer-reefs.logic.ttl"),
            path("atlas/unnamed-heads.logic.ttl")
        ],
        "the anchor-less row's source is in the graph beside the anchored row's"
    );
    // Verse 3 is covered by `1–3` and by `3–5`: it carries both rows.
    assert_eq!(
        objects(verse(3), &v().cites),
        vec![
            anchor("lagoon-floor"),
            anchor("reef-shelf"),
            anchor("salt-pan"),
            anchor("tide-line")
        ],
        "prose beside a backticked anchor lifts nothing"
    );
    assert_eq!(
        citation_nodes(verse(3)).len(),
        2,
        "two rows cover it, so it carries two citation nodes"
    );
    let mut paths_of_three: Vec<String> = citation_triples(verse(3))
        .iter()
        .filter(|(_, p, _)| *p == v().canon_source)
        .map(|(_, _, o)| o.clone())
        .collect();
    paths_of_three.sort();
    assert_eq!(
        paths_of_three,
        vec![
            path("atlas/inner-lagoon.logic.ttl"),
            path("atlas/outer-reefs.logic.ttl"),
            path("atlas/outer-reefs.logic.ttl")
        ],
        "each row keeps its own sources, so outer-reefs is stated once per row that named it"
    );
    // Row `7–9` runs past the last verse: the verses that exist lift, the
    // one that does not lifts nothing.
    for n in [7, 8] {
        assert_eq!(
            objects(verse(n), &v().cites),
            vec![anchor("neap-tide"), anchor("spring-tide")]
        );
    }
    assert!(
        all.iter().all(|u| integer(u, &v().verse) != Some(9)),
        "a row for an absent verse lifts nothing"
    );
    let prose = all.iter().find(|u| {
        unescape(&object(u, &v().text).expect("text"))
            == "Every anchor named below is a node of the atlas, not of this guide."
    });
    assert!(
        prose.is_some(),
        "the concordance prose is a paragraph unit; the table rows are not"
    );
    assert!(
        all.iter()
            .all(|u| !unescape(&object(u, &v().text).expect("text")).contains("| Verses |")),
        "no table row is a unit"
    );

    let mut based = v1();
    based.canon_base = Some(CANON_BASE.to_owned());
    let claims = slice(GUIDE, &based);
    let one = *units(&claims)
        .iter()
        .find(|u| integer(u, &v().verse) == Some(1))
        .expect("verse 1");
    assert_eq!(
        objects(one, &v().cites),
        vec![
            format!("<{CANON_BASE}reef-shelf>"),
            format!("<{CANON_BASE}tide-line>")
        ]
    );
}

/// The lexical form and the datatype IRI of a rendered typed literal.
pub(crate) fn typed_parts(term: &str) -> (String, String) {
    let (lexical, datatype) = term.split_once("\"^^<").expect("a typed literal");
    (
        unescape(&format!("{lexical}\"")),
        datatype.trim_end_matches('>').to_owned(),
    )
}

/// The `(subject, predicate, object)` a triple term states, read the
/// way an N-Triples consumer reads the line it sits in.
pub(crate) fn reified(term: &str) -> (String, String, String) {
    let inner = term
        .strip_prefix("<<( ")
        .and_then(|t| t.strip_suffix(" )>>"))
        .unwrap_or_else(|| panic!("an RDF 1.2 triple term: {term}"));
    let (subject, rest) = inner.split_once("> ").expect("a subject");
    let (predicate, object) = rest.split_once("> ").expect("a predicate");
    (
        subject.trim_start_matches('<').to_owned(),
        predicate.trim_start_matches('<').to_owned(),
        object.to_owned(),
    )
}

#[test]
fn every_line_of_a_claim_is_its_own_node_or_a_citation_of_it() {
    // A claim is read by two helpers — `pairs` for the node's own lines
    // and `citation_triples` for the rest — and this is what keeps a
    // line from falling between them and being asserted by neither.
    for profile in [&v1(), &small()] {
        for claim in slice(GUIDE, profile) {
            assert_eq!(
                pairs(&claim).len() + citation_triples(&claim).len(),
                claim.turtle.lines().count(),
                "{}",
                claim.subject
            );
            for (subject, _, _) in citation_triples(&claim) {
                assert_eq!(
                    claim.kind,
                    ClaimKind::Unit,
                    "only a unit carries a node that is not its own"
                );
                assert!(
                    subject.starts_with(&format!("{SLICE_BASE}citation:sha256:")),
                    "and that node is a citation of it: {subject}"
                );
            }
        }
    }
}

#[test]
fn a_reification_is_spelled_the_way_purrdf_core_spells_one() {
    // Not "resembles": the very line, from the kernel's own reifier
    // writer. It pins both halves of the spelling at once — the
    // `rdf:reifies` IRI, and the RDF 1.2 triple term `<<( s p o )>>`,
    // whose parentheses are what make it non-asserting.
    let claims = slice(GUIDE, &v1());
    let three = *units(&claims)
        .iter()
        .find(|u| integer(u, &v().verse) == Some(3))
        .expect("verse 3");
    let reifications: Vec<(String, String, String)> = citation_triples(three)
        .into_iter()
        .filter(|(_, p, _)| p == isotrip_markdown::RDF_REIFIES)
        .collect();
    assert_eq!(reifications.len(), 4, "two rows, two anchors each");
    for (citation, _, term) in reifications {
        let (_, _, anchor) = reified(&term);
        let (lexical, datatype) = typed_parts(&anchor);
        assert_eq!(datatype, v().dt_anchor);
        let expected = purrdf_core::emit_reifier(
            &purrdf_core::RdfReifier {
                reifier: purrdf_core::RdfTerm::Iri(citation),
                statement: purrdf_core::RdfTriple::new(
                    purrdf_core::RdfTerm::Iri(three.subject.clone()),
                    v().cites,
                    purrdf_core::RdfTerm::Literal(purrdf_core::RdfLiteral {
                        lexical_form: lexical,
                        datatype: Some(datatype),
                        language: None,
                        direction: None,
                    }),
                ),
                graph: None,
                location: None,
            },
            &[],
        );
        assert!(
            claims
                .iter()
                .any(|c| c.turtle.contains(expected.trim_end_matches('\n'))),
            "the kernel's own line: {expected}"
        );
        assert!(expected.contains(" <<( "), "the parenthesized triple term");
        assert!(expected.contains(" )>> ."), "and its close");
    }
}

#[test]
fn a_verse_two_rows_cover_keeps_each_rows_sources_paired_with_that_rows_anchors() {
    let claims = slice(GUIDE, &v1());
    let three = *units(&claims)
        .iter()
        .find(|u| integer(u, &v().verse) == Some(3))
        .expect("verse 3");

    // Exactly what an N-Triples consumer reconstructs: group the lines
    // by their citation node, read each reified triple term for the
    // anchor it states, and collect the paths that annotate the node.
    let mut rows: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    for (subject, predicate, object) in citation_triples(three) {
        let row = rows.entry(subject).or_default();
        if predicate == isotrip_markdown::RDF_REIFIES {
            let (unit, cites, anchor) = reified(&object);
            assert_eq!(
                unit, three.subject,
                "the reified subject is the unit itself"
            );
            assert_eq!(cites, v().cites);
            assert!(row.0.insert(anchor), "one reification per (row, anchor)");
        } else if predicate == isotrip_markdown::RDF_TYPE {
            assert_eq!(object, format!("<{}>", v().citation_class));
        } else if predicate == v().in_unit {
            assert_eq!(
                object,
                format!("<{}>", three.subject),
                "the node names the unit it is an edge of"
            );
        } else {
            assert_eq!(predicate, v().canon_source);
            assert!(row.1.insert(object), "one path per (row, source)");
        }
    }
    let anchor = |name: &str| format!("\"{name}\"^^<{}>", v().dt_anchor);
    let path = |name: &str| format!("\"{name}\"^^<{}>", v().dt_path);
    let reconstructed: BTreeSet<(Vec<String>, Vec<String>)> = rows
        .values()
        .map(|(anchors, paths)| {
            (
                anchors.iter().cloned().collect(),
                paths.iter().cloned().collect(),
            )
        })
        .collect();
    assert_eq!(
        reconstructed,
        BTreeSet::from([
            (
                vec![anchor("reef-shelf"), anchor("tide-line")],
                vec![path("atlas/outer-reefs.logic.ttl")],
            ),
            (
                vec![anchor("lagoon-floor"), anchor("salt-pan")],
                vec![
                    path("atlas/inner-lagoon.logic.ttl"),
                    path("atlas/outer-reefs.logic.ttl"),
                ],
            ),
        ]),
        "row 1\u{2013}3's anchors keep row 1\u{2013}3's source, and row 3\u{2013}5's keep both of its own"
    );

    // And this is what the flat form could not say: on the unit itself
    // the four anchors lie in one heap, with nothing to tell a reader
    // that `lagoon-floor` came in beside `atlas/inner-lagoon.logic.ttl`
    // and `reef-shelf` did not.
    assert_eq!(objects(three, &v().cites).len(), 4);
    assert!(object(three, &v().canon_source).is_none());
    parses_whole(&claims);
}

#[test]
fn a_citation_node_is_content_addressed_over_the_row_and_the_unit_it_lifted_onto() {
    let document = model(GUIDE, &v1());
    let claims = slice(GUIDE, &v1());
    let contract = v1().chunking_id();
    let line_of = |row: &isotrip_markdown::Citation| {
        let span = row.span();
        &GUIDE.as_bytes()[span.start as usize..span.end as usize]
    };
    let unit_claim = |verse: u64| {
        *units(&claims)
            .iter()
            .find(|u| integer(u, &v().verse) == Some(verse))
            .expect("the verse")
    };

    let mut seen = BTreeSet::new();
    for row in document.citations() {
        let span = row.span();
        for &(verse, unit) in row.lifted() {
            assert_eq!(document.unit(unit).expect("in range").verse(), Some(verse));
            let claim = unit_claim(verse);
            let minted = isotrip_markdown::citation_iri(
                &v(),
                GUIDE_ID,
                &contract,
                span.start,
                span.end,
                line_of(row),
                &claim.subject,
                &reified_terms(row, &v1(), &claim.subject),
            );
            assert!(
                citation_nodes(claim).contains(&minted),
                "a consumer holding the source re-derives the node: {minted}"
            );
            assert!(seen.insert(minted), "one node per (row, unit)");
        }
    }
    assert_eq!(
        seen.len(),
        12,
        "3 + 3 + 2 lifts, then 2 + 1 in the second table and 1 in the third"
    );

    // The pair is what is addressed, and both halves of it are load
    // bearing: one row over two verses is two nodes, and two rows over
    // one verse are two more.
    let (first, second) = (&document.citations()[0], &document.citations()[1]);
    let mint = |row: &isotrip_markdown::Citation, verse: u64| {
        let span = row.span();
        isotrip_markdown::citation_iri(
            &v(),
            GUIDE_ID,
            &contract,
            span.start,
            span.end,
            line_of(row),
            &unit_claim(verse).subject,
            &reified_terms(row, &v1(), &unit_claim(verse).subject),
        )
    };
    assert_ne!(mint(first, 1), mint(first, 2), "one row, two verses");
    assert_ne!(mint(first, 3), mint(second, 3), "two rows, one verse");
}
