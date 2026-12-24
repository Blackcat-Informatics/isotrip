// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Profile U logical units and dataset equality over stable `PurRDF` snapshots.

mod profiles;
mod projection;
mod unit;

pub use isotrip_gpd as gpd;
pub use profiles::csv_reader;
pub use unit::{
    Asset, Unit, UnitError, UnitOptions, intern_unit_blank, intern_unit_blank_with_memory,
    units_equal,
};

pub use isotrip_core::{Cancellation, Interrupt, Limits};
use purrdf_core::{
    FallibleDatasetView, StopSignal,
    canonical_labelling::{LabellingCapacity, Limit, Scope, ViewError, label_view_with_capacity},
};

/// Inclusive limits for one dataset comparison.
#[derive(Debug, Clone, Copy)]
pub struct ComparisonLimits {
    /// Both inputs together. Count each declaration, row and visited term
    /// (including datatype IRIs) and their UTF-8 payloads at every occurrence.
    pub input: Limits,
    /// Combined byte weight of the lowered canonical lines.
    pub label_bytes: u64,
    /// Combined work credit under the `PurRDF` labelling debit schedule.
    pub credit: u64,
}

/// An input whose snapshot could not be read completely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// First argument.
    Left,
    /// Second argument.
    Right,
}

/// Failures that preclude either equality verdict.
#[derive(Debug)]
pub enum ComparisonError {
    /// An input or cancellation checkpoint refused the operation.
    Interrupted(Interrupt),
    /// The source failed, including an iterator ending after a failed read.
    Read {
        /// Snapshot being projected.
        side: Side,
        /// Original provider error.
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    /// The view cannot enumerate graph declarations.
    GraphsUnavailable(Side),
    /// A literal's datatype did not resolve to an IRI.
    InvalidDatatype(Side),
    /// A projected dataset failed structural validation.
    InvalidProjection {
        /// Snapshot being projected.
        side: Side,
        /// Original validation failure.
        source: Box<purrdf_core::RdfDiagnostic>,
    },
    /// The private comparison dataset could not be built.
    Storage(purrdf_lex::allocation::StorageError),
    /// The canonical labelling engine refused the comparison, including
    /// [`ViewError::Exhausted`] on exhausted work credit.
    Canonical(Box<ViewError<std::convert::Infallible>>),
}

impl std::fmt::Display for ComparisonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Interrupted(e) => std::fmt::Display::fmt(e, f),
            Self::Read { side, .. } => write!(f, "cannot read the {side:?} dataset"),
            Self::GraphsUnavailable(value) => {
                write!(f, "named graph support required on the {value:?} dataset")
            }
            Self::InvalidDatatype(value) => {
                write!(f, "invalid datatype reference on the {value:?} dataset")
            }
            Self::InvalidProjection { side, .. } => {
                write!(f, "invalid RDF projection of the {side:?} dataset")
            }
            Self::Storage(_) => f.write_str("comparison storage refused"),
            Self::Canonical(_) => f.write_str("dataset comparison refused"),
        }
    }
}

impl std::error::Error for ComparisonError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Interrupted(e) => std::error::Error::source(e),
            Self::Read { source, .. } => Some(source.as_ref()),
            Self::InvalidProjection { source, .. } => Some(source.as_ref()),
            Self::Storage(e) => Some(e),
            Self::Canonical(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}
impl From<Interrupt> for ComparisonError {
    fn from(value: Interrupt) -> Self {
        Self::Interrupted(value)
    }
}
impl From<purrdf_lex::allocation::StorageError> for ComparisonError {
    fn from(value: purrdf_lex::allocation::StorageError) -> Self {
        Self::Storage(value)
    }
}

/// A cancellation token as the stop signal that `PurRDF` operations poll.
/// Hold a reference to the token, or a shared pointer where the operation
/// takes an owned signal.
#[derive(Debug)]
pub struct Stop<T>(pub T);

impl<T> StopSignal for Stop<T>
where
    T: std::ops::Deref<Target = Cancellation> + Send + Sync + std::fmt::Debug,
{
    fn stopped(&self) -> bool {
        self.0.requested()
    }
}

/// Compare two RDF 1.2 datasets under Profile U §U.2.
///
/// Supply stable, valid datasets with complete named graph inventories and
/// fresh blank scopes for independent imports within each dataset. One
/// bijection covers all positions. Reifier and annotation rows contribute
/// assertions. Identity excludes storage roles, order, multiplicity and assets.
///
/// Configure backend I/O limits on each view. The input and labelling limits
/// bound logical work, independent of the provider's memory and I/O charges.
///
/// # Errors
/// Returns [`ComparisonError`] on failed reads, exhausted resources, cancellation
/// or a refused projection or labelling. Only a completed comparison returns
/// a boolean. There is no panic for inputs satisfying the view contract.
pub fn datasets_equal<A: FallibleDatasetView, B: FallibleDatasetView>(
    left: &A,
    right: &B,
    limits: ComparisonLimits,
    stop: &Cancellation,
) -> Result<bool, ComparisonError> {
    let mut budget = limits.input.start(stop);
    let a = projection::project(left, Side::Left, &mut budget)?;
    let b = projection::project(right, Side::Right, &mut budget)?;
    stop.check()?;
    let signal = Stop(stop);
    // Compare the complete sequence. An empty graph has a canonical
    // line but no N-Quads spelling. A digest alone cannot prove equality.
    // The engine limit alone exempts some inputs. Debit all work for
    // both sides from a single caller-controlled account.
    let mut capacity = LabellingCapacity::new(limits.input.items as u64, limits.label_bytes)
        .with_credit(limits.credit, Some(&signal));
    let mut label = |dataset: &purrdf_core::RdfDataset| {
        label_view_with_capacity(
            dataset,
            &[],
            Scope::Dataset,
            Limit::ENGINE,
            Some(&signal),
            &mut capacity,
        )
        .map_err(|error| match error {
            ViewError::Stopped => ComparisonError::Interrupted(Interrupt::Cancelled),
            other => ComparisonError::Canonical(Box::new(other)),
        })
    };
    let left_labels = label(&a)?;
    let right_labels = label(&b)?;
    let equal = left_labels.labelled().lines == right_labels.labelled().lines;
    projection::checkpoint(left, Side::Left)?;
    projection::checkpoint(right, Side::Right)?;
    stop.check()?;
    Ok(equal)
}

#[cfg(test)]
mod tests;
