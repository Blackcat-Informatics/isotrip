// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Profile U admission, extraction and graph ownership.

use std::{convert::Infallible, fmt::NumBuffer, num::NonZeroU64, sync::Arc};

use isotrip_core::Budget;
use isotrip_format::{AssetContent, AssetRule};
use isotrip_gpd::{Bounds, Engine, Typed};
use purrdf_core::{
    BlankScope, QuadIds, RdfDataset, RdfDatasetBuilder, TermId,
    ir::import::{DatasetImportError, DatasetImporter},
};
use purrdf_lex::allocation::{Admission, Memory, Resident, StorageError};

use crate::{
    ArchiveRows, Cancellation, ComparisonError, ComparisonLimits, Interrupt, Limits, LineOperation,
    LinesError, datasets_equal, profiles, unit_blank_label,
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
#[derive(Debug)]
pub enum UnitError {
    /// An input or generated statement exceeded a limit or was cancelled.
    Interrupted(Interrupt),
    /// Unknown profile or invalid media or source grammar.
    Profile {
        /// One-based asset position.
        key: usize,
        /// Violated admission rule.
        reason: &'static str,
    },
    /// A textual source contains invalid UTF-8.
    Utf8 {
        /// One-based asset position.
        key: usize,
        /// Decoder failure including the valid prefix length.
        source: std::str::Utf8Error,
    },
    /// The lines of a source were not produced. A source of the lines profile
    /// is refused this way when the caller supplies no operation of lines.
    Lines {
        /// One-based asset position.
        key: usize,
        /// The refusal of the operation, with its kind.
        source: LinesError,
    },
    /// Ordered JSON failed lexical or structural validation.
    Tree {
        /// One-based asset position.
        key: usize,
        /// Parser failure and position.
        source: isotrip_tree::Error,
    },
    /// A CSV record failed grammar or width checks.
    Matrix {
        /// One-based asset position.
        key: usize,
        /// Table reader failure.
        source: isotrip_matrix::Code,
    },
    /// A typed source or binding could not be verified.
    Typed(isotrip_gpd::Error),
    /// A protected graph is missing, different or claimed by an overlay.
    Ownership,
    /// A temporary collection could not grow.
    Allocation(std::collections::TryReserveError),
    /// The RDF builder refused storage.
    Storage(StorageError),
    /// The input could not be imported completely.
    Import(DatasetImportError<Infallible>),
    /// Validation of a constructed dataset failed.
    Invalid(Box<purrdf_core::RdfDiagnostic>),
}

impl std::fmt::Display for UnitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Interrupted(e) => std::fmt::Display::fmt(e, f),
            Self::Profile { key, reason, .. } => write!(f, "E_PROFILE at asset {key}: {reason}"),
            Self::Utf8 { key, source, .. } => write!(f, "E_UTF8 at asset {key}: {source}"),
            Self::Lines { key, source, .. } => write!(f, "lines of asset {key}: {source}"),
            Self::Tree { key, source, .. } => write!(f, "E_PROFILE at JSON asset {key}: {source}"),
            Self::Matrix { key, source, .. } => write!(f, "E_PROFILE at CSV asset {key}: {source}"),
            Self::Typed(value) => write!(f, "typed interchange: {value}"),
            Self::Ownership => f.write_str("E_OWNERSHIP: generated graph conflict"),
            Self::Allocation(value) => write!(f, "unit allocation refused: {value}"),
            Self::Storage(value) => write!(f, "RDF storage refused: {value}"),
            Self::Import(value) => write!(f, "RDF import refused: {value}"),
            Self::Invalid(value) => write!(f, "invalid RDF dataset: {value}"),
        }
    }
}

impl std::error::Error for UnitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Interrupted(e) => std::error::Error::source(e),
            Self::Utf8 { source, .. } => Some(source),
            Self::Lines { source, .. } => Some(source),
            Self::Tree { source, .. } => Some(source),
            Self::Matrix { source, .. } => Some(source),
            Self::Typed(e) => Some(e),
            Self::Allocation(e) => Some(e),
            Self::Storage(e) => Some(e),
            Self::Import(e) => Some(e),
            Self::Invalid(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}
impl From<Interrupt> for UnitError {
    fn from(value: Interrupt) -> Self {
        Self::Interrupted(value)
    }
}
impl From<isotrip_gpd::Error> for UnitError {
    fn from(value: isotrip_gpd::Error) -> Self {
        Self::Typed(value)
    }
}
impl From<std::collections::TryReserveError> for UnitError {
    fn from(value: std::collections::TryReserveError) -> Self {
        Self::Allocation(value)
    }
}
impl From<StorageError> for UnitError {
    fn from(value: StorageError) -> Self {
        Self::Storage(value)
    }
}
impl From<DatasetImportError<Infallible>> for UnitError {
    fn from(value: DatasetImportError<Infallible>) -> Self {
        Self::Import(value)
    }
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
    let mut digits = NumBuffer::new();
    let label = unit_blank_label(key, &mut digits);
    builder.intern_blank_with_memory(label, BlankScope::DEFAULT, memory)
}

/// Input and type limits with optional independently negotiated schema pins.
/// Supply distinct one-based target keys and lowercase hexadecimal digests.
#[derive(Debug, Clone, Copy)]
pub struct UnitOptions<'a> {
    /// Cumulative allowance, including typed validation.
    pub input: Limits,
    /// Per-component numeric and structural bounds.
    pub bounds: Bounds,
    /// Required pins. Empty means no external schema commitment.
    pub expected: &'a [(usize, &'a str)],
    /// The assets that the unit admits.
    pub profiles: &'a Arc<[AssetRule]>,
    /// The operation that divides a source of the lines profile, under the
    /// invariant that [`LineOperation`] states. Without one, such a source is
    /// refused with `E_CAPABILITY`.
    pub lines: Option<&'a dyn LineOperation>,
    /// Traversal for ordered document assets. Without one these assets fail with a missing capability.
    pub tree: Option<&'a isotrip_tree::Binding>,
    /// Selected grammar of rectangular text assets. These assets require a reader.
    pub matrix: Option<&'a isotrip_matrix::Binding>,
}

impl From<Limits> for UnitOptions<'_> {
    fn from(input: Limits) -> Self {
        Self {
            input,
            bounds: Bounds::default(),
            expected: &[],
            profiles: AssetRule::installed(),
            lines: None,
            tree: None,
            matrix: None,
        }
    }
}

/// The reader required to verify a document cover during recovery.
/// This requirement travels with a resident unit. Archive bytes and logical
/// equality cover the datasets and assets alone.
#[derive(Debug)]
pub struct DocumentSource {
    /// The registration used to select the reader.
    pub alias: isotrip_format::Alias,
    /// The selected definition, including any local restriction.
    pub pin: isotrip_format::Pin,
}

/// Immutable §U.1 views and their admitted assets. Each asset owns one
/// graph in the expanded view. No owned graph occurs in the explicit view.
#[derive(Debug)]
pub struct Unit {
    explicit: Arc<RdfDataset>,
    expanded: Arc<RdfDataset>,
    assets: Vec<Asset>,
    profiles: Arc<[AssetRule]>,
    names: Vec<String>,
    typed: std::collections::BTreeMap<usize, Typed>,
    document_source: Option<Arc<DocumentSource>>,
}

impl Unit {
    /// Check the same sources, ownership and logical limits as [`Self::attach`]
    /// without constructing a combined view. Generated facts are temporary.
    ///
    /// # Errors
    /// Returns [`UnitError`] for source, ownership, limit, cancellation or
    /// storage failures. Supply a valid independently scoped RDF dataset.
    pub fn validate<'a>(
        explicit: &RdfDataset,
        assets: &[Asset],
        limits: impl Into<UnitOptions<'a>>,
        stop: &Cancellation,
    ) -> Result<(), UnitError> {
        prepare(explicit, assets, limits.into(), stop)?;
        stop.check()?;
        Ok(())
    }

    /// Attach ordered assets to a valid, independently scoped RDF dataset.
    /// Validate all sources eagerly, even for explicit-only consumers.
    /// Charge each input RDF row, declaration and term, each asset and each
    /// generated assertion as items. Bytes cover the input RDF payload,
    /// media and original octets.
    ///
    /// The expanded view numbers its terms in one order: the generated terms,
    /// then the terms of the overlay in the order of its rows as an Archive
    /// holds them ([`ArchiveRows`]), then any other term of the overlay. The
    /// unit read from the Archive of this unit expands to the same order.
    ///
    /// # Errors
    /// Returns [`UnitError`] on invalid or unsupported input, an existing
    /// owned graph (even empty), exhausted limits, cancellation or RDF failure.
    pub fn attach<'a>(
        explicit: Arc<RdfDataset>,
        assets: Vec<Asset>,
        limits: impl Into<UnitOptions<'a>>,
        stop: &Cancellation,
    ) -> Result<Self, UnitError> {
        let options = limits.into();
        let (builder, generated) = prepare(&explicit, &assets, options, stop)?;
        let expanded = expand(builder, &explicit, &generated.names, stop)?;
        stop.check()?;
        Ok(Self {
            explicit,
            expanded,
            assets,
            profiles: Arc::clone(options.profiles),
            names: generated.names,
            typed: generated.typed,
            document_source: None,
        })
    }

    /// Lift a supplied expansion by verifying the complete generated graph
    /// set against the assets. Input and limits follow [`Self::attach`].
    ///
    /// The explicit view is the supplied dataset without the owned graphs. The
    /// expanded view is not the supplied dataset. It is rebuilt from that
    /// overlay and the generated graphs, holds the same facts and numbers its
    /// terms as [`Self::attach`] numbers the expansion of the same overlay, so
    /// the identifiers of its terms can differ from those of the supplied
    /// dataset. It holds a reifier or an annotation of the supplied dataset
    /// as an ordinary row, as a unit read from an Archive does, so its
    /// reifier and annotation rows are empty.
    ///
    /// # Errors
    /// Returns [`UnitError::Ownership`] for any missing, changed or extra
    /// owned fact. Other refusals follow [`Self::attach`].
    pub fn lift<'a>(
        expanded: Arc<RdfDataset>,
        assets: Vec<Asset>,
        limits: impl Into<UnitOptions<'a>>,
        stop: &Cancellation,
    ) -> Result<Self, UnitError> {
        let options = limits.into();
        let mut budget = options.input.start(stop);
        charge_dataset(&expanded, &mut budget)?;
        let mut builder = RdfDatasetBuilder::new();
        let generated = profiles::generate(&assets, &mut builder, &mut budget, options, stop)?;
        let expected = freeze(builder)?;
        let explicit = verified_overlay(&expanded, &expected, &generated.names, stop)?;
        drop(expanded);
        let mut builder = RdfDatasetBuilder::new();
        replay(&mut builder, &expected, stop)?;
        drop(expected);
        let expanded = expand(builder, &explicit, &generated.names, stop)?;
        stop.check()?;
        Ok(Self {
            explicit,
            expanded,
            assets,
            profiles: Arc::clone(options.profiles),
            names: generated.names,
            typed: generated.typed,
            document_source: None,
        })
    }

    /// The rules that admitted the assets of this unit. They decide how each
    /// source is read.
    #[must_use]
    pub fn profiles(&self) -> &Arc<[AssetRule]> {
        &self.profiles
    }

    /// Require recovery to reopen the sole document asset with this reader.
    /// The declaration alone proves no correspondence with the dataset.
    /// # Errors
    /// Return a binding error for a second declaration, a different media
    /// type or any number of assets other than one.
    pub fn with_document_source(
        mut self,
        source: Arc<DocumentSource>,
    ) -> Result<Self, isotrip_format::Code> {
        if self.document_source.is_some()
            || !matches!(self.assets(), [asset] if asset.media == source.alias.media)
        {
            return Err(isotrip_format::Code::Bind);
        }
        self.document_source = Some(source);
        Ok(self)
    }

    /// The reader required for document recovery, if declared.
    #[must_use]
    pub fn document_source(&self) -> Option<&Arc<DocumentSource>> {
        self.document_source.as_ref()
    }

    /// Return the checked typed value for the one-based source key, if bound.
    #[must_use]
    pub fn typed(&self, key: usize) -> Option<&Typed> {
        self.typed.get(&key)
    }

    /// Invert a gpd-values document into a new JSON asset and its binding.
    /// Reapply the mapping before returning the verified unit. A supplied
    /// schema pin refers to the new source at key one.
    ///
    /// # Errors
    /// Rejects bad declarations, pins, trees, lossy representations or any
    /// admission failure of [`Self::attach`].
    pub fn from_typed<'a>(
        view: &[u8],
        options: impl Into<UnitOptions<'a>>,
        stop: &Cancellation,
    ) -> Result<Self, UnitError> {
        let mut options = options.into();
        let mut budget = options.input.start(stop);
        let mut engine = Engine::new(&mut budget, options.bounds);
        let value = engine.read_view(view, options.expected.first().map(|(_, pin)| *pin))?;
        let json = engine.representative(&value)?;
        let values = AssetRule::reading(options.profiles, AssetContent::Values)
            .ok_or(UnitError::Profile {
                key: 1,
                reason: "no rule reads a tree of values",
            })?
            .profile;
        let binding =
            engine.write_binding(1, values, json.as_bytes(), value.declaration().text())?;
        let values = Asset::reading(options.profiles, AssetContent::Values, json.into_bytes())
            .ok_or(UnitError::Profile {
                key: 1,
                reason: "no rule reads a tree of values",
            })?;
        let typed = Asset::reading(options.profiles, AssetContent::Typed, binding.into_bytes())
            .ok_or(UnitError::Profile {
                key: 2,
                reason: "no rule binds a typed value",
            })?;
        options.input = budget.remaining();
        let empty = freeze(RdfDatasetBuilder::new())?;
        let unit = Self::attach(empty, vec![values, typed], options, stop)?;
        if unit.typed(1) != Some(&value) {
            return Err(isotrip_gpd::Error::Type("inverse mismatch").into());
        }
        stop.check()?;
        Ok(unit)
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

    /// Return the name of the graph that each asset owns in the expanded view,
    /// in slot order. The explicit view holds none of them.
    #[must_use]
    pub fn owned_graphs(&self) -> &[String] {
        &self.names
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
    options: UnitOptions<'_>,
    stop: &Cancellation,
) -> Result<(RdfDatasetBuilder, profiles::Generated), UnitError> {
    let mut budget = options.input.start(stop);
    charge_dataset(explicit, &mut budget)?;
    let mut builder = RdfDatasetBuilder::new();
    let generated = profiles::generate(assets, &mut builder, &mut budget, options, stop)?;
    reject_conflicts(explicit, &generated.names)?;
    Ok((builder, generated))
}

fn charge_dataset(dataset: &RdfDataset, budget: &mut Budget<'_>) -> Result<(), Interrupt> {
    budget.charge(dataset.term_count(), dataset.rdf_payload_bytes())?;
    budget.charge(dataset.rdf_row_count(), 0)?;
    budget.charge(dataset.named_graphs().count(), 0)
}

/// Build the expanded view of the overlay `explicit` from `builder`, which
/// holds the generated graphs of the assets named `names`. This is the one
/// construction of an expansion, for every way in which a unit comes to exist.
///
/// A unit without owned graphs expands to its overlay itself. Otherwise the
/// terms of the overlay follow the generated terms, in the order of the rows as
/// an Archive holds them, and the dataset replays its families after that. The
/// unit read from the Archive of the overlay holds every row as an ordinary row
/// in that order, so both expansions number their terms alike.
fn expand(
    mut builder: RdfDatasetBuilder,
    explicit: &Arc<RdfDataset>,
    names: &[String],
    stop: &Cancellation,
) -> Result<Arc<RdfDataset>, UnitError> {
    if names.is_empty() {
        return Ok(Arc::clone(explicit));
    }
    let rows = ArchiveRows::new(
        explicit,
        |rows, count| rows.try_reserve_exact(count).map_err(UnitError::from),
        || stop.check().map_err(UnitError::from),
    )?;
    let mut importer = DatasetImporter::new(&mut builder, explicit.as_ref())?;
    if rows.merged() {
        for row in rows.rows() {
            stop.check()?;
            for id in [row.s, row.p, row.o].into_iter().chain(row.g) {
                importer.term(id)?;
            }
        }
    }
    importer.append()?;
    freeze(builder)
}

/// Put the generated facts of `expected` into the empty `builder`, each term
/// at the identifier that it had when the assets generated it.
fn replay(
    builder: &mut RdfDatasetBuilder,
    expected: &RdfDataset,
    stop: &Cancellation,
) -> Result<(), UnitError> {
    let mut importer = DatasetImporter::new(builder, expected)?;
    // A dataset numbers its terms with 32-bit identifiers.
    let terms = u32::try_from(expected.term_count())
        .ok()
        .ok_or(StorageError::SizeOverflow)?;
    for index in 0..terms {
        stop.check()?;
        importer.term(TermId::from_index(index).map_err(StorageError::Capacity)?)?;
    }
    importer.append()?;
    Ok(())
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

// The ordered identity of one RDF row in the supplied dictionary.
type Fact = (TermId, TermId, TermId, Option<TermId>);

// Generated statements are ground. Resolve only these terms into the
// supplied dictionary and compare sets there, including every storage role.
fn verified_overlay(
    input: &RdfDataset,
    expected: &RdfDataset,
    names: &[String],
    stop: &Cancellation,
) -> Result<Arc<RdfDataset>, UnitError> {
    let mut owned = Vec::new();
    owned.try_reserve(names.len())?;
    for name in names {
        let id = input
            .term_id_by_iri(name)
            .filter(|id| input.has_named_graph(*id))
            .ok_or(UnitError::Ownership)?;
        owned.push(id);
    }
    owned.sort_unstable();
    let owns = |graph: TermId| owned.binary_search(&graph).is_ok();
    let mut facts: Vec<Fact> = Vec::new();
    let mut builder = RdfDatasetBuilder::new();
    let mut import = DatasetImporter::new(&mut builder, input)?;
    let mut graphs = Vec::new();
    let mut rows = Vec::new();
    for id in input.named_graphs() {
        stop.check()?;
        if !owns(id) {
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
        if row.g.is_some_and(owns) {
            facts.try_reserve(1)?;
            facts.push((row.s, row.p, row.o, row.g));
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
    facts.sort_unstable();
    facts.dedup();
    require_facts(input, expected, &facts, stop)?;
    for id in graphs {
        builder.declare_named_graph(id)?;
    }
    for row in rows {
        builder.push_quad(row.s, row.p, row.o, row.g)?;
    }
    freeze(builder)
}

// Require the sorted, distinct owned facts to be exactly the expected quads.
// Each expected term is resolved in the supplied dictionary once.
fn require_facts(
    input: &RdfDataset,
    expected: &RdfDataset,
    facts: &[Fact],
    stop: &Cancellation,
) -> Result<(), UnitError> {
    let mut resolved = Vec::new();
    resolved.try_reserve_exact(expected.term_count())?;
    resolved.resize(expected.term_count(), None);
    let mut lookup = |id: TermId| -> Result<TermId, UnitError> {
        let slot = resolved.get_mut(id.index()).ok_or(UnitError::Ownership)?;
        if let Some(found) = *slot {
            return Ok(found);
        }
        let found = input
            .term_id_by_value(&expected.term_value(id))
            .ok_or(UnitError::Ownership)?;
        *slot = Some(found);
        Ok(found)
    };
    let mut matched = 0usize;
    for row in expected.quads() {
        stop.check()?;
        let fact = (
            lookup(row.s)?,
            lookup(row.p)?,
            lookup(row.o)?,
            row.g.map(&mut lookup).transpose()?,
        );
        if facts.binary_search(&fact).is_err() {
            return Err(UnitError::Ownership);
        }
        matched += 1;
    }
    if matched != facts.len() {
        return Err(UnitError::Ownership);
    }
    Ok(())
}
