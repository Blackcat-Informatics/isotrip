// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Conversion through shared RDF 1.2 datasets and checked isotrip units.
mod documents;
mod fields;
mod limits;
mod plan;
mod records;
mod report;

pub use fields::{
    Binding, Field, Inference, InferenceError, InferenceLimits, Resolution, Semantics, correspond,
};
pub use isotrip_ledger as loss;
use isotrip_model::{Asset, units_equal};
pub use isotrip_model::{Cancellation, Stop, Unit};
use isotrip_rdf::{Adapter, Source};
pub use isotrip_value as value;
use isotrip_wire::{Mode, PriorStore, Reader, write_unit};
pub use limits::portable_limits;
pub use plan::{Encoding, Endpoint, Format, Preset};
use purrdf_core::RdfDataset;
pub use report::{Ledger, Step};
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
    admission: Vec<Step>,
    policy: Preset,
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
    #[must_use]
    pub fn expanded(unit: &Unit) -> (Arc<RdfDataset>, loss::LossLedger) {
        let mut step = Step::new("unit", "rdf-1.2-dataset", Preset::Useful);
        step.assets(unit.assets().len());
        (
            Arc::clone(unit.expanded()),
            step.projected.map_or_default(Arc::unwrap_or_clone),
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
    /// # Errors
    /// Refuse unauthorized losses, unrepresentable values or a failed forward check.
    pub fn export(&self, unit: &Unit, target: &Endpoint, preset: Preset) -> Result<Product> {
        self.stop.check()?;
        let limits = portable_limits().2;
        Unit::validate(unit.explicit(), unit.assets(), limits.unit, self.stop)?;
        let mut step = Step::new("unit", target.format.name(), preset);
        let primary = match target.format {
            Format::Itp => self.archive(unit)?,
            Format::Parquet => {
                let [original, _] = unit.assets() else {
                    return Err("missing Parquet source cover".into());
                };
                if original.media != Format::Parquet.media()
                    || !units_equal(
                        unit,
                        &self.read(Format::Parquet, &original.source)?,
                        limits.comparison,
                        self.stop,
                    )?
                {
                    return Err("Parquet source cover does not reproduce the unit".into());
                }
                original.source.clone()
            }
            Format::Rdf(syntax) => {
                if !unit.assets().is_empty() {
                    step.assets(unit.assets().len());
                }
                self.adapter().write(unit.expanded(), syntax)?
            }
            Format::Bytes => return Err("select a document format for a unit".into()),
            format => {
                if let [asset] = unit.assets()
                    && asset.media == format.media()
                    && units_equal(
                        unit,
                        &self.read(format, &asset.source)?,
                        limits.comparison,
                        self.stop,
                    )?
                {
                    asset.source.clone()
                } else if matches!(format, Format::Csv | Format::Json) {
                    self.project(unit, format, &mut step)?
                } else {
                    return Err("document requires its matching verified source cover".into());
                }
            }
        };
        self.publish(unit, target, preset, step, primary)
    }

    fn publish(
        &self,
        unit: &Unit,
        target: &Endpoint,
        preset: Preset,
        mut step: Step,
        primary: Vec<u8>,
    ) -> Result<Product> {
        let mut ledger = Ledger::default();
        check_size(&primary)?;
        let lossy = step.projected.as_ref().is_some_and(|p| !p.is_empty());
        if preset == Preset::Strict && lossy {
            return Err("strict conversion would lose information".into());
        }
        let witness = if preset == Preset::Archive || (preset == Preset::Sidecar && lossy) {
            Some(self.archive(unit)?)
        } else {
            None
        };
        step.finish(&primary, witness.as_deref())?;
        ledger.steps.push(step);
        let primary = target.encode(primary, &mut ledger, self.stop)?;
        Ok(Product {
            primary,
            witness,
            ledger,
            admission: Vec::new(),
            policy: preset,
        })
    }

    /// Convert a byte stream, decoding the outermost layer first.
    /// # Errors
    /// Propagate decoding, admission, projection and verification failures.
    pub fn convert(
        &self,
        source: &Endpoint,
        bytes: &[u8],
        target: &Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        let mut ledger = Ledger::default();
        self.stop.check()?;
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
            step.finish(&bytes, witness.as_deref())?;
            ledger.steps.push(step);
            return Ok(Product {
                primary: target.encode(bytes, &mut ledger, self.stop)?,
                witness,
                ledger,
                admission,
                policy: preset,
            });
        }
        let unit = self.read(source.format, &bytes)?;
        ledger.exact(source.format.name(), "unit", &bytes)?;
        let mut result = self.export(&unit, target, preset)?;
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
            self.export(unit, target, product.policy)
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
            self.mapped(unit, resolution, fields, target, product.policy)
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

#[cfg(test)]
mod tests;
