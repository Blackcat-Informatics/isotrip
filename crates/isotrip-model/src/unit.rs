// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Profile U admission, extraction and graph ownership.

use std::{collections::HashSet, convert::Infallible, num::NonZeroU64, sync::Arc};

use isotrip_core::Budget;
use purrdf_core::{
    BlankScope, QuadIds, RdfDataset, RdfDatasetBuilder, TermId,
    ir::import::{DatasetImportError, DatasetImporter},
};
use purrdf_lex::allocation::{Admission, Memory, Resident, StorageError};
use thiserror::Error;

use crate::{
    Cancellation, ComparisonError, ComparisonLimits, Interrupt, Limits, datasets_equal, profiles,
};

/// One source witness. Equality includes profile, exact media and every byte.
/// Compare just `source` for §2 source equality. Admission occurs at the unit boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// Profile octet. Media alone never selects an interpretation.
    pub profile: u8,
    /// Original ASCII media string.
    pub media: String,
    /// Original octets, including any terminator.
    pub source: Vec<u8>,
}

impl Asset {
    /// Return the profile identifier, without resolving it.
    #[must_use]
    pub fn profile_iri(&self) -> String {
        format!("https://isotrip.dev/0.2/profile/{}", self.profile)
    }
}

/// Refusal to publish a logical unit or combined view.
#[derive(Debug, Error)]
pub enum UnitError {
    /// An input or generated statement exceeded a limit or was cancelled.
    #[error(transparent)]
    Interrupted(#[from] Interrupt),
    /// Unknown profile or invalid media or source grammar.
    #[error("E_PROFILE at asset {key}: {reason}")]
    Profile {
        /// One-based asset position.
        key: usize,
        /// Violated admission rule.
        reason: &'static str,
    },
    /// A textual source contains invalid UTF-8.
    #[error("E_UTF8 at asset {key}: {source}")]
    Utf8 {
        /// One-based asset position.
        key: usize,
        /// Decoder failure including the valid prefix length.
        source: std::str::Utf8Error,
    },
    /// Ordered JSON failed lexical or structural validation.
    #[error("E_PROFILE at JSON asset {key}: {source}")]
    Json {
        /// One-based asset position.
        key: usize,
        /// Parser failure and position.
        source: purrdf_lex::json::Error,
    },
    /// A CSV record failed grammar or width checks.
    #[error("E_PROFILE at CSV asset {key}: {source}")]
    Csv {
        /// One-based asset position.
        key: usize,
        /// Table reader failure.
        source: purrdf_core::csv::CsvError,
    },
    /// Profile 04 requires the §U.6 processor.
    #[error("E_BIND at asset {0}: typed bindings are unsupported")]
    UnsupportedBinding(usize),
    /// A protected graph is missing, different or claimed by an overlay.
    #[error("E_OWNERSHIP: generated graph conflict")]
    Ownership,
    /// A temporary collection could not grow.
    #[error("unit allocation refused: {0}")]
    Allocation(#[from] std::collections::TryReserveError),
    /// The RDF builder refused storage.
    #[error("RDF storage refused: {0}")]
    Storage(#[from] StorageError),
    /// The input could not be imported completely.
    #[error("RDF import refused: {0}")]
    Import(#[from] DatasetImportError<Infallible>),
    /// Validation of a constructed dataset failed.
    #[error("invalid RDF dataset: {0}")]
    Invalid(#[source] Box<purrdf_core::RdfDiagnostic>),
}

/// Intern a positive blank key in a builder dedicated to one unit.
/// Keep the builder across dictionary resets. Combine independent units
/// through [`Unit::merge_expanded`] to allocate fresh scopes.
///
/// # Errors
/// Returns a storage error if the builder refuses the term.
pub fn intern_unit_blank(
    builder: &mut RdfDatasetBuilder,
    key: NonZeroU64,
) -> Result<TermId, StorageError> {
    let live = builder.native_buffer_bytes()?;
    intern_unit_blank_with_memory(builder, key, &mut Memory::resume(&mut Resident, live))
}

/// Intern a positive key under the builder's original storage account.
/// The builder and account must belong to a single unit, as in [`intern_unit_blank`].
///
/// # Errors
/// Returns the storage refusal if the builder cannot admit the term.
pub fn intern_unit_blank_with_memory<S: Admission + ?Sized>(
    builder: &mut RdfDatasetBuilder,
    key: NonZeroU64,
    memory: &mut Memory<'_, S>,
) -> Result<TermId, StorageError> {
    builder.intern_blank_with_memory(&key.to_string(), BlankScope::DEFAULT, memory)
}

/// Immutable §U.1 views and their admitted assets. Each asset owns one
/// graph in the expanded view. No owned graph occurs in the explicit view.
#[derive(Debug)]
pub struct Unit {
    explicit: Arc<RdfDataset>,
    expanded: Arc<RdfDataset>,
    assets: Vec<Asset>,
    names: Vec<String>,
}

impl Unit {
    /// Check the same sources, ownership and logical limits as [`Self::attach`]
    /// without constructing a combined view. Generated facts are temporary.
    ///
    /// # Errors
    /// Returns [`UnitError`] for source, ownership, limit, cancellation or
    /// storage failures. Supply a valid independently scoped RDF dataset.
    pub fn validate(
        explicit: &RdfDataset,
        assets: &[Asset],
        limits: Limits,
        stop: &Cancellation,
    ) -> Result<(), UnitError> {
        prepare(explicit, assets, limits, stop)?;
        stop.check()?;
        Ok(())
    }

    /// Attach ordered assets to a valid, independently scoped RDF dataset.
    /// Validate all sources eagerly, even for explicit-only consumers.
    /// Charge each input RDF row, declaration and term, each asset and each
    /// generated assertion as items. Bytes cover the input RDF payload,
    /// media and original octets.
    ///
    /// # Errors
    /// Returns [`UnitError`] on invalid or unsupported input, an existing
    /// owned graph (even empty), exhausted limits, cancellation or RDF failure.
    pub fn attach(
        explicit: Arc<RdfDataset>,
        assets: Vec<Asset>,
        limits: Limits,
        stop: &Cancellation,
    ) -> Result<Self, UnitError> {
        let (mut builder, names) = prepare(&explicit, &assets, limits, stop)?;
        DatasetImporter::new(&mut builder, explicit.as_ref())?.append()?;
        let expanded = freeze(builder)?;
        stop.check()?;
        Ok(Self {
            explicit,
            expanded,
            assets,
            names,
        })
    }

    /// Lift a supplied expansion by verifying the complete generated graph
    /// set against the assets. Input and limits follow [`Self::attach`].
    ///
    /// # Errors
    /// Returns [`UnitError::Ownership`] for any missing, changed or extra
    /// owned fact. Other refusals follow [`Self::attach`].
    pub fn lift(
        expanded: Arc<RdfDataset>,
        assets: Vec<Asset>,
        limits: Limits,
        stop: &Cancellation,
    ) -> Result<Self, UnitError> {
        let mut budget = limits.start(stop);
        charge_dataset(&expanded, &mut budget)?;
        let mut builder = RdfDatasetBuilder::new();
        let names = profiles::generate(&assets, &mut builder, &mut budget)?;
        let expected = freeze(builder)?;
        let explicit = verified_overlay(&expanded, &expected, &names, stop)?;
        stop.check()?;
        Ok(Self {
            explicit,
            expanded,
            assets,
            names,
        })
    }

    /// Return the overlay, including empty graph declarations.
    #[must_use]
    pub fn explicit(&self) -> &Arc<RdfDataset> {
        &self.explicit
    }

    /// Return the overlay plus all verified generated graphs.
    #[must_use]
    pub fn expanded(&self) -> &Arc<RdfDataset> {
        &self.expanded
    }

    /// Return every asset in slot order.
    #[must_use]
    pub fn assets(&self) -> &[Asset] {
        &self.assets
    }

    /// Extract a witness by one-based key. Zero and absent keys return `None`.
    #[must_use]
    pub fn asset(&self, key: u64) -> Option<&Asset> {
        self.assets.get(usize::try_from(key.checked_sub(1)?).ok()?)
    }

    /// Combine two expanded views with fresh blank scopes per import.
    /// Charge both expanded datasets and both asset lists as in [`Self::attach`].
    /// The resulting dataset has no combined asset order.
    ///
    /// # Errors
    /// Returns [`UnitError::Ownership`] on conflicting assets at one path or
    /// an overlay claiming a protected graph. Limits, cancellation and storage
    /// failures also refuse the merge.
    pub fn merge_expanded(
        &self,
        other: &Self,
        limits: Limits,
        stop: &Cancellation,
    ) -> Result<Arc<RdfDataset>, UnitError> {
        let mut budget = limits.start(stop);
        for unit in [self, other] {
            charge_dataset(&unit.expanded, &mut budget)?;
            for asset in &unit.assets {
                asset.charge(&mut budget)?;
            }
        }
        reject_conflicts(&self.explicit, &other.names)?;
        reject_conflicts(&other.explicit, &self.names)?;
        // A common path necessarily has the same one-based position.
        for ((a, b), (left, right)) in self
            .names
            .iter()
            .zip(&other.names)
            .zip(self.assets.iter().zip(&other.assets))
        {
            if a == b && left != right {
                return Err(UnitError::Ownership);
            }
        }
        let mut builder = RdfDatasetBuilder::new();
        builder.push_dataset(&self.expanded)?;
        builder.push_dataset(&other.expanded)?;
        let result = freeze(builder)?;
        stop.check()?;
        Ok(result)
    }
}

impl Asset {
    pub(super) fn charge(&self, budget: &mut Budget<'_>) -> Result<(), Interrupt> {
        budget.charge(1, self.media.len())?;
        budget.charge(0, self.source.len())
    }
}

/// Compare ordered witnesses exactly and explicit datasets under §U.2.
/// The input allowance includes both asset lists as in [`Unit::attach`].
///
/// # Errors
/// Returns [`ComparisonError`] if cancellation or limits interrupt the
/// comparison or dataset comparison fails.
pub fn units_equal(
    left: &Unit,
    right: &Unit,
    mut limits: ComparisonLimits,
    stop: &Cancellation,
) -> Result<bool, ComparisonError> {
    let mut budget = limits.input.start(stop);
    for asset in left.assets.iter().chain(&right.assets) {
        asset.charge(&mut budget)?;
    }
    limits.input = budget.remaining();
    let equal = left.assets == right.assets;
    stop.check()?;
    if !equal {
        return Ok(false);
    }
    datasets_equal(&left.explicit, &right.explicit, limits, stop)
}

fn prepare(
    explicit: &RdfDataset,
    assets: &[Asset],
    limits: Limits,
    stop: &Cancellation,
) -> Result<(RdfDatasetBuilder, Vec<String>), UnitError> {
    let mut budget = limits.start(stop);
    charge_dataset(explicit, &mut budget)?;
    let mut builder = RdfDatasetBuilder::new();
    let names = profiles::generate(assets, &mut builder, &mut budget)?;
    reject_conflicts(explicit, &names)?;
    Ok((builder, names))
}

fn charge_dataset(dataset: &RdfDataset, budget: &mut Budget<'_>) -> Result<(), Interrupt> {
    budget.charge(dataset.term_count(), dataset.rdf_payload_bytes())?;
    budget.charge(dataset.rdf_row_count(), 0)?;
    budget.charge(dataset.named_graphs().count(), 0)
}

fn freeze(builder: RdfDatasetBuilder) -> Result<Arc<RdfDataset>, UnitError> {
    builder.freeze().map_err(|e| match e.storage_error() {
        Some(error) => UnitError::Storage(error),
        None => UnitError::Invalid(Box::new(e)),
    })
}

fn reject_conflicts(dataset: &RdfDataset, names: &[String]) -> Result<(), UnitError> {
    if names.iter().any(|name| {
        dataset
            .term_id_by_iri(name)
            .is_some_and(|id| dataset.has_named_graph(id))
    }) {
        return Err(UnitError::Ownership);
    }
    Ok(())
}

// Generated statements are ground. Resolve only these terms into the
// supplied dictionary and compare sets there, including every storage role.
fn verified_overlay(
    input: &RdfDataset,
    expected: &RdfDataset,
    names: &[String],
    stop: &Cancellation,
) -> Result<Arc<RdfDataset>, UnitError> {
    let mut owned = HashSet::new();
    owned.try_reserve(names.len())?;
    for name in names {
        let id = input
            .term_id_by_iri(name)
            .filter(|id| input.has_named_graph(*id))
            .ok_or(UnitError::Ownership)?;
        owned.insert(id);
    }
    let mut facts = HashSet::new();
    let mut builder = RdfDatasetBuilder::new();
    let mut import = DatasetImporter::new(&mut builder, input)?;
    let mut graphs = Vec::new();
    let mut rows = Vec::new();
    for id in input.named_graphs() {
        stop.check()?;
        if !owned.contains(&id) {
            graphs.try_reserve(1)?;
            graphs.push(import.term(id)?);
        }
    }
    for row in input
        .quads()
        .chain(input.reifier_quads())
        .chain(input.annotation_quads())
    {
        stop.check()?;
        if row.g.is_some_and(|g| owned.contains(&g)) {
            facts.try_reserve(1)?;
            facts.insert(row);
        } else {
            rows.try_reserve(1)?;
            rows.push(QuadIds {
                s: import.term(row.s)?,
                p: import.term(row.p)?,
                o: import.term(row.o)?,
                g: row.g.map(|g| import.term(g)).transpose()?,
            });
        }
    }
    let lookup = |id| {
        input
            .term_id_by_value(&expected.term_value(id))
            .ok_or(UnitError::Ownership)
    };
    for row in expected.quads() {
        stop.check()?;
        if !facts.remove(&QuadIds {
            s: lookup(row.s)?,
            p: lookup(row.p)?,
            o: lookup(row.o)?,
            g: row.g.map(lookup).transpose()?,
        }) {
            return Err(UnitError::Ownership);
        }
    }
    if !facts.is_empty() {
        return Err(UnitError::Ownership);
    }
    for id in graphs {
        builder.declare_named_graph(id)?;
    }
    for row in rows {
        builder.push_quad(row.s, row.p, row.o, row.g)?;
    }
    freeze(builder)
}
