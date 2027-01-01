// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed physical files. A host supplies each direction of each codec
//! separately. The engine admits a file once as typed rows, then returns the
//! admitted bytes, projects the rows as readable records, or writes a new file
//! under a declared physical binding. Two typed ends exchange rows without an
//! intermediate CSV or JSON document.

use super::prepared::Body;
use super::records::Charges;
use super::{
    Asset, Cancellation, Column as Declared, Definitions, Engine, Error, Format, Ledger,
    LineReader, Operation, Preset, Product, Read, Refusal, Result, Step, Unit, plan::Named, report,
    units_equal,
};
use isotrip_format::{
    Amounts, Cell, Code, Column, Interpretation, Kind, ListText, LossTarget, Omission, Plan,
    Registry, Row, Table, TableAsset, TablePlan,
};
use isotrip_model::Interrupt;
pub use isotrip_profile::{Alias, Direction, Pin, Profile, Quantity};
use purrdf_core::RdfDataset;
use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock};

/// The checked content of one physical file.
#[derive(Debug)]
pub struct Typed {
    /// The columns in file order.
    pub fields: Vec<Column>,
    /// The rows in physical order with one cell for each column.
    pub rows: Table,
    /// The RDF projection that a declared binding generates. A file described
    /// by its own schema has none.
    pub dataset: Option<Arc<RdfDataset>>,
}

/// Decode a complete file under a declared binding.
///
/// A reader verifies the physical file, the binding's schema and limits and
/// the logical values before it returns any row. It returns an error and no
/// rows otherwise.
pub type TypedReader =
    Arc<dyn Fn(&Profile, &[u8], &Cancellation) -> std::result::Result<Typed, Error> + Send + Sync>;

/// Decode a complete file that carries its own schema. The schema holds no
/// semantic authority. It refuses any physical type outside the registered
/// subset.
pub type TypedInferer = Arc<
    dyn Fn(Alias, &[u8], Amounts, &Cancellation) -> std::result::Result<Typed, Error> + Send + Sync,
>;

/// Encode rows as a complete file under a declared binding.
///
/// A writer checks every row against the binding, reopens its output and
/// compares every cell before it returns the bytes. It returns an error and
/// no bytes otherwise. It returns the same bytes for the same binding and
/// rows: [`Engine::recover`] writes the file again and compares the bytes.
pub type TypedWriter = Arc<
    dyn Fn(&Profile, &[Row], &Cancellation) -> std::result::Result<Vec<u8>, Error> + Send + Sync,
>;

/// A structural writer receives its checked schema directly from the source.
pub type StructuralWriter = Arc<
    dyn Fn(Alias, &[Column], &[Row], Amounts, &Cancellation) -> std::result::Result<Vec<u8>, Error>
        + Send
        + Sync,
>;

#[derive(Clone, Default)]
struct Functions {
    reader: Option<TypedReader>,
    describe: Option<TypedInferer>,
    writer: Option<TypedWriter>,
    structural: Option<StructuralWriter>,
}

/// The compiled plans of one registration of the model of opaque octets.
#[derive(Clone)]
struct Octets {
    codec: Alias,
    read: Option<Arc<Plan>>,
    write: Option<Arc<Plan>>,
}

/// Locally authorized table, tree and octet operations. No direction is installed by
/// default.
#[derive(Clone)]
pub struct Physical {
    datasets: Option<Vec<isotrip_rdf::Binding>>,
    bindings: Vec<(Alias, Functions)>,
    octets: Vec<Octets>,
    trees: Option<Vec<isotrip_tree::Binding>>,
    parts: Option<Vec<isotrip_parts::Binding>>,
    document_trees: Option<Vec<isotrip_tree::documents::Binding>>,
    outlines: Option<Vec<isotrip_outline::Binding>>,
    matrices: Option<Vec<isotrip_matrix::Binding>>,
    matrix_limits: Amounts,
    dataset_limits: Amounts,
    whole_extent: std::result::Result<Alias, Code>,
    lines: std::result::Result<Arc<Plan>, Code>,
    units: Option<Vec<isotrip_wire::UnitFile>>,
    tables: Option<std::result::Result<Arc<TablePlan>, Code>>,
    losses: Option<isotrip_format::LossPlan>,
    registered: Option<BTreeSet<String>>,
    report: Option<std::result::Result<isotrip_tree::events::Binding, Code>>,
    limits: Amounts,
}

impl Physical {
    /// The most digits of one number in a cell.
    pub(super) fn digits(&self) -> usize {
        self.limits[Quantity::Digits]
    }
}

impl std::fmt::Debug for Physical {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Physical")
            .field(
                "bindings",
                &self
                    .bindings
                    .iter()
                    .map(|(alias, _)| alias)
                    .collect::<Vec<_>>(),
            )
            .field(
                "octets",
                &self
                    .octets
                    .iter()
                    .map(|entry| &entry.codec)
                    .collect::<Vec<_>>(),
            )
            .field("datasets", &self.datasets)
            .field("document_trees", &self.document_trees)
            .field("outlines", &self.outlines)
            .field("parts", &self.parts)
            .field("trees", &self.trees)
            .field("matrices", &self.matrices)
            .field("matrix_limits", &self.matrix_limits)
            .field("dataset_limits", &self.dataset_limits)
            .field("whole_extent", &self.whole_extent)
            .field("lines", &self.lines.as_ref().map(|plan| plan.pin()))
            .field("units", &self.units)
            .field("tables", &self.tables)
            .field("losses", &self.losses)
            .field("registered", &self.registered)
            .field("report", &self.report)
            .field("limits", &self.limits)
            .finish()
    }
}

impl Physical {
    /// Start with no physical operations and the receiver's explicit ceilings.
    #[must_use]
    pub const fn new(limits: Amounts) -> Self {
        Self::with_matrix_limits(limits, limits)
    }

    /// Start with separate receiver ceilings for physical tables and text matrices.
    #[must_use]
    pub const fn with_matrix_limits(limits: Amounts, matrix_limits: Amounts) -> Self {
        Self::configured(limits, matrix_limits, false)
    }

    const fn configured(limits: Amounts, matrix_limits: Amounts, portable: bool) -> Self {
        Self {
            bindings: Vec::new(),
            datasets: if portable { None } else { Some(Vec::new()) },
            octets: Vec::new(),
            document_trees: if portable { None } else { Some(Vec::new()) },
            outlines: if portable { None } else { Some(Vec::new()) },
            parts: if portable { None } else { Some(Vec::new()) },
            trees: if portable { None } else { Some(Vec::new()) },
            matrices: if portable { None } else { Some(Vec::new()) },
            matrix_limits,
            dataset_limits: limits,
            whole_extent: Err(Code::Capability),
            lines: Err(Code::Capability),
            units: None,
            tables: None,
            losses: None,
            registered: None,
            report: None,
            limits,
        }
    }

    /// The standalone engine borrows the portable document binding and its
    /// digit ceiling, and installs no physical operation that needs another one.
    pub(super) fn portable_documents() -> Self {
        let mut limits = Amounts::ZERO;
        limits.set(Quantity::Digits, Amounts::PORTABLE[Quantity::Digits]);
        Self::configured(limits, Amounts::ZERO, true)
    }

    /// Start with separate ceilings for physical tables, matrices and datasets.
    #[must_use]
    pub fn with_model_limits(
        limits: Amounts,
        matrix_limits: Amounts,
        dataset_limits: Amounts,
    ) -> Self {
        Self {
            dataset_limits,
            ..Self::with_matrix_limits(limits, matrix_limits)
        }
    }

    /// Authorize dataset grammars under these receiver ceilings.
    #[must_use]
    pub fn datasets(mut self, mut bindings: Vec<isotrip_rdf::Binding>) -> Self {
        isotrip_rdf::Binding::constrain(&mut bindings, self.dataset_limits);
        self.datasets = Some(bindings);
        self
    }

    fn grammars(&self) -> &[isotrip_rdf::Binding] {
        match &self.datasets {
            Some(bindings) => bindings,
            None => isotrip_rdf::installed(),
        }
    }

    /// Supply the ordered documents and their compiled ceilings to this receiver.
    #[must_use]
    pub fn trees(mut self, bindings: Vec<isotrip_tree::Binding>) -> Self {
        self.trees = Some(bindings);
        self
    }

    /// Supply the authorized text matrix and named record traversals.
    #[must_use]
    pub fn matrices(mut self, mut bindings: Vec<isotrip_matrix::Binding>) -> Self {
        for binding in &mut bindings {
            binding.restrict(self.matrix_limits);
        }
        self.matrices = Some(bindings);
        self
    }

    /// Supply the authorized part trees and their independent document ceilings.
    #[must_use]
    pub fn parts(mut self, bindings: Vec<isotrip_parts::Binding>) -> Self {
        self.parts = Some(bindings);
        self
    }

    /// Set the authorized document registrations and their resource ceilings.
    #[must_use]
    pub fn document_trees(mut self, sources: Vec<isotrip_tree::documents::Binding>) -> Self {
        self.document_trees = Some(sources);
        self
    }

    /// Set the authorized files of a complete unit. The first one also carries
    /// each recovery witness. A receiver that sets none uses the installed one.
    #[must_use]
    pub fn units(mut self, files: Vec<isotrip_wire::UnitFile>) -> Self {
        self.units = Some(files);
        self
    }

    fn unit_files(&self) -> &[isotrip_wire::UnitFile] {
        self.units
            .as_deref()
            .unwrap_or_else(|| std::slice::from_ref(isotrip_wire::UnitFile::installed()))
    }

    fn configured_trees(&self) -> &[isotrip_tree::documents::Binding] {
        self.document_trees
            .as_deref()
            .unwrap_or_else(|| isotrip_tree::documents::portable())
    }

    /// Set the authorized outline registrations and their resource ceilings.
    #[must_use]
    pub fn outlines(mut self, sources: Vec<isotrip_outline::Binding>) -> Self {
        self.outlines = Some(sources);
        self
    }

    fn outline_sources(&self) -> &[isotrip_outline::Binding] {
        self.outlines
            .as_deref()
            .unwrap_or_else(|| isotrip_outline::portable())
    }

    fn part_trees(&self) -> &[isotrip_parts::Binding] {
        self.parts
            .as_deref()
            .unwrap_or_else(|| std::slice::from_ref(isotrip_parts::installed()))
    }

    fn texts(&self) -> &[isotrip_matrix::Binding] {
        self.matrices
            .as_deref()
            .unwrap_or_else(|| std::slice::from_ref(isotrip_matrix::installed()))
    }

    fn documents(&self) -> &[isotrip_tree::Binding] {
        self.trees
            .as_deref()
            .unwrap_or_else(|| std::slice::from_ref(isotrip_tree::installed()))
    }

    /// Whether a registration of another model than a table or its text holds
    /// `media`.
    fn describes(&self, media: &str) -> bool {
        let grammars = self.grammars().iter().map(isotrip_rdf::Binding::alias);
        let units = self.unit_files().iter().map(isotrip_wire::UnitFile::alias);
        let streams = self
            .configured_trees()
            .iter()
            .map(isotrip_tree::Registration::alias);
        let outlines = self
            .outline_sources()
            .iter()
            .map(isotrip_outline::Binding::alias);
        let parts = self.part_trees().iter().map(isotrip_parts::Binding::alias);
        let documents = self
            .documents()
            .iter()
            .map(isotrip_tree::Registration::alias);
        let octets = self.octets.iter().map(|entry| &entry.codec);
        grammars
            .chain(units)
            .chain(streams)
            .chain(outlines)
            .chain(parts)
            .chain(documents)
            .chain(octets)
            .chain(self.bindings.iter().map(|(alias, _)| alias))
            .any(|alias| alias.media == media)
            || self
                .registered
                .as_ref()
                .unwrap_or(&INSTALLED_MEDIA)
                .contains(media)
    }

    fn get(&self, codec: &Alias) -> Functions {
        self.bindings
            .iter()
            .find(|(c, _)| c == codec)
            .map_or_else(Functions::default, |(_, entry)| entry.clone())
    }

    fn entry(&mut self, codec: Alias) -> &mut Functions {
        let pos = self
            .bindings
            .iter()
            .position(|(c, _)| *c == codec)
            .unwrap_or_else(|| {
                self.bindings.push((codec, Functions::default()));
                self.bindings.len() - 1
            });
        &mut self.bindings[pos].1
    }

    /// Reserve a known name even when this receiver lacks both directions.
    /// Discovery lists only the installed directions.
    #[must_use]
    pub fn register(mut self, codec: Alias) -> Self {
        self.entry(codec);
        self
    }

    /// Register a name of the model of opaque octets with the plans that the
    /// receiver compiled from its definition. A direction without a plan is
    /// refused with [`Code::Capability`] when a request needs it.
    #[must_use]
    pub fn octets(mut self, codec: Alias, read: Option<Plan>, write: Option<Plan>) -> Self {
        self.octets.push(Octets {
            codec,
            read: read.map(Arc::new),
            write: write.map(Arc::new),
        });
        self
    }

    /// State the registration whose definition takes the whole extent alone.
    /// It names the octets inside a layer. A further registration of the same
    /// definition names an endpoint of octets under its own name, and every
    /// other definition of octets is a layer over them.
    /// While the receiver has an error here, every such request is refused with
    /// it: [`Code::Capability`] when no definition qualifies and
    /// [`Code::Conflict`] when several do.
    #[must_use]
    pub fn whole_extent(mut self, codec: std::result::Result<Alias, Code>) -> Self {
        self.whole_extent = codec;
        self
    }

    /// State the plan that divides the sources of the lines profile, compiled
    /// from the definition of the model of lines that the receiver selects.
    /// The caller holds the plan to the framing of the profile, as
    /// [`isotrip_model::LineOperation`] states: a plan with another framing
    /// regenerates other statements for the same asset.
    /// While the receiver has an error here, every such source is refused with
    /// it: [`Code::Capability`] when no definition or operation is available
    /// and [`Code::Conflict`] when several definitions qualify.
    #[must_use]
    pub fn lines(mut self, plan: std::result::Result<Plan, Code>) -> Self {
        self.lines = plan.map(Arc::new);
        self
    }

    /// Select the definition of the unit of a table. A receiver that selects
    /// none uses the installed one. While the receiver has an error here, every
    /// request that needs the definition is refused with it.
    #[must_use]
    pub fn tables(mut self, plan: std::result::Result<TablePlan, Code>) -> Self {
        self.tables = Some(plan.map(Arc::new));
        self
    }

    /// Name every registration of the receiver, also those that the engine does
    /// not run itself, such as events and images. A receiver that names none
    /// has the installed ones.
    #[must_use]
    pub fn registered(mut self, registry: &isotrip_format::Registry) -> Self {
        self.registered = Some(other_media(registry));
        self
    }

    /// Select the losses that a conversion can state. A receiver that selects
    /// none uses the installed ones.
    #[must_use]
    pub fn losses(mut self, plan: isotrip_format::LossPlan) -> Self {
        self.losses = Some(plan);
        self
    }

    fn stated_losses(&self) -> &isotrip_format::LossPlan {
        self.losses
            .as_ref()
            .unwrap_or_else(|| &report::INSTALLED_LOSSES)
    }

    /// Select the definition that reads and writes a conversion report. A
    /// receiver that selects none uses the installed one. While the receiver
    /// has an error here, a recovery is refused with it.
    #[must_use]
    pub fn report(
        mut self,
        definition: std::result::Result<isotrip_tree::events::Binding, Code>,
    ) -> Self {
        self.report = Some(definition);
        self
    }

    fn table(&self) -> std::result::Result<&TablePlan, Code> {
        match &self.tables {
            Some(selected) => selected.as_deref().map_err(|code| *code),
            None => INSTALLED.as_ref().map_err(|code| *code),
        }
    }

    /// Authorize a read under an explicit interpretation.
    #[must_use]
    pub fn reading(
        mut self,
        codec: Alias,
        reader: impl Fn(&Profile, &[u8], &Cancellation) -> std::result::Result<Typed, Error>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.entry(codec).reader = Some(Arc::new(reader));
        self
    }

    /// Authorize a structural read when the file supplies the schema.
    #[must_use]
    pub fn inferring(
        mut self,
        codec: Alias,
        describe: impl Fn(Alias, &[u8], Amounts, &Cancellation) -> std::result::Result<Typed, Error>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.entry(codec).describe = Some(Arc::new(describe));
        self
    }

    /// Authorize a write under an explicit interpretation.
    #[must_use]
    pub fn writing(
        mut self,
        codec: Alias,
        writer: impl Fn(&Profile, &[Row], &Cancellation) -> std::result::Result<Vec<u8>, Error>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.entry(codec).writer = Some(Arc::new(writer));
        self
    }

    /// Authorize writing the structural schema obtained from a typed source.
    #[must_use]
    pub fn structural(
        mut self,
        codec: Alias,
        writer: impl Fn(
            Alias,
            &[Column],
            &[Row],
            Amounts,
            &Cancellation,
        ) -> std::result::Result<Vec<u8>, Error>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.entry(codec).structural = Some(Arc::new(writer));
        self
    }
}

/// One direction that an engine serves, as discovery reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// The selected storage binding.
    pub format: Format,
    /// The direction the host supplies.
    pub direction: Direction,
    /// Whether a request needs a declared physical binding. A file that
    /// describes its own schema can be read without one.
    pub binding_required: bool,
    /// The pins of the binding the engine holds for the format, in postorder
    /// with the root last. The list is empty while no binding is declared.
    pub pins: Vec<Pin>,
}

/// A request that the engine refuses before it produces any bytes. It carries
/// no report. A loss that a conversion refuses is a
/// [`Refusal`](super::Refusal), which holds the evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedRefusal {
    /// The host supplies no function for this direction.
    Unsupplied {
        /// The requested format.
        format: Format,
        /// The requested direction.
        direction: Direction,
    },
    /// The direction needs a declared physical binding and none is declared.
    Unbound {
        /// The requested format.
        format: Format,
        /// The requested direction.
        direction: Direction,
    },
    /// The declared binding does not authorize the direction.
    Incompatible {
        /// The requested format.
        format: Format,
        /// The requested direction.
        direction: Direction,
    },
    /// A binding for the format's codec is already declared.
    Duplicate {
        /// The format whose binding is declared twice.
        format: Format,
    },
    /// The mapping's fields disagree with the declared binding.
    Fields {
        /// The target format.
        format: Format,
        /// The first disagreement.
        reason: &'static str,
    },
    /// A source column that the target binding does not hold exactly.
    Schema {
        /// The target format.
        format: Format,
        /// The source column, or the first target column without a source.
        field: String,
        /// The difference.
        reason: &'static str,
    },
    /// A value that the declared field type does not hold.
    Value {
        /// The binding's column name.
        column: String,
        /// The zero-based record.
        row: usize,
        /// Why the type refuses it.
        reason: &'static str,
    },
    /// The rows of a field mapping exceed a ceiling of the target binding. No
    /// row beyond the ceiling is kept, and the writer does not run.
    Ceiling {
        /// The target format.
        format: Format,
        /// The exhausted quantity: rows, cells or text bytes, or the digits,
        /// work or scratch of a tree.
        quantity: Quantity,
    },
    /// The definition of the unit of a table excludes the file.
    Excluded {
        /// The table definition.
        definition: Box<Pin>,
        /// The property that it excludes.
        reason: &'static str,
    },
    /// The unit carries no typed source file.
    Cover {
        /// The requested format.
        format: Format,
    },
}

const fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Read => "read",
        Direction::Write => "write",
        Direction::Edit => "edit",
    }
}

impl std::fmt::Display for TypedRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupplied { format, direction } => write!(
                f,
                "this host supplies no {} {} function; list the supported directions with Engine::routes",
                format.name(),
                direction_name(*direction)
            ),
            Self::Unbound { format, direction } => write!(
                f,
                "{} {} needs a declared physical binding; supply a compiled profile with Engine::with_binding",
                format.name(),
                direction_name(*direction)
            ),
            Self::Incompatible { format, direction } => write!(
                f,
                "the declared {} binding does not authorize {}; compile it with that direction",
                format.name(),
                direction_name(*direction)
            ),
            Self::Duplicate { format } => {
                write!(f, "a {} binding is already declared", format.name())
            }
            Self::Fields { format, reason } => write!(
                f,
                "the mapping fields disagree with the declared {} binding: {reason}",
                format.name()
            ),
            Self::Schema {
                format,
                field,
                reason,
            } => write!(
                f,
                "the {} binding does not hold column {field} exactly: {reason}",
                format.name()
            ),
            Self::Value {
                column,
                row,
                reason,
            } => write!(f, "column {column}, record {row}: {reason}"),
            Self::Ceiling { format, quantity } => write!(
                f,
                "the mapped rows exceed the {quantity:?} ceiling of the declared {} binding",
                format.name()
            ),
            Self::Excluded { definition, reason } => {
                write!(f, "{} excludes {reason}", definition.id)
            }
            Self::Cover { format } => write!(
                f,
                "the unit has no {} source file; write a new typed file with Engine::mapped",
                format.name()
            ),
        }
    }
}

impl std::error::Error for TypedRefusal {}

impl Format {
    /// The model of a target to which a conversion can lose something.
    pub(super) const fn loss_target(&self) -> Option<LossTarget> {
        match self {
            Self::Typed(_) => Some(LossTarget::Rows),
            Self::Matrix(_) | Self::Tree(_) => Some(LossTarget::Records),
            Self::Rdf(_) => Some(LossTarget::Dataset),
            _ => None,
        }
    }

    /// The physical codec of a typed file format.
    pub(super) fn codec(&self) -> Option<Alias> {
        match self {
            Self::Typed(codec) => Some(codec.clone()),
            _ => None,
        }
    }
}

/// The media types of the registrations other than a text of rows.
fn other_media(registry: &isotrip_format::Registry) -> BTreeSet<String> {
    registry
        .carriers()
        .filter(|(_, spec)| !matches!(spec.storage, isotrip_format::Storage::Matrix(_)))
        .map(|(alias, _)| alias.media.clone())
        .collect()
}

/// The other media types of a receiver that names no registration.
static INSTALLED_MEDIA: LazyLock<BTreeSet<String>> =
    LazyLock::new(|| other_media(&isotrip_format::Registry::default()));

/// The definition of a receiver that selects none.
static INSTALLED: LazyLock<std::result::Result<TablePlan, Code>> =
    LazyLock::new(|| Registry::default().table());

/// The assets of a unit that holds a physical table.
pub(super) struct TableUnit<'u> {
    /// The source file.
    pub(super) original: &'u Asset,
    /// The place of the source file among the assets.
    pub(super) position: usize,
    /// The text of its rows, where the definition keeps it.
    pub(super) records: Option<&'u Asset>,
    source: Format,
}

impl Engine<'_> {
    /// Resolve an endpoint against the physical registrations of this engine.
    /// An endpoint of octets under a definition other than the whole extent is
    /// the whole extent inside one layer of that definition.
    /// # Errors
    /// Reject unknown encodings and unavailable carrier names. An endpoint of
    /// octets or a layer is refused with the error that
    /// [`Physical::whole_extent`] states.
    pub fn endpoint(&self, name: &str) -> Result<super::Endpoint> {
        let mut endpoint = super::Endpoint::resolve(name, |token| {
            let octets = self
                .physical
                .octets
                .iter()
                .find(|entry| entry.codec.recognizes(token))
                .map(|entry| Named::Octets(entry.codec.clone()));
            octets
                .or_else(|| {
                    self.physical
                        .unit_files()
                        .iter()
                        .find(|file| file.alias().recognizes(token))
                        .map(|file| Named::Unit(file.alias().clone()))
                })
                .or_else(|| {
                    self.physical
                        .grammars()
                        .iter()
                        .find(|b| b.alias().recognizes(token))
                        .map(|b| Named::Dataset(b.alias().clone()))
                })
                .or_else(|| {
                    self.physical
                        .configured_trees()
                        .iter()
                        .find(|b| b.alias().recognizes(token))
                        .map(|b| Named::Documents(b.alias().clone()))
                })
                .or_else(|| {
                    self.physical
                        .outline_sources()
                        .iter()
                        .find(|b| b.alias().recognizes(token))
                        .map(|b| Named::Outline(b.alias().clone()))
                })
                .or_else(|| {
                    self.physical
                        .part_trees()
                        .iter()
                        .find(|binding| binding.alias().recognizes(token))
                        .map(|binding| Named::Parts(binding.alias().clone()))
                })
                .or_else(|| {
                    self.physical
                        .texts()
                        .iter()
                        .find(|binding| binding.alias().recognizes(token))
                        .map(|binding| Named::Matrix(binding.alias().clone()))
                })
                .or_else(|| {
                    self.physical
                        .documents()
                        .iter()
                        .find(|binding| binding.alias().recognizes(token))
                        .map(|binding| Named::Tree(binding.alias().clone()))
                })
                .or_else(|| {
                    self.physical
                        .bindings
                        .iter()
                        .find(|(a, _)| a.recognizes(token))
                        .map(|(a, _)| Named::Rows(a.clone()))
                })
        })?;
        if matches!(endpoint.format, Format::Octets(_)) || !endpoint.layers.is_empty() {
            let whole = self.whole_extent()?;
            if let Format::Octets(codec) = &mut endpoint.format
                && !self.names_octets(codec, whole)
            {
                endpoint
                    .layers
                    .insert(0, std::mem::replace(codec, whole.clone()));
            }
        }
        Ok(endpoint)
    }

    /// The registered file of a complete unit with this name.
    pub(super) fn unit_file(&self, alias: &Alias) -> Result<&isotrip_wire::UnitFile> {
        let mut files = self.physical.unit_files().iter();
        Ok(files
            .find(|file| file.alias() == alias)
            .ok_or(Code::Capability)?)
    }

    /// The registration that carries a recovery witness.
    pub(super) fn witness_file(&self) -> Result<&isotrip_wire::UnitFile> {
        Ok(self.physical.unit_files().first().ok_or(Code::Capability)?)
    }

    /// The assets that a unit of this engine admits before a file is chosen
    /// for it: those of the file that carries a witness. An engine without a
    /// file of complete units writes no asset and uses the rules of the model.
    ///
    /// A unit keeps these rules. Writing it to another registered unit file
    /// is refused with `E_PROFILE` when that file reads one of its assets in
    /// another way, before any output is written. The target never re-admits
    /// the source.
    pub(super) fn asset_rules(&self) -> &Arc<[isotrip_format::AssetRule]> {
        match self.physical.unit_files() {
            [file, ..] => file.asset_rules(),
            [] => isotrip_format::AssetRule::installed(),
        }
    }

    /// The envelope of a file, as its registration admits it.
    pub(super) fn envelope<'b>(
        &self,
        file: &'b isotrip_wire::UnitFile,
        bytes: &'b [u8],
    ) -> Result<isotrip_wire::SelectedUnit<'b>> {
        self.stop.check()?;
        file.select(bytes).map_err(|code| match code {
            Code::Excluded => match file.plan(Direction::Read) {
                Ok(plan) => excluded(plan.pin(), "this envelope of a unit"),
                Err(code) => code.into(),
            },
            code => code.into(),
        })
    }

    pub(super) fn grammar(&self, alias: &Alias) -> Result<&isotrip_rdf::Binding> {
        let mut found = self
            .physical
            .grammars()
            .iter()
            .filter(|b| b.alias() == alias);
        let first = found.next().ok_or(Code::Capability)?;
        if found.next().is_some() {
            return Err(Code::Conflict.into());
        }
        Ok(first)
    }

    pub(super) fn document_tree(&self, alias: &Alias) -> Result<&isotrip_tree::documents::Binding> {
        self.physical
            .configured_trees()
            .iter()
            .find(|binding| binding.alias() == alias)
            .ok_or_else(|| Code::Capability.into())
    }

    pub(super) fn outline(&self, alias: &Alias) -> Result<&isotrip_outline::Binding> {
        self.physical
            .outline_sources()
            .iter()
            .find(|binding| binding.alias() == alias)
            .ok_or_else(|| Code::Capability.into())
    }

    pub(super) fn source_plan(
        &self,
        format: &Format,
        direction: Direction,
    ) -> Result<Option<(&Alias, &Plan)>> {
        Ok(match format {
            Format::Parts(alias) => {
                let binding = self.parts(alias)?;
                Some((binding.alias(), binding.plan(direction)?))
            }
            Format::Documents(alias) => {
                let binding = self.document_tree(alias)?;
                Some((binding.alias(), binding.plan(direction)?))
            }
            Format::Outline(alias) => {
                let binding = self.outline(alias)?;
                Some((binding.alias(), binding.plan(direction)?))
            }
            _ => None,
        })
    }

    /// The pins of the definitions that select what this engine does with
    /// `format` in one direction. A typed file that is read without a binding
    /// has none. A supplied definition of the unit of a table follows them where it decides the
    /// step: for a typed file, and for text, which is written from a table in
    /// the form that the definition states.
    /// So does a supplied definition of the losses that a write can state.
    pub(super) fn definitions(&self, format: &Format, direction: Direction) -> Result<Definitions> {
        let mut pins = self.selected_definitions(format, direction)?;
        if direction == Direction::Write
            && format.loss_target().is_some()
            && let Some(pin) = self.physical.stated_losses().explicit_pin()
        {
            pins.push((direction, Arc::new(pin.clone())));
        }
        Ok(pins)
    }

    fn selected_definitions(&self, format: &Format, direction: Direction) -> Result<Definitions> {
        let plan = match format {
            Format::Typed(codec) => {
                let pins = self.binding(codec).map_or_default(closure_pins);
                let unit = self.physical.table()?.unit.explicit_pin().cloned();
                return Ok(pins
                    .into_iter()
                    .chain(unit)
                    .map(|pin| (direction, Arc::new(pin)))
                    .collect());
            }
            Format::Rdf(alias) => self.grammar(alias)?.plan(direction)?,
            Format::Matrix(alias) => self.matrix(alias)?.plan(direction)?,
            Format::Tree(alias) => self.tree(alias)?.plan(direction)?,
            Format::Octets(codec) => self.octets_plan(codec, direction)?,
            Format::Unit(alias) => self.unit_file(alias)?.plan(direction)?,
            _ => match self.source_plan(format, direction)? {
                Some((_, plan)) => plan,
                None => return Ok(Vec::new()),
            },
        };
        let mut pins = vec![(direction, Arc::new(plan.pin().clone()))];
        // A definition that does not resolve is refused where a unit needs it.
        if direction == Direction::Write
            && matches!(format, Format::Matrix(_) | Format::Tree(_))
            && let Ok(table) = self.physical.table()
            && let Some(pin) = table.unit.explicit_pin()
        {
            pins.push((direction, Arc::new(pin.clone())));
        }
        Ok(pins)
    }

    /// Require that this engine still selects each definition that `step` names.
    pub(super) fn same_definitions(&self, step: &Step) -> Result<()> {
        // A step that writes first reads its own product back, so both of its
        // definitions are those of the target.
        let reads_back = matches!(step.definitions.first(), Some((Direction::Write, _)));
        for direction in [Direction::Read, Direction::Write] {
            let named = step.definitions.iter().filter(|(way, _)| *way == direction);
            if named.clone().next().is_none() {
                continue;
            }
            let name = if reads_back || direction == Direction::Write {
                &step.to
            } else {
                &step.from
            };
            let endpoint = self.endpoint(name)?;
            let current = match endpoint.layers.last() {
                Some(layer) => self.definitions(&Format::Octets(layer.clone()), direction)?,
                None => self.definitions(&endpoint.format, direction)?,
            };
            if !named.eq(current.iter()) {
                return Err(Code::Bind.into());
            }
        }
        Ok(())
    }

    /// Begin the step that writes `target` from a unit, under the definitions
    /// that select its writer.
    pub(super) fn target_step(&self, target: &Format, preset: Preset) -> Result<Step> {
        let mut step = Step::for_target(target, preset, self.physical.stated_losses())?;
        step.definitions = self.definitions(target, Direction::Write)?;
        Ok(step)
    }

    pub(super) fn parts(&self, alias: &Alias) -> Result<&isotrip_parts::Binding> {
        self.physical
            .part_trees()
            .iter()
            .find(|b| b.alias() == alias)
            .ok_or_else(|| Code::Capability.into())
    }

    pub(super) fn matrix(&self, alias: &Alias) -> Result<&isotrip_matrix::Binding> {
        self.physical
            .texts()
            .iter()
            .find(|binding| binding.alias() == alias)
            .ok_or_else(|| Code::Capability.into())
    }

    pub(super) fn asset_matrix(&self) -> Option<&isotrip_matrix::Binding> {
        self.physical
            .texts()
            .iter()
            .find(|binding| binding.alias() == isotrip_matrix::installed().alias())
    }

    /// The matrix that reads an asset of the text matrix profile.
    pub(super) fn matrix_asset(&self) -> Result<&isotrip_matrix::Binding> {
        Ok(self.asset_matrix().ok_or(Code::Capability)?.asset()?)
    }

    /// The definition that reads and writes the report of a conversion.
    pub(super) fn report_definition(&self) -> Result<&isotrip_tree::events::Binding> {
        match &self.physical.report {
            Some(selected) => Ok(selected.as_ref().map_err(|code| *code)?),
            None => Ok(report::installed()?),
        }
    }

    /// The registration that writes the records of a table, if its unit holds any.
    pub(super) fn records_writer(&self) -> Result<Option<&Alias>> {
        Ok(self.physical.table()?.writer.as_ref())
    }

    /// Recognize a unit that holds a table: each asset has the place, the
    /// profile and the media type that the definition gives it.
    /// # Errors
    /// Refuse a unit that holds a table in the form of another definition. Its
    /// rows would otherwise be passed over without a record.
    pub(super) fn table_unit<'u>(&self, unit: &'u Unit) -> Result<Option<TableUnit<'u>>> {
        let sources = |asset: &Asset| self.typed_format(&asset.media).is_some();
        if unit.assets().len() > 2 || !unit.assets().iter().any(sources) {
            return Ok(None);
        }
        let plan = self.physical.table();
        if let Ok(selected) = plan
            && let Some(table) = self.recognize(selected, unit)
        {
            return Ok(Some(table));
        }
        // The text can follow a registration that this receiver lacks, so text
        // of an unknown media type counts as the rows.
        let text = |asset: &Asset| {
            let mut known = self.physical.texts().iter();
            known.any(|b| b.alias().media == asset.media)
                || (!self.physical.describes(&asset.media)
                    && std::str::from_utf8(&asset.source).is_ok())
        };
        let foreign = match unit.assets() {
            [_] => true,
            [a, b] => (sources(a) && text(b)) || (text(a) && sources(b)),
            _ => false,
        };
        if foreign {
            return Err(excluded(&plan?.unit.plan.pin, "this form of a unit"));
        }
        Ok(None)
    }

    fn recognize<'u>(&self, plan: &TablePlan, unit: &'u Unit) -> Option<TableUnit<'u>> {
        let members = &plan.unit.rules().assets;
        if unit.assets().len() != members.len() {
            return None;
        }
        let (mut source, mut records) = (None, None);
        for (position, (asset, member)) in unit.assets().iter().zip(members).enumerate() {
            match member {
                TableAsset::Source { profile } if asset.profile == *profile => {
                    source = Some((asset, position, self.typed_format(&asset.media)?));
                }
                TableAsset::Records { profile, .. }
                    if asset.profile == *profile
                        && plan.writer.as_ref().is_some_and(|w| w.media == asset.media) =>
                {
                    records = Some(asset);
                }
                _ => return None,
            }
        }
        let (original, position, source) = source?;
        Some(TableUnit {
            original,
            position,
            records,
            source,
        })
    }

    /// Whether two formats are tables that convert by their rows alone.
    pub(super) fn transfers(&self, source: &Format, target: &Format) -> Result<bool> {
        Ok(source != target
            && source.codec().is_some()
            && target.codec().is_some()
            && self.physical.table()?.unit.rules().direct)
    }

    pub(super) fn tree(&self, alias: &Alias) -> Result<&isotrip_tree::Binding> {
        self.physical
            .documents()
            .iter()
            .find(|binding| binding.alias() == alias)
            .ok_or_else(|| Code::Capability.into())
    }

    pub(super) fn tree_media(&self, media: &str) -> Option<&isotrip_tree::Binding> {
        self.physical
            .documents()
            .iter()
            .find(|binding| binding.alias().media == media)
    }

    pub(super) fn document_pins(&self, format: &Format) -> Result<Option<Vec<Pin>>> {
        if let Format::Matrix(alias) = format {
            return Ok(Some(vec![
                self.matrix(alias)?.plan(Direction::Write)?.pin().clone(),
            ]));
        }
        if let Format::Tree(alias) = format {
            return Ok(Some(vec![
                self.tree(alias)?.plan(Direction::Write)?.pin().clone(),
            ]));
        }
        Ok(None)
    }

    /// Bind the selected record writer and its dependencies before preparing a mapping.
    pub(super) fn record_pins(&self, format: &Format, columns: &[Declared]) -> Result<Vec<Pin>> {
        if let Some(pins) = self.document_pins(format)? {
            return Ok(pins);
        }
        if format.codec().is_some() {
            return self.typed_target(format, columns);
        }
        Err("the target has no record writer".into())
    }

    /// The registration that names uninterpreted octets.
    pub(super) fn whole_extent(&self) -> Result<&Alias> {
        Ok(self.physical.whole_extent.as_ref().map_err(|code| *code)?)
    }

    /// Whether the two registrations select the same whole extent.
    /// A supplied plan may replace the definition that the catalog names.
    pub(super) fn names_octets(&self, codec: &Alias, whole: &Alias) -> bool {
        if codec == whole {
            return true;
        }
        let known = self.octets_plan(whole, Direction::Read);
        let named = self.octets_plan(codec, Direction::Read);
        matches!((known, named), (Ok(known), Ok(named)) if known.pin() == named.pin())
    }

    /// The archive retains the media of the source registration, which
    /// can differ from the target even when the two name one definition.
    pub(super) fn original_octets(&self, media: &str) -> Result<Format> {
        self.physical
            .octets
            .iter()
            .find(|entry| entry.codec.media == media)
            .map(|entry| Format::Octets(entry.codec.clone()))
            .ok_or_else(|| Code::Capability.into())
    }

    pub(super) fn octets_plan(&self, codec: &Alias, direction: Direction) -> Result<&Plan> {
        self.physical
            .octets
            .iter()
            .find(|entry| entry.codec == *codec)
            .and_then(|entry| match direction {
                Direction::Read => entry.read.as_deref(),
                Direction::Write => entry.write.as_deref(),
                Direction::Edit => None,
            })
            .ok_or_else(|| Code::Capability.into())
    }

    /// The operation of lines for a unit under the input bounds `bounds`.
    pub(super) fn line_reader(&self, bounds: isotrip_model::Limits) -> LineReader<'_> {
        let plan = self.physical.lines.as_deref().map_err(|code| *code);
        LineReader::new(plan, bounds, self.stop)
    }

    pub(super) const fn physical_limits(&self) -> Amounts {
        self.physical.limits
    }

    pub(super) fn typed_format(&self, media: &str) -> Option<Format> {
        // Recognition of a retained source precedes the availability check.
        // A missing reader must never turn its records into an assertion export.
        // A typed source is a table, so a registration of another model is
        // none, whatever media type it holds.
        self.physical
            .bindings
            .iter()
            .find(|(a, _)| a.media == media)
            .map(|(a, _)| a.clone())
            .or_else(|| {
                self.bindings
                    .iter()
                    .map(|p| p.codec())
                    .find(|a| a.media == media)
            })
            .or_else(|| {
                isotrip_format::catalog()
                    .carriers()
                    .find(|(a, spec)| a.media == media && spec.storage.rows().is_some())
                    .map(|(a, _)| a.clone())
            })
            .map(Format::Typed)
    }

    pub(super) fn check_product(&self, bytes: &[u8]) -> Result<()> {
        if bytes.len() > self.physical.limits[Quantity::Product] {
            return Err(isotrip_format::Code::Limit.into());
        }
        Ok(())
    }
}

/// How an engine reads one format.
enum Decoder<'a> {
    Declared(&'a Profile, TypedReader),
    Inferred(Alias, TypedInferer),
}

impl<'a> Engine<'a> {
    /// Use the physical functions of a host.
    #[must_use]
    pub fn with_physical(mut self, physical: Physical) -> Self {
        self.physical = physical;
        self
    }

    /// Declare the physical binding of one codec. The binding fixes the file
    /// schema for reads and writes of that codec. An engine holds at most one
    /// binding for each codec.
    ///
    /// # Errors
    /// Returns [`TypedRefusal::Duplicate`] when the codec already has a binding.
    pub fn with_binding(mut self, profile: &'a Profile) -> Result<Self> {
        if self.binding(&profile.codec()).is_some() {
            let format = Format::Typed(profile.codec());
            return Err(TypedRefusal::Duplicate { format }.into());
        }
        self.bindings.push(profile);
        Ok(self)
    }

    fn binding(&self, codec: &Alias) -> Option<&'a Profile> {
        self.bindings.iter().copied().find(|p| &p.codec() == codec)
    }

    /// The directions this engine serves. A direction appears only when the
    /// host supplies it. Each entry reports whether it needs a declared
    /// binding and the pins of the binding the engine holds. A
    /// conversion of a whole table also needs a direction that
    /// [`Self::table_routes`] keeps.
    #[must_use]
    pub fn routes(&self) -> Vec<Route> {
        let mut routes = Vec::new();
        for (codec, functions) in &self.physical.bindings {
            let codec = codec.clone();
            let format = Format::Typed(codec);
            let pins = self.pins(&format).unwrap_or_default();
            if functions.reader.is_some() || functions.describe.is_some() {
                routes.push(Route {
                    format: format.clone(),
                    direction: Direction::Read,
                    binding_required: functions.describe.is_none(),
                    pins: pins.clone(),
                });
            }
            if functions.writer.is_some() || functions.structural.is_some() {
                routes.push(Route {
                    format,
                    direction: Direction::Write,
                    binding_required: functions.structural.is_none(),
                    pins,
                });
            }
        }
        routes
    }

    /// The directions of [`Self::routes`] in which a whole table converts.
    /// A file is read to a unit whose text has a writer, or straight to
    /// another file. It is written only from another file that can be read.
    /// # Errors
    /// Refuse a table definition that does not resolve.
    pub fn table_routes(&self) -> Result<Vec<Route>> {
        let table = match self.physical.table() {
            Ok(table) => table,
            Err(Code::Capability | Code::Excluded) => return Ok(Vec::new()),
            Err(code) => return Err(code.into()),
        };
        let rules = table.unit.rules();
        let assets = self.asset_rules();
        let (mut source, mut companion) = (None, None);
        for asset in &rules.assets {
            match asset {
                TableAsset::Source { profile } => source = Some(*profile),
                TableAsset::Records { profile, .. } => companion = Some(*profile),
            }
        }
        let profile = source.ok_or(Code::Schema)?;
        let records = companion.is_none_or(|id| {
            self.companion(id).is_ok_and(|(asset, matrix, _)| {
                asset.content(assets).is_some() && matrix.plan(Direction::Write).is_ok()
            })
        });
        let through = |route: &Route| {
            records
                && isotrip_format::AssetRule::admitting(assets, profile, route.format.media())
                    .is_some()
        };
        let routes = self.routes();
        let kept = |route: &&Route| {
            if route.direction == Direction::Read && through(route) {
                return true;
            }
            routes.iter().any(|other| {
                other.format != route.format
                    && other.direction != route.direction
                    && (rules.direct || (other.direction == Direction::Read && through(other)))
            })
        };
        Ok(routes.iter().filter(kept).cloned().collect())
    }

    fn decoder(&self, format: &Format) -> Result<Decoder<'a>> {
        let codec = format.codec().ok_or_else(|| TypedRefusal::Cover {
            format: format.clone(),
        })?;
        let functions = self.physical.get(&codec);
        if self.binding(&codec).is_none()
            && let Some(infer) = functions.describe
        {
            return Ok(Decoder::Inferred(codec, infer));
        }
        let read = functions.reader.ok_or_else(|| TypedRefusal::Unsupplied {
            format: format.clone(),
            direction: Direction::Read,
        })?;
        if let Some(profile) = self.binding(&codec) {
            if !profile.directions().contains(&Direction::Read) {
                return Err(TypedRefusal::Incompatible {
                    format: format.clone(),
                    direction: Direction::Read,
                }
                .into());
            }
            return Ok(Decoder::Declared(profile, read));
        }
        Err(TypedRefusal::Unbound {
            format: format.clone(),
            direction: Direction::Read,
        }
        .into())
    }

    /// The write function and binding of a typed target.
    pub(super) fn writer(&self, format: &Format) -> Result<(TypedWriter, &'a Profile)> {
        let codec = format.codec().ok_or_else(|| TypedRefusal::Cover {
            format: format.clone(),
        })?;
        let direction = Direction::Write;
        let write = self
            .physical
            .get(&codec)
            .writer
            .ok_or_else(|| TypedRefusal::Unsupplied {
                format: format.clone(),
                direction,
            })?;
        let profile = self.binding(&codec).ok_or_else(|| TypedRefusal::Unbound {
            format: format.clone(),
            direction,
        })?;
        if !profile.directions().contains(&direction) {
            return Err(TypedRefusal::Incompatible {
                format: format.clone(),
                direction,
            }
            .into());
        }
        Ok((write, profile))
    }

    /// Refuse an unavailable direction of a typed source before any bytes are
    /// decoded. A typed source written to the other typed format also needs
    /// the target's write direction. Another source, such as an archive,
    /// decides its needs once its source asset is known.
    pub(super) fn preflight(&self, source: &Format, target: &Format) -> Result<()> {
        self.source_plan(source, Direction::Read)?;
        self.source_plan(target, Direction::Write)?;
        if let Format::Matrix(alias) = source {
            self.matrix(alias)?.plan(Direction::Read)?;
        }
        if let Format::Tree(alias) = source {
            self.tree(alias)?.plan(Direction::Read)?;
        }
        self.document_pins(target)?;
        if source.codec().is_none() {
            return Ok(());
        }
        self.decoder(source)?;
        if let Some(codec) = target.codec()
            && target != source
            && (self.binding(&codec).is_some() || self.physical.get(&codec).structural.is_none())
        {
            self.writer(target)?;
        }
        Ok(())
    }

    /// Decode a complete file once.
    pub(super) fn decode(&self, format: &Format, bytes: &[u8]) -> Result<Typed> {
        self.stop.check()?;
        let decoder = self.decoder(format)?;
        let limits = self.physical.limits;
        if bytes.len() > limits[Quantity::Input].min(limits[Quantity::Decoded]) {
            return Err(isotrip_format::Code::Limit.into());
        }
        let typed = match decoder {
            Decoder::Declared(profile, read) => {
                if bytes.len() > profile.limits()[Quantity::Input] {
                    return Err(isotrip_format::Code::Limit.into());
                }
                read(profile, bytes, self.stop)?
            }
            Decoder::Inferred(codec, infer) => {
                infer(codec, bytes, self.physical.limits, self.stop)?
            }
        };
        self.stop.check()?;
        let table = self.physical.table()?;
        if u32::try_from(typed.fields.len()).is_ok_and(|count| count < table.unit.rules().columns) {
            return Err(excluded(
                &table.unit.plan.pin,
                "a table with so few columns",
            ));
        }
        Ok(typed)
    }

    /// Admit a typed file as a unit. The unit carries the file's own bytes as
    /// an asset, beside the other assets that the table definition states.
    pub(super) fn admit_file(&self, alias: Alias, bytes: &[u8]) -> Result<Unit> {
        let format = Format::Typed(alias);
        let typed = self.decode(&format, bytes)?;
        self.typed_unit(&format, bytes, typed)
    }

    /// Hold the assets that the table definition states.
    fn typed_unit(&self, format: &Format, bytes: &[u8], typed: Typed) -> Result<Unit> {
        let mut assets = Vec::new();
        for member in &self.physical.table()?.unit.rules().assets {
            assets.push(match member {
                TableAsset::Source { profile } => Asset {
                    profile: *profile,
                    media: format.media().to_owned(),
                    source: bytes.to_vec(),
                },
                TableAsset::Records { profile, .. } => {
                    self.write_companion(*profile, &self.readable(format, &typed, None)?)?
                }
            });
        }
        let data = match typed.dataset {
            Some(data) => data,
            None => purrdf_core::RdfDatasetBuilder::new().freeze()?,
        };
        self.attach(data, assets)
    }

    /// Reopen the original file of a typed unit and spell its rows. Charge each
    /// null and list occurrence at its one-based cell number.
    pub(super) fn reread(
        &self,
        original: &Asset,
        charges: &mut Charges,
    ) -> Result<Vec<Vec<String>>> {
        let format = self
            .typed_format(&original.media)
            .ok_or("unknown typed asset")?;
        let typed = self.decode(&format, &original.source)?;
        self.readable(&format, &typed, Some(charges))
    }

    /// Deliver a typed file from the unit's source file. The same format
    /// returns the source file after reopening it and comparing it with the
    /// unit. Another format checks the unit's cached records against the
    /// source file and writes a new file from the source file's rows.
    pub(super) fn typed_export(
        &self,
        unit: &Unit,
        target: &Format,
        step: &mut Step,
    ) -> Result<Vec<u8>> {
        let TableUnit {
            original,
            records,
            source,
            ..
        } = self.table_unit(unit)?.ok_or_else(|| TypedRefusal::Cover {
            format: target.clone(),
        })?;
        self.preflight(&source, target)?;
        if &source == target {
            step.operation = Operation::Original;
            let admitted = self.read(source, &original.source)?;
            if !units_equal(unit, &admitted, self.file.comparison, self.stop)? {
                return Err(format!(
                    "{} source file does not reproduce the unit; reopen the unit under the binding it was read with",
                    target.name()
                )
                .into());
            }
            step.exact();
            return Ok(original.source.clone());
        }
        let typed = self.decode(&source, &original.source)?;
        if let Some(records) = records {
            self.check_companion(records, &self.readable(&source, &typed, None)?)?;
        }
        let explicit = Some(unit.explicit().as_ref());
        self.typed_step(&typed, explicit, unit.assets().len(), target, step)
    }

    /// Write a new typed file from decoded rows. Charge the omitted dataset,
    /// its empty graphs and the omitted assets, and refuse a source schema
    /// that the target binding does not hold exactly.
    fn typed_step(
        &self,
        typed: &Typed,
        explicit: Option<&RdfDataset>,
        assets: usize,
        target: &Format,
        step: &mut Step,
    ) -> Result<Vec<u8>> {
        step.operation = Operation::Typed;
        step.permit(report::TYPED_FILE);
        let mut charges = Charges::default();
        if let Some(explicit) = explicit {
            self.overlay_losses(explicit, &mut charges)?;
        }
        charges.assets(assets);
        charges.predict(step);
        let codec = target.codec().ok_or_else(|| TypedRefusal::Cover {
            format: target.clone(),
        })?;
        let bytes = if self.binding(&codec).is_none()
            && let Some(write) = self.physical.get(&codec).structural
        {
            write(
                codec,
                &typed.fields,
                &typed.rows,
                self.physical.limits,
                self.stop,
            )?
        } else {
            let (write, profile) = self.writer(target)?;
            let rules = self.physical.table()?.unit.rules();
            if let Some((field, reason)) = rules.mismatch(&typed.fields, profile.binding().columns)
            {
                return Err(TypedRefusal::Schema {
                    format: target.clone(),
                    field: field.to_owned(),
                    reason,
                }
                .into());
            }
            self.write_rows(&write, profile, &typed.rows)?
        };
        charges.observe_reopened(step);
        Ok(bytes)
    }

    fn write_rows(&self, write: &TypedWriter, profile: &Profile, rows: &[Row]) -> Result<Vec<u8>> {
        self.stop.check()?;
        let bytes = write(profile, rows, self.stop)?;
        self.check_product(&bytes)?;
        self.stop.check()?;
        Ok(bytes)
    }

    /// Convert between two typed files by their rows alone. The input is
    /// decoded once and no CSV or JSON document stands between the two
    /// files. The step equals the export of the unit admitted from the
    /// input, so recovery replays it. Build the recovery archive, which holds
    /// the readable records, only when the preset needs one. A direction or a
    /// schema that cannot be served returns a [`TypedRefusal`], and a loss that
    /// the preset refuses returns a [`Refusal`] with its evidence.
    pub(super) fn transfer(
        &self,
        mut ledger: Ledger,
        bytes: &[u8],
        source: &Format,
        target: &super::Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        let typed = self.decode(source, bytes)?;
        // The admitted unit carries the input bytes as its source asset.
        ledger.exact(source.name(), "unit", bytes, true)?;
        ledger.define(self.definitions(source, Direction::Read)?)?;
        let mut step = self.target_step(&target.format, preset)?;
        let explicit = typed.dataset.as_deref();
        let assets = self.physical.table()?.unit.rules().assets.len();
        let primary = self.typed_step(&typed, explicit, assets, &target.format, &mut step)?;
        let archive = || self.archive(&self.typed_unit(source, bytes, typed)?);
        let mut result = self
            .publish_with(archive, target, preset, step, primary)
            .map_err(|error| match error.downcast::<Refusal>() {
                Ok(refusal) => (*refusal).after(&ledger).into(),
                Err(error) => error,
            })?;
        result.admission.clone_from(&ledger.steps);
        ledger.steps.append(&mut result.ledger.steps);
        result.ledger = ledger;
        Ok(result)
    }

    /// The pins of the binding that a typed target of a mapping writes under,
    /// in postorder, after the checks that do not depend on an input: the host
    /// supplies the write direction, the binding authorizes it, and the
    /// declared columns equal the binding's columns in names and order. A
    /// declared conversion equals the type of its column, and a fixed value is
    /// a value that its column holds.
    pub(super) fn typed_target(&self, target: &Format, columns: &[Declared]) -> Result<Vec<Pin>> {
        let (_, profile) = self.writer(target)?;
        let bound = profile.fields();
        let limits = profile.limits();
        let mut work = limits[Quantity::Work];
        let refuse = |reason| TypedRefusal::Fields {
            format: target.clone(),
            reason,
        };
        if bound.len() != columns.len() {
            return Err(refuse("the field counts differ").into());
        }
        for (declared, column) in columns.iter().zip(bound) {
            if declared.name != column.name {
                return Err(refuse("the names or their order differ").into());
            }
            if declared
                .convert
                .as_ref()
                .is_some_and(|kind| *kind != column.kind)
            {
                return Err(refuse("a declared conversion differs from the column type").into());
            }
            if let Read::Fixed { value } = &declared.read
                && self.stated_list(column)?.is_none()
            {
                let held = if let Kind::Tree(expression) = &column.kind {
                    self.read_tree(target, limits, &mut work, expression, value)?
                        .is_ok()
                } else {
                    column
                        .parse_cell(value, limits[Quantity::Digits], self.stop)
                        .is_ok()
                };
                if !held {
                    return Err(refuse("a fixed value that the column type cannot hold").into());
                }
            }
        }
        Ok(closure_pins(profile))
    }

    /// The text by which the table definition reads a value as a list `column`.
    /// `None` for another type and under a definition that states no text,
    /// where the column itself reads or refuses the value. A text that this
    /// reads always spells back to itself.
    /// # Errors
    /// Refuse a list where the definition states a text and reads none from
    /// it, and an unusable definition.
    pub(super) fn stated_list(&self, column: &isotrip_profile::Field) -> Result<Option<&ListText>> {
        if !matches!(column.kind, Kind::List) {
            return Ok(None);
        }
        let unit = &self.physical.table()?.unit;
        match &unit.rules().text {
            None => Ok(None),
            Some(text) if text.list.read => Ok(Some(&text.list)),
            Some(_) => Err(excluded(&unit.plan.pin, "a list read from text")),
        }
    }

    /// The pin of the table definition where it decides how a mapping to
    /// `target` reads a text as a list. `None` where no column of the mapping is
    /// a list and under a definition that reads none, since no value then
    /// depends on the text that it states.
    pub(super) fn list_table(&self, target: &Format, body: &Body) -> Option<Pin> {
        let list = |kind: &Kind| matches!(kind, Kind::List);
        let reads = match (target.codec(), body) {
            // The writer of a typed target reads each value as its column.
            (Some(codec), _) => self
                .binding(&codec)
                .is_some_and(|profile| profile.fields().iter().any(|f| list(&f.kind))),
            (None, Body::Direct(direct)) => direct
                .columns
                .iter()
                .any(|c| c.convert.as_ref().is_some_and(|f| list(&f.kind))),
            (None, Body::Select(_)) => false,
        };
        // A definition that does not resolve is refused where a run needs it.
        let unit = &self.physical.table().ok().filter(|_| reads)?.unit;
        let text = unit.rules().text.as_ref()?;
        text.list.read.then(|| unit.plan.pin.clone())
    }

    /// The pins of the binding that the engine holds for a typed format, in
    /// postorder, or `None` for another format.
    pub(super) fn pins(&self, format: &Format) -> Option<Vec<Pin>> {
        if let Some(pins) = self.document_pins(format).ok()? {
            return Some(pins);
        }
        self.binding(&format.codec()?).map(closure_pins)
    }

    /// Read one text as a cell of `column`.
    /// # Errors
    /// Refuse a text outside the type and cancellation.
    fn cell(
        &self,
        limits: &Amounts,
        column: &isotrip_profile::Field,
        row: usize,
        text: &str,
    ) -> Result<ReadCell> {
        let digits = limits[Quantity::Digits];
        let cell = column.parse_cell(text, digits, self.stop);
        self.stop.check()?;
        let cell = cell.map_err(|reason| unheld(column, row, reason))?;
        let exact = column.display_cell(&cell, digits, self.stop).as_deref() == Ok(text);
        Ok(ReadCell { cell, exact })
    }

    /// Read one text as a tree under the ceilings of a target. `work` is what is
    /// left of its work. The inner result is the verdict on the value.
    /// # Errors
    /// Refuse an exhausted ceiling and cancellation.
    fn read_tree(
        &self,
        target: &Format,
        limits: &Amounts,
        work: &mut usize,
        expression: &isotrip_format::Expression,
        text: &str,
    ) -> Result<std::result::Result<isotrip_format::Spelled, &'static str>> {
        use isotrip_format::Refusal;
        let account = isotrip_model::Limits {
            items: *work,
            bytes: limits[Quantity::Scratch],
        };
        let mut budget = account.start(self.stop);
        let read = expression.read_spelling(text, limits[Quantity::Digits], &mut budget);
        *work = budget.remaining().items;
        self.stop.check()?;
        let quantity = match read {
            Ok(spelled) => return Ok(Ok(spelled)),
            Err(Refusal::Limit("numeric digits")) => Quantity::Digits,
            Err(Refusal::Interrupted(Interrupt::Items)) => Quantity::Work,
            Err(Refusal::Interrupted(_) | Refusal::Limit(_)) => Quantity::Scratch,
            Err(_) => return Ok(Err("a value outside the declared type")),
        };
        Err(TypedRefusal::Ceiling {
            format: target.clone(),
            quantity,
        }
        .into())
    }

    /// The cells inside one text and the octets that the binding charges for it.
    /// A tree is read to count its values, and comes with them and with whether
    /// it keeps the spelling.
    /// # Errors
    /// Refuse a tree outside its type, exhausted ceilings and cancellation.
    fn measure(
        &self,
        target: &Format,
        limits: &Amounts,
        work: &mut usize,
        column: &isotrip_profile::Field,
        row: usize,
        text: &str,
    ) -> Result<(Option<ReadCell>, usize, usize)> {
        let expression = match &column.kind {
            Kind::Tree(expression) => expression,
            Kind::Text | Kind::Enum(_) => return Ok((None, 0, text.len())),
            _ => return Ok((None, 0, 0)),
        };
        let spelled = self
            .read_tree(target, limits, work, expression, text)?
            .map_err(|reason| unheld(column, row, reason))?;
        let (items, octets) = (spelled.value.inside(), spelled.cell.len());
        let read = ReadCell {
            cell: Cell::Text(spelled.cell),
            exact: spelled.exact,
        };
        Ok((Some(read), items, octets))
    }

    /// Write the grouped values of a field mapping as a new typed file. Each
    /// value is read as the declared type of its column. A value that the type
    /// cannot hold exactly refuses the file, and a spelling that the cell does
    /// not keep is charged as a loss at its cell number. The columns equal the
    /// binding's columns, as [`Engine::typed_target`] checked. The rows, the
    /// cells, the text bytes and the work of all trees are charged to the
    /// ceilings of the target
    /// binding as the rows are built, and no row beyond a ceiling is kept.
    /// The writer then applies the same ceilings to its own work. A file
    /// longer than `limit` bytes is refused.
    pub(super) fn mapped_file(
        &self,
        target: &Format,
        groups: &[Vec<Option<&str>>],
        mut charges: Charges,
        step: &mut Step,
        limit: usize,
    ) -> Result<Vec<u8>> {
        let (write, profile) = self.writer(target)?;
        let columns = profile.fields();
        step.operation = Operation::Typed;
        let limits = profile.limits();
        let beyond = |quantity| TypedRefusal::Ceiling {
            format: target.clone(),
            quantity,
        };
        if groups.len() > limits[Quantity::Rows] {
            return Err(beyond(Quantity::Rows).into());
        }
        let (mut cells, mut text_bytes) = (0_usize, 0_usize);
        let mut work = limits[Quantity::Work];
        let mut rows = Vec::with_capacity(groups.len());
        for (r, group) in groups.iter().enumerate() {
            self.stop.check()?;
            cells = cells.saturating_add(columns.len());
            if cells > limits[Quantity::Cells] {
                return Err(beyond(Quantity::Cells).into());
            }
            let mut row = Vec::with_capacity(columns.len());
            for (c, (column, value)) in columns.iter().zip(group).enumerate() {
                row.push(match value {
                    None if column.nullable => Cell::Null,
                    None => {
                        let reason = "a missing value in a column that is not nullable";
                        return Err(unheld(column, r, reason).into());
                    }
                    Some(text) => {
                        let list = self.stated_list(column)?;
                        let (read, items, octets) = if let Some(list) = list {
                            let (items, octets) = list.measure(text);
                            (None, items, octets)
                        } else {
                            self.measure(target, limits, &mut work, column, r, text)?
                        };
                        cells = cells.saturating_add(items);
                        if cells > limits[Quantity::Cells] {
                            return Err(beyond(Quantity::Cells).into());
                        }
                        text_bytes = text_bytes.saturating_add(octets);
                        if text_bytes > limits[Quantity::Text] {
                            return Err(beyond(Quantity::Text).into());
                        }
                        if let Some(list) = list {
                            Cell::List(list.elements(text))
                        } else {
                            let ReadCell { cell, exact } = match read {
                                Some(read) => read,
                                None => self.cell(limits, column, r, text)?,
                            };
                            if !exact {
                                charges.charge(
                                    report::Loss::Scale,
                                    "cell",
                                    r * columns.len() + c + 1,
                                    None,
                                );
                            }
                            cell
                        }
                    }
                });
            }
            rows.push(row);
        }
        charges.predict(step);
        let bytes = self.write_rows(&write, profile, &rows)?;
        if bytes.len() > limit {
            return Err(format!(
                "byte limit exceeded: the {} file has {} bytes and the plan allows {limit}",
                target.name(),
                bytes.len()
            )
            .into());
        }
        charges.observe_reopened(step);
        Ok(bytes)
    }
}

/// The refusal of a value that `column` cannot hold in a row.
fn unheld(column: &isotrip_profile::Field, row: usize, reason: &'static str) -> TypedRefusal {
    TypedRefusal::Value {
        column: column.name.clone(),
        row,
        reason,
    }
}

/// A cell that was read from a text, and whether it spells back to that text.
struct ReadCell {
    cell: Cell,
    exact: bool,
}

/// The refusal of a source that the definition `pin` excludes.
fn excluded(pin: &Pin, reason: &'static str) -> Error {
    TypedRefusal::Excluded {
        definition: Box::new(pin.clone()),
        reason,
    }
    .into()
}

impl Engine<'_> {
    /// Spell a header and the rows as text. Charge the omitted schema once and
    /// each cell whose text omits a distinction at its one-based number in row
    /// order, excluding the header. The definition of the unit decides which
    /// distinctions the text may omit. The text of a null and of a list is the
    /// one that the definition states, if any. The octets that it adds to the
    /// values count toward the scratch ceiling of the receiver.
    fn readable(
        &self,
        format: &Format,
        typed: &Typed,
        mut evidence: Option<&mut Charges>,
    ) -> Result<Vec<Vec<String>>> {
        let Format::Typed(alias) = format else {
            return Err("expected a typed registration".into());
        };
        let table = self.physical.table()?;
        let mut scratch = self.physical.limits[Quantity::Scratch];
        let Typed { fields, rows, .. } = typed;
        if let Some(charges) = evidence.as_deref_mut() {
            charges.charge(report::Loss::Schema, "schema", 1, None);
        }
        let mut spelled = Vec::with_capacity(rows.len() + 1);
        spelled.push(fields.iter().map(|f| f.name.clone()).collect());
        let mut index = 0;
        for row in rows {
            self.stop.check()?;
            if row.len() != fields.len() {
                return Err("columnar row width mismatch".into());
            }
            let mut cells = Vec::with_capacity(fields.len());
            for (field, cell) in fields.iter().zip(row) {
                index += 1;
                if let Some(omission) = Omission::of(cell) {
                    if !table.unit.rules().omissions.contains(&omission) {
                        return Err(excluded(
                            &table.unit.plan.pin,
                            "the text of a null or a list",
                        ));
                    }
                    if let Some(charges) = evidence.as_deref_mut() {
                        let loss = match omission {
                            Omission::Null => report::Loss::Null,
                            Omission::List => report::Loss::List,
                        };
                        charges.charge(loss, "cell", index, None);
                    }
                }
                // The column admits the cell before a stated text replaces its own.
                let own = isotrip_profile::display_column(
                    field,
                    cell,
                    alias.time,
                    self.physical.digits(),
                    self.stop,
                );
                self.stop.check()?;
                let own = own?;
                let stated = match &table.unit.rules().text {
                    Some(text) => text.spell(cell, &mut scratch)?,
                    None => None,
                };
                cells.push(stated.unwrap_or(own));
            }
            spelled.push(cells);
        }
        Ok(spelled)
    }
}

/// The pins of a binding and of every profile that it depends on, in postorder.
fn closure_pins(profile: &Profile) -> Vec<Pin> {
    profile.closure().iter().map(|d| d.pin.clone()).collect()
}
