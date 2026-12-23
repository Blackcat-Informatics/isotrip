// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The climate contract operates on logical JSON evidence under one fixed root.

use super::logical::{instant, tree};
use super::{
    Cancellation, Error, Profile, Projection, Result, Sha256, Source, Value, encode, ensure, json,
    parse,
};
use isotrip_profile::{Cell, Row};
use std::collections::BTreeSet;

// The mapping is defined against this exact revision of the Parquet profile.
const ROOT_SHA256: &str = "94dbad2757ee9ef715b8365f43ef87ebb07559ed6e16da4bc846312b880efaeb";
const START: usize = 2;
const TEMPERATURE: usize = 4;
const FORMAT: &str = "climate-context-1";

pub(super) fn validate(
    profile: &Profile,
    facts: &BTreeSet<String>,
    rule: Option<&str>,
    recover: &str,
    forward: &[String],
) -> Result<bool> {
    if profile
        .closure()
        .last()
        .is_none_or(|d| super::hex::encode(&d.pin.digest) != ROOT_SHA256)
    {
        return Err(Error::Bind);
    }
    let known = |s: &String| {
        profile.fields().iter().any(|f| &f.name == s)
            || facts.contains(s)
            || rule == Some(s.as_str())
    };
    if recover != "climate-rows-1"
        || !forward.iter().all(known)
        || !["start", "temperature"]
            .iter()
            .all(|k| forward.iter().any(|s| s == k))
    {
        return Err(Error::Schema);
    }
    Ok(forward.len() == 2)
}

pub(super) fn residual(view: &Projection, stop: &Cancellation) -> Result<Vec<u8>> {
    let mut items = Vec::new();
    for (r, row) in view.rows().iter().enumerate() {
        stop.check()?;
        let cells = row
            .iter()
            .enumerate()
            .filter(|(i, _)| !matches!(*i, START | TEMPERATURE))
            .map(|(_, cell)| tree(cell))
            .collect::<Result<Vec<_>>>()?;
        items.push((r.to_string(), cells));
    }
    encode(&(FORMAT, items))
}

fn columns(row: &Row) -> Result<(String, String)> {
    let (Some(Cell::Utc(ms)), Some(Cell::Scaled(coefficient))) =
        (row.get(START), row.get(TEMPERATURE))
    else {
        return Err(Error::Evidence);
    };
    Ok((
        instant(*ms)?,
        format!("{}.{:03}", coefficient / 1000, coefficient % 1000),
    ))
}

pub(super) fn flat(view: &Projection, stop: &Cancellation) -> Result<Vec<u8>> {
    let mut csv = Vec::new();
    for row in view.rows() {
        stop.check()?;
        let (time, temp) = columns(row)?;
        let line = format!("{time},{temp}\n");
        if csv.len() > super::FILE.saturating_sub(line.len()) {
            return Err(Error::Limit);
        }
        csv.extend_from_slice(line.as_bytes());
    }
    Ok(csv)
}

fn read<'a>(csv: &'a [u8], stop: &Cancellation) -> Result<Vec<(&'a str, String)>> {
    let text = str::from_utf8(csv).map_err(|_bad| Error::Evidence)?;
    let mut values = Vec::new();
    for line in text.split_inclusive('\n') {
        stop.check()?;
        let (time, temperature) = line
            .strip_suffix('\n')
            .and_then(|s| s.split_once(','))
            .ok_or(Error::Evidence)?;
        let (whole, frac) = temperature.split_once('.').ok_or(Error::Evidence)?;
        ensure(
            time.len() == 20
                && whole.len() == 3
                && frac.len() == 3
                && whole
                    .bytes()
                    .chain(frac.bytes())
                    .all(|b| b.is_ascii_digit()),
        )?;
        values.push((time, format!("{whole}{frac}")));
    }
    Ok(values)
}

pub(super) fn check(primary: &[u8], view: &Projection, stop: &Cancellation) -> Result<()> {
    let columns = read(primary, stop)?;
    ensure(columns.len() == view.rows().len())?;
    for ((time, coefficient), row) in columns.iter().zip(view.rows()) {
        stop.check()?;
        ensure(
            matches!(row.get(START),Some(Cell::Utc(ms)) if instant(*ms)?==*time)
                && matches!(row.get(TEMPERATURE),Some(Cell::Scaled(n)) if &n.to_string()==coefficient),
        )?;
    }
    Ok(())
}

fn reassemble(primary: &[u8], witness: &[u8], stop: &Cancellation) -> Result<Vec<u8>> {
    let values = read(primary, stop)?;
    let (format, items): (String, Vec<(String, Vec<Value>)>) = parse(witness, stop)?;
    ensure(format == FORMAT && values.len() == items.len())?;
    let mut rows = Vec::new();
    for (r, ((ordinal, mut cells), (time, n))) in items.into_iter().zip(values).enumerate() {
        stop.check()?;
        ensure(ordinal == r.to_string() && cells.len() == 13)?;
        cells.insert(START, json!(time));
        cells.insert(TEMPERATURE, json!(n));
        rows.push(cells);
    }
    encode(&rows)
}

pub(super) fn recover(
    profile: &Profile,
    primary: &[u8],
    witness: &[u8],
    archive: bool,
    input: &[u8; 32],
    stop: &Cancellation,
) -> Result<(Vec<u8>, Projection)> {
    let bytes = if archive {
        ensure(Sha256::digest(witness) == *input)?;
        witness.to_vec()
    } else {
        reassemble(primary, witness, stop)?
    };
    let source = Source {
        bytes: &bytes,
        digest: Sha256::digest(&bytes),
        codec: profile.codec(),
    };
    let view = profile.open(source, stop)?.project_json(false)?;
    check(primary, &view, stop)?;
    Ok((bytes, view))
}
