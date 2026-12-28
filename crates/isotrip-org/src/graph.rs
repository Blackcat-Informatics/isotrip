// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Document, GraphFault, Kind, OrgError, Profile, analyze};
use purrdf_core::{
    ContentDigest, DatasetView, GraphMatch, TermRef,
    cover::{VerbatimSpan, reconstruct_with_memory},
    ir::{RdfDataset, RdfDatasetBuilder, TermId},
    vocab::rdf::TYPE,
};
use purrdf_lex::allocation::{Memory, Resident};
use purrdf_xsd::datatype::{XSD_INTEGER, XSD_STRING};
use std::{fmt, sync::Arc};

fn literal(
    builder: &mut RdfDatasetBuilder,
    s: TermId,
    p: TermId,
    text: &str,
    memory: &mut Memory<'_, Resident>,
) -> Result<(), OrgError> {
    let value =
        builder.intern_literal_parts_with_memory(text, Some(XSD_STRING), None, None, memory)?;
    builder.push_quad(s, p, value, None)?;
    Ok(())
}

/// Text spelled on the stack, so a short spelling holds no storage once it
/// is interned.
struct Scratch {
    bytes: [u8; Self::ROOM],
    len: usize,
}

impl Scratch {
    const ROOM: usize = 192;

    const fn new() -> Self {
        Self {
            bytes: [0; Self::ROOM],
            len: 0,
        }
    }

    /// Spell `value`, or return `None` when it needs more room.
    fn spell(&mut self, value: fmt::Arguments<'_>) -> Option<&str> {
        self.len = 0;
        fmt::Write::write_fmt(self, value).ok()?;
        str::from_utf8(self.bytes.get(..self.len)?).ok()
    }
}

impl fmt::Write for Scratch {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.len.checked_add(text.len()).ok_or(fmt::Error)?;
        self.bytes
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

/// Spell `value` and intern it through `intern`. A spelling longer than the
/// scratch is rendered into accounted storage and released before returning.
fn spelled<T>(
    scratch: &mut Scratch,
    memory: &mut Memory<'_, Resident>,
    value: fmt::Arguments<'_>,
    intern: impl FnOnce(&str, &mut Memory<'_, Resident>) -> Result<T, OrgError>,
) -> Result<T, OrgError> {
    if let Some(text) = scratch.spell(value) {
        return intern(text, memory);
    }
    let text = memory.format(&value)?;
    let interned = intern(&text, memory);
    memory.release_string(text)?;
    interned
}

/// Intern a canonical XSD integer.
fn integer(
    builder: &mut RdfDatasetBuilder,
    value: usize,
    scratch: &mut Scratch,
    memory: &mut Memory<'_, Resident>,
) -> Result<TermId, OrgError> {
    spelled(scratch, memory, format_args!("{value}"), |text, memory| {
        Ok(
            builder.intern_literal_parts_with_memory(
                text,
                Some(XSD_INTEGER),
                None,
                None,
                memory,
            )?,
        )
    })
}

/// Intern the IRI `base` followed by `local`.
fn namespaced(
    builder: &mut RdfDatasetBuilder,
    base: &str,
    local: &str,
    memory: &mut Memory<'_, Resident>,
) -> Result<TermId, OrgError> {
    let iri = memory.format(&format_args!("{base}{local}"))?;
    let id = builder.intern_iri(&iri)?;
    memory.release_string(iri)?;
    Ok(id)
}

/// Project one document into a self-contained RDF 1.2 default graph.
///
/// # Errors
/// Rejects a profile mismatch and preserves RDF builder and allocation refusals.
#[expect(
    clippy::string_slice,
    reason = "The scanner uses byte offsets of ASCII delimiters and complete UTF-8 line spans."
)]
pub fn project(doc: &Document<'_>, profile: &Profile<'_>) -> Result<Arc<RdfDataset>, OrgError> {
    doc.admit(profile)?;
    profile.check_quads(doc.nodes().len().saturating_mul(6).saturating_add(5))?;
    let mut builder = RdfDatasetBuilder::new();
    let mut resident = Resident;
    let mut memory = Memory::new(&mut resident);
    let root = builder.intern_iri(doc.id())?;
    let source = builder.intern_iri(doc.source)?;
    let mut term = |local: &str| namespaced(&mut builder, profile.base, local, &mut memory);
    let class = term("Document")?;
    let origin = term("source")?;
    let length = term("byteLength")?;
    let digest = term("digest")?;
    let identity = term("profile")?;
    let parent = term("parent")?;
    let ordinal = term("ordinal")?;
    let start = term("byteStart")?;
    let end = term("byteEnd")?;
    let verbatim = term("verbatim")?;
    let value = term("value")?;
    let ty = builder.intern_iri(TYPE)?;
    builder.push_quad(root, ty, class, None)?;
    builder.push_quad(root, origin, source, None)?;
    for (p, hash) in [(digest, &doc.digest), (identity, &doc.profile)] {
        let hex = memory.format(&format_args!("{hash}"))?;
        literal(&mut builder, root, p, &hex, &mut memory)?;
        memory.release_string(hex)?;
    }
    let mut scratch = Scratch::new();
    let (text, nodes) = doc.scan.view();
    let size = integer(&mut builder, text.len(), &mut scratch, &mut memory)?;
    builder.push_quad(root, length, size, None)?;
    let mut ids = Vec::new();
    // Each class is interned at its first use.
    let mut classes = [None; Kind::Blank as usize + 1];
    for (index, node) in nodes.iter().enumerate() {
        profile.charge(0)?;
        let subject = spelled(
            &mut scratch,
            &mut memory,
            format_args!("{}#{index}", doc.id()),
            |text, _| Ok(builder.intern_iri(text)?),
        )?;
        let class = &mut classes[node.kind as usize];
        let kind = match *class {
            Some(kind) => kind,
            None => *class.insert(namespaced(
                &mut builder,
                profile.base,
                node.kind.name(),
                &mut memory,
            )?),
        };
        builder.push_quad(subject, ty, kind, None)?;
        builder.push_quad(subject, parent, node.parent.map_or(root, |i| ids[i]), None)?;
        memory.push(&mut ids, subject)?;
        for (p, n) in [
            (ordinal, index),
            (start, node.span.start),
            (end, node.span.end),
        ] {
            let number = integer(&mut builder, n, &mut scratch, &mut memory)?;
            builder.push_quad(subject, p, number, None)?;
        }
        literal(
            &mut builder,
            subject,
            if node.line { verbatim } else { value },
            &text[node.span.clone()],
            &mut memory,
        )?;
    }
    Ok(builder.freeze()?)
}

struct Reader<'a> {
    data: &'a RdfDataset,
    base: &'a str,
}

impl<'a> Reader<'a> {
    fn open(data: &'a RdfDataset, profile: &Profile<'a>) -> Result<Self, OrgError> {
        let fault = |f| Err(OrgError::Graph(f));
        profile.check_quads(data.quad_count())?;
        if data.named_graphs().next().is_some() {
            return fault(GraphFault::NamedGraph);
        }
        for q in data.quads() {
            profile.charge(0)?;
            if q.g.is_some() {
                return fault(GraphFault::NamedGraph);
            }
        }
        if data.reifier_quads().next().is_some() {
            return fault(GraphFault::Reifier);
        }
        if data.annotation_quads().next().is_some() {
            return fault(GraphFault::Annotation);
        }
        Ok(Self {
            data,
            base: profile.base,
        })
    }

    fn iri(&self, text: &str) -> Result<TermId, OrgError> {
        self.data
            .term_id_by_iri(text)
            .ok_or(OrgError::Graph(GraphFault::MissingTerm))
    }

    fn get(&self, s: TermId, p: TermId, name: &'static str) -> Result<TermRef<'a>, OrgError> {
        let mut facts =
            DatasetView::quads_for_pattern(self.data, Some(s), Some(p), None, GraphMatch::Default);
        let row = facts
            .next()
            .ok_or(OrgError::Graph(GraphFault::MissingField(name)))?;
        if facts.next().is_some() {
            return Err(OrgError::Graph(GraphFault::ConflictingField(name)));
        }
        Ok(self.data.resolve(row.o))
    }

    /// Resolve `base` followed by `local`.
    fn local(&self, memory: &mut Memory<'_, Resident>, local: &str) -> Result<TermId, OrgError> {
        let iri = memory.format(&format_args!("{}{local}", self.base))?;
        let found = self.iri(&iri);
        memory.release_string(iri)?;
        found
    }

    fn field(
        &self,
        memory: &mut Memory<'_, Resident>,
        s: TermId,
        local: &'static str,
    ) -> Result<TermRef<'a>, OrgError> {
        self.get(s, self.local(memory, local)?, local)
    }

    /// The lexical form of `term` as a plain literal of datatype `ty`.
    fn lexical(
        &self,
        term: TermRef<'a>,
        local: &'static str,
        ty: &str,
    ) -> Result<&'a str, OrgError> {
        match term {
            TermRef::Literal {
                lexical,
                datatype,
                language: None,
                direction: None,
            } if matches!(self.data.resolve(datatype), TermRef::Iri(iri) if iri == ty) => {
                Ok(lexical)
            }
            _ => Err(OrgError::Graph(GraphFault::FieldType(local))),
        }
    }

    fn text(
        &self,
        memory: &mut Memory<'_, Resident>,
        s: TermId,
        local: &'static str,
        ty: &str,
    ) -> Result<&'a str, OrgError> {
        self.lexical(self.field(memory, s, local)?, local, ty)
    }

    fn number(
        &self,
        memory: &mut Memory<'_, Resident>,
        s: TermId,
        local: &'static str,
    ) -> Result<u32, OrgError> {
        canonical(self.text(memory, s, local, XSD_INTEGER)?, local)
    }

    /// [`Self::number`] for a predicate read on many subjects: `predicate` keeps
    /// the term resolved at its first use.
    fn repeated_number(
        &self,
        memory: &mut Memory<'_, Resident>,
        s: TermId,
        predicate: &mut Option<TermId>,
        local: &'static str,
    ) -> Result<u32, OrgError> {
        let p = match *predicate {
            Some(p) => p,
            None => *predicate.insert(self.local(memory, local)?),
        };
        let text = self.lexical(self.get(s, p, local)?, local, XSD_INTEGER)?;
        canonical(text, local)
    }
}

/// An unsigned integer in its canonical spelling: no sign and no leading zero.
fn canonical(text: &str, local: &'static str) -> Result<u32, OrgError> {
    let value = text
        .parse::<u32>()
        .map_err(|cause| OrgError::Integer(local, cause))?;
    if text.starts_with('+') || (text.len() > 1 && text.starts_with('0')) {
        return Err(OrgError::Graph(GraphFault::NoncanonicalInteger(local)));
    }
    Ok(value)
}

fn compare(
    data: &RdfDataset,
    expected: &RdfDataset,
    profile: &Profile<'_>,
) -> Result<(), OrgError> {
    if data.quad_count() != expected.quad_count() {
        return Err(OrgError::Graph(GraphFault::StatementCount));
    }
    let id = |term| {
        match expected.resolve(term) {
            TermRef::Iri(iri) => data.term_id_by_iri(iri),
            TermRef::Literal {
                lexical,
                datatype,
                language,
                direction,
            } => {
                // The regenerated projection types every literal with an IRI.
                match expected.resolve(datatype) {
                    TermRef::Iri(ty) => data.term_id_by_literal(lexical, ty, language, direction),
                    _ => None,
                }
            }
            _ => None,
        }
        .ok_or(OrgError::Graph(GraphFault::MissingReparsedTerm))
    };
    for q in expected.quads() {
        profile.charge(1)?;
        let mut rows = DatasetView::quads_for_pattern(
            data,
            Some(id(q.s)?),
            Some(id(q.p)?),
            Some(id(q.o)?),
            GraphMatch::Default,
        );
        if rows.next().is_none() {
            return Err(OrgError::Graph(GraphFault::InconsistentStatement));
        }
    }
    Ok(())
}

/// Recover a revision from its isolated carrier graph without access to source bytes.
///
/// # Errors
/// Refuses inconsistent or missing metadata, foreign statements, coverage gaps,
/// wrong datatypes, digest or identity changes, reparse differences and limits.
pub fn decode_document(
    data: &RdfDataset,
    revision: &str,
    profile: &Profile<'_>,
) -> Result<String, OrgError> {
    let reader = Reader::open(data, profile)?;
    let mut resident = Resident;
    let mut memory = Memory::new(&mut resident);
    let root = reader.iri(revision)?;
    let TermRef::Iri(source) = reader.field(&mut memory, root, "source")? else {
        return Err(OrgError::Graph(GraphFault::SourceNotIri));
    };
    let recorded = reader.text(&mut memory, root, "profile", XSD_STRING)?;
    let expected = memory.format(&format_args!("{}", profile.identity))?;
    let same = recorded == expected;
    memory.release_string(expected)?;
    if !same {
        return Err(OrgError::Graph(GraphFault::ProfileMismatch));
    }
    let length = reader.number(&mut memory, root, "byteLength")?;
    let (bytes, nodes) = profile.graph_limits()?;
    if length as usize > bytes {
        return Err(OrgError::Limit("bytes", bytes));
    }
    let digest = ContentDigest::from_hex(reader.text(&mut memory, root, "digest", XSD_STRING)?)
        .ok_or(OrgError::Graph(GraphFault::InvalidDigest))?;
    let verbatim = match reader.local(&mut memory, "verbatim") {
        Ok(term) => Some(term),
        // Without the predicate no line statement exists; coverage then fails.
        Err(OrgError::Graph(GraphFault::MissingTerm)) => None,
        Err(other) => return Err(other),
    };
    let mut spans = Vec::new();
    let mut remaining = length as usize;
    let (mut starts, mut ends) = (None, None);
    for q in data.quads() {
        profile.charge(1)?;
        if Some(q.p) != verbatim {
            continue;
        }
        if spans.len() >= nodes {
            return Err(OrgError::Limit("nodes", nodes));
        }
        let text = reader.lexical(reader.get(q.s, q.p, "verbatim")?, "verbatim", XSD_STRING)?;
        remaining = remaining
            .checked_sub(text.len())
            .ok_or(OrgError::Graph(GraphFault::ExcessCover))?;
        let byte_start = reader.repeated_number(&mut memory, q.s, &mut starts, "byteStart")?;
        let byte_end = reader.repeated_number(&mut memory, q.s, &mut ends, "byteEnd")?;
        memory.push(
            &mut spans,
            VerbatimSpan {
                byte_start: u64::from(byte_start),
                byte_end: u64::from(byte_end),
                text,
                continues: None,
            },
        )?;
    }
    if remaining != 0 {
        return Err(OrgError::Graph(GraphFault::IncompleteCover));
    }
    profile.charge(length as usize)?;
    let text = reconstruct_with_memory(u64::from(length), &digest, &spans, &mut memory)?;
    let doc = analyze(source, text.as_bytes(), profile)?;
    if doc.id() != revision {
        return Err(OrgError::Graph(GraphFault::RevisionMismatch));
    }
    compare(data, project(&doc, profile)?.as_ref(), profile)?;
    Ok(text)
}

/// Render a fresh notebook from an authored graph of ordered, typed lines
/// with LF endings. It creates; it never edits. An existing revision changes
/// through [`Document::edit`], which preserves every untouched byte.
/// Each source-to-line edge requires a zero-based ordinal, RDF type and a
/// value without line breaks. An empty graph denotes an empty source.
///
/// # Errors
/// Refuses extra data, duplicate or missing ordinals, line or type injection,
/// invalid source identity, storage failure and limit violations.
pub fn author(data: &RdfDataset, source: &str, profile: &Profile<'_>) -> Result<String, OrgError> {
    let reader = Reader::open(data, profile)?;
    let mut resident = Resident;
    let mut memory = Memory::new(&mut resident);
    let mut lines = Vec::new();
    let (bytes, nodes) = profile.graph_limits()?;
    let mut remaining = bytes;
    if data.quad_count() != 0 {
        let root = reader.iri(source)?;
        let line = reader.local(&mut memory, "line")?;
        let ty = reader.iri(TYPE)?;
        for q in
            DatasetView::quads_for_pattern(data, Some(root), Some(line), None, GraphMatch::Default)
        {
            profile.charge(1)?;
            if lines.len() >= nodes {
                return Err(OrgError::Limit("nodes", nodes));
            }
            let TermRef::Iri(kind) = reader.get(q.o, ty, "type")? else {
                return Err(OrgError::Graph(GraphFault::LineTypeNotIri));
            };
            let value = reader.text(&mut memory, q.o, "value", XSD_STRING)?;
            remaining = remaining
                .checked_sub(1)
                .and_then(|n| n.checked_sub(value.len()))
                .ok_or(OrgError::Limit("bytes", bytes))?;
            if value.contains(['\n', '\r']) {
                return Err(OrgError::Graph(GraphFault::LineBreakInValue));
            }
            let ordinal = reader.number(&mut memory, q.o, "ordinal")?;
            memory.push(&mut lines, (ordinal, kind, value))?;
        }
        if lines.len().checked_mul(4) != Some(data.quad_count()) {
            return Err(OrgError::Graph(GraphFault::DraftStatements));
        }
    }
    lines.sort_unstable_by_key(|line| line.0);
    if source.len() > profile.source_id_bytes {
        return Err(OrgError::Limit("source IRI", profile.source_id_bytes));
    }
    purrdf_core::BaseIri::parse(source)?;
    let mut draft = Vec::new();
    for (i, (position, iri, text)) in lines.into_iter().enumerate() {
        profile.charge(1)?;
        if position as usize != i {
            return Err(OrgError::Graph(GraphFault::NoncontiguousOrdinals));
        }
        let kind = iri
            .strip_prefix(profile.base)
            .and_then(Kind::named)
            .ok_or(OrgError::Graph(GraphFault::RenderedTypeChanged))?;
        memory.push(&mut draft, super::NewLine { kind, text })?;
    }
    super::author_lines(&draft, profile).map_err(|error| match error {
        OrgError::Edit(..) => OrgError::Graph(GraphFault::RenderedTypeChanged),
        other => other,
    })
}
