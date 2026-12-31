// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Conversion through shared RDF 1.2 datasets and checked isotrip units.
mod carrier;
mod columnar;
mod documents;
mod execute;
mod fields;
mod limits;
mod lines;
mod plan;
mod prepared;
mod rdf_report;
mod records;
mod report;
mod report_document;
mod supplied;

pub use carrier::Carrier;
pub use columnar::{
    Alias, Direction, Physical, Pin, Profile, Quantity, Route, StructuralWriter, Typed,
    TypedInferer, TypedReader, TypedRefusal, TypedWriter,
};
pub use execute::{Execution, Origin, Record};
pub use fields::{
    Binding, Field, Inference, InferenceError, InferenceLimits, Resolution, Semantics, correspond,
};
use isotrip_format::{AssetContent, AssetRule};
pub use isotrip_ledger as loss;
use isotrip_model::{Asset, DocumentSource, units_equal};
pub use isotrip_model::{Cancellation, Stop, Unit};
pub use isotrip_profile::Kind;
use isotrip_rdf::Source;
pub use isotrip_rdf::{Exclusion, View};
pub use isotrip_value as value;
use isotrip_wire::{PriorStore, Reader, UnitFile, write_unit};
pub use limits::{ArchiveLimits, portable_limits};
pub use lines::LineReader;
pub use plan::{Endpoint, Format, Preset};
pub use prepared::{
    Column, Flow, MapRefusal, Mapping, Mismatch, Notes, Overlap, Prepared, Presented, Read, Schema,
};
use purrdf_core::{FallibleDatasetView, RdfDataset};
pub use report::{Carried, Count, Definitions, Ledger, Operation, Refusal, ReportForm, Step};
pub use report_document::DEFINITION as REPORT_DEFINITION;
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
pub use supplied::{QueryLimits, RecordTerms, RecordValues, Selected, Supplied, SuppliedBinding};

/// A failed admission, unsupported correspondence or verification error.
pub type Error = Box<dyn std::error::Error + Send + Sync>;
type Result<T> = std::result::Result<T, Error>;

/// A checked primary and the evidence for the complete path.
#[derive(Debug)]
pub struct Product {
    /// Target bytes, including requested layers.
    pub primary: Vec<u8>,
    /// A self-contained archive when recovery needs one.
    pub witness: Option<Vec<u8>>,
    /// Always present, including on exact routes.
    pub ledger: Ledger,
    /// What a native RDF target leaves out of the exported dataset: always the
    /// other selection of the logical unit, and the count of assets when there
    /// are any. A carrier without assets has one dataset, so the other
    /// selection holds the same data and nothing is lost. Only a native RDF
    /// target fills this list; every other target leaves it empty and states
    /// its losses in the ledger.
    pub exclusions: Vec<Exclusion>,
    /// The external packages that the source of the export required. The
    /// product embeds none of them.
    pub dependencies: Vec<[u8; 32]>,
    admission: Vec<Step>,
    document_source: Option<Arc<DocumentSource>>,
    policy: Preset,
    selection: View,
}

impl Product {
    /// The registration and exact reader pin required to recover a source document.
    /// A witness preserves the source bytes independently of this selection.
    #[must_use]
    pub fn document_reader(&self) -> Option<(&Alias, &Pin)> {
        let source = self.document_source.as_deref()?;
        Some((&source.alias, &source.pin))
    }
}

/// The delivered outputs of a conversion, with the endpoints and preset that
/// produced them. [`Engine::recover_delivered`] checks each output by replay.
#[derive(Clone, Copy, Debug)]
pub struct Delivered<'a> {
    /// The source endpoint, with its layers.
    pub source: &'a Endpoint,
    /// The target endpoint, with its layers.
    pub target: &'a Endpoint,
    /// The preset of the conversion.
    pub preset: Preset,
    /// The primary bytes of the target.
    pub primary: &'a [u8],
    /// The archive witness of the source.
    pub witness: &'a [u8],
    /// The exact bytes of the ledger report.
    pub report: &'a [u8],
}

/// What a recovery restored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restored {
    /// The original file, which the witness carries as its first asset.
    Source,
    /// The document inside the source layers. The encoded file is not restored.
    Content,
    /// The logical unit that the witness archives. The original text or
    /// archive is not restored.
    Unit,
}

/// A recovered unit with the reader that its replay names and the claims
/// that the replay could not check.
#[derive(Debug)]
pub struct Recovered {
    /// The unit that the witness archives.
    pub unit: Unit,
    /// The place of the source document among the assets of the unit.
    position: usize,
    /// What the unit restores.
    pub restored: Restored,
    /// The media of the source format, without its layers.
    pub media: String,
    /// The reader and pin of the replayed product, when it names one.
    pub reader: Option<(Alias, Pin)>,
    /// Claims of the report that no delivered output binds. A recovery with
    /// any claim here is not a full verification.
    pub unchecked: Vec<&'static str>,
}

impl Recovered {
    /// The source document that the unit carries, if it has an asset.
    #[must_use]
    pub fn original(&self) -> Option<&Asset> {
        self.unit.assets().get(self.position)
    }

    /// Whether the delivered outputs bind every claim of the report.
    #[must_use]
    pub fn verified(&self) -> bool {
        self.unchecked.is_empty()
    }
}

/// Portable conversions use a shared cancellation signal.
#[derive(Debug)]
pub struct Engine<'a> {
    /// Cancellation is sticky across stages. In an engine made by
    /// [`Engine::shared`], a prepared query runs only while this field names
    /// the shared token; with another token assigned here, the run is refused
    /// with [`MapRefusal::Unshared`].
    pub stop: &'a Cancellation,
    /// The shared pointer of `stop`, when the engine was made by
    /// [`Engine::shared`]. A prepared query runs only in such an engine,
    /// because the evaluator holds its stop signal as a shared pointer.
    shared: Option<&'a Arc<Cancellation>>,
    /// Host ceilings for native documents, intersected with each selected grammar.
    pub rdf: isotrip_rdf::RdfLimits,
    /// Host budgets and required schema pins on both archive directions.
    pub file: ArchiveLimits<'a>,
    /// Per-document byte and item ceilings.
    pub document: isotrip_model::Limits,
    physical: Physical,
    bindings: Vec<&'a Profile>,
    prepared: AtomicU64,
}

impl<'a> Engine<'a> {
    /// Use the portable document codecs. The engine has no physical columnar
    /// function, no name for octets or for a layer and no declared binding
    /// until [`with_physical`](Self::with_physical) and
    /// [`with_binding`](Self::with_binding) supply them.
    #[must_use]
    pub fn new(stop: &'a Cancellation) -> Self {
        let (document, rdf, file) = portable_limits();
        Self {
            stop,
            shared: None,
            rdf,
            document,
            file: file.into(),
            physical: Physical::portable_documents(),
            bindings: Vec::new(),
            prepared: AtomicU64::new(0),
        }
    }

    /// Use the portable document codecs under a shared cancellation token. The
    /// engine stops as [`Engine::new`] does, and it can also run a prepared
    /// query, because the evaluator polls the token through the shared pointer.
    /// A prepared query runs only while [`stop`](Self::stop) names this token:
    /// after another token is assigned to it, the run is refused with
    /// [`MapRefusal::Unshared`].
    #[must_use]
    pub fn shared(stop: &'a Arc<Cancellation>) -> Self {
        Self {
            shared: Some(stop),
            ..Self::new(stop)
        }
    }

    /// Adopt the caller's frozen dataset as the explicit view.
    /// # Errors
    /// Reject invalid RDF and exhausted resource limits.
    pub fn dataset(&self, data: Arc<RdfDataset>) -> Result<Unit> {
        let mut options = self.file.wire().unit;
        options.profiles = self.asset_rules();
        Ok(Unit::attach(data, vec![], options, self.stop)?)
    }

    /// Read a decoded document, a typed file or a self-contained archive.
    /// # Errors
    /// Reject malformed, unsupported or oversized input. A typed file returns a
    /// [`TypedRefusal`] when the host supplies no read function for it or the
    /// binding it needs is missing or incompatible.
    pub fn read(&self, format: Format, bytes: &[u8]) -> Result<Unit> {
        self.stop.check()?;
        if format.codec().is_none() {
            check_size(bytes, self.document.bytes)?;
        }
        let mut limits = self.file.wire();
        let lines = self.line_reader(limits.unit.input);
        limits.unit.lines = Some(&lines);
        limits.unit.tree = self.tree_media(&isotrip_format::tree_definition().0.media);
        limits.unit.matrix = self.asset_matrix();
        match format {
            Format::Typed(alias) => self.admit_file(alias, bytes),
            Format::Unit(alias) => {
                let file = self.unit_file(&alias)?;
                limits.unit.profiles = file.asset_rules();
                Ok(Reader {
                    mode: self.envelope(file, bytes)?,
                    expected: None,
                    store: &PriorStore::new(),
                    predicate: false,
                    limits,
                }
                .open(bytes, self.stop)?
                .unit)
            }
            Format::Rdf(syntax) => self.dataset(self.rdf.adapter(self.stop).read(Source {
                syntax: self.grammar(&syntax)?,
                bytes,
                base: None,
            })?),
            Format::Octets(_) => Err("raw bytes require a byte target".into()),
            _ => self.cover(&format, bytes.to_vec()),
        }
    }

    /// Attach an admitted record or document source as the unit's only asset.
    /// A document also supplies the unit's verified dataset.
    fn cover(&self, format: &Format, source: Vec<u8>) -> Result<Unit> {
        if let Format::Matrix(alias) = format {
            let matrix = self.matrix(alias)?.asset()?;
            let asset = Asset::reading(self.asset_rules(), AssetContent::Rows, source)
                .ok_or(isotrip_format::Code::Capability)?;
            return self.attach_with_matrix(
                purrdf_core::RdfDatasetBuilder::new().freeze()?,
                vec![asset],
                Some(matrix),
            );
        }
        let data = self.document(format, &source)?;
        let asset = Asset {
            profile: self.opaque_profile()?,
            media: format.media().to_owned(),
            source,
        };
        let unit = self.attach(data, vec![asset])?;
        let Some((alias, plan)) = self.source_plan(format, isotrip_format::Direction::Read)? else {
            return Ok(unit);
        };
        Ok(unit.with_document_source(Arc::new(DocumentSource {
            alias: alias.clone(),
            pin: plan.pin().clone(),
        }))?)
    }

    /// Attach assets to a dataset under the bounds of a unit.
    fn attach(&self, data: Arc<RdfDataset>, assets: Vec<Asset>) -> Result<Unit> {
        self.attach_with_matrix(data, assets, self.asset_matrix())
    }

    fn attach_with_matrix(
        &self,
        data: Arc<RdfDataset>,
        assets: Vec<Asset>,
        matrix: Option<&isotrip_matrix::Binding>,
    ) -> Result<Unit> {
        let mut options = self.file.wire().unit;
        options.profiles = self.asset_rules();
        options.tree = self.tree_media(&isotrip_format::tree_definition().0.media);
        options.matrix = matrix;
        Ok(Unit::attach(data, assets, options, self.stop)?)
    }

    /// Select the expanded RDF dataset and account for omitted source covers.
    /// A dataset holds no asset, so the ledger states one occurrence of
    /// `source-cover-omitted` for each asset of the unit. It uses the installed
    /// loss definition, since no engine selects another one here.
    #[must_use]
    pub fn expanded(unit: &Unit) -> (Arc<RdfDataset>, loss::LossLedger) {
        let mut step = Step::new("unit", "rdf-1.2-dataset", Preset::Useful);
        step.state_installed(isotrip_format::LossTarget::Dataset);
        step.observe(report::omitted(unit.assets().len()));
        (
            Arc::clone(unit.expanded()),
            step.realized.map_or_default(Arc::unwrap_or_clone),
        )
    }

    /// Encode the entire unit with a checked round trip, in the registration
    /// that a witness takes.
    /// # Errors
    /// Reject invalid units, a withdrawn writer, cancellation and resource
    /// exhaustion.
    pub fn archive(&self, unit: &Unit) -> Result<Vec<u8>> {
        self.write_file(self.witness_file()?, unit)
    }

    fn write_file(&self, file: &UnitFile, unit: &Unit) -> Result<Vec<u8>> {
        let mut limits = self.file.wire();
        let lines = self.line_reader(limits.unit.input);
        limits.unit.profiles = file.asset_rules();
        limits.unit.lines = Some(&lines);
        limits.unit.tree = self.tree_media(&isotrip_format::tree_definition().0.media);
        limits.unit.matrix = self.asset_matrix();
        Ok(write_unit(unit, file.written()?, limits, self.stop)?)
    }

    /// Convert a decoded intermediate, applying layers from inside out.
    /// The unit is the carrier of its expanded view: this is
    /// [`Engine::export_view`] over [`Carrier::unit`].
    /// # Errors
    /// Refuse unauthorized losses, unrepresentable values or a failed forward
    /// check, with a [`Refusal`] or a [`TypedRefusal`] as
    /// [`Engine::export_view`] states.
    pub fn export(&self, unit: &Unit, target: &Endpoint, preset: Preset) -> Result<Product> {
        self.export_view(&Carrier::unit(unit, View::Expanded), target, preset)
    }

    /// Convert the selected dataset of a carrier, applying layers from inside
    /// out. A native RDF target writes the unit the carrier already holds, or
    /// else reads the view directly. Every other target, the validation of
    /// declared assets and a witness that the preset requests freeze the view
    /// once, under the host limits. From then on no target of the same
    /// carrier reads a row of the view. When a native RDF product carries a
    /// witness, the freeze precedes the text, and the text labels each blank
    /// node by its key in the witness, which archives the explicit dataset of
    /// the unit, under either selection.
    ///
    /// A failed view, a cancellation and a refused output each return an error
    /// and no product.
    /// # Errors
    /// Refuse a failed or inadmissible view, unauthorized losses,
    /// unrepresentable values or a failed forward check. These return a
    /// [`Refusal`] whose evidence holds the step as far as it was written: a
    /// loss that the contract, the prediction or the preset does not cover, a
    /// source cell that a reopened table lacks, a part of the selection that
    /// an RDF text target cannot represent, and an RDF target that does not
    /// reproduce the selection. A mismatch of an archive or of a typed source
    /// file with the unit, a [`TypedRefusal`] of a typed source or target, a
    /// failed view and a cancellation are plain errors.
    pub fn export_view<V: FallibleDatasetView>(
        &self,
        carrier: &Carrier<'_, V>,
        target: &Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        let mut step = self.target_step(&target.format, preset)?;
        self.write_view(carrier, target, preset, &mut step)
            .map_err(|error| report::refused_by_writer(error, &step))
    }

    /// Write the target of [`Engine::export_view`], recording `step` as far as
    /// the target allows.
    fn write_view<V: FallibleDatasetView>(
        &self,
        carrier: &Carrier<'_, V>,
        target: &Endpoint,
        preset: Preset,
        step: &mut Step,
    ) -> Result<Product> {
        self.stop.check()?;
        self.admit(carrier)?;
        let mut exclusions = Vec::new();
        let primary = match target.format.clone() {
            Format::Unit(alias) => {
                self.write_file(self.unit_file(&alias)?, self.freeze(carrier)?)?
            }
            Format::Typed(_) => self.typed_export(self.freeze(carrier)?, &target.format, step)?,
            Format::Rdf(syntax) => {
                // A dataset may omit assets, if the definition of the losses
                // says so, and nothing else: the writer refuses any other drop
                // and verifies the reopened dataset.
                step.permit(&[report::Loss::Asset]);
                step.predict(report::Loss::Asset, carrier.assets.len());
                // The witness archives the explicit dataset of the unit, and the
                // text names each blank node by its key in that Archive under
                // either selection, so a witnessed text is written from the unit.
                if witnessed(preset, step) {
                    self.freeze(carrier)?;
                }
                let syntax = self.grammar(&syntax)?;
                let adapter = self.rdf.adapter(self.stop);
                let selection = carrier.selection;
                let native = match carrier.frozen() {
                    Some(unit) => adapter.export(unit, selection, syntax)?,
                    None => adapter.export_view(
                        carrier.view,
                        selection,
                        carrier.assets.len(),
                        syntax,
                    )?,
                };
                exclusions = native.exclusions;
                native.value
            }
            Format::Octets(_) => return Err("select a document format for a unit".into()),
            format => {
                self.document_cover(self.freeze(carrier)?, carrier.selection, &format, step)?
            }
        };
        match target.format {
            // Native documents carry the selected dataset alone. The adapter
            // has already reopened it and checked the complete graph inventory.
            Format::Rdf(_) => step.observe(report::omitted(carrier.assets.len())),
            // The writer of a unit file reopened the target and compared it
            // with the unit. A typed export states its own observation.
            Format::Unit(_) => step.exact(),
            _ => {}
        }
        let mut product = self.publish(carrier, target, preset, step.clone(), primary)?;
        product.exclusions = exclusions;
        Ok(product)
    }

    fn document_cover(
        &self,
        unit: &Unit,
        selection: View,
        format: &Format,
        step: &mut Step,
    ) -> Result<Vec<u8>> {
        self.source_plan(format, isotrip_format::Direction::Write)?;
        self.document_pins(format)?;
        if let Some(asset) = self.matching_source(unit, format)? {
            if let Format::Matrix(alias) = format {
                self.matrix(alias)?.check_product(&asset.source)?;
            }
            if let Format::Documents(alias) = format {
                self.document_tree(alias)?.check_product(&asset.source)?;
            }
            if let Format::Tree(alias) = format {
                self.tree(alias)?.check_product(&asset.source)?;
            }
            step.operation = Operation::Original;
            step.exact();
            Ok(asset.source.clone())
        } else if matches!(format, Format::Matrix(_) | Format::Tree(_)) {
            self.project(unit, selection, format, step)
        } else {
            Err("document requires its matching verified source cover".into())
        }
    }

    /// The profile of an asset whose source the unit does not read. The rules
    /// of the supplied definition state it.
    fn opaque_profile(&self) -> Result<u8> {
        AssetRule::reading(self.asset_rules(), AssetContent::Opaque)
            .map(|rule| rule.profile)
            .ok_or_else(|| isotrip_format::Code::Capability.into())
    }

    /// The media type of the asset that holds a source of `format` under the
    /// rules that admitted the unit. The rule that reads rows gives the type of
    /// a row asset.
    fn asset_media<'m>(rules: &'m [AssetRule], format: &'m Format) -> Option<&'m str> {
        if matches!(format, Format::Matrix(_)) {
            let rule = AssetRule::reading(rules, AssetContent::Rows)?;
            return rule.media.as_ref()?.first().map(String::as_str);
        }
        Some(format.media())
    }

    fn matching_source<'u>(&self, unit: &'u Unit, format: &Format) -> Result<Option<&'u Asset>> {
        let [asset] = unit.assets() else {
            return Ok(None);
        };
        if Self::asset_media(unit.profiles(), format) != Some(&asset.media)
            || matches!(format, Format::Matrix(alias) if self.matrix(alias)?.asset().is_err())
        {
            return Ok(None);
        }
        Ok(units_equal(
            unit,
            &self.read(format.clone(), &asset.source)?,
            self.file.comparison,
            self.stop,
        )?
        .then_some(asset))
    }

    fn publish<V: FallibleDatasetView>(
        &self,
        carrier: &Carrier<'_, V>,
        target: &Endpoint,
        preset: Preset,
        step: Step,
        primary: Vec<u8>,
    ) -> Result<Product> {
        let archive = || self.archive(self.freeze(carrier)?);
        let mut product = self.publish_with(archive, target, preset, step, primary)?;
        product.dependencies = carrier.dependencies.to_vec();
        product.selection = carrier.selection;
        product.document_source = carrier.frozen().and_then(Unit::document_source).cloned();
        product.ledger.reader = product
            .document_reader()
            .map(|(alias, pin)| (alias.clone(), pin.clone()));
        Ok(product)
    }

    /// Record the digests of the artifacts of a step and the registration that
    /// writes its witness.
    fn seal(&self, step: &mut Step, primary: &[u8], witness: Option<&[u8]>) -> Result<()> {
        step.seal(primary, witness);
        if witness.is_some() {
            let file = self.witness_file()?;
            let pin = file.plan(Direction::Write)?.pin().clone();
            step.witness_file = Some((file.alias().name.clone(), Arc::new(pin)));
        }
        Ok(())
    }

    /// Finish a step. `archive` builds the recovery archive and runs only when
    /// the preset and the realized losses call for one. The product is that of
    /// a source with no dependencies under the expanded selection.
    fn publish_with(
        &self,
        archive: impl FnOnce() -> Result<Vec<u8>>,
        target: &Endpoint,
        preset: Preset,
        mut step: Step,
        primary: Vec<u8>,
    ) -> Result<Product> {
        let mut ledger = Ledger::default();
        if target.format.codec().is_some() {
            self.check_product(&primary)?;
        } else {
            check_size(&primary, self.document.bytes)?;
        }
        ledger.check(&step)?;
        let witness = if preset == Preset::Archive || (preset == Preset::Sidecar && step.lossy()) {
            Some(archive()?)
        } else {
            None
        };
        // The archive writer reopened the witness and compared it with the
        // unit, so every observed occurrence is recoverable from it.
        step.recover(witness.is_some());
        self.seal(&mut step, &primary, witness.as_deref())?;
        ledger.steps.push(step);
        let primary = self.encode_layers(target, primary, &mut ledger)?;
        Ok(Product {
            primary,
            witness,
            ledger,
            exclusions: Vec::new(),
            dependencies: Vec::new(),
            admission: Vec::new(),
            document_source: None,
            policy: preset,
            selection: View::Expanded,
        })
    }

    /// Convert a byte stream, decoding the outermost layer first. This is
    /// [`Engine::convert_after`] with no earlier steps.
    /// # Errors
    /// Propagate decoding, admission, projection and verification failures.
    /// A loss that the contract, the prediction or the preset does not cover,
    /// and an exactness claim that the evidence contradicts, return a
    /// [`Refusal`] with the evidence gathered so far and no product.
    /// A typed source or target returns a [`TypedRefusal`], which carries no
    /// report, when its direction is unsupplied, its binding is missing or
    /// incompatible, the target binding does not hold the source columns or
    /// the source has no typed file for a typed target.
    pub fn convert(
        &self,
        source: &Endpoint,
        bytes: &[u8],
        target: &Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        self.convert_after(&Ledger::default(), source, bytes, target, preset)
    }

    /// Convert the product of an earlier conversion, continuing its ledger.
    /// `bytes` must be the product whose digest the last step of `prior`
    /// records. The earlier steps open the new ledger, so every loss they left
    /// standing stays visible with the step where it occurred, and is charged
    /// only there. The preset governs the new steps only: `Preset::Strict`
    /// refuses a new loss and accepts the losses that earlier steps left
    /// standing. A witness of an earlier operation is not delivered again, so
    /// [`Ledger::standing`] names the archive that recovers its occurrences.
    /// # Errors
    /// Return an `E_EVIDENCE` [`Refusal`] when `bytes` is not the product of
    /// `prior`, and every error of [`Engine::convert`]. A refusal counts its
    /// step from the first step of `prior`.
    pub fn convert_after(
        &self,
        prior: &Ledger,
        source: &Endpoint,
        bytes: &[u8],
        target: &Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        self.stop.check()?;
        prior.continues(bytes)?;
        let mut ledger = prior.clone();
        ledger.begin_operation();
        self.preflight(&source.format, &target.format)?;
        let bytes = self.decode_layers(source, bytes, &mut ledger)?;
        self.convert_content(ledger, source, bytes, target, preset)
    }

    /// Convert the decoded content of a source. `ledger` holds the earlier
    /// steps and one step for each source layer.
    fn convert_content(
        &self,
        mut ledger: Ledger,
        source: &Endpoint,
        bytes: Cow<'_, [u8]>,
        target: &Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        if matches!(source.format, Format::Octets(_)) && matches!(target.format, Format::Octets(_))
        {
            let bytes = bytes.into_owned();
            let witness = if preset == Preset::Archive {
                let asset = Asset {
                    profile: self.opaque_profile()?,
                    media: source.format.media().to_owned(),
                    source: bytes.clone(),
                };
                let unit =
                    self.attach(purrdf_core::RdfDatasetBuilder::new().freeze()?, vec![asset])?;
                Some(self.archive(&unit)?)
            } else {
                None
            };
            let admission = ledger.steps.clone();
            let mut step = Step::new(source.format.name(), target.format.name(), preset);
            step.operation = Operation::Exact;
            step.definitions = self.definitions(&source.format, Direction::Read)?;
            step.definitions
                .extend(self.definitions(&target.format, Direction::Write)?);
            step.exact();
            ledger.check(&step)?;
            self.seal(&mut step, &bytes, witness.as_deref())?;
            ledger.steps.push(step);
            return Ok(Product {
                primary: self.encode_layers(target, bytes, &mut ledger)?,
                witness,
                ledger,
                exclusions: Vec::new(),
                dependencies: Vec::new(),
                admission,
                document_source: None,
                policy: preset,
                selection: View::Expanded,
            });
        }
        if self.transfers(&source.format, &target.format)? {
            return self.transfer(ledger, &bytes, &source.format, target, preset);
        }
        let unit = self.read(source.format.clone(), &bytes)?;
        let carried = unit.assets().iter().any(|asset| *asset.source == *bytes);
        self.admission(&mut ledger, &source.format, bytes, carried)?;
        self.export_admitted(ledger, &unit, target, preset)
    }

    /// Record that `format` read `source` as a unit, which `carried` it or not.
    fn admission<'b>(
        &self,
        ledger: &mut Ledger,
        format: &Format,
        source: impl Into<Cow<'b, [u8]>>,
        carried: bool,
    ) -> Result<()> {
        let name = format.name();
        let bytes = source.into();
        match format {
            // The dataset that RDF text or an archive yields is not compared
            // with the input, so the step states no observation.
            Format::Rdf(_) | Format::Unit(_) => ledger.unobserved(name, "unit", &bytes),
            // A document is exact when the unit carries it as an asset.
            _ => ledger.exact(name, "unit", &bytes, carried)?,
        }
        ledger.define(self.definitions(format, Direction::Read)?)
    }

    /// Export an admitted unit and continue the ledger of its admission.
    fn export_admitted(
        &self,
        mut ledger: Ledger,
        unit: &Unit,
        target: &Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        let mut result = self.export(unit, target, preset).map_err(|error| {
            match error.downcast::<Refusal>() {
                Ok(refusal) => (*refusal).after(&ledger).into(),
                Err(error) => error,
            }
        })?;
        result.admission = ledger.steps.clone();
        ledger.steps.append(&mut result.ledger.steps);
        // The reader belongs to the product, and the admission ledger holds none.
        ledger.reader = result.ledger.reader.take();
        result.ledger = ledger;
        Ok(result)
    }

    /// Verify the primary and witness against their recorded hashes and replay the projection.
    /// # Errors
    /// Refuse absent or mismatched evidence and invalid archives. The replay
    /// returns the [`Refusal`] or [`TypedRefusal`] of the conversion that it
    /// repeats, for example in an engine without the binding.
    pub fn recover(&self, product: &Product, target: &Endpoint) -> Result<Unit> {
        self.recover_with(product, |unit| {
            if matches!(target.format, Format::Octets(_)) {
                let [asset] = unit.assets() else {
                    return Err("missing original bytes".into());
                };
                let content = self.original_octets(&asset.media)?.into();
                return self.convert(&content, &asset.source, target, product.policy);
            }
            let carrier = Carrier::unit(unit, product.selection);
            self.export_view(&carrier, target, product.policy)
        })
    }

    /// Recover what a conversion's delivered evidence restores. The conversion
    /// is replayed from the witness under this engine's registrations, and the
    /// delivered primary, witness and report must equal the replay. The caller
    /// compares the reader with [`Recovered::reader`].
    ///
    /// The digests that the report claims enter the replay only for an
    /// admission that the witness cannot repeat: the removal of source layers,
    /// and the reading of RDF text or of an archive.
    /// [`Recovered::unchecked`] names each such claim.
    /// # Errors
    /// Return `E_EVIDENCE` for a witness without the source document, a report
    /// without its step digests, and any difference between the delivered
    /// primary, witness or report and the replay. The replay's own refusals and
    /// cancellation are returned unchanged.
    pub fn recover_delivered(&self, evidence: &Delivered<'_>) -> Result<Recovered> {
        use isotrip_format::Code::Evidence;
        self.stop.check()?;
        let source = &evidence.source.format;
        self.preflight(source, &evidence.target.format)?;
        let unit = self.witness_unit(evidence.witness)?;
        let layers = evidence.source.layers.len();
        let definition = self.report_definition()?;
        let mut claims = report::step_digests(definition, evidence.report, self.stop)?;
        let mut unchecked = Vec::new();
        let mut ledger = Ledger::default();
        for layer in evidence.source.layers.iter().rev() {
            let content = self.whole_extent()?;
            let primary = claims.next().ok_or(Evidence)?;
            ledger.unobserved(&layer.name, &content.name, &[]);
            ledger.claim(&primary)?;
            ledger.define(self.definitions(&Format::Octets(layer.clone()), Direction::Read)?)?;
        }
        if layers > 0 {
            unchecked.push("the removal of the source encodings");
        }
        // An archive can carry raw bytes under the media of a dataset source,
        // and they are not its document.
        let position = if source.codec().is_some() {
            self.table_unit(&unit)?.map_or(0, |table| table.position)
        } else {
            0
        };
        let original = unit.assets().get(position).filter(|asset| {
            source.has_documents()
                && Self::asset_media(unit.profiles(), source) == Some(&asset.media)
        });
        let (restored, expected) = if let Some(original) = original {
            ledger.continues(&original.source)?;
            let bytes = Cow::Borrowed(original.source.as_slice());
            let restored = if layers == 0 {
                Restored::Source
            } else {
                Restored::Content
            };
            let product = self.convert_content(
                ledger,
                &Endpoint::from(source.clone()),
                bytes,
                evidence.target,
                evidence.preset,
            )?;
            (restored, product)
        } else {
            let primary = claims.next().ok_or(Evidence)?;
            // The last layer yields the bytes that the reader admits.
            if ledger
                .steps
                .last()
                .is_some_and(|step| step.primary != primary)
            {
                return Err(Evidence.into());
            }
            self.admission(&mut ledger, source, Vec::new(), false)?;
            ledger.claim(&primary)?;
            unchecked.push("the reading of the source text or archive as the unit");
            let product = self.export_admitted(ledger, &unit, evidence.target, evidence.preset)?;
            (Restored::Unit, product)
        };
        if expected.primary != evidence.primary
            || expected.witness.as_deref() != Some(evidence.witness)
            || expected.ledger.records_under(definition)?.as_bytes() != evidence.report
        {
            return Err(Evidence.into());
        }
        let reader = expected
            .document_reader()
            .map(|(alias, pin)| (alias.clone(), pin.clone()));
        Ok(Recovered {
            unit,
            position,
            restored,
            media: source.media().to_owned(),
            reader,
            unchecked,
        })
    }

    /// Reopen a mapped export using its original fields and resolution.
    /// The replay requests inference again where the original export did.
    /// # Errors
    /// Refuse a missing witness, a substituted artifact or a different mapping
    /// result, and propagate every error of [`Engine::mapped`].
    pub fn recover_mapped(
        &self,
        product: &Product,
        resolution: &Resolution<'_>,
        fields: &[Field],
        target: &Endpoint,
    ) -> Result<Unit> {
        self.recover_with(product, |unit| {
            let carrier = Carrier::unit(unit, product.selection);
            self.mapped_view(&carrier, resolution, fields, target, product.policy)
        })
    }

    /// Read the archive of a recovery witness.
    fn witness_unit(&self, witness: &[u8]) -> Result<Unit> {
        self.read(Format::Unit(self.witness_file()?.alias().clone()), witness)
    }

    fn recover_with(
        &self,
        product: &Product,
        replay: impl FnOnce(&Unit) -> Result<Product>,
    ) -> Result<Unit> {
        let witness = product
            .witness
            .as_deref()
            .ok_or("missing recovery archive")?;
        let mut unit = self.witness_unit(witness)?;
        if let Some(source) = &product.document_source {
            let endpoint = self
                .endpoint(&source.alias.name)
                .map_err(|_missing| isotrip_format::Code::Capability)?;
            let (alias, plan) = self
                .source_plan(&endpoint.format, isotrip_format::Direction::Read)?
                .ok_or(isotrip_format::Code::Bind)?;
            if alias != &source.alias || plan.pin() != &source.pin {
                return Err(isotrip_format::Code::Bind.into());
            }
            self.matching_source(&unit, &endpoint.format)?
                .ok_or(isotrip_format::Code::Evidence)?;
            unit = unit.with_document_source(Arc::clone(source))?;
        }
        for step in &product.admission {
            self.same_definitions(step)?;
        }
        let expected = replay(&unit)?;
        if expected.primary != product.primary
            || expected.witness != product.witness
            || !product.ledger.steps.starts_with(&product.admission)
            || product.ledger.steps.get(product.admission.len()..)
                != Some(expected.ledger.steps.as_slice())
        {
            return Err("archive, primary or conversion evidence mismatch".into());
        }
        Ok(unit)
    }
}

fn check_size(bytes: &[u8], limit: usize) -> Result<()> {
    if bytes.len() > limit {
        return Err(isotrip_format::Code::Limit.into());
    }
    Ok(())
}

/// Whether the step has projected a loss.
fn lossy(step: &Step) -> bool {
    step.projected.as_ref().is_some_and(|p| !p.is_empty())
}

/// Whether a product carries a witness: always under [`Preset::Archive`], and
/// under [`Preset::Sidecar`] when its step has projected a loss. A native RDF
/// target asks this before its text exists, so it reads the prediction. The
/// only loss of such a target is an omitted asset, which the observation
/// counts as the prediction does, so the later decision of the witness from
/// the observation agrees with it.
fn witnessed(preset: Preset, step: &Step) -> bool {
    preset == Preset::Archive || (preset == Preset::Sidecar && lossy(step))
}

#[cfg(test)]
mod tests;
