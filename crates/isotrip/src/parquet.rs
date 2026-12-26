// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and foreign host conversion through the shared intermediate.
use crate::convert::{Cancellation, Codec, Engine, Error, Format, Physical, Profile, Typed, Unit};
use isotrip_profile::{Amounts, Row, Source};
use std::sync::Arc;

/// The physical functions of this host: both directions of both registered
/// columnar formats, with schema inference for Parquet reads.
const PHYSICAL: Physical = Physical::new()
    .reading(Codec::Parquet, read)
    .inferring(Codec::Parquet, infer_parquet)
    .writing(Codec::Parquet, write)
    .reading(Codec::ArrowIpc, read)
    .writing(Codec::ArrowIpc, write);

/// Build the document engine with every physical direction of this host.
/// Declare the physical bindings of a request with `Engine::with_binding`.
#[must_use]
pub const fn engine(stop: &Cancellation) -> Engine<'_> {
    Engine::new(stop).with_physical(PHYSICAL)
}

/// Build the document engine with every physical direction of this host under
/// a shared cancellation token, so that it also runs a plan of supplied
/// bindings. Declare the physical bindings of a request with
/// `Engine::with_binding`.
#[must_use]
pub fn shared_engine(stop: &Arc<Cancellation>) -> Engine<'_> {
    Engine::shared(stop).with_physical(PHYSICAL)
}

/// The engine selects a binding by the codec of the requested format, so the
/// binding names the codec of the file.
fn read(profile: &Profile, bytes: &[u8], stop: &Cancellation) -> Result<Typed, Error> {
    let source = Source::from_bytes(profile.codec(), bytes);
    let projection = isotrip_columnar::read(profile, source, false, stop)?;
    let fields = projection.fields().to_vec();
    let (rows, dataset) = projection.into_rows_and_dataset();
    Ok(Typed {
        fields,
        rows,
        dataset: Some(dataset),
    })
}

fn infer_parquet(bytes: &[u8], stop: &Cancellation) -> Result<Typed, Error> {
    let (fields, rows) = isotrip_columnar::read_parquet(bytes, Amounts::default(), stop)?;
    Ok(Typed {
        fields,
        rows,
        dataset: None,
    })
}

fn write(profile: &Profile, rows: &[Row], stop: &Cancellation) -> Result<Vec<u8>, Error> {
    Ok(isotrip_columnar::write(profile, rows, false, stop)?)
}

/// Build a unit containing the original Parquet file and a readable CSV asset.
/// A supplied profile is the declared binding: it fixes the schema and
/// contributes its verified semantic dataset.
/// # Errors
/// Reject a binding for another codec, unsupported physical types, failed
/// profile checks and resource limits.
pub fn parquet_unit(
    bytes: &[u8],
    profile: Option<&Profile>,
    stop: &Cancellation,
) -> Result<Unit, Error> {
    stop.check()?;
    let mut engine = engine(stop);
    if let Some(profile) = profile {
        if profile.codec() != Codec::Parquet {
            return Err("parquet_unit needs a Parquet binding".into());
        }
        engine = engine.with_binding(profile)?;
    }
    engine.read(Format::Parquet, bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::{Preset, loss::conversion as report, portable_limits};
    use std::sync::Arc;
    /// The independent `PyArrow` file uses uncompressed PLAIN V2 pages with no
    /// dictionary. Rows distinguish a null from empty text and retain list nulls.
    #[test]
    fn parquet_rechecks_the_cached_projection_before_export() -> Result<(), Error> {
        let stop = Cancellation::default();
        let engine = engine(&stop);
        let data = include_bytes!("../tests/list-v2.parquet");
        let unit = engine.read(Format::Parquet, data)?;
        let target = Format::Csv.into();
        let product = engine.export(&unit, &target, Preset::Sidecar)?;
        assert_eq!(
            product.primary,
            b"region,comment\r\nAB,\"a, b\"\r\n\"\",\"\"\r\n\"\",\"y, \"\r\n"
        );
        for (loss, count) in [(report::NULL, 1), (report::LIST, 3)] {
            assert_eq!(
                product.ledger.steps()[0]
                    .realized
                    .as_deref()
                    .ok_or("not observed")?
                    .entries()
                    .iter()
                    .filter(|entry| entry.code == loss.0)
                    .count(),
                count
            );
        }
        let restored = engine.recover(&product, &target)?;
        assert_eq!(
            engine
                .export(&restored, &Format::Parquet.into(), Preset::Strict)?
                .primary,
            data
        );
        let mut assets = unit.assets().to_vec();
        assets[1].source = b"region,comment\r\nAB,forged\r\n".to_vec();
        let forged = Unit::attach(
            Arc::clone(unit.explicit()),
            assets,
            portable_limits().2.unit,
            &stop,
        )?;
        let error = engine
            .export(&forged, &target, Preset::Useful)
            .expect_err("forged cached cells");
        assert!(error.to_string().contains("does not match"));
        Ok(())
    }
}
