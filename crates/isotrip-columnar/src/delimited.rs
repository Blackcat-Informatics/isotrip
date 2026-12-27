// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed records with a declared bare null, numeric spelling and UTC representation.
//! Quoting always distinguishes present text from the null spelling.
use crate::{Cell, Error, Field, Kind, Meter, Quantity, Result, Row, Table, ensure};
use isotrip_format::{Code, DecimalSpelling, Dialect};
use purrdf_xsd::rfc3339;
use std::borrow::Cow;

fn controls(meter: &Meter<'_>) -> Result<Dialect> {
    meter
        .plan
        .binding()
        .dialect
        .ok_or(Error::Invalid("missing record controls"))
}

fn spelling<'a>(cell: &'a Cell, kind: &Kind, d: Dialect) -> Result<Cow<'a, str>> {
    Ok(match (cell, kind) {
        (Cell::Text(text), Kind::Text | Kind::Enum(_)) => Cow::Borrowed(text),
        (Cell::Utc(ms), Kind::Utc) if d.utc_seconds => {
            ensure(ms % 1000 == 0, "timestamp loses milliseconds")?;
            Cow::Owned(
                rfc3339::format(ms / 1000, 0)
                    .map_err(|_bad| Error::Invalid("timestamp out of range"))?,
            )
        }
        (Cell::Utc(ms), Kind::Utc) => Cow::Owned(ms.to_string()),
        (Cell::Scaled(value), Kind::Scaled { .. }) if d.decimal == DecimalSpelling::Coefficient => {
            Cow::Owned(value.to_string())
        }
        (Cell::Scaled(value), Kind::Scaled { scale: 0, .. }) => Cow::Owned(value.to_string()),
        (Cell::Scaled(value), Kind::Scaled { scale, .. }) => {
            let n = value.unsigned_abs();
            let unit = 10_u32
                .checked_pow(u32::from(*scale))
                .ok_or(Error::Invalid("invalid decimal scale"))?;
            let sign = if *value < 0 { "-" } else { "" };
            Cow::Owned(format!(
                "{sign}{}.{:0width$}",
                n / unit,
                n % unit,
                width = usize::from(*scale)
            ))
        }
        _ => return Err(Error::Contract(Code::Schema)),
    })
}

fn append(out: &mut Vec<u8>, text: &[u8], d: Dialect, meter: &mut Meter<'_>) -> Result<()> {
    let mut quoted = text == d.null.as_slice();
    let mut doubles = 0;
    for &b in text {
        if b == d.quote {
            quoted = true;
            doubles += 1;
        } else if b == d.delimiter || matches!(b, b'\r' | b'\n') {
            quoted = true;
        }
    }
    let extra = if quoted { 2 + doubles } else { 0 };
    meter.charge(Quantity::Product, text.len() + extra)?;
    if quoted {
        out.push(d.quote);
        for &b in text {
            if b == d.quote {
                out.push(b);
            }
            out.push(b);
        }
        out.push(d.quote);
    } else {
        out.extend_from_slice(text);
    }
    Ok(())
}

fn ending(d: Dialect) -> &'static [u8] {
    if d.crlf { b"\r\n" } else { b"\n" }
}

pub(super) fn write(fields: &[Field], rows: &[Row], meter: &mut Meter<'_>) -> Result<Vec<u8>> {
    let d = controls(meter)?;
    let mut out = Vec::new();
    for row in rows {
        meter.charge(
            Quantity::Product,
            row.len().saturating_sub(1) + ending(d).len(),
        )?;
        for (index, (field, cell)) in fields.iter().zip(row).enumerate() {
            if index > 0 {
                out.push(d.delimiter);
            }
            if *cell == Cell::Null {
                meter.charge(Quantity::Product, d.null.as_slice().len())?;
                out.extend_from_slice(d.null.as_slice());
            } else {
                append(
                    &mut out,
                    spelling(cell, &field.kind, d)?.as_bytes(),
                    d,
                    meter,
                )?;
            }
        }
        out.extend_from_slice(ending(d));
    }
    Ok(out)
}

fn token(input: &mut &[u8], d: Dialect, meter: &mut Meter<'_>) -> Result<Option<String>> {
    if let Some(mut rest) = input.strip_prefix(&[d.quote]) {
        let mut bytes = Vec::new();
        loop {
            let n = rest
                .iter()
                .position(|&b| b == d.quote)
                .ok_or(Error::Invalid("unclosed quote"))?;
            meter.string(n)?;
            bytes.extend_from_slice(&rest[..n]);
            rest = &rest[n + 1..];
            if let Some(next) = rest.strip_prefix(&[d.quote]) {
                meter.string(1)?;
                bytes.push(d.quote);
                rest = next;
            } else {
                *input = rest;
                return Ok(Some(
                    String::from_utf8(bytes).map_err(|e| Error::Utf8(e.utf8_error()))?,
                ));
            }
        }
    }
    let n = input
        .iter()
        .position(|&b| [d.delimiter, d.quote, b'\r', b'\n'].contains(&b))
        .unwrap_or(input.len());
    let (text, rest) = input.split_at(n);
    *input = rest;
    if text == d.null.as_slice() {
        Ok(None)
    } else {
        Ok(Some(meter.text(text)?))
    }
}

fn parse(field: &Field, value: Option<String>, d: Dialect) -> Result<Cell> {
    let Some(text) = value else {
        ensure(field.nullable, "null in required field")?;
        return Ok(Cell::Null);
    };
    if matches!(field.kind, Kind::Text | Kind::Enum(_)) {
        return Ok(Cell::Text(text));
    }
    let text = if d.allow_plus
        && !(d.utc_seconds && field.kind == Kind::Utc)
        && text.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
    {
        text.strip_prefix('+').unwrap_or(&text)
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
        Kind::Scaled { .. } => {
            let digits = text.replace('.', "");
            Cell::Scaled(
                digits
                    .parse()
                    .map_err(|_invalid| Error::Invalid("invalid coefficient"))?,
            )
        }
        Kind::Text | Kind::Enum(_) | Kind::List => return Err(Error::Contract(Code::Schema)),
    };
    ensure(
        spelling(&cell, &field.kind, d)? == text,
        "noncanonical scalar or wrong scale",
    )?;
    Ok(cell)
}

pub(super) fn read(mut input: &[u8], fields: &[Field], meter: &mut Meter<'_>) -> Result<Table> {
    let d = controls(meter)?;
    ensure(!fields.is_empty(), "missing column bindings")?;
    meter.columns(fields.len())?;
    let mut rows = Vec::new();
    while !input.is_empty() {
        meter.rows(1, fields.len())?;
        let mut row = Vec::with_capacity(fields.len());
        for (i, field) in fields.iter().enumerate() {
            row.push(parse(field, token(&mut input, d, meter)?, d)?);
            let separator = [d.delimiter];
            let expected = if i + 1 == fields.len() {
                if input.is_empty() {
                    return Err(meter.unavailable(
                        isotrip_format::Feature::FinalRecord,
                        "missing final line ending",
                    ));
                }
                ending(d)
            } else {
                &separator
            };
            input = input
                .strip_prefix(expected)
                .ok_or(Error::Invalid("record separator or width"))?;
        }
        rows.push(row);
    }
    Ok(rows)
}
