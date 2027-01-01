// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Execute a checked structural mapping and compare the primary before recovery.

use super::operation::Budget;
use super::{
    Cancellation, Cell, Code, Columns, Field, Kind, Meter, Quantity, Result, Row, Table, decode,
    emit, validate,
};
use isotrip_format::{
    Digest, Evidence, ExchangePlan, MappingSpec, Residual, Selection, bounded, unpack_with,
};
use thin_rust_sha2::Sha256;

/// Evidence accompanies the primary even when no residual is needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    /// Complete native output.
    pub primary: Vec<u8>,
    /// Ordinal residual with only the omitted cells.
    pub witness: Option<Vec<u8>>,
    /// Canonical structural evidence.
    pub report: Vec<u8>,
}

fn bind(mapping: &MappingSpec, fields: &[Field], meter: &mut Meter<'_>) -> Result<Selection> {
    meter.columns(fields.len())?;
    meter.charge(Quantity::Work, fields.len())?;
    mapping.select(fields, meter.plan).map_err(|code| {
        if code == Code::Excluded {
            meter.excluded("selected column excluded by target")
        } else {
            code.into()
        }
    })
}

fn copy_cells(
    fields: &[Field],
    row: &[Cell],
    indices: &[usize],
    meter: &mut Meter<'_>,
) -> Result<Row> {
    meter.charge(Quantity::Work, indices.len())?;
    let mut cells = Vec::with_capacity(indices.len());
    for &index in indices {
        let cell = row.get(index).ok_or(Code::Type)?;
        match cell {
            Cell::Text(text) => {
                if let Some(Kind::Tree(expression)) = fields.get(index).map(|field| &field.kind) {
                    meter.tree(text, expression)?;
                }
                meter.string(text.len())?;
            }
            Cell::List(items) => {
                meter.cells(items.len())?;
                for item in items.iter().flatten() {
                    meter.string(item.len())?;
                }
            }
            _ => (),
        }
        cells.push(cell.clone());
    }
    Ok(cells)
}

fn project(
    bound: &Selection,
    fields: &[Field],
    rows: &[Row],
    meter: &mut Meter<'_>,
) -> Result<Table> {
    meter.rows(rows.len(), bound.selected.len())?;
    let mut selected = Vec::with_capacity(rows.len());
    for row in rows {
        selected.push(copy_cells(fields, row, &bound.selected, meter)?);
    }
    Ok(selected)
}

fn residual(
    bound: &Selection,
    fields: &[Field],
    rows: &[Row],
    meter: &mut Meter<'_>,
) -> Result<Option<Vec<u8>>> {
    if bound.omitted.is_empty() {
        return Ok(None);
    }
    meter.rows(rows.len(), bound.omitted.len())?;
    let mut residual = Vec::with_capacity(rows.len());
    for (ordinal, row) in rows.iter().enumerate() {
        residual.push(Residual {
            ordinal: ordinal as u64,
            cells: copy_cells(fields, row, &bound.omitted, meter)?,
        });
    }
    let data = bounded(&residual, meter.left[Quantity::Product])?;
    meter.charge(Quantity::Product, data.len())?;
    Ok(Some(data))
}

fn restore(
    bound: &Selection,
    primary: Table,
    witness: Option<&[u8]>,
    meter: &mut Meter<'_>,
) -> Result<Table> {
    let mut residual = match (bound.omitted.is_empty(), witness) {
        (true, None) => Vec::new(),
        (false, Some(bytes)) => {
            meter.input(bytes.len())?;
            let entries: Vec<Residual> = unpack_with(bytes, &mut meter.left, meter.stop)?;
            if entries.len() != primary.len() {
                return Err(Code::Evidence.into());
            }
            entries
        }
        _ => return Err(Code::Evidence.into()),
    }
    .into_iter();
    let width = bound.selected.len() + bound.omitted.len();
    meter.rows(primary.len(), width)?;
    let mut rows = Vec::with_capacity(primary.len());
    for (ordinal, values) in primary.into_iter().enumerate() {
        meter.charge(Quantity::Work, width)?;
        let mut row = vec![Cell::Null; width];
        for (&i, cell) in bound.selected.iter().zip(values) {
            row[i] = cell;
        }
        if let Some(entry) = residual.next() {
            if entry.ordinal != ordinal as u64 || entry.cells.len() != bound.omitted.len() {
                return Err(Code::Evidence.into());
            }
            for (&i, cell) in bound.omitted.iter().zip(entry.cells) {
                row[i] = cell;
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

fn omissions(bound: &Selection, schema: &[Field]) -> Vec<String> {
    bound
        .omitted
        .iter()
        .map(|&i| schema[i].name.clone())
        .collect()
}

/// Apply a mapping, reopen the native product and exercise its inverse.
/// # Errors
/// Refuse unavailable operations, undeclared loss, corruption, interrupted work,
/// a changed value or insufficient allowance to verify and recover the result.
pub fn convert(plan: &ExchangePlan, source: &[u8], stop: &Cancellation) -> Result<Delivery> {
    let (mapping, pin, limits) = plan.mapping();
    let (input, output, reopen) = plan.directions();
    let mut meter = Meter::new(limits, stop, input)?;
    let (schema, rows) = decode(None, source, &mut meter)?;
    meter.use_plan(output)?;
    let bound = bind(mapping, &schema, &mut meter)?;
    let selected = project(&bound, &schema, &rows, &mut meter)?;
    let primary = emit(&bound.target, &selected, &mut meter)?;
    meter.use_plan(reopen)?;
    let (_, actual) = decode(Some(&bound.target), &primary, &mut meter)?;
    if actual != selected {
        return Err(Code::Evidence.into());
    }
    drop(selected);
    let witness = residual(&bound, &schema, &rows, &mut meter)?;
    let restored = restore(&bound, actual, witness.as_deref(), &mut meter)?;
    if rows != restored {
        return Err(Code::Evidence.into());
    }
    drop(restored);
    // Replay validates the entire inverse, including cells absent from the
    // primary. Admit that work and the source-free reply before committing.
    meter.use_plan(input)?;
    validate(Columns::Profile(&schema), &rows, &mut meter)?;
    let encoded = bounded(
        &rows,
        meter.left[Quantity::Scratch].min(limits[Quantity::Product]),
    )?;
    let row_bytes = encoded.len();
    let cells = Sha256::digest(&encoded);
    drop(encoded);
    bounded(&schema, limits[Quantity::Product] - row_bytes)?;
    let omitted = omissions(&bound, &schema);
    let report = Evidence {
        mapping: pin.clone(),
        input: Sha256::digest(source),
        schema,
        count: rows.len() as u64,
        omitted,
        cells,
        primary: Sha256::digest(&primary),
        witness: witness.as_deref().map(Sha256::digest),
    }
    .publish(&mut meter.left, meter.stop)?;
    meter.charge(Quantity::Scratch, row_bytes)?;
    Ok(Delivery {
        primary,
        witness,
        report,
    })
}

fn returned(
    plan: &ExchangePlan,
    delivery: &Delivery,
    commitment: &Digest,
    stop: &Cancellation,
    source: Option<&[u8]>,
) -> Result<(Vec<Field>, Table)> {
    let (mapping, pin, limits) = plan.mapping();
    let (input, output, reopen) = plan.directions();
    let mut meter = Meter::new(limits, stop, input)?;
    // The comparison hashes all extents. Check the cumulative account first.
    let total = [
        source.map_or(0, <[u8]>::len),
        delivery.primary.len(),
        delivery.report.len(),
        delivery.witness.as_ref().map_or(0, Vec::len),
    ]
    .into_iter()
    .try_fold(0usize, usize::checked_add)
    .ok_or(Code::Limit)?;
    if total > limits[Quantity::Input].min(limits[Quantity::Decoded]) {
        return Err(Code::Limit.into());
    }
    meter.input(delivery.report.len())?;
    if Sha256::digest(&delivery.report) != *commitment {
        return Err(Code::Evidence.into());
    }
    let report: Evidence = unpack_with(&delivery.report, &mut meter.left, meter.stop)?;
    if report.mapping != *pin || report.primary != Sha256::digest(&delivery.primary) {
        return Err(Code::Evidence.into());
    }
    let expected = if let Some(bytes) = source {
        if report.input != Sha256::digest(bytes) {
            return Err(Code::Evidence.into());
        }
        let (fields, rows) = decode(None, bytes, &mut meter)?;
        if fields != report.schema {
            return Err(Code::Evidence.into());
        }
        Some(rows)
    } else {
        None
    };
    meter.admit(&report.schema)?;
    meter.use_plan(output)?;
    let bound = bind(mapping, &report.schema, &mut meter)?;
    if report.omitted != omissions(&bound, &report.schema) {
        return Err(Code::Evidence.into());
    }
    meter.use_plan(reopen)?;
    let (_, values) = decode(Some(&bound.target), &delivery.primary, &mut meter)?;
    if values.len() as u64 != report.count {
        return Err(Code::Evidence.into());
    }
    if let Some(rows) = &expected
        && project(&bound, &report.schema, rows, &mut meter)? != values
    {
        return Err(Code::Evidence.into());
    }
    if report.witness != delivery.witness.as_deref().map(Sha256::digest) {
        return Err(Code::Evidence.into());
    }
    let rows = restore(&bound, values, delivery.witness.as_deref(), &mut meter)?;
    meter.use_plan(input)?;
    validate(Columns::Profile(&report.schema), &rows, &mut meter)?;
    if Sha256::digest(&bounded(&rows, meter.left[Quantity::Scratch])?) != report.cells
        || expected.is_some_and(|original| original != rows)
    {
        return Err(Code::Evidence.into());
    }
    stop.check()?;
    Ok((report.schema, rows))
}

/// Compare a delivery with the original input and an independent report commitment.
/// # Errors
/// Refuse every mismatch, unavailable direction, budget overrun and cancellation.
pub fn verify(
    plan: &ExchangePlan,
    source: &[u8],
    delivery: &Delivery,
    commitment: &Digest,
    stop: &Cancellation,
) -> Result<()> {
    returned(plan, delivery, commitment, stop, Some(source)).map(drop)
}

/// Recover structural rows from a committed delivery without the source file.
/// # Errors
/// Refuse invalid evidence, an inconsistent inverse or interrupted work.
pub fn recover(
    plan: &ExchangePlan,
    delivery: &Delivery,
    commitment: &Digest,
    stop: &Cancellation,
) -> Result<(Vec<Field>, Table)> {
    returned(plan, delivery, commitment, stop, None)
}
