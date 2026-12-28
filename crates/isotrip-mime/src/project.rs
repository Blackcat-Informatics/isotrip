// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Occurrence-preserving projection directly into the production RDF IR.

use std::{
    fmt::{Arguments, Display, Write},
    ops::Range,
    sync::Arc,
};

use purrdf_core::{
    datatype::{XSD_HEX_BINARY, XSD_INTEGER, XSD_STRING},
    ir::{RdfDataset, RdfDatasetBuilder, TermId},
    vocab::rdf::TYPE,
};
use purrdf_lex::allocation::{Memory, Resident, StorageError};

use crate::{Document, MimeError, Profile, Vocabulary, check, profile::TERMS};
use isotrip_format::Cancellation;

/// Statement emission in first-use term order: a predicate is interned before
/// its object, and a vocabulary term only when a statement needs it.
struct Writer<'a> {
    stop: &'a Cancellation,
    remaining: usize,
    builder: RdfDatasetBuilder,
    memory: Memory<'a, Resident>,
    vocabulary: &'a Vocabulary,
    document: &'a str,
    root: TermId,
    rdf_type: TermId,
    terms: [Option<TermId>; TERMS.len()],
    /// The IRI, number or digest being interned; bounded by one occurrence IRI.
    text: String,
}

impl<'a> Writer<'a> {
    fn new(
        document: &'a str,
        vocabulary: &'a Vocabulary,
        resident: &'a mut Resident,
        stop: &'a Cancellation,
        remaining: usize,
    ) -> Result<Self, MimeError> {
        let mut builder = RdfDatasetBuilder::new();
        let mut memory = Memory::new(resident);
        let root = builder.intern_iri_with_memory(document, &mut memory)?;
        let rdf_type = builder.intern_iri_with_memory(TYPE, &mut memory)?;
        Ok(Self {
            stop,
            remaining,
            builder,
            memory,
            vocabulary,
            document,
            root,
            rdf_type,
            terms: [None; TERMS.len()],
            text: String::new(),
        })
    }

    fn term(&mut self, local: &str) -> Result<TermId, MimeError> {
        let slot = TERMS.iter().position(|name| *name == local);
        if let Some(known) = slot.and_then(|slot| self.terms[slot]) {
            return Ok(known);
        }
        let iri = self.vocabulary.term(local)?;
        let id = self.builder.intern_iri_with_memory(iri, &mut self.memory)?;
        if let Some(slot) = slot {
            self.terms[slot] = Some(id);
        }
        Ok(id)
    }

    fn render(&mut self, value: Arguments<'_>) -> Result<(), StorageError> {
        self.text.clear();
        self.text
            .write_fmt(value)
            .map_err(|_failed| StorageError::FormattingFailed)
    }

    /// Intern the occurrence at `path` below the document.
    fn node(&mut self, path: Arguments<'_>) -> Result<TermId, MimeError> {
        let document = self.document;
        self.render(format_args!("{document}/{path}"))?;
        Ok(self
            .builder
            .intern_iri_with_memory(&self.text, &mut self.memory)?)
    }

    fn push(
        &mut self,
        subject: TermId,
        predicate: TermId,
        object: TermId,
    ) -> Result<(), MimeError> {
        check(self.stop)?;
        self.remaining = self.remaining.checked_sub(1).ok_or_else(|| {
            MimeError::Binding(isotrip_parts::Error::Contract(isotrip_format::Code::Limit))
        })?;
        self.builder
            .push_quad_with_memory(subject, predicate, object, None, &mut self.memory)?;
        Ok(())
    }

    /// Relate a subject to a term that an earlier statement interned.
    fn link(&mut self, subject: TermId, field: &str, object: TermId) -> Result<(), MimeError> {
        let predicate = self.term(field)?;
        self.push(subject, predicate, object)
    }

    fn part(&mut self, subject: TermId, field: &str, index: usize) -> Result<(), MimeError> {
        let predicate = self.term(field)?;
        let object = self.node(format_args!("part/{index}"))?;
        self.push(subject, predicate, object)
    }

    fn literal(
        &mut self,
        subject: TermId,
        field: &str,
        lexical: &str,
        datatype: &str,
    ) -> Result<(), MimeError> {
        let predicate = self.term(field)?;
        let object = self.typed(lexical, datatype)?;
        self.push(subject, predicate, object)
    }

    fn typed(&mut self, lexical: &str, datatype: &str) -> Result<TermId, StorageError> {
        self.builder.intern_literal_parts_with_memory(
            lexical,
            Some(datatype),
            None,
            None,
            &mut self.memory,
        )
    }

    /// State a short computed value through the shared text buffer.
    fn rendered(
        &mut self,
        subject: TermId,
        field: &str,
        value: &impl Display,
        datatype: &str,
    ) -> Result<(), MimeError> {
        self.render(format_args!("{value}"))?;
        let text = std::mem::take(&mut self.text);
        self.literal(subject, field, &text, datatype)?;
        self.text = text;
        Ok(())
    }

    fn number(&mut self, subject: TermId, field: &str, value: usize) -> Result<(), MimeError> {
        self.rendered(subject, field, &value, XSD_INTEGER)
    }

    fn bytes(&mut self, subject: TermId, field: &str, value: &[u8]) -> Result<(), MimeError> {
        let digits = thin_rust_hex::encode(value);
        let predicate = self.term(field)?;
        let object = self.typed(&digits, XSD_HEX_BINARY)?;
        // The digits of a long line are released before the row table grows.
        drop(digits);
        self.push(subject, predicate, object)
    }

    fn range(&mut self, subject: TermId, range: &Range<usize>) -> Result<(), MimeError> {
        self.number(subject, "byteStart", range.start)?;
        self.number(subject, "byteEnd", range.end)
    }

    /// Intern an occurrence and state its class, document and order.
    fn occurrence(
        &mut self,
        path: Arguments<'_>,
        class: &str,
        ordinal: usize,
    ) -> Result<TermId, MimeError> {
        let subject = self.node(path)?;
        let class = self.term(class)?;
        self.push(subject, self.rdf_type, class)?;
        self.link(subject, "document", self.root)?;
        self.number(subject, "ordinal", ordinal)?;
        self.link(self.root, "occurrence", subject)?;
        Ok(subject)
    }

    fn parts(&mut self, document: &Document<'_>) -> Result<(), MimeError> {
        for (index, part) in document.parts().iter().enumerate() {
            let subject = self.occurrence(format_args!("part/{index}"), "Part", part.ordinal)?;
            self.range(subject, &part.span)?;
            self.number(subject, "bodyStart", part.body.start)?;
            self.number(subject, "bodyEnd", part.body.end)?;
            self.number(subject, "depth", part.depth)?;
            let encoding = &part.transfer_encoding;
            self.literal(subject, "transferEncoding", encoding.name(), XSD_STRING)?;
            if let crate::TransferEncoding::Unknown(token) = encoding {
                self.bytes(subject, "value", token)?;
            }
            if let Some(parent) = part.parent {
                self.part(subject, "parent", parent)?;
            }
            for child in &part.children {
                self.part(subject, "child", *child)?;
            }
            if let Some(media) = &part.media_type {
                self.bytes(subject, "mediaType", &media.token())?;
                for (ordinal, (name, value)) in media.parameters.iter().enumerate() {
                    let parameter = self.occurrence(
                        format_args!("part/{index}/parameter/{ordinal}"),
                        "Parameter",
                        ordinal,
                    )?;
                    self.link(subject, "parameter", parameter)?;
                    self.link(parameter, "part", subject)?;
                    self.bytes(parameter, "parameterName", name)?;
                    self.bytes(parameter, "parameterValue", value)?;
                }
            }
            // A malformed transfer has a typed source problem, never a fabricated
            // decoded-content identity. Explicit decoding returns its exact refusal.
            if let Ok(digest) = document.decoded_digest(index) {
                self.rendered(subject, "decodedDigest", &digest, XSD_STRING)?;
            }
        }
        Ok(())
    }

    fn headers(&mut self, document: &Document<'_>) -> Result<(), MimeError> {
        let source = document.source.bytes;
        for (index, header) in document.headers().iter().enumerate() {
            let subject =
                self.occurrence(format_args!("header/{index}"), "Header", header.ordinal)?;
            self.range(subject, &header.span)?;
            self.part(subject, "part", header.part)?;
            if let Some(name) = &header.name {
                self.bytes(subject, "name", &source[name.clone()])?;
            }
            self.bytes(subject, "value", &header.value(source))?;
            for (ordinal, range) in header.segments.iter().enumerate() {
                let segment = self.occurrence(
                    format_args!("header/{index}/segment/{ordinal}"),
                    "Segment",
                    ordinal,
                )?;
                self.link(subject, "segment", segment)?;
                self.link(segment, "related", subject)?;
                self.range(segment, range)?;
            }
        }
        Ok(())
    }
}

/// Project every occurrence, physical byte-cover span and typed defect into a
/// default-graph dataset. Repeated equal headers have distinct occurrence IRIs.
/// No text encoding is guessed: all byte-valued facts are `xsd:hexBinary`.
///
/// # Errors
/// Refuse a changed profile, an exhausted quad budget or an RDF construction failure.
pub fn project(document: &Document<'_>, profile: &Profile) -> Result<Arc<RdfDataset>, MimeError> {
    project_with(document, profile, &Cancellation::default())
}

/// Project a complete document with cancellation during statement emission.
/// # Errors
/// Refuse cancellation, a changed profile, an exhausted quad budget or failure to build the dataset.
pub fn project_with(
    document: &Document<'_>,
    profile: &Profile,
    stop: &Cancellation,
) -> Result<Arc<RdfDataset>, MimeError> {
    check(stop)?;
    if document.profile_id != profile.identity() {
        return Err(MimeError::ProfileMismatch {
            expected: profile.identity(),
            actual: document.profile_id,
        });
    }
    let mut resident = Resident;
    let mut writer = Writer::new(
        document.id(),
        profile.vocabulary(),
        &mut resident,
        stop,
        document.quad_limit,
    )?;
    let root = writer.root;
    let class = writer.term("Document")?;
    writer.push(root, writer.rdf_type, class)?;
    let predicate = writer.term("source")?;
    let source = writer
        .builder
        .intern_iri_with_memory(document.source.id, &mut writer.memory)?;
    writer.push(root, predicate, source)?;
    let digest = document.cover.source_digest();
    writer.rendered(root, "sourceDigest", &digest, XSD_STRING)?;
    writer.rendered(root, "profile", &profile.identity(), XSD_STRING)?;
    writer.number(root, "byteLength", document.source.bytes.len())?;

    for (index, span) in document.cover.spans().iter().enumerate() {
        let subject = writer.occurrence(format_args!("span/{index}"), "Span", index)?;
        writer.rendered(subject, "byteStart", &span.byte_start, XSD_INTEGER)?;
        writer.rendered(subject, "byteEnd", &span.byte_end, XSD_INTEGER)?;
        writer.bytes(subject, "verbatim", span.bytes)?;
    }
    writer.parts(document)?;
    writer.headers(document)?;
    for (index, structure) in document.structures().iter().enumerate() {
        let subject = writer.occurrence(format_args!("structure/{index}"), "Structure", index)?;
        writer.range(subject, &structure.span)?;
        writer.part(subject, "part", structure.part)?;
        writer.literal(subject, "kind", structure.kind.name(), XSD_STRING)?;
    }
    for (index, problem) in document.problems().iter().enumerate() {
        let subject = writer.occurrence(format_args!("problem/{index}"), "Problem", index)?;
        writer.range(subject, &problem.span)?;
        writer.part(subject, "part", problem.part)?;
        writer.literal(subject, "kind", problem.kind.name(), XSD_STRING)?;
    }
    drop(writer.text);
    Ok(writer.builder.freeze()?)
}
