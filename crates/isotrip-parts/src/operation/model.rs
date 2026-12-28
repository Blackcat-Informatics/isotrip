// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::{borrow::Cow, ops::Range};
/// One physical header occurrence, including malformed field lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// Original containing part occurrence.
    pub part: usize,
    /// Header order within its part, including repeats and invalid fields.
    pub ordinal: usize,
    /// Entire physical range, folding and line endings included.
    pub span: Range<usize>,
    /// Exact field name, absent for an invalid field line.
    pub name: Option<Range<usize>>,
    /// Value segments in order, retaining original horizontal whitespace.
    pub segments: Vec<Range<usize>>,
}

impl Header {
    /// Original bytes of this occurrence, without unfolding or charset guessing.
    #[must_use]
    pub fn raw<'a>(&self, source: &'a [u8]) -> &'a [u8] {
        &source[self.span.clone()]
    }

    /// RFC5322 unfolding removes physical line endings only. Every retained
    /// segment is a source slice; original folding remains in span/segments.
    #[must_use]
    pub fn unfolded(&self, source: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for segment in &self.segments {
            bytes.extend_from_slice(&source[segment.clone()]);
        }
        bytes
    }

    /// The unfolded value, borrowed from the source when no fold splits it.
    #[must_use]
    pub fn value<'a>(&self, source: &'a [u8]) -> Cow<'a, [u8]> {
        if let [segment] = self.segments.as_slice() {
            Cow::Borrowed(&source[segment.clone()])
        } else {
            Cow::Owned(self.unfolded(source))
        }
    }

    pub(super) fn named(&self, source: &[u8], name: &[u8]) -> bool {
        self.name
            .as_ref()
            .is_some_and(|range| source[range.clone()].eq_ignore_ascii_case(name))
    }
}

/// Declared media type and ordered parameter occurrences, including duplicates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaType {
    /// ASCII identity fold of the declared type token.
    pub main: Vec<u8>,
    /// ASCII identity fold of the declared subtype token.
    pub sub: Vec<u8>,
    /// Parameters in source order; names are ASCII-folded, values unchanged.
    pub parameters: Vec<(Vec<u8>, Vec<u8>)>,
}

impl MediaType {
    /// The folded type and subtype joined by their separator, without parameters.
    #[must_use]
    pub fn token(&self) -> Vec<u8> {
        [self.main.as_slice(), b"/", &self.sub].concat()
    }
}

/// Declared transfer encoding. Unknown or ambiguous declarations are never
/// silently substituted with a known decoder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferEncoding {
    /// RFC2045 default, or explicit 7bit.
    SevenBit,
    /// Explicit 8bit.
    EightBit,
    /// Explicit binary.
    Binary,
    /// Base64, decoded through the existing native binary home.
    Base64,
    /// RFC2045 quoted-printable.
    QuotedPrintable,
    /// Unfolded field value of an unsupported or malformed declaration.
    Unknown(Vec<u8>),
    /// Conflicting singleton declarations.
    Ambiguous,
}

impl TransferEncoding {
    /// Stable typed spelling independent of source token casing.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::SevenBit => "7bit",
            Self::EightBit => "8bit",
            Self::Binary => "binary",
            Self::Base64 => "base64",
            Self::QuotedPrintable => "quoted-printable",
            Self::Unknown(_) => "unknown",
            Self::Ambiguous => "ambiguous",
        }
    }
}

/// A flat part occurrence: children name indices, so depth never controls
/// native stack use during parsing, projection, cloning or destruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Parent occurrence, absent only for the root message.
    pub parent: Option<usize>,
    /// Child order under its parent.
    pub ordinal: usize,
    /// Nesting depth, with zero at the root.
    pub depth: usize,
    /// Exact part bytes, excluding its parent's delimiter-owned CRLF.
    pub span: Range<usize>,
    /// Original body bytes under this part's header separator.
    pub body: Range<usize>,
    /// Original ordered header occurrence indices.
    pub headers: Vec<usize>,
    /// Original ordered child occurrence indices.
    pub children: Vec<usize>,
    /// Parsed explicit or RFC-default media type; None denotes invalid/ambiguous declarations.
    pub media_type: Option<MediaType>,
    /// Exact declared transfer policy or a typed unsupported/ambiguous state.
    pub transfer_encoding: TransferEncoding,
}

/// Non-payload structure inside a multipart body, still present in the byte cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureKind {
    /// Original bytes preceding the first declared delimiter.
    Preamble,
    /// A delimiter introducing a child part, including parent-owned CRLF.
    Boundary,
    /// The declared closing delimiter ending the multipart body.
    ClosingBoundary,
    /// Original bytes following the closing delimiter.
    Epilogue,
}

impl StructureKind {
    /// Stable occurrence kind for RDF/query projection.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Preamble => "preamble",
            Self::Boundary => "boundary",
            Self::ClosingBoundary => "closingBoundary",
            Self::Epilogue => "epilogue",
        }
    }
}

/// An original structural occurrence under a part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Structure {
    /// Containing multipart part.
    pub part: usize,
    /// Original source range.
    pub span: Range<usize>,
    /// Typed structural role.
    pub kind: StructureKind,
}

/// A defect observed in the original bytes; it is not a guessed repair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemKind {
    /// A physical field line has no valid field-name/colon production.
    InvalidHeader,
    /// A folded continuation has no preceding valid field occurrence.
    OrphanFold,
    /// A physical line ends with LF without the required preceding CR.
    BareLf,
    /// A physical line uses CR without the following LF.
    BareCr,
    /// Original header bytes contain a non-ASCII octet.
    NonAsciiHeader,
    /// No empty physical line separates a part's fields and body.
    MissingHeaderSeparator,
    /// A MIME structural singleton field occurs more than once.
    DuplicateStructuralHeader,
    /// Repeated structural declarations disagree; no first-value repair is chosen.
    ConflictingStructuralHeaders,
    /// A media-type or boundary parameter does not define an unambiguous structure.
    InvalidContentType,
    /// A declared multipart boundary is absent from the declaration or body.
    MissingBoundary,
    /// A closing delimiter appears before any opening delimiter.
    MissingOpeningBoundary,
    /// A started multipart body has no matching closing delimiter.
    MissingClosingBoundary,
    /// An original delimiter candidate does not match the declared boundary.
    UnexpectedBoundary,
    /// Transfer spelling or payload does not admit a defined exact decoder.
    InvalidTransferEncoding,
    /// An encoded container cannot define child windows in original source bytes.
    UnsupportedContainerEncoding,
    /// A header encoded-word has broken delimiters, encoding token or transfer syntax.
    InvalidEncodedWord,
}

impl ProblemKind {
    /// Stable typed spelling for lossless RDF occurrences.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::InvalidHeader => "invalidHeader",
            Self::OrphanFold => "orphanFold",
            Self::BareLf => "bareLf",
            Self::BareCr => "bareCr",
            Self::NonAsciiHeader => "nonAsciiHeader",
            Self::MissingHeaderSeparator => "missingHeaderSeparator",
            Self::DuplicateStructuralHeader => "duplicateStructuralHeader",
            Self::ConflictingStructuralHeaders => "conflictingStructuralHeaders",
            Self::InvalidContentType => "invalidContentType",
            Self::MissingBoundary => "missingBoundary",
            Self::MissingOpeningBoundary => "missingOpeningBoundary",
            Self::MissingClosingBoundary => "missingClosingBoundary",
            Self::UnexpectedBoundary => "unexpectedBoundary",
            Self::InvalidTransferEncoding => "invalidTransferEncoding",
            Self::UnsupportedContainerEncoding => "unsupportedContainerEncoding",
            Self::InvalidEncodedWord => "invalidEncodedWord",
        }
    }
}

/// One typed problem at an unchanged original byte range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Containing part occurrence.
    pub part: usize,
    /// Original source range, possibly empty for a missing separator/boundary.
    pub span: Range<usize>,
    /// Closed typed observation.
    pub kind: ProblemKind,
}
