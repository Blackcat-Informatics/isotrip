// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Conversion through shared RDF 1.2 datasets and checked isotrip units.
mod carrier;
mod documents;
mod fields;
mod limits;
mod plan;
mod rdf_report;
mod records;
mod report;

pub use carrier::Carrier;
pub use fields::{
    Binding, Field, Inference, InferenceError, InferenceLimits, Resolution, Semantics, correspond,
};
pub use isotrip_ledger as loss;
use isotrip_model::{Asset, units_equal};
pub use isotrip_model::{Cancellation, Stop, Unit};
use isotrip_rdf::{Adapter, Source};
pub use isotrip_rdf::{Exclusion, View};
pub use isotrip_value as value;
use isotrip_wire::{Mode, PriorStore, Reader, write_unit};
pub use limits::portable_limits;
pub use plan::{Encoding, Endpoint, Format, Preset};
use purrdf_core::{FallibleDatasetView, RdfDataset};
pub use report::{Carried, Count, Ledger, Refusal, Step};
use std::sync::Arc;

/// A failed admission, unsupported correspondence or verification error.
pub type Error = Box<dyn std::error::Error + Send + Sync>;
type Result<T> = std::result::Result<T, Error>;

/// A checked primary and the evidence for the complete path.
#[derive(Debug)]
pub struct Product {
    /// Target bytes, including requested encodings.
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
    policy: Preset,
    selection: View,
}

/// A physical cell whose readable projection can lose type information.
#[derive(Debug)]
pub enum ParquetCell {
    /// A scalar in its checked lexical representation.
    Scalar(String),
    /// An absent cell.
    Null,
    /// A list rendered for display.
    List(String),
}

/// A checked columnar adapter. The first row contains the column names.
pub type ParquetReader =
    fn(&[u8], &Cancellation) -> std::result::Result<Vec<Vec<ParquetCell>>, Error>;

/// Portable conversions use a shared cancellation signal.
#[derive(Debug)]
pub struct Engine<'a> {
    /// Cancellation is sticky across stages.
    pub stop: &'a Cancellation,
    parquet: Option<ParquetReader>,
}

impl<'a> Engine<'a> {
    /// Use the portable document codecs and no physical columnar reader.
    #[must_use]
    pub const fn new(stop: &'a Cancellation) -> Self {
        Self {
            stop,
            parquet: None,
        }
    }

    /// Supply a trusted physical reader. It must verify the input and return
    /// the column names followed by rectangular rows in source order.
    #[must_use]
    pub const fn with_parquet_reader(mut self, reader: ParquetReader) -> Self {
        self.parquet = Some(reader);
        self
    }

    fn adapter(&self) -> Adapter<'_> {
        Adapter {
            limits: portable_limits().1,
            stop: self.stop,
        }
    }

    /// Adopt the caller's frozen dataset as the explicit view.
    /// # Errors
    /// Reject invalid RDF and exhausted resource limits.
    pub fn dataset(&self, data: Arc<RdfDataset>) -> Result<Unit> {
        Ok(Unit::attach(
            data,
            vec![],
            portable_limits().2.unit,
            self.stop,
        )?)
    }

    /// Read a decoded document or a self-contained archive.
    /// # Errors
    /// Reject malformed, unsupported or oversized input.
    pub fn read(&self, format: Format, bytes: &[u8]) -> Result<Unit> {
        self.stop.check()?;
        check_size(bytes)?;
        let limits = portable_limits().2;
        match format {
            Format::Parquet => self.parquet_records(
                bytes,
                &self.parquet_rows(bytes, None)?,
                purrdf_core::RdfDatasetBuilder::new().freeze()?,
            ),
            Format::Itp => Ok(Reader {
                mode: Mode::from_header(bytes).ok_or("invalid isotrip header")?,
                expected: None,
                store: &PriorStore::new(),
                predicate: false,
                limits,
            }
            .open(bytes, self.stop)?
            .unit),
            Format::Rdf(syntax) => self.dataset(self.adapter().read(Source {
                syntax,
                bytes,
                base: None,
            })?),
            Format::Bytes => Err("raw bytes require a byte target".into()),
            _ => self.cover(format, bytes.to_vec()),
        }
    }

    /// Attach an admitted record or document source as the unit's only asset.
    /// A document also supplies the unit's verified dataset.
    fn cover(&self, format: Format, source: Vec<u8>) -> Result<Unit> {
        let (profile, data) = if format == Format::Csv {
            (2, purrdf_core::RdfDatasetBuilder::new().freeze()?)
        } else {
            (0, self.document(format, &source)?)
        };
        let asset = Asset {
            profile,
            media: format.media().to_owned(),
            source,
        };
        Ok(Unit::attach(
            data,
            vec![asset],
            portable_limits().2.unit,
            self.stop,
        )?)
    }

    /// Select the expanded RDF dataset and account for omitted source covers.
    /// A dataset holds no asset, so the ledger states one occurrence of
    /// `source-cover-omitted` for each asset of the unit.
    #[must_use]
    pub fn expanded(unit: &Unit) -> (Arc<RdfDataset>, loss::LossLedger) {
        let mut step = Step::new("unit", "rdf-1.2-dataset", Preset::Useful);
        step.permit(&[report::ASSET]);
        step.observe(report::omitted(unit.assets().len()));
        (
            Arc::clone(unit.expanded()),
            step.realized.map_or_default(Arc::unwrap_or_clone),
        )
    }

    /// Encode the entire unit with a checked archive round trip.
    /// # Errors
    /// Reject invalid units, cancellation and resource exhaustion.
    pub fn archive(&self, unit: &Unit) -> Result<Vec<u8>> {
        Ok(write_unit(
            unit,
            Mode::Archive,
            portable_limits().2,
            self.stop,
        )?)
    }

    /// Convert a decoded intermediate, applying encodings from inside out.
    /// The unit is the carrier of its expanded view: this is
    /// [`Engine::export_view`] over [`Carrier::unit`].
    /// # Errors
    /// Refuse unauthorized losses, unrepresentable values or a failed forward check.
    pub fn export(&self, unit: &Unit, target: &Endpoint, preset: Preset) -> Result<Product> {
        self.export_view(&Carrier::unit(unit, View::Expanded), target, preset)
    }

    /// Convert the selected dataset of a carrier, applying encodings from inside
    /// out. A native RDF target writes the unit the carrier already holds, or
    /// else reads the view directly. Every other target, the validation of
    /// declared assets and a witness that the preset requests freeze the view
    /// once, under the portable limits. From then on no target of the same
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
    /// reproduce the selection. A mismatch of an archive or of a Parquet cover
    /// with the unit, a failed view and a cancellation are plain errors.
    pub fn export_view<V: FallibleDatasetView>(
        &self,
        carrier: &Carrier<'_, V>,
        target: &Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        let mut step = Step::new("unit", target.format.name(), preset);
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
        if matches!(target.format, Format::Rdf(_)) {
            // A native RDF target may omit assets and nothing else: the writer
            // refuses any other drop and verifies the reopened dataset.
            step.permit(&[report::ASSET]);
        }
        let mut exclusions = Vec::new();
        let primary = match target.format {
            Format::Itp => self.archive(self.freeze(carrier)?)?,
            Format::Parquet => self.parquet_cover(self.freeze(carrier)?)?,
            Format::Rdf(syntax) => {
                if !carrier.assets.is_empty() {
                    step.assets(carrier.assets.len());
                }
                // The witness archives the explicit dataset of the unit, and the
                // text names each blank node by its key in that Archive under
                // either selection, so a witnessed text is written from the unit.
                if witnessed(preset, step) {
                    self.freeze(carrier)?;
                }
                let adapter = self.adapter();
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
            Format::Bytes => return Err("select a document format for a unit".into()),
            format => {
                self.document_cover(self.freeze(carrier)?, carrier.selection, format, step)?
            }
        };
        match target.format {
            Format::Rdf(syntax) => {
                // Without assets nothing can be omitted. Otherwise read the
                // target back and count the assets it carries.
                let reopened = if carrier.assets.is_empty() {
                    0
                } else {
                    self.read(Format::Rdf(syntax), &primary)?.assets().len()
                };
                step.observe(report::omitted(
                    carrier.assets.len().saturating_sub(reopened),
                ));
            }
            // The archive writer and the Parquet cover reopened the target and
            // compared it with the unit.
            Format::Itp | Format::Parquet => step.exact(),
            _ => {}
        }
        let mut product = self.publish(carrier, target, preset, step.clone(), primary)?;
        product.exclusions = exclusions;
        Ok(product)
    }

    fn parquet_cover(&self, unit: &Unit) -> Result<Vec<u8>> {
        let [original, _] = unit.assets() else {
            return Err("missing Parquet source cover".into());
        };
        if original.media != Format::Parquet.media()
            || !units_equal(
                unit,
                &self.read(Format::Parquet, &original.source)?,
                portable_limits().2.comparison,
                self.stop,
            )?
        {
            return Err("Parquet source cover does not reproduce the unit".into());
        }
        Ok(original.source.clone())
    }

    fn document_cover(
        &self,
        unit: &Unit,
        selection: View,
        format: Format,
        step: &mut Step,
    ) -> Result<Vec<u8>> {
        if let [asset] = unit.assets()
            && asset.media == format.media()
            && units_equal(
                unit,
                &self.read(format, &asset.source)?,
                portable_limits().2.comparison,
                self.stop,
            )?
        {
            step.exact();
            Ok(asset.source.clone())
        } else if matches!(format, Format::Csv | Format::Json) {
            self.project(unit, selection, format, step)
        } else {
            Err("document requires its matching verified source cover".into())
        }
    }

    fn publish<V: FallibleDatasetView>(
        &self,
        carrier: &Carrier<'_, V>,
        target: &Endpoint,
        preset: Preset,
        mut step: Step,
        primary: Vec<u8>,
    ) -> Result<Product> {
        let mut ledger = Ledger::default();
        check_size(&primary)?;
        ledger.check(&step)?;
        let witness = if preset == Preset::Archive || (preset == Preset::Sidecar && step.lossy()) {
            Some(self.archive(self.freeze(carrier)?)?)
        } else {
            None
        };
        // The archive writer reopened the witness and compared it with the
        // unit, so every observed occurrence is recoverable from it.
        step.recover(witness.is_some());
        step.seal(&primary, witness.as_deref());
        ledger.steps.push(step);
        let primary = target.encode(primary, &mut ledger, self.stop)?;
        Ok(Product {
            primary,
            witness,
            ledger,
            exclusions: Vec::new(),
            dependencies: carrier.dependencies.to_vec(),
            admission: Vec::new(),
            policy: preset,
            selection: carrier.selection,
        })
    }

    /// Convert a byte stream, decoding the outermost layer first. This is
    /// [`Engine::convert_after`] with no earlier steps.
    /// # Errors
    /// Propagate decoding, admission, projection and verification failures.
    /// A loss that the contract, the prediction or the preset does not cover,
    /// and an exactness claim that the evidence contradicts, return a
    /// [`Refusal`] with the evidence gathered so far and no product.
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
        let bytes = source.decode(bytes, &mut ledger, self.stop)?;
        if source.format == Format::Bytes && target.format == Format::Bytes {
            let bytes = bytes.into_owned();
            let witness = if preset == Preset::Archive {
                let asset = Asset {
                    profile: 0,
                    media: "application/octet-stream".into(),
                    source: bytes.clone(),
                };
                let unit = Unit::attach(
                    purrdf_core::RdfDatasetBuilder::new().freeze()?,
                    vec![asset],
                    portable_limits().2.unit,
                    self.stop,
                )?;
                Some(self.archive(&unit)?)
            } else {
                None
            };
            let admission = ledger.steps.clone();
            let mut step = Step::new("bytes", "bytes", preset);
            step.exact();
            ledger.check(&step)?;
            step.seal(&bytes, witness.as_deref());
            ledger.steps.push(step);
            return Ok(Product {
                primary: target.encode(bytes, &mut ledger, self.stop)?,
                witness,
                ledger,
                exclusions: Vec::new(),
                dependencies: Vec::new(),
                admission,
                policy: preset,
                selection: View::Expanded,
            });
        }
        let unit = self.read(source.format, &bytes)?;
        let name = source.format.name();
        match source.format {
            // The dataset that RDF text or an archive yields is not compared
            // with the input, so the step states no observation.
            Format::Rdf(_) | Format::Itp => ledger.unobserved(name, "unit", &bytes),
            // A document is exact when the unit carries it as an asset.
            _ => {
                let carried = unit.assets().iter().any(|asset| *asset.source == *bytes);
                ledger.exact(name, "unit", &bytes, carried)?;
            }
        }
        let mut result = self.export(&unit, target, preset).map_err(|error| {
            match error.downcast::<Refusal>() {
                Ok(refusal) => (*refusal).after(&ledger).into(),
                Err(error) => error,
            }
        })?;
        result.admission = ledger.steps.clone();
        ledger.steps.append(&mut result.ledger.steps);
        result.ledger = ledger;
        Ok(result)
    }

    /// Verify the primary and witness against their recorded hashes and replay the projection.
    /// # Errors
    /// Refuse absent or mismatched evidence and invalid archives.
    pub fn recover(&self, product: &Product, target: &Endpoint) -> Result<Unit> {
        self.recover_with(product, |unit| {
            if target.format == Format::Bytes {
                let [asset] = unit.assets() else {
                    return Err("missing original bytes".into());
                };
                return self.convert(&Format::Bytes.into(), &asset.source, target, product.policy);
            }
            let carrier = Carrier::unit(unit, product.selection);
            self.export_view(&carrier, target, product.policy)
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

    fn recover_with(
        &self,
        product: &Product,
        replay: impl FnOnce(&Unit) -> Result<Product>,
    ) -> Result<Unit> {
        let witness = product
            .witness
            .as_deref()
            .ok_or("missing recovery archive")?;
        let unit = self.read(Format::Itp, witness)?;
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

fn check_size(bytes: &[u8]) -> Result<()> {
    if bytes.len() > portable_limits().0.bytes {
        return Err("portable byte limit exceeded".into());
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
