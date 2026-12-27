// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::support::v;
use isotrip_markdown::{
    Claim, ClaimKind, Document, Profile, SourceDocument, analyze, slice_markdown,
};

/// A guide of numbered verses with movement markers, nested headings,
/// multi-byte scalars, oversize units, and a concordance table: the
/// authored shape the slicer was written against.
pub(crate) const GUIDE: &str = include_str!("../fixtures/field-guide.md");
pub(crate) const GUIDE_ID: &str = "https://example.org/doc/field-guide";
/// The guide sliced under the declared profile below: the claims this
/// crate must reproduce byte for byte.
pub(crate) const GUIDE_GOLDEN: &str = include_str!("../fixtures/field-guide.nt");
/// The same, with a canon base declared.
pub(crate) const GUIDE_GOLDEN_CANON: &str = include_str!("../fixtures/field-guide.canon.nt");
pub(crate) const PROFILE_NAME: &str = "example-slice-md-v1";
pub(crate) const CANON_BASE: &str = "https://example.org/canon#";
pub(crate) const TITLE: &str = "A Field Guide to the Marrow Archipelago";

/// The declared profile: the goldens are minted under it.
pub(crate) fn v1() -> Profile {
    Profile::new(PROFILE_NAME, 1, v())
}

/// The same law under a reduced bound, so the fixture's long units
/// split.
pub(crate) fn small() -> Profile {
    let mut profile = v1();
    profile.max_bytes = 200;
    profile.overlap = 40;
    profile
}

/// The triple terms a row's lift onto one unit reifies, written as the
/// graph writes them: `<<( <unit> <cites> <anchor> )>>`, the anchor
/// being the IRI `base ++ anchor` under a declared canon base and a
/// typed literal under none.
///
/// It is spelled out here rather than borrowed from the crate, because
/// it is the field a consumer re-deriving a citation node has to build
/// for itself out of the row, the unit and the profile it holds. The
/// guide's anchors need no escaping, so the plain format is the
/// canonical one.
pub(crate) fn reified_terms(
    row: &isotrip_markdown::Citation,
    profile: &Profile,
    unit: &str,
) -> Vec<String> {
    row.anchors()
        .iter()
        .map(|anchor| {
            let object = match &profile.canon_base {
                Some(base) => format!("<{base}{anchor}>"),
                None => format!("\"{anchor}\"^^<{}>", profile.vocabulary.dt_anchor),
            };
            format!("<<( <{unit}> <{}> {object} )>>", profile.vocabulary.cites)
        })
        .collect()
}

pub(crate) fn slice(text: &str, profile: &Profile) -> Vec<Claim> {
    slice_markdown(
        &SourceDocument {
            id: GUIDE_ID,
            bytes: text.as_bytes(),
        },
        profile,
    )
    .expect("slices")
}

/// Every claim of the guide under a profile, concatenated: the shape a
/// golden records.
pub(crate) fn rendered(profile: &Profile) -> String {
    slice(GUIDE, profile)
        .iter()
        .map(|c| c.turtle.as_str())
        .collect()
}

/// `(predicate, object)` pairs of the lines a claim states about **its
/// own** node, objects as rendered. A claim's lines are sorted bytewise,
/// so repeated predicates come back in object order.
///
/// A unit's claim also carries the triples of the citation nodes minted
/// for the concordance rows that lifted onto it; those are
/// [`citation_triples`], and
/// [`every_line_of_a_claim_is_its_own_node_or_a_citation_of_it`] is what
/// keeps this split from hiding a line neither reader looks at.
pub(crate) fn pairs(claim: &Claim) -> Vec<(String, String)> {
    let prefix = format!("<{}> ", claim.subject);
    claim
        .turtle
        .lines()
        .filter_map(|line| line.strip_prefix(&prefix))
        .map(|rest| {
            let rest = rest.strip_suffix(" .").expect("terminator");
            let (p, o) = rest.split_once(' ').expect("predicate then object");
            (
                p.trim_start_matches('<').trim_end_matches('>').to_owned(),
                o.to_owned(),
            )
        })
        .collect()
}

/// `(subject, predicate, object)` of every line of a claim whose
/// subject is **not** the claim's own node: exactly the citation edges
/// of a unit.
pub(crate) fn citation_triples(claim: &Claim) -> Vec<(String, String, String)> {
    let prefix = format!("<{}> ", claim.subject);
    claim
        .turtle
        .lines()
        .filter(|line| !line.starts_with(&prefix))
        .map(|line| {
            let rest = line.strip_suffix(" .").expect("terminator");
            let (s, rest) = rest.split_once("> ").expect("a subject, then the rest");
            let (p, o) = rest.split_once(' ').expect("predicate then object");
            (
                s.trim_start_matches('<').to_owned(),
                p.trim_start_matches('<').trim_end_matches('>').to_owned(),
                o.to_owned(),
            )
        })
        .collect()
}

/// The objects a citation node states under a predicate, in the order
/// the claim's sorted lines give them.
pub(crate) fn citation_objects(claim: &Claim, citation: &str, predicate: &str) -> Vec<String> {
    citation_triples(claim)
        .into_iter()
        .filter(|(s, p, _)| s == citation && p == predicate)
        .map(|(_, _, o)| o)
        .collect()
}

/// The citation nodes a claim carries, in first-seen order, without
/// repeats.
pub(crate) fn citation_nodes(claim: &Claim) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (subject, _, _) in citation_triples(claim) {
        if !out.contains(&subject) {
            out.push(subject);
        }
    }
    out
}

pub(crate) fn object(claim: &Claim, predicate: &str) -> Option<String> {
    pairs(claim)
        .into_iter()
        .find(|(p, _)| p == predicate)
        .map(|(_, o)| o)
}

pub(crate) fn objects(claim: &Claim, predicate: &str) -> Vec<String> {
    pairs(claim)
        .into_iter()
        .filter(|(p, _)| p == predicate)
        .map(|(_, o)| o)
        .collect()
}

pub(crate) fn integer(claim: &Claim, predicate: &str) -> Option<u64> {
    object(claim, predicate).map(|o| {
        o.split_once("\"^^")
            .expect("typed")
            .0
            .trim_start_matches('"')
            .parse()
            .expect("integer")
    })
}

pub(crate) fn unescape(literal: &str) -> String {
    let inner = literal
        .strip_prefix('"')
        .and_then(|l| l.strip_suffix('"'))
        .expect("plain literal");
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                out.push(
                    char::from_u32(u32::from_str_radix(&hex, 16).expect("hex")).expect("char"),
                );
            }
            other => panic!("unexpected escape {other:?}"),
        }
    }
    out
}

pub(crate) fn units(claims: &[Claim]) -> Vec<&Claim> {
    claims
        .iter()
        .filter(|c| c.kind == ClaimKind::Unit)
        .collect()
}

pub(crate) fn sections(claims: &[Claim]) -> Vec<&Claim> {
    claims
        .iter()
        .filter(|c| c.kind == ClaimKind::Section)
        .collect()
}

/// A claim's byte span as offsets into the text it was sliced from.
pub(crate) fn span_of(claim: &Claim) -> (usize, usize) {
    let (start, end) = claim.span.expect("span");
    (start as usize, end as usize)
}

/// The lexical form of a typed literal object, without its datatype.
pub(crate) fn typed_value(claim: &Claim, predicate: &str) -> Option<String> {
    object(claim, predicate).map(|o| {
        o.split_once("\"^^")
            .expect("typed")
            .0
            .trim_start_matches('"')
            .to_owned()
    })
}

/// The lexical form of a **plain** literal object — a heading's words —
/// refusing a typed one: plainness is the assertion, not a formatting
/// detail, because plain is what a text index selects on.
pub(crate) fn plain_value(claim: &Claim, predicate: &str) -> Option<String> {
    object(claim, predicate).map(|o| {
        assert!(!o.contains("\"^^"), "a plain literal carries no datatype");
        // One quote from each end and exactly one, so words that
        // themselves begin or end with a quote come back whole — and a
        // language-tagged literal, which ends past its closing quote,
        // fails the strip and the test with it.
        o.strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .expect("a plain literal sits between one pair of quotes")
            .to_owned()
    })
}

/// The continuation chains of a slice: the pieces of one unit in order,
/// a new chain opening at every piece that continues nothing. A unit
/// that never split is a chain of one.
pub(crate) fn chains(claims: &[Claim]) -> Vec<Vec<&Claim>> {
    let mut out: Vec<Vec<&Claim>> = Vec::new();
    for unit in units(claims) {
        if object(unit, &v().continues).is_some() {
            out.last_mut()
                .expect("a continuation follows the piece it continues")
                .push(unit);
        } else {
            out.push(vec![unit]);
        }
    }
    out
}

/// Whether a section claim is a movement marker rather than a heading.
pub(crate) fn is_movement(claim: &Claim) -> bool {
    object(claim, isotrip_markdown::RDF_TYPE).as_deref()
        == Some(&*format!("<{}>", v().movement_class))
}

/// Every split unit the very next claim of the document is an ATX
/// heading for, paired with that heading.
#[expect(
    clippy::match_same_arms,
    reason = "each claim kind keeps its own arm and comment"
)]
pub(crate) fn split_chains_before_a_heading(claims: &[Claim]) -> Vec<(Vec<&Claim>, &Claim)> {
    let mut out = Vec::new();
    let mut chain: Vec<&Claim> = Vec::new();
    for claim in claims {
        match claim.kind {
            ClaimKind::Unit => {
                if object(claim, &v().continues).is_none() {
                    chain.clear();
                }
                chain.push(claim);
            }
            ClaimKind::Section => {
                if chain.len() > 1 && !is_movement(claim) {
                    out.push((std::mem::take(&mut chain), claim));
                }
                chain.clear();
            }
            ClaimKind::Document => {}
            // Structure claims are the bytes *between* things — the cut
            // newline inside a chain, the blank run before the heading —
            // and neither open nor close a chain of pieces.
            ClaimKind::Structure => {}
        }
    }
    out
}

/// The model of a document under a profile.
pub(crate) fn model<'a>(text: &'a str, profile: &Profile) -> Document<'a> {
    analyze(
        &SourceDocument {
            id: GUIDE_ID,
            bytes: text.as_bytes(),
        },
        profile,
    )
    .expect("analyzes")
}
