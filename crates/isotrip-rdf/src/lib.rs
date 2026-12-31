// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Fidelity §N.3 native RDF 1.2 dataset exchanges. Read a complete document,
//! choose a view explicitly and verify each staged target before release.

mod admit;
#[cfg(feature = "definition")]
pub mod definition;
mod names;
mod operation {
    pub(crate) mod number;
}
mod read;
pub mod resource;
#[cfg(test)]
mod tests;
mod write;

use std::sync::Arc;

use isotrip_format::{Code, Feature, Pin};
use isotrip_model::{
    Asset, Cancellation, ComparisonError, ComparisonLimits, Interrupt, Limits, Unit, UnitError,
};
use purrdf_core::{
    DrainCheckpoint, DrainFailure, FallibleDatasetView, RdfDataset, RdfDatasetBuilder,
    RdfDiagnostic, checkpointed_drain,
    ir::import::{DatasetImportError, DatasetImporter},
};
use purrdf_lex::allocation::StorageError;
use purrdf_rdf::BorrowedReadError;
mod binding;
pub use binding::{Binding, bindings, grammar, installed, internal, registry};

/// One complete standalone document. A caller base must be absolute.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    /// Selected grammar.
    pub syntax: &'a Binding,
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
    /// Controlled parser storage ceiling, including source occurrences.
    pub parser_memory: usize,
    /// Parser progress units or bytes consumed by a line reader.
    pub parser_work: u64,
    /// Each resident dataset and complete unit admission under Profile U.
    pub model: Limits,
    /// Comparison of the selected dataset with the reopened target.
    pub comparison: ComparisonLimits,
}

impl RdfLimits {
    /// Apply these per-operation ceilings under the shared cancellation signal.
    #[must_use]
    pub const fn adapter(self, stop: &Cancellation) -> Adapter<'_> {
        Adapter { limits: self, stop }
    }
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
    /// Operation or definition unavailable to this receiver.
    Registration(Code),
    /// A selected definition excludes an observed feature.
    Excluded(Box<Pin>, Feature),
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
    /// A view failed or could not be read completely.
    Read {
        /// The status checkpoint that observed the failure, or `None` when a read
        /// reported it first.
        checkpoint: Option<DrainCheckpoint>,
        /// The view's own root cause.
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Registration(code) => std::fmt::Display::fmt(code, f),
            Self::Excluded(pin, feature) => {
                write!(f, "E_EXCLUDED: {} excludes {feature:?}", pin.id)
            }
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
            Self::Read {
                checkpoint: None,
                source,
            } => write!(f, "E_IO: the dataset view could not be read: {source}"),
            Self::Read {
                checkpoint: Some(DrainCheckpoint::Before),
                source,
            } => write!(
                f,
                "E_IO: the dataset view had failed before the read: {source}"
            ),
            Self::Read {
                checkpoint: Some(DrainCheckpoint::After),
                source,
            } => write!(f, "E_IO: the dataset view failed during the read: {source}"),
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
            Self::Read { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}
impl From<Code> for Error {
    fn from(code: Code) -> Self {
        Self::Registration(code)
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

impl<E, Evidence> From<DrainFailure<E, Evidence>> for Error
where
    E: std::error::Error + Send + Sync + 'static,
{
    fn from(failure: DrainFailure<E, Evidence>) -> Self {
        Self::Read {
            checkpoint: Some(failure.checkpoint),
            source: Box::new(failure.error),
        }
    }
}

impl Error {
    fn diagnostic(cause: RdfDiagnostic) -> Self {
        match cause.storage_error() {
            Some(error) => Self::Storage(error),
            None => Self::Syntax(Box::new(cause)),
        }
    }

    /// A read that a view refused before any status checkpoint saw the failure.
    fn read(source: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Read {
            checkpoint: None,
            source: Box::new(source),
        }
    }

    fn import<E: std::error::Error + Send + Sync + 'static>(cause: DatasetImportError<E>) -> Self {
        match cause {
            DatasetImportError::Read(source) => Self::read(source),
            DatasetImportError::Capacity(cause) => Self::Storage(StorageError::Capacity(cause)),
            DatasetImportError::Storage(cause) => Self::Storage(cause),
            // The importer reports further refusals as storage.
            other => Self::read(std::io::Error::other(other.to_string())),
        }
    }
}

impl Adapter<'_> {
    /// Copy a view into one frozen dataset after admitting it. Use this only for
    /// an operation that needs a resident dataset, and keep the result for every
    /// later use of the same view.
    ///
    /// The status of the view is sampled before the first read and after the
    /// last. A view that failed at either checkpoint yields no dataset.
    ///
    /// # Errors
    /// Returns [`Error::Read`] when the view failed, [`Error::Interrupted`] on
    /// cancellation or when the model limits are exceeded, and the refusals of
    /// admission: an invalid term, or a view that cannot name its graphs.
    pub fn freeze<V: FallibleDatasetView>(&self, data: &V) -> Result<Arc<RdfDataset>, Error> {
        checkpointed_drain(data, |data| {
            self.charge_reported(data)?;
            self.admit(data, None)?;
            let mut builder = RdfDatasetBuilder::new();
            DatasetImporter::try_new(&mut builder, data)
                .map_err(Error::import)?
                .try_append()
                .map_err(Error::import)?;
            self.stop.check()?;
            builder.freeze().map_err(Error::diagnostic)
        })
        .map_err(Error::from)?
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
        let limits = source.syntax.restrict(self.limits)?;
        let (assets, exclusions) = if let Some(media) = capture {
            source.syntax.feature(Feature::SourceCapture)?;
            let mut budget = limits.model.start(self.stop);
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
            (Vec::new(), source.exclusions())
        };
        let value = Unit::attach(data, assets, limits.model, self.stop)?;
        Ok(Product { value, exclusions })
    }

    /// Export only the selected dataset and count all excluded assets.
    ///
    /// Under either selection each blank node is written under its key in an
    /// Archive of the unit, which holds the explicit dataset. The generated
    /// graphs of the expanded dataset hold no blank node, so the text of either
    /// selection labels a node as the witness of the unit numbers it.
    ///
    /// # Errors
    /// Returns the same refusals as [`Self::write`], and refuses a blank node
    /// of the expanded dataset that the explicit dataset does not hold.
    pub fn export(
        &self,
        unit: &Unit,
        view: View,
        target: &Binding,
    ) -> Result<Product<Vec<u8>>, Error> {
        let (data, names) = match view {
            View::Explicit => (unit.explicit(), None),
            View::Expanded if Arc::ptr_eq(unit.expanded(), unit.explicit()) => {
                (unit.expanded(), None)
            }
            View::Expanded => (unit.expanded(), Some(unit.explicit().as_ref())),
        };
        let value = self.write_named(data, names, target)?;
        Ok(Product {
            value,
            exclusions: excluded(view, unit.assets().len()),
        })
    }

    /// Export a view that stands for the selected dataset of a logical unit with
    /// `assets` ordered assets. The view reaches the writer directly, so no frozen
    /// copy is made, and the product counts what the selection leaves out. Each
    /// blank node is written under its key in an Archive of the view itself, as
    /// [`Self::write`] writes it; [`Self::export`] labels the nodes of a unit by
    /// their keys in the Archive of its explicit dataset.
    ///
    /// # Errors
    /// Returns the same refusals as [`Self::write`].
    pub fn export_view<V: FallibleDatasetView>(
        &self,
        data: &V,
        selected: View,
        assets: usize,
        target: &Binding,
    ) -> Result<Product<Vec<u8>>, Error> {
        let value = self.write(data, target)?;
        Ok(Product {
            value,
            exclusions: excluded(selected, assets),
        })
    }

    /// Re-encode the explicit dataset under the chosen target syntax.
    ///
    /// # Errors
    /// Propagates every [`Self::read`] and [`Self::write`] refusal.
    pub fn transcode(
        &self,
        source: Source<'_>,
        target: &Binding,
    ) -> Result<Product<Vec<u8>>, Error> {
        let data = self.read(source)?;
        Ok(Product {
            value: self.write(&data, target)?,
            exclusions: source.exclusions(),
        })
    }
}

impl Source<'_> {
    fn exclusions(&self) -> Vec<Exclusion> {
        vec![Exclusion::SourceBytes(self.bytes.len())]
    }
}

/// What an export of the `selected` dataset of a unit with `assets` assets
/// leaves out: the other selection, and the assets.
fn excluded(selected: View, assets: usize) -> Vec<Exclusion> {
    let other = match selected {
        View::Explicit => View::Expanded,
        View::Expanded => View::Explicit,
    };
    let mut exclusions = vec![Exclusion::View(other)];
    if assets != 0 {
        exclusions.push(Exclusion::Assets(assets));
    }
    exclusions
}
