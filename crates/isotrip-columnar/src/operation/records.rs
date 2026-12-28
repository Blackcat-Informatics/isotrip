// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Framing of records and canonical spelling of scaled coefficients.
use super::{Budget, Error, Feature, Quantity, Result};

#[derive(Clone, Copy)]
pub(crate) struct Dialect {
    pub(crate) delimiter: u8,
    pub(crate) quote: u8,
    pub(crate) crlf: bool,
    pub(crate) null: Option<u8>,
}

pub(crate) fn decimal(value: i32, scale: u8) -> Result<String> {
    if scale == 0 {
        return Ok(value.to_string());
    }
    let n = value.unsigned_abs();
    let unit = 10_u32
        .checked_pow(u32::from(scale))
        .ok_or(Error::Invalid("invalid decimal scale"))?;
    let sign = if value < 0 { "-" } else { "" };
    Ok(format!(
        "{sign}{}.{:0width$}",
        n / unit,
        n % unit,
        width = usize::from(scale)
    ))
}

pub(crate) fn coefficient(text: &str) -> Result<i32> {
    text.replace('.', "")
        .parse()
        .map_err(|_invalid| Error::Invalid("invalid coefficient"))
}

pub(crate) fn unsigned(text: &str) -> &str {
    if text.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
        text.strip_prefix('+').unwrap_or(text)
    } else {
        text
    }
}

fn append(out: &mut Vec<u8>, text: &[u8], d: Dialect, meter: &mut impl Budget) -> Result<()> {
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
    meter.spend(Quantity::Product, text.len() + extra)?;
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

pub(crate) fn begin(width: usize, d: Dialect, meter: &mut impl Budget) -> Result<()> {
    meter.spend(Quantity::Product, width.saturating_sub(1) + ending(d).len())?;
    Ok(())
}

pub(crate) fn write(
    out: &mut Vec<u8>,
    text: Option<&str>,
    i: usize,
    width: usize,
    d: Dialect,
    meter: &mut impl Budget,
) -> Result<()> {
    if i > 0 {
        out.push(d.delimiter);
    }
    if let Some(text) = text {
        append(out, text.as_bytes(), d, meter)?;
    } else {
        meter.spend(Quantity::Product, d.null.as_slice().len())?;
        out.extend_from_slice(d.null.as_slice());
    }
    if i + 1 == width {
        out.extend_from_slice(ending(d));
    }
    Ok(())
}

pub(crate) fn token(
    input: &mut &[u8],
    d: Dialect,
    meter: &mut impl Budget,
) -> Result<Option<String>> {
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
        Ok(Some(meter.text(text)?.to_owned()))
    }
}

pub(crate) fn separator(input: &mut &[u8], d: Dialect, last: bool) -> Result<()> {
    let separator = [d.delimiter];
    let expected = if last {
        if input.is_empty() {
            return Err(Error::Unsupported(
                Feature::FinalRecord,
                "missing final line ending",
            ));
        }
        ending(d)
    } else {
        &separator
    };
    *input = input
        .strip_prefix(expected)
        .ok_or(Error::Invalid("record separator or width"))?;
    Ok(())
}
