// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::anchorless_rows::slice_of;
use crate::common::{
    CANON_BASE, GUIDE, GUIDE_ID, TITLE, object, sections, slice, small, units, v1,
};
use crate::leading_indent::{parses_whole, under_canon};
use crate::structure::typed_parts;
use crate::support::v;
use isotrip_markdown::{Claim, ClaimKind, Profile, STANDARD_NAMESPACE, Vocabulary};
use purrdf_core::rdfc12::{CanonHash, try_canonicalize_with};
use purrdf_rdf::parse_dataset;
use std::collections::{BTreeMap, BTreeSet};

// --- the designated namespace --------------------------------------------

#[test]
fn the_standard_vocabulary_is_the_designated_namespace_term_for_term_and_slices_a_document() {
    let standard = Vocabulary::standard().expect("the designated namespace derives one");
    standard.validate().expect("and it validates");
    assert_eq!(STANDARD_NAMESPACE, "https://w3id.org/purrdf/markdown#");
    assert_eq!(
        standard,
        Vocabulary::under(STANDARD_NAMESPACE).expect("a vocabulary"),
        "standard() is under(the designated namespace), field for field"
    );
    // Spot-checked term by term, so a renamed local name is caught here
    // and not only by the equality above.
    assert_eq!(standard.node_base, STANDARD_NAMESPACE);
    assert_eq!(
        standard.document_class,
        format!("{STANDARD_NAMESPACE}Document")
    );
    assert_eq!(standard.unit_class, format!("{STANDARD_NAMESPACE}Unit"));
    assert_eq!(standard.text, format!("{STANDARD_NAMESPACE}text"));
    assert_eq!(standard.cites, format!("{STANDARD_NAMESPACE}cites"));
    assert_eq!(
        standard.dt_lineage,
        format!("{STANDARD_NAMESPACE}lineagePath")
    );
    assert_eq!(
        standard.scalar_start,
        format!("{STANDARD_NAMESPACE}scalarStart")
    );
    assert_eq!(
        standard.scalar_end,
        format!("{STANDARD_NAMESPACE}scalarEnd")
    );
    assert_eq!(
        standard.content_digest,
        format!("{STANDARD_NAMESPACE}contentDigest")
    );
    // The predicate and the datatype of the same literal are two terms,
    // because the namespace is meant to be described: `heading` carries
    // a section's heading text and `headingText` types it.
    assert_eq!(standard.heading, format!("{STANDARD_NAMESPACE}heading"));
    assert_eq!(
        standard.dt_heading,
        format!("{STANDARD_NAMESPACE}headingText")
    );
    assert_ne!(standard.heading, standard.dt_heading);
    assert_eq!(standard.lineage, format!("{STANDARD_NAMESPACE}lineage"));
    assert_ne!(standard.lineage, standard.dt_lineage);
    // A document sliced under it parses as Turtle, whole.
    let profile = Profile::new("designated-md-v1", 1, standard);
    let claims = slice_of(GUIDE, GUIDE_ID, &profile).expect("slices");
    parses_whole(&claims);
    assert!(
        claims
            .iter()
            .all(|c| c.turtle.contains(STANDARD_NAMESPACE) || c.kind == ClaimKind::Document)
    );
    assert!(
        units(&claims)[0]
            .subject
            .starts_with(&format!("{STANDARD_NAMESPACE}unit:sha256:"))
    );
    // And it is its own profile: a vocabulary is inside the identity.
    assert_ne!(profile.contract_id().to_hex(), v1().contract_id().to_hex());
    assert!(
        String::from_utf8(profile.emission_bytes())
            .expect("utf8")
            .contains(&format!("vocabulary {STANDARD_NAMESPACE}\n"))
    );
}

/// The IRIs a run of claims writes, gathered by the **position** they
/// are written in: `class` for the object of an `rdf:type` line,
/// `predicate` for the predicate of a line — inside a reified triple
/// term as well as outside one — and `datatype` for the datatype IRI of
/// a typed literal.
///
/// It reads the rendered lines rather than the vocabulary, because the
/// question is about the bytes a consumer receives. Every line is one
/// N-Triples triple written by the crate's own writer, so the subject
/// and the predicate are the first two space-separated tokens and an
/// IRI never carries a space.
fn iris_by_role(claims: &[Claim]) -> BTreeMap<&'static str, BTreeSet<String>> {
    let bare = |token: &str| {
        token
            .trim_start_matches('<')
            .trim_end_matches('>')
            .to_owned()
    };
    let mut written: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
    for line in claims.iter().flat_map(|c| c.turtle.lines()) {
        let tokens: Vec<&str> = line.split(' ').collect();
        let predicate = bare(tokens[1]);
        if predicate == isotrip_markdown::RDF_TYPE {
            written.entry("class").or_default().insert(bare(tokens[2]));
        }
        written.entry("predicate").or_default().insert(predicate);
        if tokens[2] == "<<(" {
            // The predicate of the triple term a citation node reifies.
            written
                .entry("predicate")
                .or_default()
                .insert(bare(tokens[4]));
        }
        let mut rest = line;
        while let Some((_, tail)) = rest.split_once("^^<") {
            let (datatype, tail) = tail.split_once('>').expect("a datatype IRI closes");
            written
                .entry("datatype")
                .or_default()
                .insert(datatype.to_owned());
            rest = tail;
        }
    }
    written
}

/// No IRI the slicer writes is written in two positions: the classes,
/// the predicates and the datatypes of an emitted graph are three
/// disjoint sets of IRIs.
///
/// This is the property that lets the designated namespace be
/// *described*: no OWL or SHACL document can call one IRI an
/// `owl:DatatypeProperty` and an `rdfs:Datatype` at once, so a namespace
/// offered for interchange must never ask it to. It is asked of the
/// emitted bytes and over whatever roles the scan finds, rather than of
/// the two terms that once doubled up, so a term added later that reuses
/// a name fails here.
#[test]
fn no_iri_the_slicer_writes_is_both_a_predicate_and_a_datatype() {
    assert!(
        !GUIDE.contains("^^<"),
        "the fixture writes no `^^<` of its own, so every one in the output is a datatype"
    );
    let designated = Profile::new(
        "designated-md-v1",
        1,
        Vocabulary::standard().expect("the designated namespace derives one"),
    );
    let mut designated_canon = designated.clone();
    designated_canon.canon_base = Some(CANON_BASE.to_owned());
    for profile in [
        &designated,
        &designated_canon,
        &v1(),
        &under_canon(CANON_BASE),
        &small(),
    ] {
        let written = iris_by_role(&slice(GUIDE, profile));
        assert_eq!(
            written.keys().copied().collect::<Vec<_>>(),
            ["class", "datatype", "predicate"],
            "the guide exercises all three positions"
        );
        for (left_role, left) in &written {
            for (right_role, right) in &written {
                if left_role >= right_role {
                    continue;
                }
                let shared: Vec<&String> = left.intersection(right).collect();
                assert!(
                    shared.is_empty(),
                    "{left_role} and {right_role} share {shared:?} under {}",
                    profile.name
                );
            }
        }
        // The two that used to double up, named so the vector says what
        // it is guarding: the predicate and the datatype of the same
        // literal are two IRIs.
        let v = &profile.vocabulary;
        assert!(written["predicate"].contains(&v.heading));
        assert!(written["datatype"].contains(&v.dt_heading));
        assert!(written["predicate"].contains(&v.lineage));
        assert!(written["datatype"].contains(&v.dt_lineage));
    }
    // The neighbouring case, so the property above is not vacuous: a
    // caller is still sovereign over its own terms and may point a
    // datatype field at a predicate's IRI — this crate derives no such
    // vocabulary, and the scan sees it the moment one is emitted.
    let mut dual = v1();
    dual.vocabulary.dt_heading.clone_from(&v().heading);
    dual.vocabulary.dt_lineage.clone_from(&v().lineage);
    let written = iris_by_role(&slice(GUIDE, &dual));
    assert_eq!(
        written["predicate"]
            .intersection(&written["datatype"])
            .cloned()
            .collect::<Vec<String>>(),
        vec![v().heading, v().lineage],
        "the two roles a derived vocabulary no longer puts on one IRI"
    );
}

/// The heading and lineage literals of the designated namespace carry
/// their own datatype IRIs — `headingText` and `lineagePath`, neither of
/// which is a predicate — and the document they sit in still parses and
/// canonicalizes whole.
#[test]
fn the_designated_heading_and_lineage_literals_carry_their_own_datatypes() {
    let standard = Vocabulary::standard().expect("the designated namespace derives one");
    let profile = Profile::new("designated-md-v1", 1, standard.clone());
    let claims = slice(GUIDE, &profile);
    let datatype_of =
        |claim: &Claim, predicate: &str| object(claim, predicate).map(|term| typed_parts(&term).1);
    assert_eq!(
        datatype_of(&claims[0], &standard.title).as_deref(),
        Some(&*format!("{STANDARD_NAMESPACE}headingText")),
        "the document's title is a heading text"
    );
    let section = sections(&claims)[0];
    assert_eq!(
        object(section, &standard.heading).as_deref(),
        Some(&*format!("\"{TITLE}\"")),
        "a heading's words are the section's one plain literal"
    );
    assert_eq!(
        object(section, &standard.verbatim).map(|term| typed_parts(&term).1),
        Some(format!("{STANDARD_NAMESPACE}verbatimText")),
        "and its line's bytes stay typed beside them"
    );
    let lineages: Vec<(String, String)> = units(&claims)
        .iter()
        .filter_map(|u| object(u, &standard.lineage))
        .map(|term| typed_parts(&term))
        .collect();
    assert!(!lineages.is_empty(), "the guide's units sit under headings");
    for (lexical, datatype) in &lineages {
        assert_eq!(datatype, &format!("{STANDARD_NAMESPACE}lineagePath"));
        assert_ne!(lexical, "", "and a stated lineage is never the empty one");
    }
    assert!(
        lineages.iter().any(|(lexical, _)| lexical.contains(" > ")),
        "and a lineage is a path through the heading stack"
    );
    // Neither datatype is a predicate of the namespace.
    for datatype in [&standard.dt_heading, &standard.dt_lineage] {
        assert!(
            !claims
                .iter()
                .flat_map(|c| c.turtle.lines())
                .any(|line| line.split(' ').nth(1) == Some(&*format!("<{datatype}>"))),
            "{datatype} is written in no predicate position"
        );
    }
    // And the graph is still a graph.
    parses_whole(&claims);
    for claim in &claims {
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
            claim.turtle.lines().count()
        );
    }
}
