// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{Document, Profile, SourceDocument, TomlError, analyze};
use isotrip_tree::assignment::{Float, Kind, Scalar, TableOrigin};
use purrdf_core::{
    BaseIri, ContentDigest, DatasetView, GraphMatch, TermRef,
    cover::{VerbatimSpan, reconstruct},
    ir::{QuadIds, RdfDataset, RdfDatasetBuilder, TermId},
};
use purrdf_lex::allocation::{Memory, Resident};
use purrdf_xsd::datatype::{XSD_BOOLEAN, XSD_DOUBLE, XSD_INTEGER, XSD_STRING};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fmt::{Display, Write as _},
    io,
    ops::Range,
    sync::Arc,
};

#[derive(Clone, Copy)]
enum Object<'a> {
    Term(TermId),
    /// An `xsd:string` literal.
    Text(&'a str),
    /// A lexical form and its datatype IRI.
    Typed(&'a str, &'a str),
    /// A lexical form and the vocabulary local name of its datatype.
    Local(&'a str, &'static str),
    /// A value whose display form is its lexical form, and its datatype IRI.
    Shown(&'a dyn Display, &'a str),
}

struct Emitter {
    builder: RdfDatasetBuilder,
    remaining: usize,
    identifier_bytes: usize,
    terms: BTreeMap<&'static str, TermId>,
    root: TermId,
    /// The document IRI and `#`, then the current occurrence suffix.
    occurrence: String,
    occurrence_prefix: usize,
    /// The vocabulary namespace, then the current datatype local name.
    datatype: String,
    datatype_prefix: usize,
}

/// Room for a displayed lexical form on the stack. It holds every integer,
/// boolean and count, and the plain digits of every finite `f64`.
const SHOWN_ROOM: usize = 352;

/// The display spelling of `value` in `room`, when it fits.
fn on_stack<'a>(value: &dyn Display, room: &'a mut [u8]) -> Option<&'a str> {
    let size = room.len();
    let mut rest = &mut *room;
    io::Write::write_fmt(&mut rest, format_args!("{value}")).ok()?;
    let len = size - rest.len();
    str::from_utf8(room.get(..len)?).ok()
}

impl Emitter {
    fn new(profile: &Profile, document: &str) -> Result<Self, TomlError> {
        let mut builder = RdfDatasetBuilder::new();
        let mut terms = BTreeMap::new();
        terms.insert("type", builder.intern_iri(purrdf_core::vocab::rdf::TYPE)?);
        for &local in crate::profile::TERMS {
            terms.insert(
                local,
                builder.intern_iri(&profile.vocabulary().term(local)?)?,
            );
        }
        let root = builder.intern_iri(document)?;
        // Reserve the longest suffix each buffer takes: a temporal datatype name,
        // and a hash, a tag and the decimal digits of an index.
        let namespace = profile.vocabulary().base();
        let mut datatype = String::with_capacity(namespace.len() + "OffsetDateTime".len());
        datatype.push_str(namespace);
        let digits = usize::MAX.ilog10() as usize + 1;
        let mut occurrence = String::with_capacity(document.len() + 2 + digits);
        occurrence.push_str(document);
        occurrence.push('#');
        Ok(Self {
            builder,
            remaining: profile.statements(),
            identifier_bytes: profile.identifier_bytes,
            terms,
            root,
            occurrence_prefix: occurrence.len(),
            occurrence,
            datatype_prefix: datatype.len(),
            datatype,
        })
    }
    fn fact(
        &mut self,
        subject: TermId,
        predicate: &'static str,
        value: Object<'_>,
    ) -> Result<(), TomlError> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or_else(|| TomlError::Binding(isotrip_format::Code::Limit.into()))?;
        // A displayed value lives no longer than this statement.
        let mut room = [0; SHOWN_ROOM];
        let long;
        let (lexical, datatype) = match value {
            Object::Term(object) => {
                self.builder
                    .push_quad(subject, self.terms[predicate], object, None)?;
                return Ok(());
            }
            Object::Text(text) => (text, XSD_STRING),
            Object::Typed(text, datatype) => (text, datatype),
            Object::Local(text, local) => {
                self.datatype.truncate(self.datatype_prefix);
                self.datatype.push_str(local);
                (text, self.datatype.as_str())
            }
            Object::Shown(value, datatype) => {
                let text = if let Some(text) = on_stack(value, &mut room) {
                    text
                } else {
                    long = value.to_string();
                    &long
                };
                (text, datatype)
            }
        };
        let object = self.builder.intern_literal_parts_with_memory(
            lexical,
            Some(datatype),
            None,
            None,
            &mut Memory::new(&mut Resident),
        )?;
        self.builder
            .push_quad(subject, self.terms[predicate], object, None)?;
        Ok(())
    }
    /// Intern the IRI of one numbered occurrence of this document.
    #[expect(
        clippy::expect_used,
        clippy::unwrap_in_result,
        reason = "Invariant: writing into String."
    )]
    fn occurrence(&mut self, tag: char, index: usize) -> Result<TermId, TomlError> {
        self.occurrence.truncate(self.occurrence_prefix);
        write!(self.occurrence, "{tag}{index}").expect("writing into String");
        if self.occurrence.len() > self.identifier_bytes {
            return Err(TomlError::Binding(isotrip_format::Code::Limit.into()));
        }
        Ok(self.builder.intern_iri(&self.occurrence)?)
    }
    /// Intern one occurrence and state its class, document, index and span.
    fn describe(
        &mut self,
        tag: char,
        class: &'static str,
        index: usize,
        span: &Range<usize>,
    ) -> Result<TermId, TomlError> {
        let subject = self.occurrence(tag, index)?;
        self.fact(subject, "type", Object::Term(self.terms[class]))?;
        self.fact(subject, "document", Object::Term(self.root))?;
        for (field, number) in [
            ("occurrence", index),
            ("byteStart", span.start),
            ("byteEnd", span.end),
        ] {
            self.fact(subject, field, Object::Shown(&number, XSD_INTEGER))?;
        }
        Ok(subject)
    }
    fn verbatim(&mut self, subject: TermId, text: &str) -> Result<(), TomlError> {
        self.fact(subject, "verbatim", Object::Local(text, "verbatimText"))
    }
}

/// Analyze and project directly into the native RDF dataset.
/// # Errors
/// Reject malformed input, resource exhaustion or invalid RDF.
pub fn encode(source: SourceDocument<'_>, profile: &Profile) -> Result<Arc<RdfDataset>, TomlError> {
    project(
        &analyze(source, profile, &isotrip_format::Cancellation::default())?,
        profile,
    )
}

/// Project the model under the exact profile that admitted its source.
/// # Errors
/// Reject a mismatched profile or an RDF construction failure.
#[expect(
    clippy::string_slice,
    reason = "The cursor advances by complete scalars or ASCII punctuation."
)]
#[expect(
    clippy::too_many_lines,
    reason = "Keep the codec transitions together with their shared cursor and error positions."
)]
pub fn project(document: &Document<'_>, profile: &Profile) -> Result<Arc<RdfDataset>, TomlError> {
    if !profile.binding.admits_scan_from(&document.binding)? {
        analyze(
            document.source,
            profile,
            &isotrip_format::Cancellation::default(),
        )?;
    }
    if document.profile != profile.identity() {
        return Err(TomlError::Metadata("model/profile identity mismatch"));
    }
    let mut emit = Emitter::new(profile, document.id())?;
    let root = emit.root;
    emit.fact(root, "type", Object::Term(emit.terms["Document"]))?;
    let source = emit.builder.intern_iri(document.source.id)?;
    emit.fact(root, "source", Object::Term(source))?;
    emit.fact(
        root,
        "sourceDigest",
        Object::Local(&format!("sha256:{}", document.digest.to_hex()), "digest"),
    )?;
    emit.fact(
        root,
        "byteLength",
        Object::Shown(&document.text.len(), XSD_INTEGER),
    )?;
    emit.fact(root, "profile", Object::Text(&profile.identity().to_hex()))?;
    for (index, node) in document.nodes.iter().enumerate() {
        let id = emit.describe('v', "Value", index, &node.span)?;
        emit.fact(id, "path", Object::Text(&node.path))?;
        emit.fact(id, "ordinal", Object::Shown(&node.ordinal, XSD_INTEGER))?;
        let parent = match node.parent {
            Some(parent) => emit.occurrence('v', parent)?,
            None => root,
        };
        emit.fact(id, "parent", Object::Term(parent))?;
        if let Some(key) = &node.key {
            emit.fact(id, "key", Object::Text(&key.decoded))?;
        }
        let kind = match &node.kind {
            Kind::Table(origin) => match origin {
                TableOrigin::Root => "root-table",
                TableOrigin::Implicit => "implicit-table",
                TableOrigin::Explicit => "table",
                TableOrigin::Dotted => "dotted-table",
                TableOrigin::Inline => "inline-table",
                TableOrigin::ArrayElement => "table-element",
            },
            Kind::Array => "array",
            Kind::ArrayOfTables => "array-of-tables",
            Kind::Scalar(value) => {
                emit.verbatim(id, &document.text[node.span.clone()])?;
                let lexical;
                let (kind, value) = match value {
                    Scalar::String(text) => ("string", Object::Typed(text, XSD_STRING)),
                    Scalar::Integer(integer) => ("integer", Object::Shown(integer, XSD_INTEGER)),
                    Scalar::Unsigned(integer) => ("integer", Object::Shown(integer, XSD_INTEGER)),
                    Scalar::Boolean(flag) => ("boolean", Object::Shown(flag, XSD_BOOLEAN)),
                    Scalar::Float(float) => match float {
                        Float::Finite(value) => ("float", Object::Shown(value, XSD_DOUBLE)),
                        Float::Infinity { negative } => (
                            "float",
                            Object::Typed(if *negative { "-INF" } else { "INF" }, XSD_DOUBLE),
                        ),
                        Float::Nan { negative } => (
                            if *negative { "negative-nan" } else { "nan" },
                            Object::Typed("NaN", XSD_DOUBLE),
                        ),
                    },
                    Scalar::OffsetDateTime(text) => {
                        lexical = temporal_lexical(text);
                        (
                            "offset-date-time",
                            Object::Local(&lexical, "OffsetDateTime"),
                        )
                    }
                    Scalar::LocalDateTime(text) => {
                        lexical = temporal_lexical(text);
                        ("local-date-time", Object::Local(&lexical, "LocalDateTime"))
                    }
                    Scalar::LocalDate(text) => ("local-date", Object::Local(text, "LocalDate")),
                    Scalar::LocalTime(text) => ("local-time", Object::Local(text, "LocalTime")),
                };
                emit.fact(id, "value", value)?;
                kind
            }
        };
        emit.fact(id, "kind", Object::Text(kind))?;
        if !matches!(node.kind, Kind::Scalar(_)) {
            emit.fact(id, "size", Object::Shown(&node.children.len(), XSD_INTEGER))?;
        }
    }
    for (index, key) in document.keys.iter().enumerate() {
        let id = emit.describe('k', "Key", index, &key.span)?;
        emit.fact(id, "key", Object::Text(&key.decoded))?;
    }
    for (index, statement) in document.statements.iter().enumerate() {
        let id = emit.describe('d', "Statement", index, &statement.span)?;
        let node = emit.occurrence('v', statement.node)?;
        emit.fact(id, "node", Object::Term(node))?;
        emit.fact(id, "header", Object::Shown(&statement.header, XSD_BOOLEAN))?;
    }
    for (index, span) in document.structure().enumerate() {
        let id = emit.describe('s', "Structure", index, &span)?;
        emit.verbatim(id, &document.text[span])?;
    }
    // Release the scratch text before the freeze allocates.
    drop((emit.occurrence, emit.datatype));
    Ok(emit.builder.freeze()?)
}

/// The XSD spelling of a date and time, with upper-case `T` and `Z`.
fn temporal_lexical(text: &str) -> Cow<'_, str> {
    if text.contains(['t', ' ', 'z']) {
        Cow::Owned(text.replace(['t', ' '], "T").replace('z', "Z"))
    } else {
        Cow::Borrowed(text)
    }
}

fn required<'a>(
    dataset: &'a RdfDataset,
    subject: TermId,
    predicate: &str,
) -> Result<TermRef<'a>, TomlError> {
    let predicate = dataset
        .term_id_by_iri(predicate)
        .ok_or(TomlError::Metadata("missing required predicate"))?;
    let annotations = dataset
        .annotations_of_with_graph(subject)
        .map(|(p, o, g)| QuadIds {
            s: subject,
            p,
            o,
            g,
        });
    let mut objects = DatasetView::quads_for_pattern(
        dataset,
        Some(subject),
        Some(predicate),
        None,
        GraphMatch::Any,
    )
    .chain(dataset.reifier_quads_of(subject))
    .chain(annotations)
    .filter(|row| row.p == predicate);
    let first = objects
        .next()
        .ok_or(TomlError::Metadata("missing required field"))?;
    let object = first.o;
    if first.g.is_some() || objects.any(|row| row.o != object || row.g.is_some()) {
        return Err(TomlError::Metadata("conflicting required field"));
    }
    Ok(dataset.resolve(object))
}

fn literal<'a>(
    dataset: &'a RdfDataset,
    subject: TermId,
    predicate: &str,
    datatype: &str,
) -> Result<&'a str, TomlError> {
    match required(dataset, subject, predicate)? {
        TermRef::Literal {
            lexical,
            datatype: stated,
            language: None,
            direction: None,
        } if matches!(dataset.resolve(stated), TermRef::Iri(iri) if iri == datatype) => Ok(lexical),
        _ => Err(TomlError::Metadata("required literal datatype")),
    }
}

fn number(dataset: &RdfDataset, subject: TermId, predicate: &str) -> Result<u64, TomlError> {
    let raw = literal(dataset, subject, predicate, XSD_INTEGER)?;
    let value: u64 = raw
        .parse()
        .map_err(|_invalid| TomlError::Metadata("unsigned byte/count field"))?;
    // The parser admits a plus sign and leading zeros.
    if raw.starts_with('+') || raw.len() > 1 && raw.starts_with('0') {
        return Err(TomlError::Metadata("canonical integer spelling"));
    }
    Ok(value)
}

/// Reconstruct the selected source and check every occurrence under the same traversal.
/// # Errors
/// Refuse cancellation, exhausted ceilings, invalid bytes and inconsistent metadata.
#[expect(
    clippy::too_many_lines,
    reason = "Keep the codec transitions together with their shared cursor and error positions."
)]
pub fn decode_document(
    dataset: &RdfDataset,
    document: &str,
    profile: &Profile,
    stop: &isotrip_format::Cancellation,
) -> Result<String, TomlError> {
    stop.check()
        .map_err(|_stop| isotrip_tree::Error::from(isotrip_format::Code::Cancel))?;
    profile.admit_identifier(document)?;
    BaseIri::parse(document)?;
    let root = dataset
        .term_id_by_iri(document)
        .ok_or(TomlError::Metadata("selected document"))?;
    let vocabulary = profile.vocabulary();
    let length = number(dataset, root, &vocabulary.term("byteLength")?)?;
    profile.binding.admit_reconstruction(length)?;
    let TermRef::Iri(source) = required(dataset, root, &vocabulary.term("source")?)? else {
        return Err(TomlError::Metadata("absolute source IRI"));
    };
    profile.admit_identifier(source)?;
    BaseIri::parse(source)?;
    let stated_profile = literal(dataset, root, &vocabulary.term("profile")?, XSD_STRING)?;
    if stated_profile != profile.identity().to_hex() {
        return Err(TomlError::Metadata("profile identity"));
    }
    let digest_text = literal(
        dataset,
        root,
        &vocabulary.term("sourceDigest")?,
        &vocabulary.term("digest")?,
    )?;
    let hex = digest_text
        .strip_prefix("sha256:")
        .ok_or(TomlError::Metadata("source digest prefix"))?;
    let digest = ContentDigest::from_hex(hex).ok_or(TomlError::Metadata("source digest"))?;
    if hex != digest.to_hex() {
        return Err(TomlError::Metadata("canonical source digest"));
    }
    let ownership = dataset
        .term_id_by_iri(&vocabulary.term("document")?)
        .ok_or(TomlError::Metadata("document ownership predicate"))?;
    let mut selected = BTreeSet::from([root]);
    // A selected subject also needs a tree entry and potentially a cover span.
    // Admit their conservative combined layout before growing either collection.
    let selected_bound =
        profile.effective().max_model_bytes / (size_of::<VerbatimSpan<'_>>() + 64) as u64;
    let prefix = format!("{document}#");
    if dataset.named_graphs().any(|graph| matches!(dataset.resolve(graph), TermRef::Iri(iri) if iri == document || iri.starts_with(&prefix))) {
        return Err(TomlError::Metadata("document metadata cannot declare a named graph"));
    }
    for row in dataset
        .quads()
        .chain(dataset.reifier_quads())
        .chain(dataset.annotation_quads())
    {
        let owned = row.p == ownership && row.o == root
            || matches!(dataset.resolve(row.s), TermRef::Iri(iri) if iri.starts_with(&prefix));
        if owned && selected.insert(row.s) && selected.len() as u64 > selected_bound {
            return Err(TomlError::Metadata("selected node bound"));
        }
    }
    let verbatim = vocabulary.term("verbatim")?;
    let verbatim_type = vocabulary.term("verbatimText")?;
    let mut spans = Vec::new();
    let mut span_bytes = 0_u64;
    if let Some(predicate) = dataset.term_id_by_iri(&verbatim) {
        let byte_start = vocabulary.term("byteStart")?;
        let byte_end = vocabulary.term("byteEnd")?;
        let mut covered = BTreeSet::new();
        for row in dataset
            .quads()
            .chain(dataset.reifier_quads())
            .chain(dataset.annotation_quads())
            .filter(|row| selected.contains(&row.s) && row.p == predicate)
        {
            if !covered.insert(row.s) {
                continue;
            }
            let text = literal(dataset, row.s, &verbatim, &verbatim_type)?;
            span_bytes = span_bytes
                .checked_add(text.len() as u64)
                .ok_or(TomlError::Metadata("cover byte overflow"))?;
            if span_bytes > length || spans.len() as u64 >= selected_bound {
                return Err(TomlError::Metadata("cover admission"));
            }
            spans.push(VerbatimSpan {
                byte_start: number(dataset, row.s, &byte_start)?,
                byte_end: number(dataset, row.s, &byte_end)?,
                text,
                continues: None,
            });
        }
    }
    stop.check()
        .map_err(|_stop| isotrip_tree::Error::from(isotrip_format::Code::Cancel))?;
    let text = reconstruct(length, &digest, &spans)?;
    let model = crate::analyze(
        SourceDocument {
            id: source,
            bytes: text.as_bytes(),
        },
        profile,
        stop,
    )?;
    if model.id() != document {
        return Err(TomlError::Metadata("document identity"));
    }
    let expected = project(&model, profile)?;
    let expected_count = expected.quads().count();
    let mut actual = BTreeSet::new();
    for row in dataset
        .quads()
        .chain(dataset.reifier_quads())
        .chain(dataset.annotation_quads())
        .filter(|row| selected.contains(&row.s))
    {
        let translate = |id| {
            match dataset.resolve(id) {
                TermRef::Iri(iri) => expected.term_id_by_iri(iri),
                TermRef::Literal {
                    lexical,
                    datatype,
                    language,
                    direction,
                } => match dataset.resolve(datatype) {
                    TermRef::Iri(datatype) => {
                        expected.term_id_by_literal(lexical, datatype, language, direction)
                    }
                    _ => None,
                },
                _ => expected.as_ref().term_id_by_value(&dataset.term_value(id)),
            }
            .ok_or(TomlError::Metadata("unexpected metadata term"))
        };
        if row.g.is_some() {
            return Err(TomlError::Metadata("metadata must be in the default graph"));
        }
        let row = (translate(row.s)?, translate(row.p)?, translate(row.o)?);
        if actual.insert(row) && actual.len() > expected_count {
            return Err(TomlError::Metadata("extra document metadata"));
        }
    }
    let wanted: BTreeSet<_> = expected
        .quads()
        .map(|QuadIds { s, p, o, .. }| (s, p, o))
        .collect();
    if actual != wanted {
        return Err(TomlError::Metadata("complete reparsed document structure"));
    }
    Ok(text)
}
