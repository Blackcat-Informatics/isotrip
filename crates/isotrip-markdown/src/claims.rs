// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The claim projection: a [`Document`] to one claim per node, each
//! claim the node's triples as sorted N-Triples lines, under the
//! profile that document carries.
//!
//! The profile is read off the document rather than passed in, which is
//! what makes this module total: every law it applies is a law
//! [`analyze`](crate::analyze) already answered for on these very bytes.
//!
//! Dialect-independent, and still a *projection*: the model is the
//! finding and this is one view of it. What the view no longer drops is
//! the pairing inside a concordance row — a row's lift onto a unit is
//! its own node, and its sources hang on that node rather than on the
//! unit — and a unit's scalar offsets and content digest, which are
//! emitted as data. What stays only in the model is the part that names
//! no node at all: the rows that lifted nothing, the rows too malformed
//! to read, and a unit's surrounding context.
//!
//! Every citation node states its class and the unit it is an edge of,
//! and states them *unconditionally*. A row that named source paths and
//! no anchors mints a node that reifies nothing, and without those two
//! lines nothing in the graph would point at it: its sources would be
//! emitted and unreachable, which is the silent drop in its quietest
//! spelling. Two lines per citation node on every document is the price,
//! and it is stated plainly here because it is paid on every document.
//!
//! Every term this module writes goes through the canonical writers:
//! `purrdf-core`'s [`emit_term`], and for the subject and predicate of a
//! line the IRI writer it uses ([`write_iri_for`]). The crate's escaping is
//! the kernel's escaping by construction rather than by resemblance.

use purrdf_core::embedding::ChunkingContractId;
use purrdf_core::{ContentDigest, RdfLiteral, RdfTerm, RdfTriple, emit_term};
use purrdf_lex::iri_escape::Carrier;
use purrdf_lex::term_syntax::write_iri_for;

use crate::identity::{SECTION_KIND, UNIT_KIND, citation_iri, node_iri_of_digest, structure_iri};
use crate::model::{Citation, Document, Section, Span};
use crate::profile::{Profile, Vocabulary};
use crate::{Claim, ClaimKind};

/// Projects an analyzed document into claims under the law it was
/// admitted under: [`Document::profile`], and no other.
///
/// Infallible, and the document's own shape is what makes it so. A
/// [`Document`] can only be obtained from [`analyze`](crate::analyze),
/// which has already answered for the profile's vocabulary, its
/// constants, the source id, the encoding, and every concordance anchor
/// the document names under that profile's canon base — and it *keeps*
/// that profile, so the law answered for and the law applied here are
/// the same value. There is nothing left to refuse and nothing left to
/// pass in.
///
/// That the projection takes no profile is the whole of the guarantee.
/// A second profile would be a second law — a different vocabulary, a
/// different bound, a different canon base — asked of a document that
/// was never checked against it, and an anchor admitted as a literal
/// because no base was declared would mint an unchecked IRI the moment
/// one was. The argument does not exist, so neither does that.
///
/// Claims come in document order: the document node first, then
/// sections, units and structure nodes interleaved as they occur.
#[must_use]
pub fn render(document: &Document<'_>) -> Vec<Claim> {
    let mut claims = Vec::with_capacity(
        1 + document.sections().len() + document.units().len() + document.structures().len(),
    );
    let Ok(()) = visit_claims(document, |claim| {
        claims.push(claim);
        Ok::<(), std::convert::Infallible>(())
    });
    claims
}

/// Visit claims in source order. Discard provisional output on error.
/// # Errors
/// Stop and return the first visitor refusal.
#[expect(
    clippy::too_many_lines,
    reason = "Keep the ordered validation steps together with their shared cursor and error positions."
)]
pub fn visit_claims<E>(
    document: &Document<'_>,
    mut visit: impl FnMut(Claim) -> Result<(), E>,
) -> Result<(), E> {
    let profile = document.profile();
    // The **chunking** id, which is the third field of every node
    // preimage: a node is addressed by the law that cut it, not by the
    // law that words it, so a new vocabulary or a newly declared canon
    // base describes the same nodes rather than minting new ones. The
    // wider law still reaches the graph — as the `sliceProfile` literal
    // of the document node, through [`Profile::label`].
    let contract = profile.chunking_id();
    let source = document.source();
    let section_iris: Vec<String> = document
        .sections()
        .iter()
        .map(|s| {
            let span = s.heading_span();
            node_iri_of_digest(
                &profile.vocabulary,
                SECTION_KIND,
                document.id(),
                &contract,
                span.start,
                span.end,
                &ContentDigest::of(&source.as_bytes()[span.range()]),
            )
        })
        .collect();
    let unit_iris: Vec<String> = document
        .units()
        .iter()
        .map(|u| {
            node_iri_of_digest(
                &profile.vocabulary,
                UNIT_KIND,
                document.id(),
                &contract,
                u.span().start,
                u.span().end,
                &u.digest(),
            )
        })
        .collect();
    let structure_iris: Vec<String> = document
        .structures()
        .iter()
        .map(|span| {
            // Minted through the same public formula a consumer holds
            // (`structure_iri`), not a parallel spelling of it: the
            // model keeps no digest for a structure span, so the
            // public route costs exactly what the digest form would.
            structure_iri(
                &profile.vocabulary,
                document.id(),
                &contract,
                span.start,
                span.end,
                document.structure_text(*span).as_bytes(),
            )
        })
        .collect();
    // Index borrowed rows. A wide row has one handle per matched verse,
    // and its reified terms live only while spelling the current claim.
    let count = document.citations().iter().map(|r| r.lifted().len()).sum();
    let mut matches = Vec::with_capacity(count);
    for row in document.citations() {
        matches.extend(row.lifted().iter().map(|&(_, unit)| (unit, row)));
    }
    matches.sort_unstable_by_key(|&(unit, _)| unit);
    let mut citations = matches.as_slice();

    visit(document_claim(document))?;
    let mut sections = document.sections().iter().enumerate().peekable();
    let mut units = document.units().iter().enumerate().peekable();
    let mut structures = document.structures().iter().enumerate().peekable();
    // Document order: whichever of the next section, the next unit and
    // the next structure span starts first. The tie order is section
    // before unit before structure, though only a section and a unit
    // can actually tie: a structure span is the complement of the other
    // two, so no covered offset opens one.
    loop {
        let starts = [
            sections.peek().map(|(_, s)| s.span().start),
            units.peek().map(|(_, u)| u.span().start),
            structures.peek().map(|(_, span)| span.start),
        ];
        let Some(which) = starts
            .iter()
            .enumerate()
            .filter_map(|(kind, start)| start.map(|at| (at, kind)))
            .min()
            .map(|(_, kind)| kind)
        else {
            break;
        };
        match which {
            0 => {
                if let Some((i, section)) = sections.next() {
                    visit(section_claim(
                        document.id(),
                        &profile.vocabulary,
                        document.source(),
                        section,
                        &section_iris,
                        i,
                    ))?;
                }
            }
            1 => {
                if let Some((i, _)) = units.next() {
                    let (cites, rest) =
                        citations.split_at(citations.partition_point(|&(unit, _)| unit == i));
                    citations = rest;
                    visit(unit_claim(
                        document,
                        &contract,
                        &unit_iris,
                        &section_iris,
                        i,
                        cites,
                    ))?;
                }
            }
            _ => {
                if let Some((i, span)) = structures.next() {
                    visit(structure_claim(
                        document.id(),
                        &profile.vocabulary,
                        &structure_iris[i],
                        *span,
                        document.structure_text(*span),
                    ))?;
                }
            }
        }
    }
    // No verification here, and none needed: a `Document` cannot exist
    // without having passed the write-side cover check in
    // [`analyze`](crate::analyze) — in every build — so the spans this
    // projection just rendered are ones the decode law already
    // accepted against these very bytes.
    Ok(())
}

/// One concordance row's lift onto one unit: the node that keeps the
/// row's own anchors beside the row's own sources.
struct CitationEdge<'d> {
    /// The edge's content-addressed node IRI.
    iri: String,
    /// The row's canon source paths, in the order the row wrote them.
    sources: &'d [String],
    /// The row's anchors as the **objects the graph carries**, written
    /// in the order the row wrote them: the IRI `base ++ anchor` under a
    /// declared canon base, the anchor as a typed literal under none.
    /// These are the objects of the unit's asserted `cites` edges.
    anchors: Vec<String>,
    /// The triple terms this node reifies, one per anchor and in the
    /// same order: `<<( <unit> <cites> <anchor> )>>`, rendered.
    ///
    /// Rendered once, here, and then stated twice — as the object of
    /// this node's `rdf:reifies` line, and as a field of this node's own
    /// identity. Rendering it once is what keeps what the node *is* and
    /// what the node *says* from parting company.
    reified: Vec<String>,
}

/// Bound the canonical escapes in a typed literal, including its delimiters.
fn literal_bytes(value: &str, datatype: &str) -> usize {
    value.chars().fold(datatype.len() + 6, |total, c| {
        total.saturating_add(match c {
            '"' | '\\' => 2,
            c if c.is_control() => 6,
            c => c.len_utf8(),
        })
    })
}

/// Bound the storage and work repeated for each verse the row matches.
/// A rendered anchor and its triple term stay live while the framed row
/// and triple terms are copied and hashed for the citation identity.
pub(super) fn edge_cost(
    row: &crate::dialect::RawRow,
    profile: &Profile,
    id: &str,
) -> (usize, usize) {
    let v = &profile.vocabulary;
    let kind = crate::identity::CITATION_KIND.as_str().len();
    let digest = size_of::<[u8; 32]>();
    let suffix = crate::DIGEST_ALGORITHM.len() + 2 + 2 * digest;
    let node = v.node_base.len() + kind + suffix;
    let unit = v.node_base.len() + UNIT_KIND.as_str().len() + suffix;
    // Seven framed fields, including two offsets and two digests.
    let identity = 7 * 8 + kind + id.len() + 16 + 2 * digest + crate::DIGEST_ALGORITHM.len();
    let mut framed = (row.end - row.start).saturating_add(16 + unit);
    let mut terms = 0_usize;
    let mut lines =
        2 * node + crate::RDF_TYPE.len() + v.citation_class.len() + v.in_unit.len() + unit + 22;
    for anchor in &row.anchors {
        let object = profile.canon_base.as_ref().map_or_else(
            || literal_bytes(anchor, &v.dt_anchor),
            |base| base.len() + anchor.len() + 2,
        );
        let reified = object.saturating_add(unit + v.cites.len() + 14);
        framed = framed.saturating_add(8).saturating_add(reified);
        terms = terms.saturating_add(object).saturating_add(reified);
        lines = lines
            .saturating_add(unit + v.cites.len() + node + crate::RDF_REIFIES.len() + 18)
            .saturating_add(object)
            .saturating_add(reified);
    }
    for path in &row.sources {
        let object = literal_bytes(path, &v.dt_path);
        terms = terms.saturating_add(object);
        lines = lines
            .saturating_add(node + v.canon_source.len() + 9)
            .saturating_add(object);
    }
    let preimages = framed.saturating_add(identity);
    // The writer builds terms, copies them to sorted lines and joins the claim.
    let copies = terms.saturating_add(lines).saturating_mul(2);
    let work = copies.saturating_add(preimages.saturating_mul(2));
    let strings = row
        .anchors
        .len()
        .saturating_mul(4)
        .saturating_add(row.sources.len())
        .saturating_add(3);
    let scratch = copies
        .saturating_add(preimages)
        .saturating_add(strings.saturating_mul(size_of::<String>()))
        .saturating_add(size_of::<(usize, &Citation)>());
    (work, scratch)
}

fn citation_edge<'d>(
    row: &'d Citation,
    document: &Document<'_>,
    contract: &ChunkingContractId,
    me: &str,
) -> CitationEdge<'d> {
    let profile = document.profile();
    let vocabulary = &profile.vocabulary;
    let span = row.span();
    let line = &document.source().as_bytes()[span.range()];
    let mut anchors = Vec::with_capacity(row.anchors().len());
    let mut reified = Vec::with_capacity(row.anchors().len());
    for anchor in row.anchors() {
        let object = match &profile.canon_base {
            Some(base) => RdfTerm::Iri(format!("{base}{anchor}")),
            None => typed_term(anchor, &vocabulary.dt_anchor),
        };
        anchors.push(emit_term(&object));
        reified.push(emit_term(&RdfTerm::triple(RdfTriple::new(
            RdfTerm::Iri(me.to_owned()),
            vocabulary.cites.as_str(),
            object,
        ))));
    }
    CitationEdge {
        iri: citation_iri(
            vocabulary,
            document.id(),
            contract,
            span.start,
            span.end,
            line,
            me,
            &reified,
        ),
        sources: row.sources(),
        anchors,
        reified,
    }
}

fn document_claim(document: &Document<'_>) -> Claim {
    let profile = document.profile();
    let v = &profile.vocabulary;
    let id = document.id();
    let mut lines = vec![
        triple(id, crate::RDF_TYPE, &iri(&v.document_class)),
        triple(
            id,
            &v.source_digest,
            &typed(
                &format!(
                    "sha256:{}",
                    ContentDigest::of(document.source().as_bytes()).to_hex()
                ),
                &v.dt_digest,
            ),
        ),
        triple(id, &v.media_type, &typed("text/markdown", &v.dt_media)),
        triple(id, &v.byte_length, &integer(document.byte_length())),
        triple(
            id,
            &v.slice_profile,
            &typed(&profile.label(), &v.dt_profile),
        ),
    ];
    if let Some(title) = document.title() {
        lines.push(triple(id, &v.title, &typed(title, &v.dt_heading)));
    }
    claim(lines, id.to_owned(), ClaimKind::Document, None)
}

#[expect(
    clippy::string_slice,
    reason = "Token and line spans use UTF-8 boundaries in the original source."
)]
fn section_claim(
    document_id: &str,
    v: &Vocabulary,
    source: &str,
    s: &Section,
    iris: &[String],
    i: usize,
) -> Claim {
    let me = &iris[i];
    let class = if s.is_movement() {
        &v.movement_class
    } else {
        &v.section_class
    };
    let span = s.span();
    let heading_span = s.heading_span();
    let heading_line = &source[heading_span.range()];
    let mut lines = {
        let (heading_start, heading_end) = (integer(heading_span.start), integer(heading_span.end));
        vec![
            triple(me, crate::RDF_TYPE, &iri(class)),
            triple(me, &v.in_document, &iri(document_id)),
            triple(me, &v.level, &integer(u64::from(s.level()))),
            triple(me, &v.ordinal, &integer(s.ordinal())),
            // The heading's words, as the one plain literal of the section:
            // a chapter title is the densest content a document carries,
            // and a plain-literal index that cannot answer for it would
            // report absence for text the graph holds. The marks, the
            // whitespace and the newline stay in the typed verbatim line
            // below, so the index sees the words and not a byte of
            // structure.
            triple(me, &v.heading, &literal(s.heading())),
            triple(me, &v.byte_start, &integer(span.start)),
            triple(me, &v.byte_end, &integer(span.end)),
            // The heading line itself, byte for byte — the marks, the
            // leading spaces, the `\r` of a CRLF document — over its own
            // span, which is the section's identity span. Typed, never
            // plain: the words a search index sees stay exactly one plain
            // literal per unit, and a heading line is not a unit.
            triple(me, &v.verbatim, &typed(heading_line, &v.dt_verbatim)),
            triple(me, &v.verbatim_start, &heading_start),
            triple(me, &v.verbatim_end, &heading_end),
        ]
    };
    if let Some(p) = s.parent() {
        lines.push(triple(me, &v.parent, &iri(&iris[p])));
    }
    claim(
        lines,
        me.clone(),
        ClaimKind::Section,
        Some((span.start, span.end)),
    )
}

/// One structure node: a maximal run of bytes no unit span and no
/// heading line covers, carried verbatim so the graph decodes back to
/// the source. It states its verbatim span twice over — as its own
/// `byteStart`/`byteEnd` and as the `verbatimStart`/`verbatimEnd` the
/// literal quotes — so a decoder reads every verbatim literal by one
/// rule, whatever node carries it, and never dispatches on a class.
fn structure_claim(document_id: &str, v: &Vocabulary, me: &str, span: Span, text: &str) -> Claim {
    let lines = {
        let (start, end) = (integer(span.start), integer(span.end));
        vec![
            triple(me, crate::RDF_TYPE, &iri(&v.structure_class)),
            triple(me, &v.in_document, &iri(document_id)),
            triple(me, &v.byte_start, &start),
            triple(me, &v.byte_end, &end),
            triple(me, &v.verbatim, &typed(text, &v.dt_verbatim)),
            triple(me, &v.verbatim_start, &start),
            triple(me, &v.verbatim_end, &end),
        ]
    };
    claim(
        lines,
        me.to_owned(),
        ClaimKind::Structure,
        Some((span.start, span.end)),
    )
}

fn unit_claim(
    document: &Document<'_>,
    contract: &ChunkingContractId,
    unit_iris: &[String],
    section_iris: &[String],
    i: usize,
    cites: &[(usize, &Citation)],
) -> Claim {
    let u = &document.units()[i];
    let document_id = document.id();
    let v = &document.profile().vocabulary;
    let me = &unit_iris[i];
    let span = u.span();
    let scalars = u.scalar_span();
    let mut lines = vec![
        triple(me, crate::RDF_TYPE, &iri(&v.unit_class)),
        triple(me, &v.text, &literal(u.quote())),
        triple(me, &v.in_document, &iri(document_id)),
        triple(me, &v.ordinal, &integer(u.ordinal())),
        triple(me, &v.byte_start, &integer(span.start)),
        triple(me, &v.byte_end, &integer(span.end)),
        triple(me, &v.scalar_start, &integer(scalars.start)),
        triple(me, &v.scalar_end, &integer(scalars.end)),
        triple(
            me,
            &v.content_digest,
            &typed(&u.digest().to_hex(), crate::XSD_HEX_BINARY),
        ),
    ];
    if let Some(s) = u.section() {
        lines.push(triple(me, &v.in_section, &iri(&section_iris[s])));
    }
    if let Some(number) = u.verse() {
        lines.push(triple(me, &v.verse, &integer(number)));
    }
    if !u.lineage().is_empty() {
        lines.push(triple(
            me,
            &v.lineage,
            &typed(&u.lineage().join(" > "), &v.dt_lineage),
        ));
    }
    if let Some(p) = u.continues() {
        lines.push(triple(me, &v.continues, &iri(&unit_iris[p])));
    }
    for &(_, row) in cites {
        let edge = citation_edge(row, document, contract, me);
        // What the node is, and what it belongs to — stated for every
        // citation node, whatever its row lifted. A row that named
        // sources and no anchors reifies nothing, so these two lines are
        // the only thing between its node and an orphan: a consumer
        // walking out from the unit would otherwise never reach it, and
        // the row's sources would be in the graph and out of reach.
        lines.push(triple(&edge.iri, crate::RDF_TYPE, &iri(&v.citation_class)));
        lines.push(triple(&edge.iri, &v.in_unit, &iri(me)));
        // The asserted edge and the triple term the row's node reifies,
        // both read off values rendered once in `citation_edge` — and
        // the triple term is the very value the node's own identity was
        // taken over, so what it is and what it says cannot part
        // company however an anchor is spelled.
        for (object, reified) in edge.anchors.iter().zip(&edge.reified) {
            lines.push(triple(me, &v.cites, object));
            lines.push(triple(&edge.iri, crate::RDF_REIFIES, reified));
        }
        for path in edge.sources {
            lines.push(triple(&edge.iri, &v.canon_source, &typed(path, &v.dt_path)));
        }
    }
    claim(
        lines,
        me.clone(),
        ClaimKind::Unit,
        Some((span.start, span.end)),
    )
}

fn claim(
    mut lines: Vec<String>,
    subject: String,
    kind: ClaimKind,
    span: Option<(u64, u64)>,
) -> Claim {
    lines.sort_unstable();
    lines.dedup();
    let mut turtle = String::with_capacity(lines.iter().map(|l| l.len() + 1).sum());
    for line in lines {
        turtle.push_str(&line);
        turtle.push('\n');
    }
    Claim {
        turtle,
        subject,
        kind,
        span,
    }
}

/// One N-Triples line, its object already rendered.
///
/// **The predicate position is an IRI position**, so it is written by
/// [`write_iri_for`] exactly as the subject is: the writer [`emit_term`]
/// spells an IRI with, appending straight to the line so that neither term
/// is held beside it. Every predicate this module writes
/// is a validated absolute IRI — a vocabulary field
/// [`Vocabulary::validate`](crate::Vocabulary::validate) answered for, or
/// one of the standard's own constants — so the canonical writer escapes
/// nothing here and the two spellings agree on every byte.
///
/// They are still one spelling and not two, which is the point of the
/// specification's §11.2: a second rendering of the IRI rule standing
/// beside the canonical writer is invisible until the day a document
/// carries the one character the two disagree about, and by then it has
/// been emitting a graph nobody can read. The cost of keeping one writer
/// is a rendering that is provably the identity; the cost of keeping two
/// is a defect that cannot be seen.
fn triple(subject: &str, predicate: &str, object: &str) -> String {
    // An admitted IRI needs no escape, so each is spelled as itself between
    // `<` and `>`, and the line is reserved at its final length.
    let mut line = String::with_capacity(subject.len() + predicate.len() + object.len() + 8);
    write_iri_for(subject, Carrier::Xml, &mut line);
    line.push(' ');
    write_iri_for(predicate, Carrier::Xml, &mut line);
    for part in [" ", object, " ."] {
        line.push_str(part);
    }
    line
}

fn iri(value: &str) -> String {
    emit_term(&RdfTerm::Iri(value.to_owned()))
}

/// A plain literal: an `xsd:string`, written with no datatype IRI.
fn literal(value: &str) -> String {
    emit_term(&RdfTerm::Literal(RdfLiteral {
        lexical_form: value.to_owned(),
        datatype: None,
        language: None,
        direction: None,
    }))
}

/// A datatyped literal **term**, for a position that needs the term
/// rather than its rendering — the object of a triple term.
fn typed_term(value: impl Into<String>, datatype: &str) -> RdfTerm {
    RdfTerm::Literal(RdfLiteral {
        lexical_form: value.into(),
        datatype: Some(datatype.to_owned()),
        language: None,
        direction: None,
    })
}

fn typed(value: &str, datatype: &str) -> String {
    emit_term(&typed_term(value, datatype))
}

fn integer(value: u64) -> String {
    emit_term(&typed_term(value.to_string(), crate::XSD_INTEGER))
}

/// Characters that cannot appear inside an N-Triples IRI reference: the
/// reserved delimiters, the space, and the C0 controls.
///
/// # Why this set is narrower than the writer's, and what closes the gap
///
/// It is **not** the set `purrdf-core`'s canonical writer escapes. The
/// writer escapes every `char::is_control`, which is this set's C0 block
/// *and* the DEL (U+007F) *and* the whole C1 block (U+0080–U+009F). A
/// reader who "simplified" the two into one set, in either direction,
/// would be making a change this crate cannot check for itself — so the
/// reason they differ is stated here rather than left to be rediscovered.
///
/// The two sets do not have to agree, because this is the **eager** half
/// of a two-part refusal and never the last word. A caller's IRI is asked
/// this question first, so that a space or a `>` is refused by name and
/// carries the character that caused it
/// ([`MarkdownError::InvalidVocabulary`](crate::MarkdownError::InvalidVocabulary),
/// [`MarkdownError::InvalidSourceId`](crate::MarkdownError::InvalidSourceId));
/// then the same string is asked the **IRI law's** question, which is the
/// one that decides (`profile::absolute_iri`, through `purrdf-core`).
///
/// The IRI law is what refuses the DEL and the C1 block, and it does so
/// on the grammar rather than on a blacklist: RFC 3987 `ucschar` — the
/// range an IRI adds over a URI — opens at **U+00A0**, one code point
/// past the end of C1, and no ASCII class admits U+007F. So every
/// character the writer would have had to escape inside an IRI is refused
/// before a byte of output exists, and the writer's IRI escape can never
/// fire on a term this crate emits. U+00A0 itself is the neighbour that
/// proves the bound is the grammar's and not a taste: it is admitted, and
/// it mints.
///
/// Widening this set to match the writer's would therefore refuse nothing
/// new and would put a second, hand-written copy of a boundary the IRI
/// grammar already owns into this crate — the second law that drifts.
/// Narrowing the writer's to match this one would leave a control
/// character unescaped in a term. Neither is an improvement; the
/// difference is the design.
pub(crate) fn iri_forbids(c: char) -> bool {
    matches!(c, '<' | '>' | '"' | '{' | '}' | '|' | '^' | '`' | '\\') || c <= ' '
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line, one writer. The subject and the predicate are both
    /// rendered by `purrdf-core`'s canonical writer, so this module keeps
    /// a single spelling of the IRI rule and never a second escaper
    /// beside it — the shape §11.2 of the specification names.
    ///
    /// The predicate carried here is an ordinary validated IRI, which is
    /// the only kind that ever reaches this function: what the vector
    /// pins is the *route*, not an escape, because a route that is the
    /// identity today is what a second escaper drifts away from
    /// tomorrow.
    #[test]
    fn a_predicate_is_written_by_the_canonical_writer_the_subject_is_written_by() {
        let line = triple("urn:test:s", "urn:test:p", "\"o\"");
        assert_eq!(
            line,
            format!(
                "{} {} \"o\" .",
                emit_term(&RdfTerm::Iri("urn:test:s".to_owned())),
                emit_term(&RdfTerm::Iri("urn:test:p".to_owned()))
            )
        );
        assert_eq!(line, "<urn:test:s> <urn:test:p> \"o\" .");
    }

    #[test]
    fn escaping_covers_the_named_escapes_the_controls_and_the_delete() {
        assert_eq!(
            literal("a\"b\\c\nd\re\tf\u{1}\u{7f}"),
            "\"a\\\"b\\\\c\\nd\\re\\tf\\u0001\\u007F\""
        );
        assert_eq!(
            literal("curly \u{201c}quotes\u{201d} \u{2013}"),
            "\"curly \u{201c}quotes\u{201d} \u{2013}\""
        );
        assert_eq!(
            typed("a\u{7f}b", "urn:test:dt"),
            "\"a\\u007Fb\"^^<urn:test:dt>"
        );
    }
}
