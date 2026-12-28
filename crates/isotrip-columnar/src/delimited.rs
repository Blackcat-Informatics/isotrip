// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed records with a declared bare null, numeric spelling and UTC representation.
//! Quoting always distinguishes present text from the null spelling.
use crate::operation::{Budget, records};
use crate::{Cell, Error, Field, Kind, Meter, Result, Row, Table};
use isotrip_format::{Code, DecimalSpelling, Dialect};
use purrdf_xsd::rfc3339;
use std::borrow::Cow;

fn controls(meter: &Meter<'_>) -> Result<Dialect> {
    meter
        .binding
        .dialect
        .ok_or(Error::Invalid("missing record controls"))
}

fn grammar(d: Dialect) -> records::Dialect {
    records::Dialect {
        delimiter: d.delimiter,
        quote: d.quote,
        crlf: d.crlf,
        null: d.null,
    }
}

fn spelling<'a>(cell: &'a Cell, kind: &Kind, d: Dialect) -> Result<Cow<'a, str>> {
    Ok(match (cell, kind) {
        (Cell::Text(text), Kind::Text | Kind::Enum(_)) => Cow::Borrowed(text),
        (Cell::Utc(ms), Kind::Utc) if d.utc_seconds => {
            if ms % 1000 != 0 {
                return Err(Error::Invalid("timestamp loses milliseconds"));
            }
            Cow::Owned(
                rfc3339::format(ms / 1000, 0)
                    .map_err(|_bad| Error::Invalid("timestamp out of range"))?,
            )
        }
        (Cell::Utc(ms), Kind::Utc) => Cow::Owned(ms.to_string()),
        (Cell::Scaled(value), Kind::Scaled { .. }) if d.decimal == DecimalSpelling::Coefficient => {
            Cow::Owned(value.to_string())
        }
        (Cell::Scaled(value), Kind::Scaled { scale, .. }) => Cow::Owned(
            records::decimal(*value, *scale)
                .map_err(|_range| Error::Invalid("invalid decimal scale"))?,
        ),
        _ => return Err(Error::Contract(Code::Schema)),
    })
}

pub(super) fn write(fields: &[Field], rows: &[Row], meter: &mut Meter<'_>) -> Result<Vec<u8>> {
    let d = controls(meter)?;
    let grammar = grammar(d);
    let mut out = Vec::new();
    for row in rows {
        records::begin(row.len(), grammar, meter).map_err(|e| meter.refusal(e))?;
        for (i, (field, cell)) in fields.iter().zip(row).enumerate() {
            let text = if *cell == Cell::Null {
                None
            } else {
                Some(spelling(cell, &field.kind, d)?)
            };
            records::write(&mut out, text.as_deref(), i, row.len(), grammar, meter)
                .map_err(|e| meter.refusal(e))?;
        }
    }
    Ok(out)
}

fn parse(field: &Field, value: Option<String>, d: Dialect) -> Result<Cell> {
    let Some(text) = value else {
        if !field.nullable {
            return Err(Error::Invalid("null in required field"));
        }
        return Ok(Cell::Null);
    };
    if matches!(field.kind, Kind::Text | Kind::Enum(_)) {
        return Ok(Cell::Text(text));
    }
    let text = if d.allow_plus && !(d.utc_seconds && field.kind == Kind::Utc) {
        records::unsigned(&text)
    } else {
        &text
    };
    let cell = match field.kind {
        Kind::Utc if d.utc_seconds => {
            let (seconds, _) = rfc3339::parse(
                text,
                rfc3339::Separator::Rfc3339Abnf,
                rfc3339::LeapSecond::MonthEnd,
            )
            .map_err(|_bad| Error::Invalid("invalid timestamp"))?;
            Cell::Utc(
                seconds
                    .checked_mul(1000)
                    .ok_or(Error::Invalid("timestamp out of range"))?,
            )
        }
        Kind::Utc => Cell::Utc(
            text.parse()
                .map_err(|_invalid| Error::Invalid("invalid milliseconds"))?,
        ),
        Kind::Scaled { .. } => Cell::Scaled(
            records::coefficient(text).map_err(|_invalid| Error::Invalid("invalid coefficient"))?,
        ),
        Kind::Text | Kind::Enum(_) | Kind::List => return Err(Error::Contract(Code::Schema)),
    };
    if spelling(&cell, &field.kind, d)? != text {
        return Err(Error::Invalid("noncanonical scalar or wrong scale"));
    }
    Ok(cell)
}

pub(super) fn read(mut input: &[u8], fields: &[Field], meter: &mut Meter<'_>) -> Result<Table> {
    let d = controls(meter)?;
    if fields.is_empty() {
        return Err(Error::Invalid("missing column bindings"));
    }
    meter.columns(fields.len())?;
    let mut rows = Vec::new();
    while !input.is_empty() {
        meter.rows(1, fields.len())?;
        let mut row = Vec::with_capacity(fields.len());
        for (i, field) in fields.iter().enumerate() {
            let text =
                records::token(&mut input, grammar(d), meter).map_err(|e| meter.refusal(e))?;
            row.push(parse(field, text, d)?);
            records::separator(&mut input, grammar(d), i + 1 == fields.len())
                .map_err(|e| meter.refusal(e))?;
        }
        rows.push(row);
    }
    Ok(rows)
}
