// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::anchorless_rows::{MARKED, THREE, bounded, slice_of};
use crate::common::{
    CANON_BASE, GUIDE, GUIDE_GOLDEN, GUIDE_GOLDEN_CANON, GUIDE_ID, chains, integer, is_movement,
    model, object, objects, pairs, plain_value, rendered, sections, slice, span_of, typed_value,
    unescape, units, v1,
};
use crate::structure::typed_parts;
use crate::support::{SLICE_BASE, v};
use isotrip_markdown::{
    Claim, ClaimKind, MIN_MAX_BYTES, MarkdownError, Profile, SourceDocument, Span, Vocabulary,
    render, slice_markdown,
};
use purrdf_core::ContentDigest;
use purrdf_rdf::parse_dataset;
use std::collections::BTreeSet;

// --- the leading indent ----------------------------------------------------

/// The deepest leading run a marker is still read behind.
const LEADING_RUN: &str = "   ";

/// [`MARKED`] with every non-blank line opened by [`LEADING_RUN`]: the
/// heading, the paragraph, the verse, the concordance heading, and every
/// row of its table, each behind the deepest run the law admits.
fn indented_twin() -> String {
    let mut out = String::new();
    for line in MARKED.split_inclusive('\n') {
        if !line.trim().is_empty() {
            out.push_str(LEADING_RUN);
        }
        out.push_str(line);
    }
    out
}

#[test]
fn each_marker_the_law_names_is_read_behind_a_leading_run_of_spaces() {
    // A heading behind one space, and the verse under it: one section
    // and one verse, not two paragraphs under no title at all.
    let claims = slice_of(" # Title\n\n1. one\n", GUIDE_ID, &v1()).expect("slices");
    assert_eq!(sections(&claims).len(), 1);
    assert_eq!(
        typed_value(&claims[0], &v().title).as_deref(),
        Some("Title")
    );
    let u = units(&claims);
    assert_eq!(u.len(), 1, "the verse is the document's only unit");
    assert_eq!(integer(u[0], &v().verse), Some(1));

    // A heading behind the deepest run the law admits, with no trailing
    // newline to close it.
    let claims = slice_of("   # Title", GUIDE_ID, &v1()).expect("slices");
    let s = sections(&claims);
    assert_eq!(s.len(), 1);
    assert_eq!(plain_value(s[0], &v().heading).as_deref(), Some("Title"));
    assert_eq!(
        s[0].span,
        Some((0, 10)),
        "the heading span opens at the run's first byte and runs to the last"
    );

    // A verse behind two spaces: the run is no part of its number.
    let claims = slice_of("  1. one", GUIDE_ID, &v1()).expect("slices");
    let u = units(&claims);
    assert_eq!(u.len(), 1);
    assert_eq!(integer(u[0], &v().verse), Some(1));
    assert_eq!(
        unescape(&object(u[0], &v().text).expect("text")),
        "  1. one",
        "and the run is inside the verbatim literal all the same"
    );

    // A movement marker behind one space: a section, not a paragraph.
    let claims = slice_of(" \u{2042} *m*", GUIDE_ID, &v1()).expect("slices");
    let s = sections(&claims);
    assert_eq!(s.len(), 1);
    assert!(is_movement(s[0]));
    assert_eq!(plain_value(s[0], &v().heading).as_deref(), Some("m"));
    assert!(
        units(&claims).is_empty(),
        "a movement marker line is a section, never a unit"
    );
}

#[test]
fn nought_to_three_leading_spaces_open_a_marker_and_four_open_code() {
    for indent in 0..=3_usize {
        let run = " ".repeat(indent);
        let text = format!("{run}# T\n\n{run}\u{2042} *m*\n\n{run}1. one\n");
        let claims = slice_of(&text, GUIDE_ID, &v1()).expect("slices");
        let s = sections(&claims);
        assert_eq!(s.len(), 2, "{indent} spaces open a heading and a movement");
        assert_eq!(plain_value(s[0], &v().heading).as_deref(), Some("T"));
        assert!(is_movement(s[1]), "{indent} spaces");
        assert_eq!(plain_value(s[1], &v().heading).as_deref(), Some("m"));
        assert_eq!(
            integer(s[1], &v().level),
            Some(2),
            "a movement still sits one under the heading it is behind"
        );
        let u = units(&claims);
        assert_eq!(u.len(), 1, "{indent} spaces");
        assert_eq!(integer(u[0], &v().verse), Some(1), "{indent} spaces");
        assert_eq!(
            unescape(&object(u[0], &v().text).expect("text")),
            format!("{run}1. one"),
            "the run is in the literal, never in the number"
        );
    }

    // Four spaces opens indented code outside an active paragraph;
    // its lines carry no verse and open no section or ordinary unit.
    let deep = "    # T\n\n    \u{2042} *m*\n\n    1. one\n";
    let claims = slice_of(deep, GUIDE_ID, &v1()).expect("four spaces admits code");
    assert!(
        sections(&claims).is_empty(),
        "four spaces open neither a heading nor a movement"
    );
    assert_eq!(
        object(&claims[0], &v().title),
        None,
        "a document with no heading claims no title"
    );
    assert!(units(&claims).is_empty(), "code is structural cover");
}

#[test]
fn a_tab_in_the_leading_run_opens_no_marker_because_it_reaches_the_fourth_column() {
    // CommonMark expands a tab to the next four-column tab stop, so a
    // run of nought to three spaces followed by a tab reaches column
    // four exactly, opening indented code outside an active paragraph.
    for run in ["\t", " \t", "  \t", "   \t"] {
        let text = format!("{run}# T\n\n{run}\u{2042} *m*\n\n{run}1. one\n");
        let claims =
            slice_of(&text, GUIDE_ID, &v1()).expect("a leading tab is content, never a refusal");
        assert!(sections(&claims).is_empty(), "{run:?}");
        assert!(units(&claims).is_empty(), "{run:?} opens code");
    }
    // A tab *after* the marker is in no leading run at all, and it is
    // still the separator a heading and a verse are read by (§2.1).
    let claims = slice_of("   #\tT\n\n   1.\tone\n", GUIDE_ID, &v1()).expect("slices");
    assert_eq!(
        plain_value(sections(&claims)[0], &v().heading).as_deref(),
        Some("T")
    );
    assert_eq!(integer(units(&claims)[0], &v().verse), Some(1));
}

#[test]
fn an_indented_document_states_its_twins_structure_over_spans_shifted_by_the_leading_run() {
    let indented = indented_twin();
    let plain = slice(MARKED, &v1());
    let with_run = slice(&indented, &v1());
    assert_eq!(with_run.len(), plain.len());
    assert_eq!(sections(&plain).len(), 2);
    assert_eq!(sections(&with_run).len(), 2);
    assert_eq!(
        object(&with_run[0], &v().title),
        object(&plain[0], &v().title),
        "the first line is a heading behind its run, not a paragraph"
    );

    // The run moves an offset by itself once for every indented line
    // that opens at or before it, so a plain line start and a plain
    // line end move by different multiples of it — and both exactly.
    let shifted = |offset: u64| -> u64 {
        let runs = MARKED[..offset as usize]
            .split_inclusive('\n')
            .filter(|line| !line.trim().is_empty())
            .count();
        offset + (runs * LEADING_RUN.len()) as u64
    };

    // Minted over a shifted span, so a node IRI is expected to move;
    // everything the document says about itself is expected not to.
    let minted = [
        v().parent,
        v().in_section,
        v().continues,
        v().byte_start,
        v().byte_end,
        v().scalar_start,
        v().scalar_end,
        v().verbatim_start,
        v().verbatim_end,
    ];
    for (a, b) in plain.iter().zip(&with_run).skip(1) {
        assert_eq!(a.kind, b.kind);
        let (a_start, a_end) = a.span.expect("span");
        let (b_start, b_end) = b.span.expect("span");
        assert_eq!(
            (b_start, b_end),
            (shifted(a_start), shifted(a_end)),
            "every span moved by the runs before it and by nothing else"
        );
        if b.kind != ClaimKind::Structure {
            assert!(
                indented[b_start as usize..].starts_with(LEADING_RUN),
                "a span opens at its line's first byte, the run among them"
            );
        }
        let (a_pairs, b_pairs) = (pairs(a), pairs(b));
        assert_eq!(a_pairs.len(), b_pairs.len());
        for ((a_p, a_o), (b_p, b_o)) in a_pairs.iter().zip(&b_pairs) {
            assert_eq!(a_p, b_p);
            if minted.contains(a_p) {
                continue;
            }
            if *a_p == v().content_digest {
                // The run is inside the span, so it is inside the very
                // bytes the digest states — which is the whole reason
                // the literal keeps it. This is where the run parts
                // company with the byte order mark, which falls before
                // every span and enters no digest at all.
                let hex = typed_parts(b_o).0;
                assert_eq!(
                    ContentDigest::from_hex(&hex),
                    Some(ContentDigest::of(
                        &indented.as_bytes()[b_start as usize..b_end as usize]
                    ))
                );
                assert_ne!(a_o, b_o, "a run inside the span is a run inside the digest");
                continue;
            }
            if *a_p == v().verbatim {
                // A section's verbatim line keeps the run its line was
                // written with, and is its twin's line once it comes
                // off; a structure run between the lines carries no
                // run at all and is its twin's byte for byte.
                let (a_lex, a_dt) = typed_parts(a_o);
                let (b_lex, b_dt) = typed_parts(b_o);
                assert_eq!(a_dt, b_dt);
                if a.kind == ClaimKind::Section {
                    assert_eq!(b_lex, format!("{LEADING_RUN}{a_lex}"));
                } else {
                    // A structure run keeps the run of every non-blank
                    // line it carries — the table rows among them —
                    // and is its twin's once each comes off.
                    let stripped: String = b_lex
                        .split_inclusive('\n')
                        .map(|line| line.strip_prefix(LEADING_RUN).unwrap_or(line))
                        .collect();
                    assert_eq!(stripped, a_lex);
                }
                continue;
            }
            if *a_p == v().text {
                // A unit's literal is the verbatim bytes of its span,
                // so it keeps every run its lines were written with —
                // and is the plain twin's literal once they come off.
                let literal = unescape(b_o);
                assert_eq!(literal, indented[b_start as usize..b_end as usize]);
                assert!(literal.starts_with(LEADING_RUN));
                assert_eq!(
                    literal
                        .lines()
                        .map(|l| l.strip_prefix(LEADING_RUN).expect("an indented line"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    unescape(a_o),
                );
                continue;
            }
            assert_eq!(a_o, b_o, "{a_p}");
        }
    }

    // And what the run never entered: the heading it sits under, the
    // verse number, and the lift of a concordance table written behind
    // a run of its own.
    let cited = units(&with_run)
        .into_iter()
        .find(|u| integer(u, &v().verse) == Some(1))
        .expect("verse 1");
    assert_eq!(
        objects(cited, &v().cites),
        vec![format!("\"a-one\"^^<{}>", v().dt_anchor)],
        "an indented concordance still lifts"
    );
    assert_eq!(
        object(cited, &v().lineage).as_deref(),
        Some(&*format!("\"T\"^^<{}>", v().dt_lineage)),
        "and the run is no part of the heading the verse is under"
    );
}

#[test]
fn a_heading_whose_title_is_empty_after_the_leading_run_states_that_empty_title() {
    let source = "   #   \n\nbody\n";
    let claims = slice_of(source, GUIDE_ID, &v1()).expect("slices");
    let s = sections(&claims);
    assert_eq!(s.len(), 1);
    assert_eq!(
        plain_value(s[0], &v().heading).as_deref(),
        Some(""),
        "the run is no part of the title, and nothing else is left of it"
    );
    assert_eq!(
        typed_value(&claims[0], &v().title).as_deref(),
        Some(""),
        "an empty title is a title, not the absence of one"
    );
    assert_eq!(integer(s[0], &v().level), Some(1));
    assert_eq!(
        s[0].span,
        Some((0, source.len() as u64)),
        "the section runs to the end of the source"
    );
    assert_eq!(
        model(source, &v1()).sections()[0].heading_span(),
        Span::new(0, 7),
        "and the span its identity is minted over carries the run and the \
         trailing spaces alike"
    );
    assert_eq!(
        object(units(&claims)[0], &v().lineage).as_deref(),
        Some(&*format!("\"\"^^<{}>", v().dt_lineage))
    );
    // One space further in and the same line is indented code.
    let claims = slice_of("    #   \n\nbody\n", GUIDE_ID, &v1()).expect("slices");
    assert!(
        sections(&claims).is_empty(),
        "one space further in and the hashes open nothing"
    );
    assert_eq!(units(&claims).len(), 1);
    assert_eq!(
        unescape(&object(units(&claims)[0], &v().text).expect("text")),
        "body"
    );
}

#[test]
fn the_declared_profile_reproduces_its_goldens_byte_for_byte() {
    // The vocabulary, the name, and the constants are inside the identity;
    // the same profile reproduces every emitted claim, so nothing
    // downstream re-mints on a move of this crate.
    assert_eq!(rendered(&v1()), GUIDE_GOLDEN);
    let mut based = v1();
    based.canon_base = Some(CANON_BASE.to_owned());
    assert_eq!(rendered(&based), GUIDE_GOLDEN_CANON);
    assert_ne!(
        GUIDE_GOLDEN, GUIDE_GOLDEN_CANON,
        "a declared canon base moves every anchor into an IRI"
    );
}

#[test]
fn a_vocabulary_that_is_not_under_one_base_is_its_own_profile() {
    let mut explicit = v1();
    explicit.vocabulary.text = "https://example.org/other/body".to_owned();
    assert_ne!(explicit.contract_id().to_hex(), v1().contract_id().to_hex());
    let stage = String::from_utf8(explicit.emission_bytes()).expect("utf8");
    assert!(stage.contains("vocabulary explicit\n"));
    assert!(stage.contains("  text https://example.org/other/body\n"));
    let claims = slice(GUIDE, &explicit);
    let unit = units(&claims)[0];
    assert!(object(unit, "https://example.org/other/body").is_some());
    assert!(object(unit, &v().text).is_none());
    let mut broken = v1();
    broken.vocabulary.cites = String::new();
    assert!(matches!(
        slice_markdown(
            &SourceDocument {
                id: GUIDE_ID,
                bytes: b"# x\n",
            },
            &broken
        ),
        Err(MarkdownError::InvalidVocabulary { field: "cites", .. })
    ));
}

/// The compact vocabulary line states the **term set** and not only the
/// base, because a base names a namespace and not a set of terms: the
/// local names are the crate's, and a producer deriving other ones under
/// the same base emits a different graph.
///
/// So the emission preimage writes them out, and the dual-role spelling
/// this crate used to derive — one IRI as a section's `heading`
/// predicate and as the datatype of that literal — is a different law
/// with a different contract id. It is the same *cut*, though: not one
/// unit boundary moved, so the chunking id stands still and every unit
/// keeps its identity, which is the whole point of the two ids.
#[test]
fn the_term_set_is_inside_the_contract_id_and_the_dual_role_spelling_is_another_law() {
    let stage = String::from_utf8(v1().emission_bytes()).expect("utf8");
    assert!(stage.contains(&format!("vocabulary {SLICE_BASE}\n")));
    let terms = stage
        .lines()
        .find(|line| line.starts_with("terms "))
        .expect("the law names the terms it derives");
    let named: BTreeSet<&str> = terms
        .strip_prefix("terms ")
        .expect("the keyword")
        .split(' ')
        .collect();
    for local in [
        "Document",
        "Unit",
        "Structure",
        "heading",
        "headingText",
        "lineage",
        "lineagePath",
        "canonSource",
        "path",
        "verbatim",
        "verbatimStart",
        "verbatimEnd",
        "verbatimText",
    ] {
        assert!(named.contains(local), "{local} is named in the law");
    }
    assert_eq!(named.len(), 40, "every derived term is named once");

    let mut dual = v1();
    dual.vocabulary.dt_heading.clone_from(&v().heading);
    dual.vocabulary.dt_lineage.clone_from(&v().lineage);
    assert_ne!(
        dual.contract_id().to_hex(),
        v1().contract_id().to_hex(),
        "a term that moved is a law that moved"
    );
    assert_eq!(
        dual.chunking_id().to_hex(),
        v1().chunking_id().to_hex(),
        "and a term moves no boundary"
    );
    let subjects = |profile: &Profile| -> Vec<String> {
        slice(GUIDE, profile)
            .iter()
            .map(|c| c.subject.clone())
            .collect()
    };
    assert_eq!(
        subjects(&dual),
        subjects(&v1()),
        "so every node of the document keeps its identity"
    );
}

/// A whole small document whose one concordance row names `anchor` for
/// verse 1: the smallest thing that exercises the anchor lift.
pub(crate) fn cited(anchor: &str) -> String {
    format!(
        "# T\n\nA headnote.\n\n1. One line.\n\n## Concordance\n\n\
         | Verses | Canon source | Anchors |\n| --- | --- | --- |\n\
         | 1 | `atlas/x.logic.ttl` | `{anchor}` |\n"
    )
}

/// The declared profile with a canon base, so anchors lift into IRIs.
pub(crate) fn under_canon(base: &str) -> Profile {
    let mut profile = v1();
    profile.canon_base = Some(base.to_owned());
    profile
}

/// The `cites` objects of verse 1 of a sliced small document.
pub(crate) fn verse_one_cites(claims: &[Claim]) -> Vec<String> {
    let one = *units(claims)
        .iter()
        .find(|u| integer(u, &v().verse) == Some(1))
        .expect("verse 1");
    objects(one, &v().cites)
}

/// Every claim of a slice parses as Turtle: the lift is not merely
/// accepted, it is readable.
pub(crate) fn parses_whole(claims: &[Claim]) {
    for claim in claims {
        parse_dataset(claim.turtle.as_bytes(), "text/turtle", None)
            .unwrap_or_else(|e| panic!("{}: {e:?}", claim.subject));
    }
}

#[test]
fn an_anchor_that_mints_no_iri_refuses_under_a_canon_base_and_names_the_row_that_wrote_it() {
    for anchor in ["two words", "a>b"] {
        assert_eq!(
            slice_of(&cited(anchor), GUIDE_ID, &under_canon(CANON_BASE)),
            Err(MarkdownError::InvalidAnchor {
                anchor: anchor.to_owned(),
                verses: (1, 1),
            }),
            "the concatenation is not an IRI, and the row is named so it can be found"
        );
    }
    // The neighbouring anchor is ordinary, and it lifts.
    let claims = slice_of(&cited("a-one"), GUIDE_ID, &under_canon(CANON_BASE)).expect("slices");
    assert_eq!(
        verse_one_cites(&claims),
        vec![format!("<{CANON_BASE}a-one>")]
    );
    parses_whole(&claims);
}

#[test]
fn the_same_refused_anchors_are_lawful_typed_literals_when_no_canon_base_is_declared() {
    // Nothing is minted, so nothing is refused: the refusal is scoped to
    // IRI minting and says nothing about an anchor's bytes.
    for anchor in ["two words", "a>b", "../x", ".elsewhere.example/x"] {
        let claims = slice_of(&cited(anchor), GUIDE_ID, &v1()).expect("slices");
        assert_eq!(
            verse_one_cites(&claims),
            vec![format!("\"{anchor}\"^^<{}>", v().dt_anchor)]
        );
        parses_whole(&claims);
    }
}

/// The law a projection applies is the law the document was admitted
/// under, and a document admitted with no canon base mints nothing —
/// however hostile the anchor, and whatever base some other profile
/// declares. Nothing is minted under the profile that admitted this
/// document, so nothing was refused of it, and nothing may appear as an
/// IRI now.
#[test]
fn a_document_admitted_with_no_canon_base_renders_its_anchors_as_literals_and_mints_no_iri() {
    let traversal = "../../etc/passwd";
    let text = cited(traversal);
    // The base-declaring profile refuses this document outright: the
    // anchor climbs out of the base it would be minted under, which is
    // the containment law of the anchor lift.
    assert_eq!(
        slice_of(&text, GUIDE_ID, &under_canon(CANON_PATH_BASE)),
        Err(MarkdownError::InvalidAnchor {
            anchor: traversal.to_owned(),
            verses: (1, 1),
        }),
        "a base is declared, so the anchor is walked, and this one is outside it"
    );

    // Admitted under the profile that mints nothing, the document
    // projects exactly the anchors it was admitted with.
    let document = model(&text, &v1());
    let claims = render(&document);
    assert_eq!(
        verse_one_cites(&claims),
        vec![format!("\"{traversal}\"^^<{}>", v().dt_anchor)],
        "no canon base, no minting: the anchor stays the literal it was admitted as"
    );
    for base in [CANON_BASE, CANON_PATH_BASE] {
        let minted = format!("{base}{traversal}");
        assert!(
            claims.iter().all(|claim| !claim.turtle.contains(&minted)),
            "an IRI no profile admitted this document under is written nowhere, \
             asserted or reified"
        );
    }
    assert_eq!(claims, slice(&text, &v1()), "one law, two doors");
    parses_whole(&claims);
}

/// `render` takes the document alone. Its signature carries no second
/// profile, so the law of a projection is the law the document carries
/// and there is no argument through which another could be handed in.
#[test]
fn render_takes_the_document_alone_and_applies_the_law_the_document_carries() {
    let text = cited("a-one");
    let plain = model(&text, &v1());
    let based = model(&text, &under_canon(CANON_BASE));
    assert_eq!(
        plain.profile(),
        &v1(),
        "the document keeps what admitted it"
    );
    assert_eq!(based.profile(), &under_canon(CANON_BASE));
    // One call shape, two documents, two laws: the projection follows
    // the document it is handed, and it is handed nothing else.
    assert_eq!(
        verse_one_cites(&render(&plain)),
        vec![format!("\"a-one\"^^<{}>", v().dt_anchor)]
    );
    assert_eq!(
        verse_one_cites(&render(&based)),
        vec![format!("<{CANON_BASE}a-one>")]
    );
}

/// The neighbouring case the law must keep admitting: a document
/// analyzed *with* a canon base lifts every lawful anchor into the IRI
/// it was checked as, and analyze-then-render is slice-whole.
#[test]
fn a_document_admitted_under_a_canon_base_lifts_its_lawful_anchors_identically() {
    for anchor in ["a-one", "\u{4e2d}\u{6587}"] {
        let text = cited(anchor);
        let claims = render(&model(&text, &under_canon(CANON_BASE)));
        assert_eq!(
            verse_one_cites(&claims),
            vec![format!("<{CANON_BASE}{anchor}>")]
        );
        assert_eq!(
            claims,
            slice_of(&text, GUIDE_ID, &under_canon(CANON_BASE)).expect("slices"),
            "one law, two doors"
        );
        parses_whole(&claims);
    }
}

#[test]
fn a_cjk_anchor_lifts_under_a_canon_base_because_the_law_is_iri_lawfulness_not_ascii() {
    // RFC-3987 `ucschar` is inside an IRI, so `中文` needs no escaping
    // and no permission: it mints, and it mints verbatim.
    let anchor = "\u{4e2d}\u{6587}";
    for base in [CANON_BASE, CANON_PATH_BASE] {
        let claims = slice_of(&cited(anchor), GUIDE_ID, &under_canon(base)).expect("slices");
        assert_eq!(
            verse_one_cites(&claims),
            vec![format!("<{base}{anchor}>")],
            "an IRI is not an ASCII URI"
        );
        parses_whole(&claims);
    }
}

/// A path-shaped canon base, beside the fragment-shaped one the goldens
/// are minted under: the two shapes containment has to answer for.
pub(crate) const CANON_PATH_BASE: &str = "https://example.org/canon/";

#[test]
fn an_anchor_that_climbs_out_of_a_path_canon_base_refuses_and_a_plain_one_lifts() {
    assert_eq!(
        slice_of(&cited("../x"), GUIDE_ID, &under_canon(CANON_PATH_BASE)),
        Err(MarkdownError::InvalidAnchor {
            anchor: "../x".to_owned(),
            verses: (1, 1),
        }),
        "the minted IRI resolves outside the canon the caller declared"
    );
    // The same traversal under a FRAGMENT base climbs out of nothing: it
    // is a fragment, and it stays under the base. Refusing it there
    // would be an over-refusal.
    let claims = slice_of(&cited("../x"), GUIDE_ID, &under_canon(CANON_BASE)).expect("slices");
    assert_eq!(
        verse_one_cites(&claims),
        vec![format!("<{CANON_BASE}../x>")]
    );
    parses_whole(&claims);
    // And a plain anchor under the path base lifts as it reads.
    let claims =
        slice_of(&cited("a-one"), GUIDE_ID, &under_canon(CANON_PATH_BASE)).expect("slices");
    assert_eq!(
        verse_one_cites(&claims),
        vec![format!("<{CANON_PATH_BASE}a-one>")]
    );
    parses_whole(&claims);
}

#[test]
fn an_anchor_that_extends_the_bases_host_into_another_authority_refuses() {
    // Every character here is lawful in an IRI; only containment sees it.
    let host_base = "https://example.org";
    assert_eq!(
        slice_of(
            &cited(".elsewhere.example/x"),
            GUIDE_ID,
            &under_canon(host_base)
        ),
        Err(MarkdownError::InvalidAnchor {
            anchor: ".elsewhere.example/x".to_owned(),
            verses: (1, 1),
        }),
        "the concatenation lands on example.org.elsewhere.example"
    );
    // Under the same base an anchor that stays a path lifts.
    let claims = slice_of(&cited("/x"), GUIDE_ID, &under_canon(host_base)).expect("slices");
    assert_eq!(verse_one_cites(&claims), vec![format!("<{host_base}/x>")]);
    parses_whole(&claims);
}

#[test]
fn a_relative_canon_base_refuses_as_relative_and_an_absolute_one_lifts() {
    for base in ["canon#", "canon/", "#anchors"] {
        assert_eq!(
            slice_of(&cited("a-one"), GUIDE_ID, &under_canon(base)),
            Err(MarkdownError::InvalidCanonBase {
                base: base.to_owned()
            }),
            "the base is an IRI reference and carries no scheme, so nothing minted under it could"
        );
    }
    for base in [CANON_BASE, CANON_PATH_BASE] {
        let claims = slice_of(&cited("a-one"), GUIDE_ID, &under_canon(base)).expect("slices");
        assert_eq!(verse_one_cites(&claims), vec![format!("<{base}a-one>")]);
    }
}

#[test]
fn a_canon_base_that_is_no_iri_at_all_refuses_with_the_laws_own_finding() {
    // The empty base is here rather than beside the relative ones: it
    // is not a scheme-less IRI reference, it is no IRI reference.
    for (base, code) in [("", "iri-empty"), ("not an iri >", "iri-disallowed-char")]
        .into_iter()
        .chain(MALFORMED_IRIS)
    {
        let refusal =
            slice_of(&cited("a-one"), GUIDE_ID, &under_canon(base)).expect_err("no IRI, no base");
        match &refusal {
            MarkdownError::MalformedCanonBase { base: named, cause } => {
                assert_eq!(named, base);
                assert_eq!(cause.diagnostic_code(), code, "each defect keeps its own");
                let rendered = refusal.to_string();
                assert!(rendered.starts_with(&format!("canon base {base:?}")));
                assert!(rendered.ends_with(&cause.to_string()));
            }
            other => panic!("{base:?} is no IRI at all, and the refusal must say so: {other:?}"),
        }
    }
    // A base one character away from the truncated percent-encoding —
    // the triplet completed — is lawful and lifts.
    let base = "https://example.org/canon%2F";
    let claims = slice_of(&cited("a-one"), GUIDE_ID, &under_canon(base)).expect("slices");
    assert_eq!(verse_one_cites(&claims), vec![format!("<{base}a-one>")]);
    parses_whole(&claims);
}

#[test]
fn a_relative_vocabulary_refuses_and_the_absolute_one_slices() {
    // `under("Document")` derives `DocumentDocument`, `DocumentcitesX`,
    // and a node base of `Document`: writable, and every one of them
    // relative, so the kernel would refuse the lot at intern time.
    assert!(matches!(
        Vocabulary::under("Document"),
        Err(MarkdownError::InvalidVocabulary { .. })
    ));
    let mut broken = v1();
    broken.vocabulary.cites = "cites".to_owned();
    assert_eq!(
        slice_of(THREE, GUIDE_ID, &broken),
        Err(MarkdownError::InvalidVocabulary {
            field: "cites",
            iri: "cites".to_owned(),
        })
    );
    // The declared vocabulary is absolute example.org, and it slices.
    Vocabulary::under(SLICE_BASE).expect("an absolute base derives a vocabulary");
    assert_eq!(
        units(&slice_of(THREE, GUIDE_ID, &v1()).expect("slices")).len(),
        3
    );
}

/// Strings that are no IRI reference at all, each with the diagnostic
/// code the workspace IRI law states about it.
///
/// Every one of them is writable between `<` and `>`, so it reaches the
/// law rather than being stopped by the character rule in front of it,
/// and every one of them names a different defect. That is what the
/// seams have to keep apart: the code is the law's own, and a seam that
/// answered "has no scheme" would be stating something false about four
/// of these five, each of which plainly carries one.
const MALFORMED_IRIS: [(&str, &str); 5] = [
    // A percent-encoding the end of the string cuts off.
    ("https://example.org/%", "iri-bad-percent-encoding"),
    // An IP-literal that never closes its bracket.
    ("http://[not-an-ipv6", "iri-bad-authority"),
    // `~` is no scheme character, so the scheme is read, and refused.
    ("ht~tp://example.org/", "iri-bad-scheme"),
    // A scheme may not begin with a digit, so the law reads no scheme
    // here at all and refuses the `:` where it stands — a relative
    // reference's first segment may not carry one.
    ("1http://example.org/", "iri-disallowed-char"),
    // U+007F, which the IRI grammar admits in no component.
    ("https://example.org/a\u{7f}b", "iri-disallowed-char"),
];

#[test]
fn a_malformed_source_id_refuses_as_malformed_and_never_as_relative() {
    let mut codes = BTreeSet::new();
    for (id, code) in MALFORMED_IRIS {
        let refusal = slice_of(THREE, id, &v1()).expect_err("no IRI, no document");
        match &refusal {
            MarkdownError::MalformedSourceId { id: named, cause } => {
                assert_eq!(named, id);
                assert_eq!(cause.diagnostic_code(), code);
                codes.insert(cause.diagnostic_code());
                // The message names the seam and carries the law's
                // finding whole, rather than wording it again.
                let rendered = refusal.to_string();
                assert!(rendered.starts_with(&format!("source id {id:?}")));
                assert!(rendered.ends_with(&cause.to_string()));
                assert!(
                    !rendered.contains("no scheme"),
                    "{rendered:?} states a defect the id does not have"
                );
            }
            other => panic!("{id:?} is no IRI at all, and the refusal must say so: {other:?}"),
        }
    }
    assert_eq!(
        codes.len(),
        4,
        "four defects, four findings, and not one of them a missing scheme"
    );
    // The neighbouring refusal, unmoved: an id the law reads whole and
    // finds scheme-less is relative, and says so.
    assert_eq!(
        slice_of(THREE, "not-absolute", &v1()),
        Err(MarkdownError::RelativeSourceId {
            id: "not-absolute".to_owned()
        })
    );
    // The valid neighbour: one character from the truncated one, and it
    // slices.
    let id = "https://example.org/doc";
    let claims = slice_of(THREE, id, &v1()).expect("slices");
    assert_eq!(claims[0].subject, id);
    assert_eq!(units(&claims).len(), 3);
}

#[test]
fn a_malformed_vocabulary_iri_refuses_as_malformed_and_names_the_field() {
    for (iri, code) in MALFORMED_IRIS {
        let mut broken = v1();
        broken.vocabulary.cites = iri.to_owned();
        let refusal = slice_of(THREE, GUIDE_ID, &broken).expect_err("no IRI, no term");
        match &refusal {
            MarkdownError::MalformedVocabulary {
                field,
                iri: named,
                cause,
            } => {
                assert_eq!(*field, "cites");
                assert_eq!(named, iri);
                assert_eq!(cause.diagnostic_code(), code);
                let rendered = refusal.to_string();
                assert!(rendered.starts_with("vocabulary field cites"));
                assert!(rendered.ends_with(&cause.to_string()));
            }
            other => panic!("{iri:?} states no term, and the refusal must say so: {other:?}"),
        }
        // The same law asked directly answers the same way.
        assert!(matches!(
            broken.vocabulary.validate(),
            Err(MarkdownError::MalformedVocabulary { field: "cites", .. })
        ));
    }
    // The neighbouring refusals are unmoved: an empty field and a
    // scheme-less one are still the relative refusal.
    for iri in ["", "cites"] {
        let mut relative = v1();
        relative.vocabulary.cites = iri.to_owned();
        assert_eq!(
            slice_of(THREE, GUIDE_ID, &relative),
            Err(MarkdownError::InvalidVocabulary {
                field: "cites",
                iri: iri.to_owned(),
            })
        );
    }
    // And the declared vocabulary still slices.
    assert_eq!(
        units(&slice_of(THREE, GUIDE_ID, &v1()).expect("slices")).len(),
        3
    );
}

#[test]
fn a_relative_source_id_refuses_and_an_absolute_one_slices() {
    for id in ["not-absolute", "doc/field-guide", "#fragment"] {
        assert_eq!(
            slice_of(THREE, id, &v1()),
            Err(MarkdownError::RelativeSourceId { id: id.to_owned() }),
            "a scheme-less id names a document only relative to whatever holds the claims"
        );
    }
    let claims = slice_of(THREE, GUIDE_ID, &v1()).expect("slices");
    assert_eq!(claims[0].subject, GUIDE_ID);
    assert_eq!(units(&claims).len(), 3);
}

/// Documents of two-, three-, and four-byte scalars, with lines both
/// under and far over a bound of four or five bytes: the shapes the
/// split law has to answer for at the narrowest bound a profile may
/// declare, where a single scalar can fill a whole piece.
const NARROW: [&str; 3] = [
    "# H\n\n\u{e9}\u{2013}\u{1f41a}\u{e9}\u{e9}\u{2013}\u{1f41a}abc\n\u{1f41a}\u{1f41a}\n\u{e9}\n",
    "# H\n\nab\ncd\nef\ngh\nij\n",
    "# H\n\n\u{e9}\u{e9}\n\u{2013}\u{2013}\n\u{1f41a}\u{1f41a}\nabcdefghij\n",
];

#[test]
#[expect(
    clippy::single_match_else,
    reason = "both outcomes of the cut carry their own assertions"
)]
fn at_the_narrowest_bounds_every_piece_stays_inside_the_bound_and_the_pieces_cover_their_unit() {
    // The sweep completing at all is half the claim: at these bounds a
    // cut past the bound would index into the middle of a scalar.
    let mut newline_cuts = 0;
    let mut scalar_cuts = 0;
    let mut bound_inside_a_scalar = 0;
    let mut one_scalar_filled_the_bound = 0;
    let mut reached_back = 0;
    let mut snapped_to_a_line_start = 0;
    let mut snapped_to_a_scalar_boundary = 0;
    let mut cut_newlines_stepped_over = 0;
    for text in NARROW {
        let bytes = text.as_bytes();
        // The same units under a bound nothing reaches: the units the
        // pieces have to add back up to.
        let whole: Vec<(usize, usize)> = units(&slice(text, &v1()))
            .iter()
            .map(|u| span_of(u))
            .collect();
        assert!(!whole.is_empty(), "the document has units to split");
        for max_bytes in [MIN_MAX_BYTES, MIN_MAX_BYTES + 1] {
            for overlap in 0..max_bytes {
                let claims = slice(text, &bounded(max_bytes, overlap));
                let chains = chains(&claims);
                assert_eq!(
                    chains.len(),
                    whole.len(),
                    "a split makes pieces of a unit, never another unit"
                );
                for (chain, &(unit_start, unit_end)) in chains.iter().zip(&whole) {
                    assert_eq!(
                        span_of(chain[0]).0,
                        unit_start,
                        "the first piece opens the unit"
                    );
                    assert_eq!(
                        span_of(chain[chain.len() - 1]).1,
                        unit_end,
                        "the last piece closes it"
                    );
                    let mut covered = unit_start;
                    let mut previous: Option<(usize, usize)> = None;
                    for (at, piece) in chain.iter().enumerate() {
                        let (start, end) = span_of(piece);
                        assert!(end > start, "a piece is never empty");
                        assert!(
                            text.is_char_boundary(start) && text.is_char_boundary(end),
                            "a piece never begins or ends inside a scalar"
                        );
                        assert!(
                            end - start <= max_bytes,
                            "no piece is over the bound, line or no line"
                        );
                        assert!(
                            start >= unit_start && end <= unit_end,
                            "a piece stays inside its unit"
                        );
                        assert_eq!(
                            unescape(&object(piece, &v().text).expect("text")),
                            &text[start..end]
                        );
                        if start > covered {
                            assert_eq!(
                                start,
                                covered + 1,
                                "a split steps over nothing but the newline it cut at"
                            );
                            assert_eq!(bytes[covered], b'\n');
                            cut_newlines_stepped_over += 1;
                        }
                        covered = covered.max(end);
                        if let Some((p_start, p_end)) = previous {
                            assert!(start > p_start, "every piece starts after the one before");
                            let resume = if bytes[p_end] == b'\n' {
                                p_end + 1
                            } else {
                                p_end
                            };
                            assert!(start <= resume, "a continuation never skips forward");
                            if start < resume {
                                reached_back += 1;
                                let candidate = p_end - overlap;
                                assert!(
                                    start <= candidate,
                                    "a continuation reaches back at least the overlap"
                                );
                                assert!(start > p_start, "and never past the piece it continues");
                                if bytes[p_start..candidate].contains(&b'\n') {
                                    snapped_to_a_line_start += 1;
                                    assert_eq!(bytes[start - 1], b'\n', "snapped to a line start");
                                    assert!(
                                        !bytes[start..candidate].contains(&b'\n'),
                                        "the nearest line start at or before the candidate"
                                    );
                                } else {
                                    snapped_to_a_scalar_boundary += 1;
                                    assert_eq!(
                                        start,
                                        text.floor_char_boundary(candidate),
                                        "with no line start to reach, the scalar boundary at or \
                                         before the candidate"
                                    );
                                }
                            }
                        }
                        previous = Some((start, end));
                        if at + 1 == chain.len() {
                            continue;
                        }
                        // Everything below is the law of a cut, so it is
                        // asked only of a piece that was cut.
                        let bound = start + max_bytes;
                        assert!(end <= bound, "a cut is never past the bound");
                        assert!(
                            bound < unit_end,
                            "a unit is only cut where it runs past the bound"
                        );
                        match bytes[start + 1..=bound].iter().rposition(|b| *b == b'\n') {
                            Some(i) => {
                                newline_cuts += 1;
                                assert_eq!(
                                    end,
                                    start + 1 + i,
                                    "the last newline at or before the bound is preferred"
                                );
                                assert_eq!(
                                    bytes[end], b'\n',
                                    "the cut lands on that newline and the piece stops short of it"
                                );
                            }
                            None => {
                                scalar_cuts += 1;
                                assert_eq!(
                                    end,
                                    text.floor_char_boundary(bound),
                                    "with no newline the cut is the last scalar boundary at or \
                                     before the bound"
                                );
                                if !text.is_char_boundary(bound) {
                                    bound_inside_a_scalar += 1;
                                }
                                let opening =
                                    text[start..].chars().next().expect("a scalar").len_utf8();
                                if end == start + opening {
                                    one_scalar_filled_the_bound += 1;
                                }
                            }
                        }
                    }
                    assert_eq!(covered, unit_end, "the pieces cover the whole unit");
                }
            }
        }
    }
    assert!(newline_cuts > 0, "a line ends inside the bound somewhere");
    assert!(
        scalar_cuts > 0,
        "and somewhere a stretch carries no newline"
    );
    assert!(
        bound_inside_a_scalar > 0,
        "a scalar straddles the bound and the cut falls back off it"
    );
    assert!(
        one_scalar_filled_the_bound > 0,
        "one scalar fills a whole piece, which is why the bound cannot go under four"
    );
    assert!(reached_back > 0, "an overlap is reachable somewhere");
    assert!(
        snapped_to_a_line_start > 0 && snapped_to_a_scalar_boundary > 0,
        "both snaps of a continuation are exercised"
    );
    assert!(
        cut_newlines_stepped_over > 0,
        "a cut at a newline is the one place a byte is not carried into a piece"
    );
}

/// A small document written with CRLF endings: a heading, a movement, a
/// verse, a rule, and a paragraph.
const CRLF: &str = "# T\r\n\r\n\u{2042} *m*\r\n\r\n1. One line.\r\n\r\n---\r\n\r\npara\r\n";

#[test]
fn a_crlf_document_states_the_structure_its_lf_twin_states_and_keeps_the_return_in_its_text() {
    let claims = slice(CRLF, &v1());
    let s = sections(&claims);
    assert_eq!(s.len(), 2, "the heading and the movement are both read");
    assert_eq!(plain_value(s[0], &v().heading).as_deref(), Some("T"));
    assert_eq!(
        plain_value(s[1], &v().heading).as_deref(),
        Some("m"),
        "a movement name is trimmed, and the return trims away with it"
    );
    assert!(is_movement(s[1]));
    assert_eq!(integer(s[1], &v().level), Some(2));
    let u = units(&claims);
    assert_eq!(
        integer(u[0], &v().verse),
        Some(1),
        "a verse number is read from the opening digits, whatever ends the line"
    );
    let literals: Vec<String> = u
        .iter()
        .map(|piece| unescape(&object(piece, &v().text).expect("text")))
        .collect();
    assert_eq!(
        literals,
        vec!["1. One line.\r".to_owned(), "para\r".to_owned()],
        "the rule closed the verse, and every literal keeps the return its span holds"
    );
    for unit in &u {
        let (start, end) = span_of(unit);
        assert_eq!(
            unescape(&object(unit, &v().text).expect("text")),
            &CRLF[start..end],
            "the literal is still the verbatim bytes of the span"
        );
    }
    // The same document with LF endings states the same structure, and
    // says it in the same order, over shorter spans.
    let lf = CRLF.replace("\r\n", "\n");
    let plain = slice(&lf, &v1());
    assert_eq!(plain.len(), claims.len());
    for (a, b) in plain.iter().zip(&claims) {
        assert_eq!(a.kind, b.kind);
    }
    assert_eq!(
        typed_value(&plain[0], &v().title),
        typed_value(&claims[0], &v().title)
    );
    assert_eq!(
        sections(&plain)
            .iter()
            .map(|x| plain_value(x, &v().heading))
            .collect::<Vec<_>>(),
        sections(&claims)
            .iter()
            .map(|x| plain_value(x, &v().heading))
            .collect::<Vec<_>>()
    );
}

#[test]
fn an_empty_document_states_one_claim_and_it_is_the_document_itself() {
    let claims = slice_of("", GUIDE_ID, &v1()).expect("slices");
    assert_eq!(claims.len(), 1, "there is no structure to state");
    assert_eq!(claims[0].kind, ClaimKind::Document);
    assert_eq!(claims[0].subject, GUIDE_ID);
    assert_eq!(claims[0].span, None);
    assert_eq!(integer(&claims[0], &v().byte_length), Some(0));
    assert_eq!(
        object(&claims[0], &v().title),
        None,
        "a document with no heading claims no title rather than an empty one"
    );
}

#[test]
fn a_heading_at_the_end_of_the_document_needs_no_trailing_newline_to_open_a_section() {
    let claims = slice_of("# T", GUIDE_ID, &v1()).expect("slices");
    let s = sections(&claims);
    assert_eq!(s.len(), 1);
    assert_eq!(plain_value(s[0], &v().heading).as_deref(), Some("T"));
    assert_eq!(s[0].span, Some((0, 3)), "the section runs to the last byte");
    assert_eq!(typed_value(&claims[0], &v().title).as_deref(), Some("T"));
    assert!(
        units(&claims).is_empty(),
        "a heading line is a section, never a unit"
    );
}

#[test]
fn a_heading_of_nothing_but_hashes_states_an_empty_heading_and_still_opens_its_section() {
    let claims = slice_of("# #\n\nbody\n", GUIDE_ID, &v1()).expect("slices");
    let s = sections(&claims);
    assert_eq!(s.len(), 1);
    assert_eq!(
        plain_value(s[0], &v().heading).as_deref(),
        Some(""),
        "the closing hashes are trimmed and nothing is left of the title"
    );
    assert_eq!(
        typed_value(&claims[0], &v().title).as_deref(),
        Some(""),
        "the document's title is that same empty text, not the absence of one"
    );
    assert_eq!(integer(s[0], &v().level), Some(1));
    let u = units(&claims);
    assert_eq!(u.len(), 1);
    assert_eq!(
        object(u[0], &v().lineage).as_deref(),
        Some(&*format!("\"\"^^<{}>", v().dt_lineage)),
        "an empty heading is a heading in force all the same"
    );
}

#[test]
fn a_tab_after_the_hashes_and_after_the_verse_dot_opens_a_heading_and_a_verse() {
    let claims = slice_of("#\tTitle\n\n1.\tText\n", GUIDE_ID, &v1()).expect("slices");
    assert_eq!(
        plain_value(sections(&claims)[0], &v().heading).as_deref(),
        Some("Title"),
        "the tab separates the hashes from the title and trims away with the rest"
    );
    let u = units(&claims);
    assert_eq!(integer(u[0], &v().verse), Some(1));
    assert_eq!(
        unescape(&object(u[0], &v().text).expect("text")),
        "1.\tText",
        "the tab stays in the verbatim literal"
    );
    // With nothing at all after the hashes or the dot there is no
    // separator, and neither is claimed: the space or tab is the mark.
    let claims = slice_of("#Title\n\n1.Text\n", GUIDE_ID, &v1()).expect("slices");
    assert!(
        sections(&claims).is_empty(),
        "hashes running straight into the text open no section"
    );
    assert_eq!(
        units(&claims)
            .iter()
            .map(|piece| unescape(&object(piece, &v().text).expect("text")))
            .collect::<Vec<_>>(),
        vec!["#Title".to_owned(), "1.Text".to_owned()],
        "both lines are ordinary paragraphs"
    );
    assert!(
        units(&claims)
            .iter()
            .all(|piece| object(piece, &v().verse).is_none())
    );
}

#[test]
fn a_verse_number_over_the_bound_is_no_verse_number_and_the_largest_one_that_fits_still_is() {
    let over = "# T\n\n99999999999999999999999. text\n";
    let claims = slice_of(over, GUIDE_ID, &v1()).expect("slices");
    let u = units(&claims);
    assert_eq!(u.len(), 1);
    assert_eq!(
        object(u[0], &v().verse),
        None,
        "a run of digits no u64 carries leaves an ordinary paragraph"
    );
    assert_eq!(
        unescape(&object(u[0], &v().text).expect("text")),
        "99999999999999999999999. text",
        "and the line is kept whole, digits and all"
    );
    // The neighbouring number is the largest a u64 states, and it is a
    // verse: the bound refuses what it cannot carry, nothing more.
    let at_the_bound = format!("# T\n\n{}. text\n", u64::MAX);
    let claims = slice_of(&at_the_bound, GUIDE_ID, &v1()).expect("slices");
    assert_eq!(integer(units(&claims)[0], &v().verse), Some(u64::MAX));
}
