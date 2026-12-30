// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The typed occurrence of a runtime loss: where it happened, what it concerns
//! and the counts and identifiers that qualify it.
//!
//! A producer holds these as values (a term with its datatype and language, a
//! graph name, a segment index, a count) at the point it records a loss. They
//! are stored as values and written to the JSON ledger as typed members; prose
//! is produced from them by [`LossEntry::presentation`](super::LossEntry::presentation)
//! and is never the stored form. No member's meaning depends on a prefix, a
//! suffix, a marker or a reserved value: absence is an explicit variant.

use std::borrow::Cow;
use std::fmt::Write as _;

use isotrip_value::{Decode, Model, ModelError, ModelPath, ValueReader};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

/// Where a loss occurred.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Model)]
#[model(tag = "kind", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum LossSite {
    /// The producer names no position.
    #[default]
    Unspecified,
    /// A position in a source document.
    Document {
        /// The source file path, when the document has one.
        path: Option<String>,
        /// The 1-based line within the document.
        line: Option<u64>,
        /// The 1-based column within the line.
        column: Option<u32>,
    },
    /// A position in a GTS container.
    Gts {
        /// The segment index.
        segment: Option<u64>,
        /// The frame index.
        frame: Option<u64>,
        /// The term id.
        term: Option<u64>,
        /// The quad index.
        quad: Option<u64>,
        /// The reifier id.
        reifier: Option<u64>,
    },
    /// A named stage of a conversion or projection.
    Stage {
        /// The stage name.
        name: String,
    },
}

/// The name of a graph in a dataset.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Model)]
#[model(tag = "kind", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum LossGraphName {
    /// The default graph.
    Default,
    /// A graph named by an IRI.
    Iri {
        /// The IRI.
        value: String,
    },
    /// A graph named by a blank node: its label and, when the producer scopes
    /// labels, its scope.
    Blank {
        /// The blank-node label.
        label: String,
        /// The label scope, when labels are scoped.
        scope: Option<String>,
    },
}

/// An RDF term, kept with every part that identifies it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Model)]
#[model(tag = "kind", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum LossTerm {
    /// An IRI.
    Iri {
        /// The IRI.
        value: String,
    },
    /// A blank node: its label and, when the producer scopes labels, its scope.
    Blank {
        /// The blank-node label.
        label: String,
        /// The label scope, when labels are scoped.
        scope: Option<String>,
    },
    /// A literal with its datatype IRI and, for a language-tagged literal, its
    /// tag and, for a directional one, its base direction.
    Literal {
        /// The lexical form.
        lexical: String,
        /// The datatype IRI.
        datatype: String,
        /// The language tag.
        language: Option<String>,
        /// The base direction of a directional language-tagged literal.
        #[model(with = direction)]
        direction: Option<purrdf_events::TextDirection>,
    },
    /// A triple term.
    Triple {
        /// The subject.
        subject: Box<Self>,
        /// The predicate.
        predicate: Box<Self>,
        /// The object.
        object: Box<Self>,
    },
    /// A term known only by its index in the producer's term table.
    Indexed {
        /// The index.
        index: u64,
    },
}

/// What a loss concerns.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Model)]
#[model(tag = "kind", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum LossSubject {
    /// The loss concerns no particular subject.
    #[default]
    Absent,
    /// An RDF term.
    Term {
        /// The term.
        term: LossTerm,
    },
    /// A source row, by its kind and the SHA-256 digest of its canonical JSON
    /// form.
    Row {
        /// The row kind, such as `quad`, `reifier` or `annotation`.
        #[model(rename = "row_kind")]
        kind: String,
        /// The SHA-256 digest of the row's canonical JSON form.
        #[model(with = digest)]
        digest: [u8; 32],
    },
    /// A record a document names by an identifier of its own (an LPG node or
    /// edge id, a research-object entity id), by its kind and that identifier.
    Resource {
        /// The record kind, such as `node`, `edge` or `statement`.
        #[model(rename = "resource_kind")]
        kind: String,
        /// The identifier the document assigns.
        identifier: String,
    },
    /// A graph.
    Graph {
        /// The graph name.
        graph: LossGraphName,
    },
    /// A JSON Pointer, as its unescaped reference tokens in order. Built from
    /// text only through [`LossSubject::parse_pointer`].
    Pointer {
        /// The reference tokens.
        tokens: Vec<String>,
    },
    /// A node of an XML document, as its path of steps from the root element.
    Path {
        /// The steps.
        steps: Vec<LossPathStep>,
    },
}

/// One step of a [`LossSubject::Path`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Model)]
#[model(tag = "kind", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum LossPathStep {
    /// An element, by its local name and its 1-based position among its
    /// parent's element children.
    Element {
        /// The element's local name.
        name: String,
        /// The 1-based position among the parent's element children.
        position: u64,
    },
    /// An attribute of the preceding element, by its local name.
    Attribute {
        /// The attribute's local name.
        name: String,
    },
}

/// Text that is not a JSON Pointer (RFC 6901): it neither is empty nor begins
/// with `/`, or a `~` in it is not followed by `0` or `1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LossPointerError {
    text: String,
}

impl LossPointerError {
    /// The refused text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

impl std::fmt::Display for LossPointerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} is not a JSON Pointer (RFC 6901)", self.text)
    }
}

impl std::error::Error for LossPointerError {}

impl StructuredError for LossPointerError {
    thin_rust_error::error_visit! {
        @record self { text } => "loss-pointer-invalid" {
            "text" => Text(&self.text),
        }
    }
}

/// The value of one [`LossDetail`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Model)]
#[model(tag = "kind", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum LossValue {
    /// A count.
    Count {
        /// The count.
        count: u64,
    },
    /// An identifier, such as a segment head id.
    Identifier {
        /// The identifier.
        identifier: String,
    },
    /// A term.
    Term {
        /// The term.
        term: LossTerm,
    },
    /// A graph name.
    Graph {
        /// The graph name.
        graph: LossGraphName,
    },
}

/// One named, typed fact about a loss occurrence.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Model)]
#[model(from = DetailRecord, into = DetailRecord)]
pub struct LossDetail {
    /// The stable name of the fact, kebab-case.
    pub name: Cow<'static, str>,
    /// The fact.
    pub value: LossValue,
}

/// The record of a [`LossDetail`], with the tag that every ledger member has.
#[derive(Model)]
#[model(tag = "kind", rename_all = "kebab-case")]
enum DetailRecord {
    Detail {
        #[model(decode_with = owned_name)]
        name: Cow<'static, str>,
        value: LossValue,
    },
}

impl From<DetailRecord> for LossDetail {
    fn from(record: DetailRecord) -> Self {
        let DetailRecord::Detail { name, value } = record;
        Self { name, value }
    }
}

impl From<&LossDetail> for DetailRecord {
    fn from(detail: &LossDetail) -> Self {
        Self::Detail {
            name: detail.name.clone(),
            value: detail.value.clone(),
        }
    }
}

/// Read a stable name, which the detail owns.
fn owned_name(
    path: &ModelPath<'_>,
    reader: &mut dyn ValueReader<'_>,
) -> Result<Cow<'static, str>, ModelError> {
    String::decode(path, reader).map(Cow::Owned)
}

/// The digest of a row as lowercase hexadecimal text.
mod digest {
    use isotrip_value::{
        Decode, Description, Encode, ModelError, ModelPath, Shape, ValueReader, ValueWriter,
    };

    pub(super) fn describe() -> Description {
        Description {
            name: None,
            shape: Shape::Text,
        }
    }

    pub(super) fn encode(
        digest: &[u8; 32],
        path: &ModelPath<'_>,
        writer: &mut dyn ValueWriter,
    ) -> Result<(), ModelError> {
        thin_rust_hex::Lower(digest)
            .to_string()
            .encode(path, writer)
    }

    pub(super) fn decode(
        path: &ModelPath<'_>,
        reader: &mut dyn ValueReader<'_>,
    ) -> Result<[u8; 32], ModelError> {
        let text = String::decode(path, reader)?;
        thin_rust_hex::decode_32_canonical(&text)
            .ok_or_else(|| ModelError::mismatch(path, "64 lowercase hexadecimal digits"))
    }
}

/// A base direction as its RDF 1.2 token.
mod direction {
    use isotrip_value::{
        Decode, Describe, Description, Encode, ModelError, ModelPath, ValueReader, ValueWriter,
    };
    use purrdf_events::TextDirection;

    pub(super) fn describe() -> Description {
        <Option<String>>::describe()
    }

    #[expect(
        clippy::ref_option,
        clippy::trivially_copy_pass_by_ref,
        reason = "the derive passes a `with` field by reference"
    )]
    pub(super) fn encode(
        direction: &Option<TextDirection>,
        path: &ModelPath<'_>,
        writer: &mut dyn ValueWriter,
    ) -> Result<(), ModelError> {
        direction.map(TextDirection::as_str).encode(path, writer)
    }

    pub(super) fn decode(
        path: &ModelPath<'_>,
        reader: &mut dyn ValueReader<'_>,
    ) -> Result<Option<TextDirection>, ModelError> {
        <Option<String>>::decode(path, reader)?
            .map(|token| {
                TextDirection::from_str_token(&token)
                    .ok_or_else(|| ModelError::mismatch(path, "ltr or rtl"))
            })
            .transpose()
    }
}

impl LossDetail {
    /// A count named `name`.
    #[must_use]
    pub const fn count(name: &'static str, count: u64) -> Self {
        Self {
            name: Cow::Borrowed(name),
            value: LossValue::Count { count },
        }
    }

    /// An identifier named `name`.
    #[must_use]
    pub fn identifier(name: &'static str, identifier: impl Into<String>) -> Self {
        Self {
            name: Cow::Borrowed(name),
            value: LossValue::Identifier {
                identifier: identifier.into(),
            },
        }
    }

    /// A term named `name`.
    #[must_use]
    pub const fn term(name: &'static str, term: LossTerm) -> Self {
        Self {
            name: Cow::Borrowed(name),
            value: LossValue::Term { term },
        }
    }

    /// A graph name named `name`.
    #[must_use]
    pub const fn graph(name: &'static str, graph: LossGraphName) -> Self {
        Self {
            name: Cow::Borrowed(name),
            value: LossValue::Graph { graph },
        }
    }
}

/// `Display` for a type whose `present` writes its one-line prose form.
macro_rules! display_by_presentation {
    ($($type:ty),+ $(,)?) => {$(
        impl std::fmt::Display for $type {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let mut out = String::new();
                self.present(&mut out);
                f.write_str(&out)
            }
        }
    )+};
}

display_by_presentation!(LossGraphName, LossTerm);

impl LossSubject {
    /// The subject spelled for a person: a pointer as `#` and its escaped
    /// tokens, a term or graph as its display text, a row as its identifier.
    /// `None` when the loss has no subject. Presentation only.
    #[must_use]
    pub fn text(&self) -> Option<String> {
        match self {
            Self::Absent => None,
            Self::Term { term } => Some(term.to_string()),
            Self::Row { kind, digest } => Some(format!("{kind} {}", thin_rust_hex::Lower(digest))),
            Self::Resource { kind, identifier } => Some(format!("{kind} {identifier}")),
            Self::Graph { graph } => Some(graph.to_string()),
            Self::Path { steps } => {
                let mut out = String::new();
                present_path(steps, &mut out);
                Some(out)
            }
            Self::Pointer { tokens } => {
                let mut out = String::from("#");
                for token in tokens {
                    purrdf_lex::json_pointer::push_token(&mut out, token);
                }
                Some(out)
            }
        }
    }

    /// The subject a JSON Pointer (RFC 6901) names: its reference tokens, with
    /// `~1` and `~0` decoded. The empty string names the document root (no
    /// tokens).
    ///
    /// # Errors
    ///
    /// [`LossPointerError`] when `pointer` is not a JSON Pointer: it is not
    /// empty and does not begin with `/`, or it holds a `~` not followed by `0`
    /// or `1`.
    pub fn parse_pointer(pointer: &str) -> Result<Self, LossPointerError> {
        purrdf_lex::json_pointer::tokens(pointer)
            .map(|tokens| Self::Pointer {
                tokens: tokens.into_iter().map(Cow::into_owned).collect(),
            })
            .ok_or_else(|| LossPointerError {
                text: pointer.to_owned(),
            })
    }
}

fn present_path(steps: &[LossPathStep], out: &mut String) {
    for step in steps {
        let _ = match step {
            LossPathStep::Element { name, position } => write!(out, "/{name}[{position}]"),
            LossPathStep::Attribute { name } => write!(out, "/@{name}"),
        };
    }
}

// ---------------------------------------------------------------------------
// Structured inspection
// ---------------------------------------------------------------------------

fn optional_unsigned<T: Copy + Into<u128>>(value: Option<T>) -> ErrorValue<'static> {
    value.map_or(ErrorValue::Absent, |value| {
        ErrorValue::Unsigned(value.into())
    })
}

impl StructuredError for LossSite {
    thin_rust_error::error_visit! {
        Unspecified => "loss-site-unspecified" {},
        Document { path, line, column } => "loss-site-document" {
            "path" => Value(path.as_deref().map_or(ErrorValue::Absent, ErrorValue::Text)),
            "line" => Value(optional_unsigned(*line)),
            "column" => Value(optional_unsigned(*column)),
        },
        Gts { segment, frame, term, quad, reifier } => "loss-site-gts" {
            "segment" => Value(optional_unsigned(*segment)),
            "frame" => Value(optional_unsigned(*frame)),
            "term" => Value(optional_unsigned(*term)),
            "quad" => Value(optional_unsigned(*quad)),
            "reifier" => Value(optional_unsigned(*reifier)),
        },
        Stage { name } => "loss-site-stage" {
            "name" => Code(name),
        },
    }
}

impl StructuredError for LossGraphName {
    thin_rust_error::error_visit! {
        Default => "loss-graph-default" {},
        Iri { value } => "loss-graph-iri" { "iri" => Identifier(value) },
        Blank { label, scope } => "loss-graph-blank" {
            "label" => Text(label),
            "scope" => Value(scope.as_deref().map_or(ErrorValue::Absent, ErrorValue::Text)),
        },
    }
}

impl StructuredError for LossTerm {
    thin_rust_error::error_visit! {
        Iri { value } => "loss-term-iri" { "iri" => Identifier(value) },
        Blank { label, scope } => "loss-term-blank" {
            "label" => Text(label),
            "scope" => Value(scope.as_deref().map_or(ErrorValue::Absent, ErrorValue::Text)),
        },
        Literal { lexical, datatype, language, direction } => "loss-term-literal" {
            "lexical" => Text(lexical),
            "datatype" => Identifier(datatype),
            "language" => Value(language.as_deref().map_or(ErrorValue::Absent, ErrorValue::Text)),
            "direction" => Value(direction.map_or(ErrorValue::Absent, |direction| ErrorValue::Code(direction.as_str()))),
        },
        Triple { subject, predicate, object } => "loss-term-triple" {
            "subject" => Record(&**subject),
            "predicate" => Record(&**predicate),
            "object" => Record(&**object),
        },
        Indexed { index } => "loss-term-indexed" { "index" => Unsigned(u128::from(*index)) },
    }
}

impl StructuredError for LossSubject {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        match self {
            Self::Absent => visitor.variant("loss-subject-absent"),
            Self::Term { term } => {
                visitor.variant("loss-subject-term");
                visitor.value(Some("term"), ErrorValue::Record(term));
            }
            Self::Row { kind, digest } => {
                visitor.variant("loss-subject-row");
                visitor.value(Some("kind"), ErrorValue::Code(kind));
                visitor.value(Some("digest"), ErrorValue::Bytes(digest));
            }
            Self::Resource { kind, identifier } => {
                visitor.variant("loss-subject-resource");
                visitor.value(Some("kind"), ErrorValue::Code(kind));
                visitor.value(Some("identifier"), ErrorValue::Text(identifier));
            }
            Self::Path { steps } => {
                visitor.variant("loss-subject-path");
                visitor.begin_list(Some("steps"), steps.len());
                for step in steps {
                    visitor.value(None, ErrorValue::Record(step));
                }
                visitor.end_list();
            }
            Self::Graph { graph } => {
                visitor.variant("loss-subject-graph");
                visitor.value(Some("graph"), ErrorValue::Record(graph));
            }
            Self::Pointer { tokens } => {
                visitor.variant("loss-subject-pointer");
                visitor.begin_list(Some("tokens"), tokens.len());
                for token in tokens {
                    visitor.value(None, ErrorValue::Text(token));
                }
                visitor.end_list();
            }
        }
    }
}

impl StructuredError for LossPathStep {
    thin_rust_error::error_visit! {
        Element { name, position } => "loss-path-element" {
            "name" => Text(name),
            "position" => Unsigned(u128::from(*position)),
        },
        Attribute { name } => "loss-path-attribute" { "name" => Text(name) },
    }
}

impl StructuredError for LossValue {
    thin_rust_error::error_visit! {
        Count { count } => "loss-value-count" { "count" => Unsigned(u128::from(*count)) },
        Identifier { identifier } => "loss-value-identifier" { "identifier" => Text(identifier) },
        Term { term } => "loss-value-term" { "term" => Record(term) },
        Graph { graph } => "loss-value-graph" { "graph" => Record(graph) },
    }
}

impl StructuredError for LossDetail {
    thin_rust_error::error_visit! {
        @record self { name, value } => "loss-detail" {
            "name" => Code(self.name.as_ref()),
            "value" => Record(&self.value),
        }
    }
}

// ---------------------------------------------------------------------------
// Presentation
// ---------------------------------------------------------------------------

impl LossGraphName {
    fn present(&self, out: &mut String) {
        match self {
            Self::Default => out.push_str("the default graph"),
            Self::Iri { value: iri } => {
                let _ = write!(out, "<{iri}>");
            }
            Self::Blank {
                label,
                scope: Some(scope),
            } => {
                let _ = write!(out, "_:{label} (scope {scope})");
            }
            Self::Blank { label, scope: None } => {
                let _ = write!(out, "_:{label}");
            }
        }
    }
}

impl LossTerm {
    fn present(&self, out: &mut String) {
        let _ = match self {
            Self::Iri { value: iri } => write!(out, "<{iri}>"),
            Self::Blank {
                label,
                scope: Some(scope),
            } => write!(out, "_:{label} (scope {scope})"),
            Self::Blank { label, scope: None } => write!(out, "_:{label}"),
            Self::Literal {
                lexical,
                datatype,
                language: Some(language),
                direction: Some(direction),
            } => write!(
                out,
                "\"{lexical}\"@{language}--{} ({datatype})",
                direction.as_str()
            ),
            Self::Literal {
                lexical,
                datatype,
                language: Some(language),
                direction: None,
            } => write!(out, "\"{lexical}\"@{language} ({datatype})"),
            Self::Literal {
                lexical,
                datatype,
                language: None,
                ..
            } => write!(out, "\"{lexical}\"^^<{datatype}>"),
            Self::Triple {
                subject,
                predicate,
                object,
            } => {
                out.push_str("<< ");
                subject.present(out);
                out.push(' ');
                predicate.present(out);
                out.push(' ');
                object.present(out);
                out.push_str(" >>");
                Ok(())
            }
            Self::Indexed { index } => write!(out, "term {index}"),
        };
    }
}

impl LossSite {
    pub(super) fn present(&self, out: &mut String) {
        let _ = match self {
            Self::Unspecified => return,
            Self::Document { path, line, column } => {
                out.push_str("at ");
                out.push_str(path.as_deref().unwrap_or("the document"));
                if let Some(line) = line {
                    let _ = write!(out, ", line {line}");
                }
                if let Some(column) = column {
                    let _ = write!(out, ", column {column}");
                }
                return;
            }
            Self::Gts {
                segment,
                frame,
                term,
                quad,
                reifier,
            } => {
                out.push_str("at GTS");
                for (label, value) in [
                    ("segment", segment),
                    ("frame", frame),
                    ("term", term),
                    ("quad", quad),
                    ("reifier", reifier),
                ] {
                    if let Some(value) = value {
                        let _ = write!(out, " {label} {value}");
                    }
                }
                return;
            }
            Self::Stage { name } => write!(out, "in stage {name}"),
        };
    }
}

impl LossSubject {
    pub(super) fn present(&self, out: &mut String) {
        match self {
            Self::Absent => {}
            Self::Term { term } => {
                out.push_str("concerning ");
                term.present(out);
            }
            Self::Row { kind, digest } => {
                let _ = write!(
                    out,
                    "concerning {kind} row {}",
                    thin_rust_hex::Lower(digest)
                );
            }
            Self::Resource { kind, identifier } => {
                let _ = write!(out, "concerning {kind} {identifier}");
            }
            Self::Path { steps } => {
                out.push_str("concerning ");
                present_path(steps, out);
            }
            Self::Graph { graph } => {
                out.push_str("concerning graph ");
                graph.present(out);
            }
            Self::Pointer { tokens } => {
                out.push_str("concerning ");
                if tokens.is_empty() {
                    out.push_str("the document root");
                }
                for token in tokens {
                    purrdf_lex::json_pointer::push_token(out, token);
                }
            }
        }
    }
}

impl LossDetail {
    pub(super) fn present(&self, out: &mut String) {
        let _ = write!(out, "{}: ", self.name);
        match &self.value {
            LossValue::Count { count } => {
                let _ = write!(out, "{count}");
            }
            LossValue::Identifier { identifier } => out.push_str(identifier),
            LossValue::Term { term } => term.present(out),
            LossValue::Graph { graph } => graph.present(out),
        }
    }
}
