// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use isotrip_markdown::STANDARD_NAMESPACE;

// --- the specification ----------------------------------------------------

/// The specification the conformance clause names, read from the crate.
const SPEC: &str = include_str!("../../SPEC.md");

/// An **anti-rot pin**, and deliberately nothing more: every clause of
/// the specification this suite executes elsewhere is still *present* in
/// the specification, spelled the way the vectors were written against.
///
/// It catches a clause deleted, reworded past recognition, or quietly
/// weakened in an edit, and that is worth having — a law nobody can read
/// is not a law. What it cannot catch is the opposite failure, and no
/// reader should mistake it for conformance: **a specification can state
/// a clause the code does not implement, and every one of these
/// assertions will still pass.** Twice in this crate's history it did —
/// a clause about trimmed text, and a clause putting the canon base
/// outside a contract id — and this vector was green throughout both.
///
/// The clause-to-behaviour vectors are the ones that answer for the law
/// being *true*: §2 in
/// [`the_dialect_grammar_of_section_two_recognizes_exactly_what_it_states`],
/// §4.3 in
/// [`the_anchor_lift_concatenates_never_resolves_and_walks_every_row_of_the_table`],
/// and §5 in
/// [`the_preimage_section_five_states_mints_the_very_ids_the_slicer_emits`]
/// and its neighbours. Adding a clause here is cheap and proves nothing;
/// adding one there is the work.
#[test]
fn the_specification_still_states_every_clause_this_suite_pins_and_carries_no_process() {
    assert!(SPEC.starts_with("<!--"), "a license header opens it");
    for clause in [
        "Version 2.0.0-draft",
        "2026-09-11",
        STANDARD_NAMESPACE,
        "crates/markdown/tests/slicer.rs",
        // The split law, with the nuances the vectors pin.
        "at most `max_bytes` bytes",
        "the cut lands on that newline",
        "no piece carries it",
        "snapped backward to a line start",
        "never inside a scalar",
        "never across a heading",
        // The dialect and the concordance.
        "U+2042",
        // The leading-indent bound, both halves of it, and the tab
        // clause that keeps it total.
        "A line's **leading run** is its run of U+0020 SPACE characters",
        "leading run is **at most three** spaces",
        "A leading run reaching **four columns** opens indented code",
        "Tabs advance to four-column stops.",
        "Code is structural\ncover and opens no heading, movement or verse.",
        "the residual virtual indentation columns separately",
        "MUST NOT trim them from any of the three",
        "`## Concordance`",
        "lifts nothing here, and is not an error",
        // The two containment rules of the concordance, each of which
        // loses a row in silence when it is read the other way.
        "**Inside is containment (§1.1), not innermost.**",
        "at **any** depth",
        "### 4.1 The cell-escape law",
        "is a literal `|`",
        "is a literal `\\`",
        // The emission law, with the shapes the vectors pin.
        "<citation> rdf:reifies <<( <unit> <cites> <anchor> )>>",
        "the RDF 1.2 **triple term**",
        "only in **object** position",
        "MUST NOT emit `canonSource` on a unit",
        // The codec: the cover, the decode law, and the two literal
        // classes the split rests on.
        "### 11.3 The decode law",
        "**The round trip is normative.**",
        "**Plain means content, typed means bytes.**",
        "MUST NOT emit a plain literal\non any other node",
        "structure nodes may be adjacent",
        "A **structure node's IRI** is the same formula with",
        "MUST start **strictly before** the continuation",
        "overlap into legality",
        "An empty span covers nothing",
        "MUST be refused **even when the",
        "so a graph cannot buy an allocation with a number",
        "`verbatimStart`",
        "`verbatimText`",
        "ORDER BY ?start",
        "**snapshot codec, never an editing model**",
        "**merge-idempotent**",
        // One writer, and the predicate position inside it.
        "**The predicate position is an IRI position.**",
        "MUST NOT keep a second rendering",
        // The anchor lift, which is concatenation and never resolution.
        "**pure concatenation**",
        // The law that keeps a citation node attached to its unit, and
        // the row shape that has nothing else holding it there.
        "**A citation node is never an orphan.**",
        "MUST NOT make either one conditional",
        "**Zero is one of those numbers.**",
        "is reachable from the unit it is an edge of, in one step",
        "the DEL (U+007F)",
        "`scalarStart`",
        "`contentDigest`",
        "`xsd:hexBinary`",
        "`rdf:reifies`",
        // Identity: the two preimages, and which id addresses a node.
        "A **citation's IRI**",
        "**The chunking preimage** states only what decides where a unit starts",
        "**The emission preimage** is the chunking preimage **verbatim, as a",
        "two runs that agree on the id MUST agree on",
        // The canon base, inside the contract id and stated either way.
        "`canon base none`",
        "MUST NOT be left implied by a missing line",
        // The term set: inside the id beside the base, and every term of
        // it in one role.
        "the vocabulary, written as one base **and the local names\nderived under it**",
        "**No IRI of this term set is written in two roles.**",
        "MUST use these names and MUST NOT\ncollapse two of them into one",
        "`headingText`",
        "`lineagePath`",
        "both an `owl:DatatypeProperty` and an `rdfs:Datatype`",
        // Which id is field 3, and what a citation's identity carries.
        "Field 3 is the chunking id and MUST NOT be the contract id.",
        "triple terms the node reifies",
        // The cardinality: one node per lifting, and the reified set —
        // not one node per reified triple. Both halves are pinned,
        // because a sentence stating only the first is the one that
        // read two ways.
        "A citation node is a **reifier of one lifting**",
        "**every** cited edge that lifting produced — none,\none, or many",
        "tell apart two liftings that reify\n**different sets of terms**",
        "asserts edges no single document ever stated of it",
        "is still exactly one node, with exactly one\nidentity",
        "a row naming five anchors on\none verse is **one** citation carrying five reified terms",
        "One node per (row, unit) — **exactly one**,",
        "a row of two anchors gives **one** node carrying **two**",
        "MUST NOT split it into\n   two nodes, one per reified triple",
        // The three identities, and the law that verifies a chunk.
        "### 5.1 The three identities, and the verification law",
        "NOT write the contract id or the chunking id where a chunking-stage id is",
        "carrying **the\nchunking preimage** as its parameters",
        "The **verification law** for such a chunk is",
        // Ordering, provenance, conformance, determinism.
        "rdf:Seq",
        // Provenance guidance: the recommendation is only usable if it
        // names the term, and only honest if it says the namespace does
        // not resolve yet. A bare ontology name pins nothing.
        "`https://blackcatinformatics.ca/logic/Plan`",
        "<https://blackcatinformatics.ca/gmeow/slices/logic>",
        "`logic:planSuccessMode`",
        "the slice it is defined in is a provable layer",
        "PROV-O is not a rival here.",
        "gives up no PROV interoperability",
        "not yet publicly dereferenceable",
    ] {
        assert!(SPEC.contains(clause), "the specification states {clause:?}");
    }
    // Process lives where process lives, and that is not in the repository.
    for token in ["PR #", "issue #", "Issue #", "pull request"] {
        assert!(!SPEC.contains(token), "no process reference: {token:?}");
    }
}
