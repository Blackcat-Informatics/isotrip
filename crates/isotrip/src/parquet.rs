// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and foreign host conversion through the shared intermediate.
use crate::convert::{Cancellation, Engine, Error, Format, ParquetCell, Unit, portable_limits};
use isotrip_profile::{Amounts, Cell, Codec, Profile, Source};

/// Build the document engine with physical Parquet support.
#[must_use]
pub const fn engine(stop: &Cancellation) -> Engine<'_> {
    Engine::new(stop).with_parquet_reader(read)
}

fn read(bytes: &[u8], stop: &Cancellation) -> Result<Vec<Vec<ParquetCell>>, Error> {
    let (fields, table) = isotrip_columnar::read_parquet(bytes, Amounts::default(), stop)?;
    let mut rows = Vec::with_capacity(table.len() + 1);
    // Keep the fields for display, then move their names into the header.
    rows.push(Vec::new());
    for row in table {
        stop.check()?;
        if row.len() != fields.len() {
            return Err("Parquet row width mismatch".into());
        }
        let mut values = Vec::with_capacity(fields.len());
        for (field, cell) in fields.iter().zip(row) {
            let value = field.display_cell(&cell)?;
            values.push(match cell {
                Cell::Null => ParquetCell::Null,
                Cell::List(_) => ParquetCell::List(value),
                _ => ParquetCell::Scalar(value),
            });
        }
        rows.push(values);
    }
    rows[0] = fields
        .into_iter()
        .map(|f| ParquetCell::Scalar(f.name))
        .collect();
    Ok(rows)
}

/// Build a unit containing the original Parquet file and a readable CSV asset.
/// A supplied profile also contributes its verified semantic dataset.
/// # Errors
/// Reject unsupported physical types, failed profile checks and resource limits.
pub fn parquet_unit(
    bytes: &[u8],
    profile: Option<&Profile>,
    stop: &Cancellation,
) -> Result<Unit, Error> {
    stop.check()?;
    if bytes.len() > portable_limits().0.bytes {
        return Err("portable byte limit exceeded".into());
    }
    let engine = engine(stop);
    if let Some(profile) = profile {
        let projection = isotrip_columnar::read(
            profile,
            Source::from_bytes(Codec::Parquet, bytes),
            false,
            stop,
        )?;
        let fields = projection.fields();
        let mut rows = Vec::with_capacity(projection.rows().len() + 1);
        rows.push(fields.iter().map(|f| f.name.clone()).collect());
        for row in projection.rows() {
            if row.len() != fields.len() {
                return Err("Parquet row width mismatch".into());
            }
            rows.push(
                fields
                    .iter()
                    .zip(row)
                    .map(|(f, c)| f.display_cell(c))
                    .collect::<Result<_, _>>()?,
            );
        }
        engine.parquet_records(bytes, &rows, projection.dataset().clone())
    } else {
        engine.read(Format::Parquet, bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::{Preset, loss::conversion as report};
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
