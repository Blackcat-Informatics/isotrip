// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Fidelity §N.3 native RDF 1.2 dataset exchanges. Read a complete document,
//! choose a view explicitly and verify each staged target before release.

mod read;
#[cfg(test)]
mod tests;
mod write;

use isotrip_model::{
    Asset, Cancellation, ComparisonError, ComparisonLimits, Interrupt, Limits, Unit, UnitError,
};
use purrdf_core::{
    RdfDataset, RdfDiagnostic, TermId, TermRef, ir::import::DatasetImportError, langtag,
};
use purrdf_lex::allocation::StorageError;
use purrdf_rdf::{BorrowedReadError, NativeRdfFormat};

/// Exact grammar selected by the route, independent of file name and bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syntax {
    /// Turtle 1.2 graph.
    Turtle,
    /// `TriG` 1.2 dataset, including empty named graphs.
    TriG,
    /// N-Triples 1.2 graph.
    NTriples,
    /// N-Quads 1.2 dataset without empty named graphs.
    NQuads,
}

impl Syntax {
    /// Route token for this edition.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Turtle => "turtle12",
            Self::TriG => "trig12",
            Self::NTriples => "ntriples12",
            Self::NQuads => "nquads12",
        }
    }

    const fn format(self) -> NativeRdfFormat {
        match self {
            Self::Turtle => NativeRdfFormat::Turtle,
            Self::TriG => NativeRdfFormat::TriG,
            Self::NTriples => NativeRdfFormat::NTriples,
            Self::NQuads => NativeRdfFormat::NQuads,
        }
    }
}

/// One complete standalone document. A caller base must be absolute.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    /// Selected grammar.
    pub syntax: Syntax,
    /// Exact UTF-8 input.
    pub bytes: &'a [u8],
    /// Optional external base. Line grammars still require absolute IRIs.
    pub base: Option<&'a str>,
}

/// Selection for exporting a logical unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The independent RDF overlay.
    Explicit,
    /// The overlay and every verified generated graph.
    Expanded,
}

/// Material outside the dataset comparison. Counts cover the complete source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exclusion {
    /// Original document spelling, counted in octets.
    SourceBytes(usize),
    /// Ordered asset objects, including their original bytes.
    Assets(usize),
    /// The alternative view as a separately recoverable dataset.
    View(View),
}

/// Staged result with the scope exclusions for the operation report.
#[derive(Debug)]
pub struct Product<T> {
    /// Selected dataset carrier.
    pub value: T,
    /// Unselected material under the requested dataset comparison.
    pub exclusions: Vec<Exclusion>,
}

/// Finite inclusive per-stage ceilings, including when reopening a generated target.
#[derive(Debug, Clone, Copy)]
pub struct RdfLimits {
    /// Maximum original document plus caller base in bytes.
    pub input: usize,
    /// Maximum serialized bytes. Also bounds the input to the verification read.
    pub output: usize,
    /// Turtle and `TriG` parser storage ceiling, including source occurrences.
    pub parser_memory: usize,
    /// Turtle and `TriG` parser progress units.
    pub parser_work: u64,
    /// Each resident dataset and complete unit admission under Profile U.
    pub model: Limits,
    /// Comparison of the selected dataset with the reopened target.
    pub comparison: ComparisonLimits,
}

/// One explicit operation context. Reuse only while the stop token remains unset.
#[derive(Debug)]
pub struct Adapter<'a> {
    /// Fresh limits for each operation.
    pub limits: RdfLimits,
    /// Shared cancellation authority.
    pub stop: &'a Cancellation,
}

/// No adapter failure publishes bytes or a partial unit.
#[derive(Debug)]
pub enum Error {
    /// Byte, item or cancellation limit.
    Interrupted(Interrupt),
    /// Invalid bytes, with the valid prefix length.
    Utf8(std::str::Utf8Error),
    /// Invalid external base.
    Base(purrdf_iri::IriError),
    /// Native lexical or structural failure, with position when available.
    Syntax(Box<RdfDiagnostic>),
    /// Invalid term under the interchange grammar.
    Term(&'static str),
    /// Requested target cannot represent these named graphs.
    Graphs {
        /// Either named-graph or empty-named-graph.
        feature: &'static str,
        /// Number of affected graph names.
        count: usize,
    },
    /// The emitted document differs under dataset comparison.
    Mismatch,
    /// Physical storage or parser memory refusal.
    Storage(StorageError),
    /// Buffer reservation failed.
    Allocation(std::collections::TryReserveError),
    /// Failed to acquire a complete resident dataset.
    Import(DatasetImportError<BorrowedReadError>),
    /// A binding, ownership or admission check failed.
    Unit(UnitError),
    /// Verification could not finish.
    Comparison(ComparisonError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Interrupted(e) => std::fmt::Display::fmt(e, f),
            Self::Utf8(value) => write!(f, "E_UTF8: {value}"),
            Self::Base(value) => write!(f, "E_CONTEXT: {value}"),
            Self::Syntax(value) => write!(f, "E_PROFILE: {value}"),
            Self::Term(value) => write!(f, "E_TERM: {value}"),
            Self::Graphs { count, feature, .. } => {
                write!(f, "E_LOSS: cannot represent {count} {feature} declarations")
            }
            Self::Mismatch => f.write_str("E_EVIDENCE: native RDF round trip changed the dataset"),
            Self::Storage(value) => write!(f, "E_LIMIT: {value}"),
            Self::Allocation(value) => write!(f, "E_LIMIT: {value}"),
            Self::Import(value) => write!(f, "native dataset acquisition failed: {value}"),
            Self::Unit(e) => std::fmt::Display::fmt(e, f),
            Self::Comparison(e) => std::fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Interrupted(e) => std::error::Error::source(e),
            Self::Utf8(e) => Some(e),
            Self::Base(e) => Some(e),
            Self::Syntax(e) => Some(e.as_ref()),
            Self::Storage(e) => Some(e),
            Self::Allocation(e) => Some(e),
            Self::Import(e) => Some(e),
            Self::Unit(e) => std::error::Error::source(e),
            Self::Comparison(e) => std::error::Error::source(e),
            _ => None,
        }
    }
}
impl From<Interrupt> for Error {
    fn from(value: Interrupt) -> Self {
        Self::Interrupted(value)
    }
}
impl From<std::str::Utf8Error> for Error {
    fn from(value: std::str::Utf8Error) -> Self {
        Self::Utf8(value)
    }
}
impl From<purrdf_iri::IriError> for Error {
    fn from(value: purrdf_iri::IriError) -> Self {
        Self::Base(value)
    }
}
impl From<StorageError> for Error {
    fn from(value: StorageError) -> Self {
        Self::Storage(value)
    }
}
impl From<std::collections::TryReserveError> for Error {
    fn from(value: std::collections::TryReserveError) -> Self {
        Self::Allocation(value)
    }
}
impl From<DatasetImportError<BorrowedReadError>> for Error {
    fn from(value: DatasetImportError<BorrowedReadError>) -> Self {
        Self::Import(value)
    }
}
impl From<UnitError> for Error {
    fn from(value: UnitError) -> Self {
        Self::Unit(value)
    }
}
impl From<ComparisonError> for Error {
    fn from(value: ComparisonError) -> Self {
        Self::Comparison(value)
    }
}

impl Error {
    fn diagnostic(cause: RdfDiagnostic) -> Self {
        match cause.storage_error() {
            Some(error) => Self::Storage(error),
            None => Self::Syntax(Box::new(cause)),
        }
    }
}

impl Adapter<'_> {
    fn admit(&self, data: &RdfDataset) -> Result<(), Error> {
        let mut budget = self.limits.model.start(self.stop);
        budget.charge(data.term_count(), data.rdf_payload_bytes())?;
        budget.charge(data.rdf_row_count(), 0)?;
        budget.charge(data.named_graphs().count(), 0)?;
        // The syntax terminal also accepts tags that fail BCP 47 well-formedness.
        let terms = u32::try_from(data.term_count()).map_err(|_overflow| Interrupt::Items)?;
        // A row subject can be a triple term only if the dictionary holds one.
        let mut triples = false;
        for index in 0..terms {
            self.stop.check()?;
            let id = TermId::from_index(index).map_err(|_overflow| Interrupt::Items)?;
            match data.resolve(id) {
                TermRef::Literal {
                    language: Some(tag),
                    ..
                } if !langtag::is_well_formed(tag) => {
                    return Err(Error::Term("invalid BCP 47 language tag"));
                }
                TermRef::Triple { s, .. } if matches!(data.resolve(s), TermRef::Triple { .. }) => {
                    return Err(Error::Term("quoted subject is a triple term"));
                }
                TermRef::Triple { .. } => triples = true,
                _ => {}
            }
        }
        if !triples {
            return Ok(());
        }
        for q in data
            .quads()
            .chain(data.reifier_quads())
            .chain(data.annotation_quads())
        {
            self.stop.check()?;
            if matches!(data.resolve(q.s), TermRef::Triple { .. }) {
                return Err(Error::Term("subject is a triple term"));
            }
        }
        Ok(())
    }

    /// Import the explicit dataset and optionally capture the exact source as asset one.
    /// Pass the original media string only for a requested capture.
    ///
    /// # Errors
    /// Returns the read error or refuses an invalid media string, ownership conflict,
    /// budget violation, cancellation or incomplete unit.
    pub fn import(
        &self,
        source: Source<'_>,
        capture: Option<&str>,
    ) -> Result<Product<Unit>, Error> {
        let data = self.read(source)?;
        let (assets, exclusions) = if let Some(media) = capture {
            let mut budget = self.limits.model.start(self.stop);
            budget.charge(1, media.len())?;
            budget.charge(0, source.bytes.len())?;
            let mut bytes = Vec::new();
            bytes.try_reserve_exact(source.bytes.len())?;
            bytes.extend_from_slice(source.bytes);
            let mut label = String::new();
            label.try_reserve_exact(media.len())?;
            label.push_str(media);
            (
                vec![Asset {
                    profile: 0,
                    media: label,
                    source: bytes,
                }],
                vec![],
            )
        } else {
            (vec![], vec![Exclusion::SourceBytes(source.bytes.len())])
        };
        let value = Unit::attach(data, assets, self.limits.model, self.stop)?;
        Ok(Product { value, exclusions })
    }

    /// Export only the selected dataset and count all excluded assets.
    ///
    /// # Errors
    /// Returns the same refusals as [`Self::write`].
    pub fn export(
        &self,
        unit: &Unit,
        view: View,
        target: Syntax,
    ) -> Result<Product<Vec<u8>>, Error> {
        let (data, other) = match view {
            View::Explicit => (unit.explicit(), View::Expanded),
            View::Expanded => (unit.expanded(), View::Explicit),
        };
        let value = self.write(data, target)?;
        let mut exclusions = vec![Exclusion::View(other)];
        if !unit.assets().is_empty() {
            exclusions.push(Exclusion::Assets(unit.assets().len()));
        }
        Ok(Product { value, exclusions })
    }

    /// Re-encode the explicit dataset under the chosen target syntax.
    ///
    /// # Errors
    /// Propagates every [`Self::read`] and [`Self::write`] refusal.
    pub fn transcode(&self, source: Source<'_>, target: Syntax) -> Result<Product<Vec<u8>>, Error> {
        let data = self.read(source)?;
        Ok(Product {
            value: self.write(&data, target)?,
            exclusions: vec![Exclusion::SourceBytes(source.bytes.len())],
        })
    }
}
