// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and foreign host conversion through the shared intermediate.
use super::{Cancellation, Engine, Error, Step, Unit, check_size, report};
use isotrip_profile::{Amounts, Cell, Codec, Field, Profile, Source};
use purrdf_core::RdfDatasetBuilder;

fn records(fields: &[Field], rows: &[Vec<Cell>]) -> Result<Vec<Vec<String>>, Error> {
    let mut result = vec![fields.iter().map(|f| f.name.clone()).collect()];
    for row in rows {
        if row.len() != fields.len() {
            return Err("row width mismatch".into());
        }
        result.push(
            fields
                .iter()
                .zip(row)
                .map(|(f, c)| f.display_cell(c))
                .collect::<Result<_, _>>()?,
        );
    }
    Ok(result)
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
    check_size(bytes)?;
    let engine = Engine { stop };
    if let Some(profile) = profile {
        let projection = isotrip_columnar::read(
            profile,
            Source {
                codec: Codec::Parquet,
                bytes,
                digest: purrdf_hash::sha2::Sha256::digest(bytes),
            },
            false,
            stop,
        )?;
        engine.parquet_records(
            bytes,
            &records(projection.fields(), projection.rows())?,
            projection.dataset().clone(),
        )
    } else {
        let (fields, table) = isotrip_columnar::read_parquet(bytes, Amounts::default(), stop)?;
        engine.parquet_records(
            bytes,
            &records(&fields, &table)?,
            RdfDatasetBuilder::new().freeze()?,
        )
    }
}

/// Regenerate every displayed cell from the physical source before using a cached view.
pub(super) fn verify(
    source: &[u8],
    view: &[u8],
    step: &mut Step,
    cancel: &Cancellation,
) -> Result<Vec<Vec<String>>, Error> {
    let (fields, table) = isotrip_columnar::read_parquet(source, Amounts::default(), cancel)?;
    let rows = records(&fields, &table)?;
    if super::records::csv(&rows)? != view {
        return Err("Parquet record projection does not match the source file".into());
    }
    step.record(report::SCHEMA, "schema", 1);
    for (i, cell) in table.iter().flatten().enumerate() {
        cancel.check()?;
        match cell {
            Cell::Null => step.record(report::NULL, "cell", i + 1),
            Cell::List(_) => step.record(report::LIST, "cell", i + 1),
            _ => {}
        }
    }
    Ok(rows)
}
