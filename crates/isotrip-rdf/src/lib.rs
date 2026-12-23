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
use thiserror::Error;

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
#[derive(Debug, Error)]
pub enum Error {
    /// Byte, item or cancellation limit.
    #[error(transparent)]
    Interrupted(#[from] Interrupt),
    /// Invalid bytes, with the valid prefix length.
    #[error("E_UTF8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    /// Invalid external base.
    #[error("E_CONTEXT: {0}")]
    Base(#[from] purrdf_iri::IriError),
    /// Native lexical or structural failure, with position when available.
    #[error("E_PROFILE: {0}")]
    Syntax(#[source] Box<RdfDiagnostic>),
    /// Invalid term under the interchange grammar.
    #[error("E_TERM: {0}")]
    Term(&'static str),
    /// Requested target cannot represent these named graphs.
    #[error("E_LOSS: cannot represent {count} {feature} declarations")]
    Graphs {
        /// Either named-graph or empty-named-graph.
        feature: &'static str,
        /// Number of affected graph names.
        count: usize,
    },
    /// The emitted document differs under dataset comparison.
    #[error("E_EVIDENCE: native RDF round trip changed the dataset")]
    Mismatch,
    /// Physical storage or parser memory refusal.
    #[error("E_LIMIT: {0}")]
    Storage(#[from] StorageError),
    /// Buffer reservation failed.
    #[error("E_LIMIT: {0}")]
    Allocation(#[from] std::collections::TryReserveError),
    /// Failed to acquire a complete resident dataset.
    #[error("native dataset acquisition failed: {0}")]
    Import(#[from] DatasetImportError<BorrowedReadError>),
    /// A binding, ownership or admission check failed.
    #[error(transparent)]
    Unit(#[from] UnitError),
    /// Verification could not finish.
    #[error(transparent)]
    Comparison(#[from] ComparisonError),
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
                _ => {}
            }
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
