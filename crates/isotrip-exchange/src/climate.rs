// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Logical row evidence under a receiver-selected language 1 profile.
use super::contract::Mapping;
use super::logical::{Rows, Written};
use super::records::Residual;
use super::{Cancellation, Digest, Error, Profile, Projection, Result, Sha256, Source, ensure};
use isotrip_format::{Column, Kind, ProjectionSpec, Row, Table};
use isotrip_profile::Field;
use std::collections::BTreeSet;

struct Selection {
    positions: Vec<usize>,
    columns: Vec<Column>,
}

impl Selection {
    fn bind(spec: &ProjectionSpec, fields: &[Field]) -> Result<Self> {
        let mut positions = Vec::new();
        let mut columns = Vec::new();
        for selected in &spec.fields {
            let column = &selected.column;
            let i = fields
                .iter()
                .position(|f| {
                    f.name == column.name
                        && f.predicate == selected.predicate
                        && f.nullable == column.nullable
                        && match (&f.kind, &column.kind) {
                            (
                                Kind::Scaled { scale, low, high },
                                Kind::Scaled {
                                    scale: required,
                                    low: min,
                                    high: max,
                                },
                            ) => scale == required && low >= min && high <= max,
                            _ => f.kind == column.kind,
                        }
                })
                .ok_or(Error::Bind)?;
            positions.push(i);
            columns.push(column.clone());
        }
        Ok(Self { positions, columns })
    }

    fn select(&self, rows: &[Row], stop: &Cancellation) -> Result<Table> {
        rows.iter()
            .map(|row| {
                stop.check()?;
                self.positions
                    .iter()
                    .map(|&i| row.get(i).cloned().ok_or(Error::Evidence))
                    .collect()
            })
            .collect()
    }

    fn read(&self, map: &Mapping<'_>, primary: &[u8], stop: &Cancellation) -> Result<Table> {
        let host = map.host;
        let rows = host
            .tables
            .read(
                map.target_plan.reader(),
                &self.columns,
                primary,
                *map.from.limits(),
                stop,
            )
            .map_err(|code| Error::physical(&map.target_plan, code))?;
        let canonical = host
            .tables
            .write(
                &map.target_plan,
                &self.columns,
                &rows,
                *map.from.limits(),
                stop,
            )
            .map_err(|code| Error::physical(&map.target_plan, code))?;
        ensure(canonical == primary)?;
        Ok(rows)
    }
}

pub(super) fn validate(
    spec: &ProjectionSpec,
    profile: &Profile,
    facts: &BTreeSet<String>,
    rule: Option<&str>,
    recover: &str,
    forward: &[String],
) -> Result<bool> {
    Selection::bind(spec, profile.fields())?;
    if !profile.contributions().iter().any(|entry| {
        entry.member == "facts"
            && entry.value[0].is_null()
            && entry.value[1] == spec.property
            && entry.value[2] == spec.unit
    }) {
        return Err(Error::Bind);
    }
    let known = |s: &String| {
        profile.fields().iter().any(|f| &f.name == s)
            || facts.contains(s)
            || rule == Some(s.as_str())
    };
    if recover != spec.archive
        || !forward.iter().all(known)
        || !spec
            .fields
            .iter()
            .all(|selected| forward.contains(&selected.column.name))
    {
        return Err(Error::Schema);
    }
    Ok(forward.len() == spec.fields.len())
}

pub(super) fn residual(
    map: &Mapping<'_>,
    view: &Projection,
    stop: &Cancellation,
) -> Result<Vec<u8>> {
    let bound = Selection::bind(map.selection()?, view.fields())?;
    let rows = view.rows().iter().enumerate().map(|(r, row)| {
        stop.check()?;
        let omitted = row
            .iter()
            .enumerate()
            .filter(|(i, _)| !bound.positions.contains(i));
        let cells = omitted.map(|(i, cell)| Written::of(&view.fields()[i], cell, stop));
        Ok((r.to_string().into(), cells.collect::<Result<_>>()?))
    });
    let witness = Residual(
        map.selection()?.residual.as_str().into(),
        rows.collect::<Result<_>>()?,
    );
    Ok(map.records.residual.encode(&witness, stop)?)
}

pub(super) fn flat(map: &Mapping<'_>, view: &Projection, stop: &Cancellation) -> Result<Vec<u8>> {
    let bound = Selection::bind(map.selection()?, view.fields())?;
    let rows = bound.select(view.rows(), stop)?;
    map.host
        .tables
        .write(
            &map.target_plan,
            &bound.columns,
            &rows,
            *map.from.limits(),
            stop,
        )
        .map_err(|code| Error::physical(&map.target_plan, code))
}

pub(super) fn check(
    map: &Mapping<'_>,
    primary: &[u8],
    view: &Projection,
    stop: &Cancellation,
) -> Result<()> {
    let bound = Selection::bind(map.selection()?, view.fields())?;
    ensure(bound.read(map, primary, stop)? == bound.select(view.rows(), stop)?)
}

fn reassemble(
    map: &Mapping<'_>,
    bound: &Selection,
    lines: &[Row],
    witness: &[u8],
    stop: &Cancellation,
) -> Result<Vec<u8>> {
    map.host.documents.admit(witness, stop)?;
    let Residual(format, items) = map.records.residual.decode(witness, stop)?;
    ensure(format == map.selection()?.residual && lines.len() == items.len())?;
    let fields = map.from.fields();
    let rows = items.into_iter().zip(lines).enumerate();
    let rows = rows.map(|(r, ((written, cells), line))| {
        stop.check()?;
        ensure(written == r.to_string() && cells.len() + line.len() == fields.len())?;
        let mut omitted = cells.into_iter();
        fields
            .iter()
            .enumerate()
            .map(
                |(i, field)| match bound.positions.iter().position(|&p| p == i) {
                    Some(j) => Written::of(field, line.get(j).ok_or(Error::Evidence)?, stop),
                    None => omitted.next().ok_or(Error::Evidence),
                },
            )
            .collect()
    });
    let rows: Rows<'_> = rows.collect::<Result<_>>()?;
    Ok(map.records.rows.encode(&rows, stop)?)
}

pub(super) fn recover(
    map: &Mapping<'_>,
    primary: &[u8],
    witness: &[u8],
    sealed: &Digest,
    archive: bool,
    input: &Digest,
    stop: &Cancellation,
) -> Result<(Vec<u8>, Projection)> {
    let profile = &map.from;
    let bound = Selection::bind(map.selection()?, profile.fields())?;
    let lines = bound.read(map, primary, stop)?;
    let (bytes, digest) = if archive {
        ensure(sealed == input)?;
        (witness.to_vec(), *input)
    } else {
        let bytes = reassemble(map, &bound, &lines, witness, stop)?;
        let digest = Sha256::digest(&bytes);
        (bytes, digest)
    };
    let source = Source {
        bytes: &bytes,
        digest,
        codec: profile.codec(),
    };
    let view = profile.open(source, stop)?.project_json(false)?;
    ensure(lines == bound.select(view.rows(), stop)?)?;
    Ok((bytes, view))
}
