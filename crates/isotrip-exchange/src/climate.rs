// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The climate contract operates on logical JSON evidence under one fixed root.

use super::document::{items, string, tuple};
use super::logical::{array, instant, tree};
use super::{
    Cancellation, Digest, Error, FILE, Profile, Projection, Result, Sha256, Source, Value, bounded,
    ensure, parse,
};
use isotrip_profile::Cell;
use purrdf_lex::json;
use purrdf_lex::json_escape::{JsonEscapes, push_string};
use std::collections::BTreeSet;
use std::fmt::Write as _;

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
    let mut out = String::from("[");
    push_string(&mut out, FORMAT, JsonEscapes::ShortForms);
    out.push(',');
    array(&mut out, view.rows().iter().enumerate(), |out, (r, row)| {
        stop.check()?;
        let _ = write!(out, "[\"{r}\",");
        let omitted = row
            .iter()
            .enumerate()
            .filter(|(i, _)| !matches!(*i, START | TEMPERATURE));
        array(out, omitted.map(|(_, cell)| cell), tree)?;
        out.push(']');
        Ok(())
    })?;
    out.push(']');
    bounded(out, FILE)
}

pub(super) fn flat(view: &Projection, stop: &Cancellation) -> Result<Vec<u8>> {
    let mut csv = String::new();
    for row in view.rows() {
        stop.check()?;
        let (Some(Cell::Utc(ms)), Some(Cell::Scaled(coefficient))) =
            (row.get(START), row.get(TEMPERATURE))
        else {
            return Err(Error::Evidence);
        };
        let time = instant(*ms)?;
        let _ = writeln!(
            csv,
            "{time},{}.{:03}",
            coefficient / 1000,
            coefficient % 1000
        );
        if csv.len() > FILE {
            return Err(Error::Limit);
        }
    }
    Ok(csv.into_bytes())
}

/// Each line of the primary: its instant, and the whole and fractional digits
/// of its temperature.
fn read<'a>(csv: &'a [u8], stop: &Cancellation) -> Result<Vec<[&'a str; 3]>> {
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
        values.push([time, whole, frac]);
    }
    Ok(values)
}

/// Require each primary line to hold the instant and the coefficient, as
/// written, of its row.
fn agree(lines: &[[&str; 3]], view: &Projection, stop: &Cancellation) -> Result<()> {
    ensure(lines.len() == view.rows().len())?;
    let mut coefficient = String::new();
    for (&[time, whole, frac], row) in lines.iter().zip(view.rows()) {
        stop.check()?;
        let start = matches!(row.get(START), Some(Cell::Utc(ms)) if instant(*ms)? == time);
        let temperature = match row.get(TEMPERATURE) {
            Some(Cell::Scaled(n)) => {
                coefficient.clear();
                let _ = write!(coefficient, "{n}");
                coefficient.strip_prefix(whole) == Some(frac)
            }
            _ => false,
        };
        ensure(start && temperature)?;
    }
    Ok(())
}

pub(super) fn check(primary: &[u8], view: &Projection, stop: &Cancellation) -> Result<()> {
    agree(&read(primary, stop)?, view, stop)
}

/// Ordinals and the cells they omit from the primary.
type Residual = Vec<(String, Vec<Value>)>;

/// The `[format, [[ordinal, cells], ...]]` residual witness.
fn context(value: Value) -> Option<(String, Residual)> {
    let [format, rows] = tuple(value)?;
    let rows = items(rows, |row| {
        let [ordinal, cells] = tuple(row)?;
        Some((string(ordinal)?, items(cells, Some)?))
    })?;
    Some((string(format)?, rows))
}

/// The source rows: each witnessed row with the instant and temperature of
/// its primary line back in place.
fn reassemble(lines: &[[&str; 3]], witness: &[u8], stop: &Cancellation) -> Result<Vec<u8>> {
    let (format, items) = context(parse(witness, stop)?).ok_or(Error::Schema)?;
    ensure(format == FORMAT && lines.len() == items.len())?;
    let rows = items.into_iter().zip(lines).enumerate();
    let mut ordinal = String::new();
    let mut out = String::new();
    array(
        &mut out,
        rows,
        |out, (r, ((written, cells), &[time, whole, frac]))| {
            stop.check()?;
            ordinal.clear();
            let _ = write!(ordinal, "{r}");
            ensure(written == ordinal && cells.len() == 13)?;
            // The instant before cell START shifts the later cells by one, so the
            // temperature goes before cell TEMPERATURE - 1.
            array(out, cells.into_iter().enumerate(), |out, (i, mut cell)| {
                if i == START {
                    push_string(out, time, JsonEscapes::ShortForms);
                    out.push(',');
                }
                if i == TEMPERATURE - 1 {
                    let _ = write!(out, "\"{whole}{frac}\",");
                }
                cell.sort_keys();
                json::write_into(out, &cell, json::Format::COMPACT);
                Ok(())
            })
        },
    )?;
    bounded(out, FILE)
}

/// The source and its projection, from an archived witness that must match
/// `input` or from the residual witness the primary completes. `sealed` is
/// the SHA-256 of `witness`.
pub(super) fn recover(
    profile: &Profile,
    primary: &[u8],
    witness: &[u8],
    sealed: &Digest,
    archive: bool,
    input: &Digest,
    stop: &Cancellation,
) -> Result<(Vec<u8>, Projection)> {
    let (bytes, digest, lines) = if archive {
        ensure(sealed == input)?;
        (witness.to_vec(), *input, None)
    } else {
        let lines = read(primary, stop)?;
        let bytes = reassemble(&lines, witness, stop)?;
        let digest = Sha256::digest(&bytes);
        (bytes, digest, Some(lines))
    };
    let source = Source {
        bytes: &bytes,
        digest,
        codec: profile.codec(),
    };
    let view = profile.open(source, stop)?.project_json(false)?;
    match lines {
        Some(lines) => agree(&lines, &view, stop)?,
        None => check(primary, &view, stop)?,
    }
    Ok((bytes, view))
}
