// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed records with a declared bare null, numeric spelling and UTC representation.
//! Quoting always distinguishes present text from the null spelling.
use crate::operation::{Budget, records};
use crate::{Cell, Error, Field, Kind, Meter, Quantity, Result, Row, Table};
use frame::{End, Endings, Limits, Mark, Null, Quote, Reader, Width, Writer};
use isotrip_format::{Code, DecimalSpelling, Dialect};
use purrdf_xsd::rfc3339;
use std::borrow::Cow;
use thin_rust_delimited as frame;

fn controls(meter: &Meter<'_>) -> Result<Dialect> {
    meter
        .binding
        .dialect
        .ok_or(Error::Invalid("missing record controls"))
}

fn spelling<'a>(cell: &'a Cell, kind: &Kind, d: Dialect) -> Result<Cow<'a, str>> {
    Ok(match (cell, kind) {
        (Cell::Text(text), Kind::Text | Kind::Enum(_) | Kind::Tree(_)) => Cow::Borrowed(text),
        (Cell::Utc(ms), Kind::Utc | Kind::Instant) if d.utc_seconds => {
            if ms % 1000 != 0 {
                return Err(Error::Invalid("timestamp loses milliseconds"));
            }
            Cow::Owned(
                rfc3339::format(ms / 1000, 0)
                    .map_err(|_bad| Error::Invalid("timestamp out of range"))?,
            )
        }
        (Cell::Utc(ms), Kind::Utc | Kind::Instant) => Cow::Owned(ms.to_string()),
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

fn grammar(d: Dialect) -> frame::Dialect {
    frame::Dialect {
        delimiter: d.delimiter,
        quote: d.quote,
        endings: if d.crlf { Endings::CrLf } else { Endings::Lf },
        mark: Mark::Keep,
        null: d.null.map_or(Null::Empty, Null::Marker),
    }
}

fn failure(e: frame::Error) -> Error {
    match e.kind {
        frame::Kind::Cancelled => Error::Cancelled(isotrip_core::Interrupt::Cancelled),
        frame::Kind::Records => Error::Limit(Quantity::Rows),
        frame::Kind::Fields => Error::Limit(Quantity::Fields),
        frame::Kind::Ending | frame::Kind::Width => Error::Invalid("record separator or width"),
        frame::Kind::Quote => Error::Invalid("invalid quoted field"),
        frame::Kind::Dialect => Error::Invalid("invalid record controls"),
        _ => Error::Invalid("invalid delimited text"),
    }
}

pub(super) fn write(fields: &[Field], rows: &[Row], meter: &mut Meter<'_>) -> Result<Vec<u8>> {
    let d = controls(meter)?;
    let mut writer = Writer::new(grammar(d)).map_err(failure)?;
    let mut out = Vec::new();
    for row in rows {
        for (i, (field, cell)) in fields.iter().zip(row).enumerate() {
            let value = if *cell == Cell::Null {
                None
            } else {
                Some(spelling(cell, &field.kind, d)?)
            };
            let end = if i + 1 < row.len() {
                End::Delimiter
            } else if d.crlf {
                End::CrLf
            } else {
                End::Lf
            };
            let prepared = writer
                .prepare(value.as_deref(), Quote::Minimal, end, || {
                    meter.stop.requested()
                })
                .map_err(failure)?;
            let needed = prepared.needed();
            meter.charge(Quantity::Product, needed)?;
            out.try_reserve(needed)
                .map_err(|_allocation| Error::Limit(Quantity::Product))?;
            prepared.emit(|part| out.extend_from_slice(part));
        }
    }
    Ok(out)
}

fn parse(field: &Field, value: Option<&str>, d: Dialect) -> Result<Cell> {
    let Some(text) = value else {
        if !field.nullable {
            return Err(Error::Invalid("null in required field"));
        }
        return Ok(Cell::Null);
    };
    if matches!(field.kind, Kind::Text | Kind::Enum(_) | Kind::Tree(_)) {
        return Ok(Cell::Text(text.to_owned()));
    }
    let text =
        if d.allow_plus && !(d.utc_seconds && matches!(field.kind, Kind::Utc | Kind::Instant)) {
            records::unsigned(text)
        } else {
            text
        };
    let cell = match field.kind {
        Kind::Utc | Kind::Instant if d.utc_seconds => {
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
        Kind::Utc | Kind::Instant => Cell::Utc(
            text.parse()
                .map_err(|_invalid| Error::Invalid("invalid milliseconds"))?,
        ),
        Kind::Scaled { scale, .. } => {
            let places = if d.decimal == DecimalSpelling::Coefficient {
                0
            } else {
                scale
            };
            return records::coefficient(text, places)
                .map(Cell::Scaled)
                .ok_or(Error::Invalid("noncanonical scalar or wrong scale"));
        }
        Kind::Text | Kind::Enum(_) | Kind::Tree(_) | Kind::List => {
            return Err(Error::Contract(Code::Schema));
        }
    };
    if spelling(&cell, &field.kind, d)? != text {
        return Err(Error::Invalid("noncanonical scalar or wrong scale"));
    }
    Ok(cell)
}

pub(super) fn read(input: &[u8], fields: &[Field], meter: &mut Meter<'_>) -> Result<Table> {
    let d = controls(meter)?;
    if fields.is_empty() {
        return Err(Error::Invalid("missing column bindings"));
    }
    meter.columns(fields.len())?;
    let limits = Limits {
        records: meter.left[Quantity::Rows],
        fields: meter.left[Quantity::Fields],
        ..Limits::UNBOUNDED
    };
    let mut reader =
        Reader::new(input, grammar(d), limits, Width::Fixed(fields.len())).map_err(failure)?;
    let mut rows = Vec::new();
    let mut scratch = Vec::new();
    while reader.summary().is_none() {
        meter.rows(1, fields.len())?;
        let mut row = Vec::with_capacity(fields.len());
        for field in fields {
            let token = reader
                .next_with(|| meter.stop.requested())
                .map_err(|e| {
                    // Reconstruct the standard error against the complete
                    // record stream so valid_up_to retains the source offset.
                    if e.kind == frame::Kind::Utf8
                        && let Err(source) = std::str::from_utf8(input)
                    {
                        return Error::Utf8(source);
                    }
                    failure(e)
                })?
                .ok_or(Error::Invalid("missing field"))?;
            meter.string(token.len())?;
            let required = token.scratch_len();
            if required > scratch.len() {
                scratch
                    .try_reserve(required - scratch.len())
                    .map_err(|_allocation| Error::Limit(Quantity::Scratch))?;
                scratch.resize(required, 0);
            }
            let value = token.decode(&mut scratch).map_err(failure)?;
            row.push(parse(field, value, d)?);
            if token.end() == End::Eof {
                return Err(meter.unavailable(
                    isotrip_format::Feature::FinalRecord,
                    "missing final line ending",
                ));
            }
        }
        rows.push(row);
    }
    Ok(rows)
}
