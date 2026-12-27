// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::common::{
    CANON_BASE, GUIDE, GUIDE_ID, PROFILE_NAME, TITLE, citation_nodes, citation_objects,
    citation_triples, integer, model, object, objects, pairs, reified_terms, rendered, sections,
    slice, small, span_of, typed_value, unescape, units, v1,
};
use crate::leading_indent::{CANON_PATH_BASE, parses_whole, under_canon};
use crate::structure::reified;
use crate::support::{SLICE_BASE, v};
use isotrip_markdown::{
    Claim, ClaimKind, MarkdownError, Profile, SourceDocument, Vocabulary, slice_markdown, unit_iri,
};
use purrdf_core::ContentDigest;
use purrdf_core::rdfc12::{CanonHash, try_canonicalize_with};
use purrdf_rdf::parse_dataset;
use std::collections::{BTreeMap, BTreeSet};

// --- a row that names sources and no anchors ------------------------------

/// The sheet the guide's anchor-less row names: an atlas file for the
/// heads the chart leaves unnamed, with nothing inside it yet to point
/// at.
const UNNAMED_SHEET: &str = "atlas/unnamed-heads.logic.ttl";

/// A whole small document whose only concordance row names a canon
/// source and no anchor at all. It is the shape whose citation node
/// reifies nothing, and therefore the shape that has nothing but §11.1's
/// class and back-edge holding it into the graph.
const ANCHORLESS: &str = "# T\n\n1. One.\n\n## Concordance\n\n\
                          | Verses | Canon source | Anchors |\n| --- | --- | --- |\n\
                          | 1 | `atlas/a.ttl` | |\n";

/// The `(predicate, object)` lines one citation node of a claim states,
/// in the claim's own bytewise order.
fn citation_lines(claim: &Claim, citation: &str) -> Vec<(String, String)> {
    citation_triples(claim)
        .into_iter()
        .filter(|(subject, _, _)| subject == citation)
        .map(|(_, predicate, object)| (predicate, object))
        .collect()
}

#[test]
fn a_row_with_sources_and_no_anchors_states_a_typed_citation_node_bound_to_its_unit() {
    // The model reports the row: its range, its source, and no anchors
    // at all.
    let document = model(GUIDE, &v1());
    let row = document
        .citations()
        .iter()
        .find(|row| row.sources() == [UNNAMED_SHEET])
        .expect("the guide names a sheet no anchor has been cut in yet");
    assert_eq!(row.verses(), (2, 2));
    assert!(row.anchors().is_empty(), "its anchor cell names nothing");
    assert_eq!(
        row.lifted().len(),
        1,
        "and it lifts onto verse 2 all the same"
    );
    assert!(!row.is_unmatched());

    // And so does the graph. The node the lift mints reifies nothing,
    // and it still states what it is and what it belongs to — which is
    // what keeps the sheet the row names reachable from the verse
    // instead of stranded beside it.
    let claims = slice(GUIDE, &v1());
    let two = *units(&claims)
        .iter()
        .find(|u| integer(u, &v().verse) == Some(2))
        .expect("verse 2");
    let span = row.span();
    let minted = isotrip_markdown::citation_iri(
        &v(),
        GUIDE_ID,
        &v1().chunking_id(),
        span.start,
        span.end,
        &GUIDE.as_bytes()[span.start as usize..span.end as usize],
        &two.subject,
        &reified_terms(row, &v1(), &two.subject),
    );
    let stated = citation_lines(two, &minted);
    assert_eq!(
        stated,
        vec![
            (
                isotrip_markdown::RDF_TYPE.to_owned(),
                format!("<{}>", v().citation_class)
            ),
            (
                v().canon_source,
                format!("\"{UNNAMED_SHEET}\"^^<{}>", v().dt_path)
            ),
            (v().in_unit, format!("<{}>", two.subject)),
        ],
        "the whole node: its class, its row's source, and the unit it is an edge of"
    );
    assert!(
        !stated
            .iter()
            .any(|(predicate, _)| predicate == isotrip_markdown::RDF_REIFIES),
        "there is no anchor to reify, which is the whole of the case"
    );
    // The row lifted no anchor, so the verse cites what the other row
    // covering it named, and nothing more.
    assert_eq!(
        objects(two, &v().cites),
        vec![
            format!("\"reef-shelf\"^^<{}>", v().dt_anchor),
            format!("\"tide-line\"^^<{}>", v().dt_anchor)
        ]
    );
    parses_whole(&claims);

    // The same shape alone in a document, where nothing else covers the
    // verse: three lines, and the node is still named by its unit.
    let claims = slice_of(ANCHORLESS, GUIDE_ID, &v1()).expect("slices");
    let one = units(&claims)[0];
    let nodes = citation_nodes(one);
    assert_eq!(nodes.len(), 1);
    assert_eq!(
        citation_lines(one, &nodes[0]),
        vec![
            (
                isotrip_markdown::RDF_TYPE.to_owned(),
                format!("<{}>", v().citation_class)
            ),
            (
                v().canon_source,
                format!("\"atlas/a.ttl\"^^<{}>", v().dt_path)
            ),
            (v().in_unit, format!("<{}>", one.subject)),
        ]
    );
    assert!(
        objects(one, &v().cites).is_empty(),
        "no anchor, so no asserted edge on the unit"
    );
    parses_whole(&claims);
}

#[test]
fn a_row_with_both_sources_and_anchors_lifts_exactly_what_it_always_lifted() {
    // The neighbouring case the law must keep admitting. A row that
    // names both states every line it always stated — the asserted edge
    // on the unit, one reification per anchor, one path per source —
    // with the class and the back-edge added beside them and nothing
    // taken away.
    let claims = slice(GUIDE, &v1());
    let one = *units(&claims)
        .iter()
        .find(|u| integer(u, &v().verse) == Some(1))
        .expect("verse 1");
    let nodes = citation_nodes(one);
    assert_eq!(
        nodes.len(),
        1,
        "row 1\u{2013}3 is the only row covering verse 1"
    );
    let reifies = |anchor: &str| {
        format!(
            "<<( <{}> <{}> \"{anchor}\"^^<{}> )>>",
            one.subject,
            v().cites,
            v().dt_anchor
        )
    };
    assert_eq!(
        citation_lines(one, &nodes[0]),
        vec![
            (
                isotrip_markdown::RDF_REIFIES.to_owned(),
                reifies("reef-shelf")
            ),
            (
                isotrip_markdown::RDF_REIFIES.to_owned(),
                reifies("tide-line")
            ),
            (
                isotrip_markdown::RDF_TYPE.to_owned(),
                format!("<{}>", v().citation_class)
            ),
            (
                v().canon_source,
                format!("\"atlas/outer-reefs.logic.ttl\"^^<{}>", v().dt_path)
            ),
            (v().in_unit, format!("<{}>", one.subject)),
        ]
    );
    assert_eq!(
        objects(one, &v().cites),
        vec![
            format!("\"reef-shelf\"^^<{}>", v().dt_anchor),
            format!("\"tide-line\"^^<{}>", v().dt_anchor)
        ],
        "the asserted edges are the row's anchors, unchanged"
    );
    parses_whole(&claims);
}

/// One document shape, one verse, one row, and only the anchor cell
/// differing: the three cardinalities §11.1 clause 2 has to answer for.
fn one_row_naming(anchors: &str) -> String {
    format!(
        "# T\n\n1. One.\n\n## Concordance\n\n\
         | Verses | Canon source | Anchors |\n| --- | --- | --- |\n\
         | 1 | `atlas/a.ttl` |{anchors}|\n"
    )
}

/// The **cardinality** law, executed. A citation node is a reifier of one
/// *lifting* and not of one triple, so a row lifting onto a unit mints
/// **exactly one** node whatever that lifting reified — two edges, one,
/// or none — and §5's preimage claim is what keeps liftings that reified
/// different sets apart.
///
/// This is the vector for a sentence the specification could otherwise
/// state two ways. Read as one node per reified triple, the first case
/// below would be two nodes and the last would be **none at all** — and
/// the last case is a row whose canon sources would then hang off no
/// node any unit reaches, which is exactly the orphan §11.1 closes by
/// name. The count and the reachability are one law, so they are asked
/// here together.
#[test]
fn a_rows_lifting_is_one_citation_node_carrying_every_edge_that_lifting_reified() {
    for (anchors, expected) in [
        (" `a-one`, `a-two` ", &["a-one", "a-two"][..]),
        (" `a-one` ", &["a-one"][..]),
        (" ", &[][..]),
    ] {
        let text = one_row_naming(anchors);
        let claims = slice_of(&text, GUIDE_ID, &v1()).expect("slices");
        let unit = units(&claims)[0];
        let nodes = citation_nodes(unit);
        assert_eq!(
            nodes.len(),
            1,
            "one row lifting onto one unit is one node, whatever it reified: {anchors:?}"
        );
        let lines = citation_lines(unit, &nodes[0]);
        let reified: Vec<String> = lines
            .iter()
            .filter(|(predicate, _)| predicate == isotrip_markdown::RDF_REIFIES)
            .map(|(_, object)| object.clone())
            .collect();
        let want: Vec<String> = expected
            .iter()
            .map(|anchor| {
                format!(
                    "<<( <{}> <{}> \"{anchor}\"^^<{}> )>>",
                    unit.subject,
                    v().cites,
                    v().dt_anchor
                )
            })
            .collect();
        assert_eq!(
            reified, want,
            "one `rdf:reifies` object per anchor, and all of them on the one node"
        );
        // Typed and back-edged unconditionally, the empty case included:
        // that is what makes a lifting of nothing a node and not an
        // orphaned source path.
        assert!(
            lines.contains(&(
                isotrip_markdown::RDF_TYPE.to_owned(),
                format!("<{}>", v().citation_class)
            )),
            "the class holds whatever the row lifted: {anchors:?}"
        );
        assert!(
            lines.contains(&(v().in_unit, format!("<{}>", unit.subject))),
            "and so does the back-edge to its unit: {anchors:?}"
        );
        parses_whole(&claims);
    }

    // And the reified **set** is inside the node's identity. The row's
    // bytes, its span and the unit are held fixed here, so the only
    // thing that can move the IRI is the list of terms: the whole list
    // mints the node the graph states, and that list one term short
    // mints one the graph never states. Were the terms outside the
    // preimage those two would carry the same IRI, and merging a store
    // whose node reified both with a store whose node reified one would
    // leave a single node asserting the union — an edge no document ever
    // stated of it.
    let text = one_row_naming(" `a-one`, `a-two` ");
    let claims = slice_of(&text, GUIDE_ID, &v1()).expect("slices");
    let unit = units(&claims)[0];
    let document = model(&text, &v1());
    let row = &document.citations()[0];
    let span = row.span();
    let terms = reified_terms(row, &v1(), &unit.subject);
    assert_eq!(terms.len(), 2, "the row named two anchors");
    let mint = |reified: &[String]| {
        isotrip_markdown::citation_iri(
            &v(),
            GUIDE_ID,
            &v1().chunking_id(),
            span.start,
            span.end,
            &text.as_bytes()[span.start as usize..span.end as usize],
            &unit.subject,
            reified,
        )
    };
    assert_eq!(
        citation_nodes(unit),
        vec![mint(&terms)],
        "the node the graph states is minted over the whole reified set"
    );
    for short in [&terms[..1], &terms[1..], &[][..]] {
        assert_ne!(
            mint(short),
            mint(&terms),
            "a lifting that reified a different set is a different node"
        );
        assert!(
            !citation_nodes(unit).contains(&mint(short)),
            "and it is a node this graph never states"
        );
    }
}

/// Every `(subject, predicate, object)` of every claim of a slice, read
/// off the emitted lines the way a consumer reads them.
fn emitted_triples(claims: &[Claim]) -> Vec<(String, String, String)> {
    claims
        .iter()
        .flat_map(|claim| claim.turtle.lines())
        .map(|line| {
            let rest = line.strip_suffix(" .").expect("terminator");
            let (subject, rest) = rest.split_once("> ").expect("a subject, then the rest");
            let (predicate, object) = rest.split_once(' ').expect("predicate then object");
            (
                subject.trim_start_matches('<').to_owned(),
                predicate
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .to_owned(),
                object.to_owned(),
            )
        })
        .collect()
}

/// Every node an object position **names**: a plain IRI object, and the
/// IRIs inside a triple term, which an N-Triples consumer reads as the
/// triple they are.
///
/// A literal's datatype IRI is not one. It types a value rather than
/// pointing at a node, and walking through it would wire every unit of
/// a document to every other through the datatypes they share — which
/// would make a reachability walk say yes to anything.
fn object_iris(object: &str) -> Vec<String> {
    if object.starts_with("<<( ") {
        let (subject, predicate, inner) = reified(object);
        let mut out = vec![subject, predicate];
        out.extend(object_iris(&inner));
        return out;
    }
    if object.starts_with('<') {
        return vec![
            object
                .trim_start_matches('<')
                .trim_end_matches('>')
                .to_owned(),
        ];
    }
    Vec::new()
}

/// How many steps each node of the emitted graph lies from the nearest
/// **unit** node, walking the triples as edges in either direction.
///
/// A breadth-first walk, not a count: it starts at the units, and a node
/// it never reaches is a node a consumer that starts where the law says
/// to start — a unit — cannot get to at all.
fn steps_from_a_unit(claims: &[Claim]) -> BTreeMap<String, usize> {
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (subject, _, object) in emitted_triples(claims) {
        for named in object_iris(&object) {
            edges
                .entry(subject.clone())
                .or_default()
                .insert(named.clone());
            edges.entry(named).or_default().insert(subject.clone());
        }
    }
    let mut depth: BTreeMap<String, usize> = units(claims)
        .iter()
        .map(|unit| (unit.subject.clone(), 0))
        .collect();
    let mut frontier: Vec<String> = depth.keys().cloned().collect();
    let mut step = 0;
    while !frontier.is_empty() {
        step += 1;
        let mut next = Vec::new();
        for node in frontier {
            for neighbour in edges.get(&node).into_iter().flatten() {
                if !depth.contains_key(neighbour) {
                    depth.insert(neighbour.clone(), step);
                    next.push(neighbour.clone());
                }
            }
        }
        frontier = next;
    }
    depth
}

/// Every subject of an emitted line that is no claim's own node: the
/// citation nodes, found without asking what they are called.
fn nodes_no_claim_is_about(claims: &[Claim]) -> BTreeSet<String> {
    let own: BTreeSet<&str> = claims.iter().map(|c| c.subject.as_str()).collect();
    emitted_triples(claims)
        .into_iter()
        .map(|(subject, _, _)| subject)
        .filter(|subject| !own.contains(subject.as_str()))
        .collect()
}

/// The property that makes the orphan shape impossible to write again:
/// **every** citation node of an emitted graph is reachable from a unit,
/// and reachable in one step, whatever its row lifted.
///
/// It is a walk of the emitted triples rather than a count of them
/// because a count is exactly what missed this: a row naming sources and
/// no anchors emitted its `canonSource` line, so every line was present
/// and every total was right, and nothing in the graph named the subject
/// that line hung on.
#[test]
fn every_citation_node_of_a_slice_is_reachable_from_a_unit_by_a_walk_of_the_graph() {
    for profile in [&v1(), &small(), &under_canon(CANON_BASE)] {
        let claims = slice(GUIDE, profile);
        let document = model(GUIDE, profile);
        let lifts: usize = document
            .citations()
            .iter()
            .map(|row| row.lifted().len())
            .sum();
        let depth = steps_from_a_unit(&claims);
        let citations = nodes_no_claim_is_about(&claims);
        assert_eq!(
            citations.len(),
            lifts,
            "one node per (row, unit) the model states a lift for"
        );
        for citation in &citations {
            assert_eq!(
                depth.get(citation).copied(),
                Some(1),
                "a unit names it directly: {citation}"
            );
        }
        // And nothing else of the graph is stranded either: every node
        // the emitted lines name is reached from some unit.
        for (subject, _, object) in emitted_triples(&claims) {
            for named in std::iter::once(subject).chain(object_iris(&object)) {
                assert!(
                    depth.contains_key(&named),
                    "the walk reaches every node the graph names: {named}"
                );
            }
        }
    }

    // The shape the law is written for, alone in a document: the row
    // that names a source and no anchor is reachable exactly as an
    // anchored row is.
    let claims = slice_of(ANCHORLESS, GUIDE_ID, &v1()).expect("slices");
    let depth = steps_from_a_unit(&claims);
    let citations = nodes_no_claim_is_about(&claims);
    assert_eq!(citations.len(), 1);
    for citation in &citations {
        assert_eq!(depth.get(citation).copied(), Some(1));
    }
}

#[test]
fn a_units_scalar_offsets_and_content_digest_are_stated_as_data() {
    let text = "# T\u{ed}tulo\n\n\u{2042} *el camino*\n\n1. \u{201c}Quoted\u{201d} \u{2013} \u{4e2d} \u{1f41a} and \u{2042} inside.\n\n2. Tail\n";
    let claims = slice(text, &v1());
    let document = model(text, &v1());
    for (unit, claim) in document.units().iter().zip(units(&claims)) {
        let (start, end) = span_of(claim);
        // Counted straight off the text, not read back off the model.
        assert_eq!(
            integer(claim, &v().scalar_start),
            Some(text[..start].chars().count() as u64)
        );
        assert_eq!(
            integer(claim, &v().scalar_end),
            Some(text[..end].chars().count() as u64)
        );
        assert_eq!(
            typed_value(claim, &v().content_digest),
            Some(unit.digest().to_hex()),
            "the digest as data is the digest the model carries"
        );
        assert_eq!(
            unit.digest(),
            ContentDigest::of(&text.as_bytes()[start..end])
        );
        // Both new facts are typed, so the unit's text stays the one
        // plain literal a text index selects.
        for predicate in [&v().scalar_start, &v().scalar_end] {
            assert!(
                object(claim, predicate)
                    .expect("an offset")
                    .ends_with(&format!("^^<{}>", isotrip_markdown::XSD_INTEGER))
            );
        }
        assert!(
            object(claim, &v().content_digest)
                .expect("a digest")
                .ends_with(&format!("^^<{}>", isotrip_markdown::XSD_HEX_BINARY))
        );
        assert_eq!(
            pairs(claim)
                .iter()
                .filter(|(_, o)| o.starts_with('"') && !o.contains("\"^^<"))
                .count(),
            1,
            "{}",
            claim.subject
        );
    }
    // The first unit, counted by hand: `# Título` is 8 scalars and 9
    // bytes, the blank line and the marker line another 17 scalars and
    // 19 bytes; the unit is 31 scalars and 44 bytes.
    let first = units(&claims)[0];
    assert_eq!(integer(first, &v().byte_start), Some(28));
    assert_eq!(integer(first, &v().byte_end), Some(72));
    assert_eq!(integer(first, &v().scalar_start), Some(25));
    assert_eq!(integer(first, &v().scalar_end), Some(56));
    // And the digest states the very hex the identity carries.
    let hex = typed_value(first, &v().content_digest).expect("a digest");
    assert_eq!(hex.len(), 64);
    assert_eq!(
        first.subject,
        unit_iri(
            &v(),
            GUIDE_ID,
            &v1().chunking_id(),
            28,
            72,
            &text.as_bytes()[28..72]
        )
    );
    assert_eq!(
        ContentDigest::from_hex(&hex),
        Some(ContentDigest::of(&text.as_bytes()[28..72]))
    );
}

/// Every C0 control except the newline — which would end the line and
/// with it the unit — plus the DEL, the two characters N-Triples names
/// an escape for, and a C1 character the literal grammar leaves raw.
fn control_corpus() -> String {
    let mut out = String::from("ctrl ");
    for c in 1..0x20_u32 {
        if c != u32::from(b'\n') {
            out.push(char::from_u32(c).expect("a control character"));
        }
    }
    out.push('\u{7f}');
    out.push_str(" \"quoted\" \\ backslash \u{80}\u{9f} end");
    out
}

#[test]
fn a_literal_is_escaped_by_purrdf_cores_canonical_writer_the_delete_included() {
    let corpus = control_corpus();
    assert!(corpus.contains('\u{7f}'), "the DEL is in the corpus");
    let claims = slice(&format!("# T\n\n{corpus}\n"), &v1());
    let written = object(units(&claims)[0], &v().text).expect("text");
    assert_eq!(
        written,
        purrdf_core::emit_term(&purrdf_core::RdfTerm::Literal(purrdf_core::RdfLiteral {
            lexical_form: corpus.clone(),
            datatype: None,
            language: None,
            direction: None,
        })),
        "the crate's literal is the kernel's literal, byte for byte"
    );
    assert!(
        written.contains("\\u007F"),
        "the DEL is escaped \u{2014} the divergence the crate's own escaper carried"
    );
    assert!(!written.contains('\u{7f}'), "and it is never written raw");
    assert!(
        written.contains('\u{80}'),
        "while the C1 block stays raw, which the literal grammar permits"
    );
    assert_eq!(
        unescape(&written),
        corpus,
        "and it reads back to the bytes it was written from"
    );
    parses_whole(&claims);
}

#[test]
fn two_identical_paragraphs_are_two_distinct_nodes() {
    let text = "# B\n\nSame words here.\n\nSame words here.\n";
    let claims = slice(text, &v1());
    let u = units(&claims);
    assert_eq!(u.len(), 2);
    assert_ne!(u[0].subject, u[1].subject);
    assert_eq!(object(u[0], &v().text), object(u[1], &v().text));
}

#[test]
fn every_claim_parses_as_turtle_and_canonicalizes_under_purrdf() {
    for profile in [&v1(), &small()] {
        for claim in slice(GUIDE, profile) {
            let dataset = parse_dataset(claim.turtle.as_bytes(), "text/turtle", None)
                .unwrap_or_else(|e| panic!("{}: {e:?}", claim.subject));
            let canonical = try_canonicalize_with(
                &dataset,
                CanonHash::Sha256,
                &mut purrdf_core::CanonicalizationControl::new(
                    purrdf_core::rdfc12::RDFC_V2_CORPUS_POLICY,
                    None,
                ),
            )
            .unwrap_or_else(|e| panic!("{}: {e:?}", claim.subject));
            assert_eq!(
                canonical.nquads().lines().count(),
                claim.turtle.lines().count(),
                "every line is one distinct triple"
            );
        }
    }
}

/// The declared profile's two ids, pinned as the goldens pin the
/// claims. The contract id is the one the document node states as its
/// `sliceProfile`, so `field-guide.nt` carries it too; the chunking id
/// is the one inside every node IRI, and nothing in the graph spells it
/// out, which is why it is spelled out here.
///
/// A change to the law moves one or both, and editing these two lines
/// is the deliberate step that records which. They are the real values
/// a report about a law change should quote.
const DECLARED_CONTRACT_ID: &str =
    "21bad1db0c0f143581ab997b6a1cde919a031c67308f422004e0c960135e0014";
const DECLARED_CHUNKING_ID: &str =
    "49163dedf627bb356d9561a880ba61320133c0c7a11eb6be6cc51a90a627a34c";

/// The same profile with the byte bound widened to 4096 and nothing
/// else touched: a split constant, so **both** ids move, and these are
/// the values they move to.
const WIDER_CONTRACT_ID: &str = "ddbf9ab60a3e1e2327335b5699156475d81aa90107bf151e1885d6d0e5ce365e";
const WIDER_CHUNKING_ID: &str = "6057e22fad4e1aee6444ca130b0473bae3b9369d7eebaf6065403a3f3c9d859a";

/// A second canon base, under another authority: the third profile of
/// the split's central vector.
const OTHER_CANON_BASE: &str = "https://other.example/atlas/";

/// The declared profile with its byte bound widened and nothing else
/// changed.
pub(crate) fn wider() -> Profile {
    let mut profile = v1();
    profile.max_bytes = 4096;
    profile
}

#[test]
fn the_profile_id_states_itself_and_moves_with_every_constant_the_canon_base_among_them() {
    let id = |profile: &Profile| profile.contract_id().to_hex();
    let declared = id(&v1());
    assert_eq!(
        declared,
        id(&v1()),
        "the same constants state the same identity"
    );
    // The before value, pinned: a law change that moved it silently
    // would pass every other vector in this file.
    assert_eq!(declared, DECLARED_CONTRACT_ID);
    assert_eq!(v1().chunking_id().to_hex(), DECLARED_CHUNKING_ID);

    let mut renamed = v1();
    renamed.name = format!("{PROFILE_NAME}-other");
    let mut reversioned = v1();
    reversioned.version = 2;
    let mut revocabularied = v1();
    revocabularied.vocabulary.text = "https://example.org/other/body".to_owned();
    let mut looser = v1();
    looser.overlap = 64;
    let based = under_canon(CANON_BASE);
    let otherwise_based = under_canon(OTHER_CANON_BASE);
    let widened = wider();
    let moved = [
        &renamed,
        &reversioned,
        &revocabularied,
        &widened,
        &looser,
        // The clause that used to be outside the id, and the one the
        // whole split was drawn for: a declared canon base flips every
        // citation object from a typed literal to a minted IRI, so a
        // profile that declares one emits different bytes and MUST NOT
        // answer to the same id.
        &based,
        &otherwise_based,
    ];
    for profile in moved {
        assert_ne!(
            id(profile),
            declared,
            "a clause of the law is inside the identity: {}",
            String::from_utf8(profile.emission_bytes()).expect("utf8")
        );
    }
    let ids: BTreeSet<String> = moved.iter().map(|p| id(p)).collect();
    assert_eq!(ids.len(), moved.len(), "each change mints its own identity");

    // And the after value of the one deliberate constant change, pinned
    // beside the before value.
    assert_eq!(id(&widened), WIDER_CONTRACT_ID);
    assert_eq!(widened.chunking_id().to_hex(), WIDER_CHUNKING_ID);
    assert_ne!(WIDER_CONTRACT_ID, DECLARED_CONTRACT_ID);
    assert_ne!(WIDER_CHUNKING_ID, DECLARED_CHUNKING_ID);

    let claims = slice(GUIDE, &v1());
    assert_eq!(
        object(&claims[0], &v().slice_profile).as_deref(),
        Some(&*format!(
            "\"{PROFILE_NAME}:{declared}\"^^<{}>",
            v().dt_profile
        )),
        "the document states the profile it was sliced under"
    );
}

#[test]
fn three_profiles_that_differ_only_in_their_canon_base_are_three_contracts_under_one_chunking_law()
{
    // The whole of the split, in one vector. These three profiles are
    // the same law word for word but for where a canon lives, and they
    // emit three different graphs — so their contract ids must be three
    // values, and their chunking ids one, because not a byte of any
    // unit moved.
    let three = [v1(), under_canon(CANON_BASE), under_canon(OTHER_CANON_BASE)];

    let contracts: BTreeSet<String> = three.iter().map(|p| p.contract_id().to_hex()).collect();
    assert_eq!(
        contracts.len(),
        3,
        "a graph that differs is a contract that differs"
    );
    let chunkings: BTreeSet<String> = three.iter().map(|p| p.chunking_id().to_hex()).collect();
    assert_eq!(
        chunkings.len(),
        1,
        "not one boundary moved, so a consumer's embeddings are not stale"
    );
    assert_eq!(
        chunkings.iter().next().map(String::as_str),
        Some(DECLARED_CHUNKING_ID)
    );

    // The three graphs really are three graphs, and they differ where
    // the canon base is read: the object of every citation.
    let graphs: Vec<String> = three.iter().map(rendered).collect();
    assert_ne!(graphs[0], graphs[1]);
    assert_ne!(graphs[0], graphs[2]);
    assert_ne!(graphs[1], graphs[2]);
    for (profile, graph) in three.iter().zip(&graphs) {
        let claims = slice(GUIDE, profile);
        let one = *units(&claims)
            .iter()
            .find(|u| integer(u, &v().verse) == Some(1))
            .expect("verse 1");
        let expected = match &profile.canon_base {
            Some(base) => vec![format!("<{base}reef-shelf>"), format!("<{base}tide-line>")],
            None => vec![
                format!("\"reef-shelf\"^^<{}>", v().dt_anchor),
                format!("\"tide-line\"^^<{}>", v().dt_anchor),
            ],
        };
        assert_eq!(objects(one, &v().cites), expected);
        assert!(graph.contains(&format!(
            "\"{PROFILE_NAME}:{}\"",
            profile.contract_id().to_hex()
        )));
    }

    // The units are the same units under all three, because a canon
    // base says more about a verse and never changes what the verse is.
    let subjects = |profile: &Profile| -> Vec<String> {
        slice(GUIDE, profile)
            .iter()
            .filter(|c| c.kind != ClaimKind::Document)
            .map(|c| c.subject.clone())
            .collect()
    };
    assert_eq!(subjects(&three[0]), subjects(&three[1]));
    assert_eq!(subjects(&three[0]), subjects(&three[2]));

    // And the citation nodes are not — precisely the ones that reify
    // something. What a reifier reifies is inside its identity, so a
    // node that states a triple term is re-minted by the base, and a
    // node that states none is not, because nothing about it changed.
    let reifying = |profile: &Profile| -> BTreeSet<String> {
        slice(GUIDE, profile)
            .iter()
            .flat_map(citation_triples)
            .filter(|(_, predicate, _)| predicate == isotrip_markdown::RDF_REIFIES)
            .map(|(subject, _, _)| subject)
            .collect()
    };
    let silent = |profile: &Profile| -> BTreeSet<String> {
        let reifies = reifying(profile);
        slice(GUIDE, profile)
            .iter()
            .flat_map(citation_triples)
            .map(|(subject, _, _)| subject)
            .filter(|subject| !reifies.contains(subject))
            .collect()
    };
    let (none, first, second) = (
        reifying(&three[0]),
        reifying(&three[1]),
        reifying(&three[2]),
    );
    assert_eq!(none.len(), 11, "every lift of the guide but the silent one");
    assert!(none.is_disjoint(&first));
    assert!(none.is_disjoint(&second));
    assert!(first.is_disjoint(&second));
    // The neighbouring case, which must NOT move: the guide's one row
    // that names a source and no anchor mints a node that reifies
    // nothing, and a canon base it never reads cannot re-mint it.
    let quiet = silent(&three[0]);
    assert_eq!(quiet.len(), 1, "the guide's anchor-less row");
    assert_eq!(quiet, silent(&three[1]));
    assert_eq!(quiet, silent(&three[2]));
}

#[test]
fn every_pair_of_profiles_that_agrees_on_the_contract_id_agrees_on_every_byte_it_emits() {
    // The MUST of the identity law, asked as a property over a spread
    // of profile shapes rather than of one pair: some of them the same
    // law reached by two routes, the rest differing in exactly one
    // clause apiece.
    let mut renamed = v1();
    renamed.name = format!("{PROFILE_NAME}-other");
    let mut reversioned = v1();
    reversioned.version = 2;
    let mut retermed = v1();
    retermed.vocabulary.text = "https://example.org/other/body".to_owned();
    let mut rebased = v1();
    rebased.vocabulary = Vocabulary::under("https://example.org/other/").expect("a vocabulary");
    let mut looser = v1();
    looser.overlap = 64;
    // The declared law, reached by declaring a canon base and taking it
    // back again: the same value, and the id has to say so.
    let mut restored = under_canon(CANON_BASE);
    restored.canon_base = None;
    // And the declared law written out a second time from its parts.
    let again = Profile::new(PROFILE_NAME, 1, v());

    let profiles = [
        v1(),
        small(),
        under_canon(CANON_BASE),
        under_canon(CANON_PATH_BASE),
        renamed,
        reversioned,
        retermed,
        rebased,
        wider(),
        looser,
        restored,
        again,
    ];
    let (mut agreed, mut differed) = (0usize, 0usize);
    for (i, left) in profiles.iter().enumerate() {
        for right in &profiles[i + 1..] {
            if left.contract_id() == right.contract_id() {
                assert_eq!(
                    rendered(left),
                    rendered(right),
                    "two runs that agree on the contract id agree on every byte they emit"
                );
                agreed += 1;
            } else if rendered(left) != rendered(right) {
                differed += 1;
            }
        }
    }
    // Neither half of the property is vacuous: three pairs really do
    // share an id, and the rest really do emit different graphs.
    assert_eq!(agreed, 3, "the declared law is in the spread three times");
    assert!(
        differed >= 40,
        "the spread emits a wide field of different graphs: {differed}"
    );
}

#[test]
fn a_split_constant_moves_both_ids_and_a_term_or_a_canon_base_moves_only_the_contract_id() {
    let declared = v1();
    // A split constant re-cuts the text, so it is inside both.
    for moved in [wider(), small()] {
        assert_ne!(moved.contract_id(), declared.contract_id());
        assert_ne!(
            moved.chunking_id(),
            declared.chunking_id(),
            "a bound that re-cuts a unit is a chunking law that changed"
        );
    }
    // A vocabulary IRI and a canon base move neither boundary, so they
    // are inside the contract id and outside the chunking id: a
    // consumer's embeddings survive both.
    let mut retermed = declared.clone();
    retermed.vocabulary.cites = "https://example.org/other/cites".to_owned();
    for standing in [retermed, under_canon(CANON_BASE)] {
        assert_ne!(
            standing.contract_id(),
            declared.contract_id(),
            "the graph changed, so the contract changed"
        );
        assert_eq!(
            standing.chunking_id(),
            declared.chunking_id(),
            "not one chunk boundary moved, so no embedding is stale"
        );
    }
    // The name and the version are declarations about the cut as much
    // as about the graph, so they are inside both.
    let mut renamed = declared.clone();
    renamed.name = format!("{PROFILE_NAME}-other");
    assert_ne!(renamed.chunking_id(), declared.chunking_id());
    assert_ne!(renamed.contract_id(), declared.contract_id());
}

#[test]
fn the_chunking_preimage_is_a_prefix_of_the_emission_one_and_both_state_the_canon_base_or_its_absence()
 {
    for profile in [v1(), under_canon(CANON_BASE), small()] {
        let chunking = profile.chunking_bytes();
        let emission = profile.emission_bytes();
        assert!(
            emission.starts_with(&chunking),
            "no clause that moves a boundary can be outside the wider id"
        );
        assert!(emission.len() > chunking.len());
        let chunking = String::from_utf8(chunking).expect("utf8");
        let emission = String::from_utf8(emission).expect("utf8");
        // What the narrow preimage holds, and what it deliberately does
        // not.
        assert!(chunking.starts_with(&format!("{}\nversion {}\n", profile.name, profile.version)));
        assert!(chunking.contains(&format!("max_bytes {}\n", profile.max_bytes)));
        assert!(chunking.contains(&format!("overlap {}\n", profile.overlap)));
        assert!(!chunking.contains("vocabulary "));
        assert!(!chunking.contains("canon base"));
        assert!(!chunking.contains("emit "));
        // The canon base is stated either way, so its absence is a fact
        // of the preimage and never an omission from it.
        let stated = match &profile.canon_base {
            Some(base) => format!("canon base {base}\n"),
            None => "canon base none\n".to_owned(),
        };
        assert!(emission.contains(&stated), "{emission}");
        assert!(emission.contains(&format!("vocabulary {SLICE_BASE}\n")));
    }
}

#[test]
fn two_liftings_of_one_row_that_reify_different_terms_are_two_citation_nodes() {
    // The row, the span and the unit held fixed, so the only thing that
    // can tell these apart is the triple term each node reifies. Before
    // that term entered the preimage every one of these was the same
    // IRI, and a consumer merging two stores held one reifier reifying
    // several mutually exclusive triples.
    let contract = v1().chunking_id();
    let row = b"| 1 | `atlas/x.logic.ttl` | `a-one` |";
    let unit = units(&slice(GUIDE, &v1()))[0].subject.clone();
    let mint = |reified: &[String]| {
        isotrip_markdown::citation_iri(&v(), GUIDE_ID, &contract, 40, 76, row, &unit, reified)
    };
    let term =
        |predicate: &str, object: String| vec![format!("<<( <{unit}> <{predicate}> {object} )>>")];
    let literal = |anchor: &str| format!("\"{anchor}\"^^<{}>", v().dt_anchor);
    let minted = [
        // Two anchors under one row.
        mint(&term(&v().cites, literal("a-one"))),
        mint(&term(&v().cites, literal("a-two"))),
        // One anchor under two canon bases.
        mint(&term(&v().cites, format!("<{CANON_BASE}a-one>"))),
        mint(&term(&v().cites, format!("<{OTHER_CANON_BASE}a-one>"))),
        // One anchor cited through two spellings of the predicate: the
        // reifier states the whole triple, so the whole triple is in it.
        mint(&term("https://example.org/other/cites", literal("a-one"))),
        // And a row that reified nothing at all.
        mint(&[]),
    ];
    let distinct: BTreeSet<&String> = minted.iter().collect();
    assert_eq!(
        distinct.len(),
        minted.len(),
        "a different term is a different reifier"
    );
    // And it is still a function of what it is handed.
    assert_eq!(mint(&term(&v().cites, literal("a-one"))), minted[0]);
}

pub(crate) const THREE: &str = "# B\n\n1. One.\n\n2. Two two.\n\n3. Three.\n";

#[test]
fn a_same_length_substitution_re_mints_only_the_unit_it_touches() {
    let before = slice(THREE, &v1());
    let after = slice(&THREE.replace("Two two.", "Too twoo"), &v1());
    let (b, a) = (units(&before), units(&after));
    assert_eq!(b.len(), 3);
    for i in [0, 2] {
        assert_eq!(b[i].subject, a[i].subject);
        assert_eq!(b[i].span, a[i].span);
        assert_eq!(pairs(b[i]), pairs(a[i]), "not one triple of it moved");
    }
    assert_ne!(b[1].subject, a[1].subject);
    assert_eq!(b[1].span, a[1].span, "no boundary moved");
    // The two new facts move exactly with the identity they belong to:
    // a substitution of equal length changes the bytes and nothing else,
    // so the digest re-mints and the offsets — byte and scalar alike —
    // stand still.
    assert_ne!(
        typed_value(b[1], &v().content_digest),
        typed_value(a[1], &v().content_digest),
        "the digest is a statement about the bytes"
    );
    for offsets in [
        &v().byte_start,
        &v().byte_end,
        &v().scalar_start,
        &v().scalar_end,
    ] {
        assert_eq!(integer(b[1], offsets), integer(a[1], offsets));
    }
    assert_eq!(
        integer(b[1], &v().scalar_end).expect("an offset")
            - integer(b[1], &v().scalar_start).expect("an offset"),
        "2. Two two.".chars().count() as u64
    );
}

#[test]
fn an_insertion_shifts_every_later_span_by_its_length_and_changes_no_content() {
    let inserted = "0. Zero.\n\n";
    let text = THREE.replacen("1. One.", &format!("{inserted}1. One."), 1);
    let before = slice(THREE, &v1());
    let after = slice(&text, &v1());
    let (b, a) = (units(&before), units(&after));
    assert_eq!(a.len(), b.len() + 1);
    for (old, new) in b.iter().zip(&a[1..]) {
        let (os, oe) = old.span.expect("span");
        let (ns, ne) = new.span.expect("span");
        assert_eq!(
            (ns, ne),
            (os + inserted.len() as u64, oe + inserted.len() as u64)
        );
        assert_eq!(object(old, &v().text), object(new, &v().text));
        assert_ne!(old.subject, new.subject, "the span is inside the identity");
        // The opposite signature, in the two new facts: the offsets all
        // move by the insertion's length — the text is ASCII, so its
        // scalars are its bytes — and the digest does not move at all.
        let shift = inserted.chars().count() as u64;
        assert_eq!(
            integer(new, &v().scalar_start),
            integer(old, &v().scalar_start).map(|s| s + shift)
        );
        assert_eq!(
            integer(new, &v().scalar_end),
            integer(old, &v().scalar_end).map(|s| s + shift)
        );
        assert_eq!(
            typed_value(old, &v().content_digest),
            typed_value(new, &v().content_digest),
            "the bytes are untouched, so the digest is"
        );
    }
}

#[test]
fn inside_an_oversize_unit_the_two_edits_have_opposite_signatures() {
    let line = "abcdefghij klmnopqrst\n";
    let body: String = (0..40).map(|_| line).collect();
    let text = format!("# B\n\n{body}\n");
    let mut profile = v1();
    profile.max_bytes = 100;
    profile.overlap = 20;
    let before = slice(&text, &profile);
    let pieces = units(&before);
    assert!(pieces.len() > 3);
    let (s2, _) = pieces[2].span.expect("span");
    let mut substituted = text.clone().into_bytes();
    substituted[s2 as usize..s2 as usize + 3].copy_from_slice(b"ABC");
    let after = slice(std::str::from_utf8(&substituted).expect("utf8"), &profile);
    let changed: Vec<usize> = units(&after)
        .iter()
        .enumerate()
        .filter(|(i, u)| u.subject != pieces[*i].subject)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(units(&after).len(), pieces.len());
    assert!(
        units(&after)
            .iter()
            .zip(&pieces)
            .all(|(a, b)| a.span == b.span),
        "no boundary moved"
    );
    assert!(
        changed.iter().all(|i| {
            let (s, e) = pieces[*i].span.expect("span");
            s <= s2 && s2 < e
        }),
        "only pieces covering the edit re-mint: {changed:?}"
    );

    let inserted = "Inserted paragraph.\n\n";
    let shifted = text.replacen(&body, &format!("{inserted}{body}"), 1);
    let after = slice(&shifted, &profile);
    let shifted_pieces = units(&after);
    assert_eq!(shifted_pieces.len(), pieces.len() + 1);
    for (old, new) in pieces.iter().zip(&shifted_pieces[1..]) {
        let (os, oe) = old.span.expect("span");
        let (ns, ne) = new.span.expect("span");
        assert_eq!(
            (ns, ne),
            (os + inserted.len() as u64, oe + inserted.len() as u64)
        );
        assert_eq!(object(old, &v().text), object(new, &v().text));
    }
}

#[test]
fn the_whole_guide_slices_to_its_recorded_counts() {
    let claims = slice(GUIDE, &v1());
    let all = units(&claims);
    let verses = all
        .iter()
        .filter(|u| integer(u, &v().verse).is_some())
        .count();
    assert_eq!(verses, 8);
    assert_eq!(
        all.len(),
        8 + 6,
        "the headnote, two notes, the concordance prose, and each subsection's prose are paragraphs"
    );
    let count = |predicate: &str| -> usize {
        all.iter()
            .flat_map(|u| pairs(u))
            .filter(|(p, _)| p == predicate)
            .count()
    };
    let on_citations = |predicate: &str| -> usize {
        all.iter()
            .flat_map(|u| citation_triples(u))
            .filter(|(_, p, _)| p == predicate)
            .count()
    };
    // Two anchors per row in the first table and one in each row of the
    // second's; every verse is lifted onto, verse 3 by two rows, verses
    // 4 and 5 by two, and verse 2 by two of which one names no anchor.
    assert_eq!(count(&v().cites), 19);
    assert_eq!(count(&v().scalar_start), 14);
    assert_eq!(count(&v().scalar_end), 14);
    assert_eq!(count(&v().content_digest), 14);
    assert_eq!(
        count(&v().canon_source),
        0,
        "no source path hangs on a unit any more"
    );
    // Twelve (row, unit) lifts: 3 + 3 + 2 from the first table, 2 + 1
    // from the second's, which the innermost reading lost whole, and 1
    // from the third's anchor-less row. Each states one reification per
    // anchor, one path per source of its own row, and — whatever it
    // lifted — its class and the unit it is an edge of.
    let rows: BTreeSet<String> = all.iter().flat_map(|u| citation_nodes(u)).collect();
    assert_eq!(rows.len(), 12);
    assert_eq!(on_citations(isotrip_markdown::RDF_REIFIES), 19);
    assert_eq!(
        on_citations(&v().canon_source),
        17,
        "3\u{d7}1 + 3\u{d7}2 + 2\u{d7}1 + 2\u{d7}2 + 1\u{d7}1 + 1\u{d7}1: the escaped pipe keeps both paths of the row that names two, and the anchor-less row keeps its one"
    );
    assert_eq!(
        on_citations(isotrip_markdown::RDF_TYPE),
        12,
        "one class per citation node, unconditionally"
    );
    assert_eq!(
        on_citations(&v().in_unit),
        12,
        "and one back-edge to the unit it is an edge of, likewise"
    );
    assert_eq!(
        integer(&claims[0], &v().byte_length),
        Some(GUIDE.len() as u64)
    );
    assert_eq!(
        object(&claims[0], &v().title).as_deref(),
        Some(&*format!("\"{TITLE}\"^^<{}>", v().dt_heading))
    );
}

#[test]
fn non_utf8_bytes_and_an_unwritable_source_id_refuse_typed() {
    let bad = slice_markdown(
        &SourceDocument {
            id: GUIDE_ID,
            bytes: &[0x23, 0x20, 0xFF],
        },
        &v1(),
    );
    assert!(matches!(
        bad,
        Err(MarkdownError::InvalidUtf8 { valid_up_to: 2 })
    ));
    let bad = slice_markdown(
        &SourceDocument {
            id: "https://example.org/with space",
            bytes: b"# x\n",
        },
        &v1(),
    );
    assert!(matches!(
        bad,
        Err(MarkdownError::InvalidSourceId { found: ' ' })
    ));
}

/// A profile's bound and overlap, with everything else declared.
pub(crate) fn bounded(max_bytes: usize, overlap: usize) -> Profile {
    let mut profile = v1();
    profile.max_bytes = max_bytes;
    profile.overlap = overlap;
    profile
}

pub(crate) fn slice_of(
    text: &str,
    id: &str,
    profile: &Profile,
) -> Result<Vec<Claim>, MarkdownError> {
    slice_markdown(
        &SourceDocument {
            id,
            bytes: text.as_bytes(),
        },
        profile,
    )
}

#[test]
fn a_bound_under_the_widest_scalar_refuses_and_a_bound_of_four_slices_a_four_byte_scalar() {
    let text = "# B\n\n\u{1f41a}\u{1f41a}\u{1f41a} tail\n";
    for max_bytes in [0, 3] {
        assert_eq!(
            slice_of(text, GUIDE_ID, &bounded(max_bytes, 0)),
            Err(MarkdownError::InvalidMaxBytes {
                max_bytes,
                least: 4
            })
        );
    }
    // The neighbouring bound is lawful, and it is exactly the width of
    // the scalar it must never cut.
    let claims = slice_of(text, GUIDE_ID, &bounded(4, 0)).expect("slices");
    let all = units(&claims);
    assert!(all.len() > 1, "the paragraph is over the bound and splits");
    assert_eq!(
        unescape(&object(all[0], &v().text).expect("text")),
        "\u{1f41a}",
        "a four-byte scalar fills the bound whole"
    );
    let mut rejoined = String::new();
    for unit in &all {
        let (start, end) = unit.span.expect("span");
        assert!(text.is_char_boundary(start as usize) && text.is_char_boundary(end as usize));
        assert!(end - start <= 4, "no piece is over the bound");
        rejoined.push_str(&unescape(&object(unit, &v().text).expect("text")));
    }
    assert_eq!(rejoined, "\u{1f41a}\u{1f41a}\u{1f41a} tail");
}

#[test]
fn an_overlap_at_the_bound_refuses_and_one_byte_under_it_slices() {
    let body: String = (0..10).map(|_| "abcdefghij\n").collect();
    let text = format!("# B\n\n{body}");
    assert_eq!(
        slice_of(&text, GUIDE_ID, &bounded(20, 20)),
        Err(MarkdownError::InvalidOverlap {
            overlap: 20,
            max_bytes: 20
        })
    );
    assert_eq!(
        slice_of(&text, GUIDE_ID, &bounded(20, 400)),
        Err(MarkdownError::InvalidOverlap {
            overlap: 400,
            max_bytes: 20
        })
    );
    // One byte under the bound is lawful, and the split still advances.
    let claims = slice_of(&text, GUIDE_ID, &bounded(20, 19)).expect("slices");
    let all = units(&claims);
    assert!(all.len() > 1, "the paragraph is over the bound and splits");
    let mut previous = 0;
    for unit in &all {
        let (start, end) = unit.span.expect("span");
        assert!(end - start <= 20, "no piece is over the bound");
        assert!(start >= previous, "every piece starts at or after the last");
        previous = start;
    }
    assert_eq!(
        all.last().and_then(|u| u.span).map(|s| s.1),
        Some(text.len() as u64 - 1),
        "the split reaches the end of the paragraph"
    );
}

#[test]
fn a_control_character_in_the_profile_name_refuses_and_a_worded_name_slices() {
    for (name, found) in [("a\nb", '\n'), ("a\u{7f}b", '\u{7f}'), ("a\tb", '\t')] {
        let mut profile = v1();
        profile.name = name.to_owned();
        assert_eq!(
            slice_of(THREE, GUIDE_ID, &profile),
            Err(MarkdownError::InvalidProfileName { found }),
            "the stage description states one fact per line"
        );
    }
    // A name of several words, spaces and all, is no threat to a line.
    let mut worded = v1();
    worded.name = "example slice md, first law".to_owned();
    let claims = slice_of(THREE, GUIDE_ID, &worded).expect("slices");
    assert_eq!(units(&claims).len(), 3);
    assert_eq!(
        object(&claims[0], &v().slice_profile).as_deref(),
        Some(&*format!(
            "\"{}:{}\"^^<{}>",
            worded.name,
            worded.contract_id().to_hex(),
            v().dt_profile
        ))
    );
}

#[test]
fn an_empty_source_id_refuses_and_an_absolute_one_slices() {
    assert_eq!(
        slice_of(THREE, "", &v1()),
        Err(MarkdownError::EmptySourceId),
        "<> is a relative reference, not a document"
    );
    let id = "https://example.org/doc/three";
    let claims = slice_of(THREE, id, &v1()).expect("slices");
    assert_eq!(claims[0].subject, id);
    assert_eq!(units(&claims).len(), 3);
}

/// A whole small document: a title, a headnote, a verse, and a
/// concordance row that cites it.
pub(crate) const MARKED: &str = "# T\n\nA headnote.\n\n1. One line.\n\n## Concordance\n\n| Verses | Canon source | Anchors |\n| --- | --- | --- |\n| 1 | `atlas/x.logic.ttl` | `a-one` |\n";

#[test]
fn a_leading_byte_order_mark_shifts_every_span_and_changes_no_structure() {
    let marked = format!("\u{feff}{MARKED}");
    let plain = slice(MARKED, &v1());
    let with_mark = slice(&marked, &v1());
    // The mark's own bytes are covered like every other byte — as one
    // structure claim the unmarked twin has no counterpart of, so the
    // graph still decodes back to the marked bytes exactly.
    assert_eq!(with_mark.len(), plain.len() + 1);
    let (mark_claims, with_mark): (Vec<Claim>, Vec<Claim>) = with_mark
        .into_iter()
        .partition(|c| c.kind == ClaimKind::Structure && c.span == Some((0, 3)));
    assert_eq!(mark_claims.len(), 1, "the mark is one structure node");
    assert_eq!(
        object(&mark_claims[0], &v().verbatim).as_deref(),
        Some(&*format!("\"\u{feff}\"^^<{}>", v().dt_verbatim)),
        "and that node carries the mark itself"
    );
    assert_eq!(
        object(&with_mark[0], &v().title),
        object(&plain[0], &v().title),
        "the first line is a heading, not a paragraph"
    );
    assert_eq!(sections(&plain).len(), 2);
    assert_eq!(sections(&with_mark).len(), 2);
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
    for (a, b) in plain.iter().zip(&with_mark).skip(1) {
        assert_eq!(a.kind, b.kind);
        let (a_start, a_end) = a.span.expect("span");
        let (b_start, b_end) = b.span.expect("span");
        assert_eq!(
            (b_start, b_end),
            (a_start + 3, a_end + 3),
            "the mark falls before every span"
        );
        let (a_pairs, b_pairs) = (pairs(a), pairs(b));
        assert_eq!(a_pairs.len(), b_pairs.len());
        for ((a_p, a_o), (b_p, b_o)) in a_pairs.iter().zip(&b_pairs) {
            assert_eq!(a_p, b_p);
            if minted.contains(a_p) {
                continue;
            }
            assert_eq!(a_o, b_o, "{a_p}");
        }
        assert_eq!(
            unescape_if_plain(a),
            unescape_if_plain(b),
            "a unit's literal is the verbatim bytes of its span"
        );
        // A citation is minted over the row's own line span, which the
        // mark moved too, so the node re-mints while the row it states
        // does not change at all.
        let (a_rows, b_rows) = (citation_nodes(a), citation_nodes(b));
        assert_eq!(a_rows.len(), b_rows.len());
        for (a_row, b_row) in a_rows.iter().zip(&b_rows) {
            assert_ne!(a_row, b_row, "the row's span is inside the citation's id");
            assert_eq!(
                citation_objects(a, a_row, &v().canon_source),
                citation_objects(b, b_row, &v().canon_source)
            );
        }
    }
    let cited = units(&with_mark)
        .into_iter()
        .find(|u| integer(u, &v().verse) == Some(1))
        .expect("verse 1");
    assert_eq!(
        objects(cited, &v().cites),
        vec![format!("\"a-one\"^^<{}>", v().dt_anchor)],
        "the concordance still lifts"
    );
    assert_eq!(
        object(cited, &v().lineage).as_deref(),
        Some(&*format!("\"T\"^^<{}>", v().dt_lineage))
    );
    assert_eq!(
        integer(&with_mark[0], &v().byte_length),
        Some(marked.len() as u64),
        "the document still counts its own bytes, the mark among them"
    );
}

/// A unit's verbatim literal, or none for a node that carries no text.
fn unescape_if_plain(claim: &Claim) -> Option<String> {
    object(claim, &v().text).map(|o| unescape(&o))
}

#[test]
fn a_byte_order_mark_after_the_first_byte_is_ordinary_content() {
    let text = "# T\n\nA line with \u{feff} inside it.\n\n\u{feff}## Not a heading\n";
    let claims = slice(text, &v1());
    assert_eq!(
        sections(&claims).len(),
        1,
        "only the opening mark is read as encoding"
    );
    let literals: Vec<String> = units(&claims)
        .iter()
        .map(|u| unescape(&object(u, &v().text).expect("text")))
        .collect();
    assert_eq!(
        literals,
        vec![
            "A line with \u{feff} inside it.".to_owned(),
            "\u{feff}## Not a heading".to_owned()
        ],
        "a mark inside the text is content, and a mark before a heading leaves a paragraph"
    );
    for unit in units(&claims) {
        let (start, end) = unit.span.expect("span");
        assert_eq!(
            unescape(&object(unit, &v().text).expect("text")),
            &text[start as usize..end as usize]
        );
    }
}
