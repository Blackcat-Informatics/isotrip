// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Parquet hybrid runs. A packed run consists of eight-value groups,
//! with only its final group permitted to pad the requested count.

use crate::{Error, Meter, Quantity, Result, ensure, number, short, take, word};

fn header(input: &mut &[u8]) -> Result<usize> {
    let mut value = 0usize;
    for shift in (0..32).step_by(7) {
        let [byte] = word(input)?;
        if shift == 28 && byte > 15 {
            return Err(Error::Invalid("level run overflow"));
        }
        value |= usize::from(byte & 127) << shift;
        if byte < 128 {
            ensure(value >= 2, "empty level run")?;
            return Ok(value);
        }
    }
    Err(Error::Invalid("invalid level run"))
}

pub(super) fn read(
    input: &mut &[u8],
    max: u8,
    n: usize,
    length: Option<usize>,
    meter: &mut Meter<'_>,
) -> Result<Vec<u8>> {
    meter.charge(Quantity::Work, n)?;
    if max == 0 {
        ensure(length.unwrap_or_default() == 0, "unexpected level data")?;
        return Ok(vec![0; n]);
    }
    // V1 prefixes each level stream with its size. V2 carries both sizes
    // in the page header and starts directly with the hybrid runs.
    let len = match length {
        Some(size) => size,
        None => number(input)?,
    };
    let mut bytes = take(input, len)?;
    let mut result = Vec::with_capacity(n);
    let width = if max == 1 { 1 } else { 2 };
    while result.len() < n {
        meter.stop.check()?;
        let code = header(&mut bytes)?;
        let count = code >> 1;
        let left = n - result.len();
        if code & 1 == 0 {
            let [v] = word(&mut bytes)?;
            ensure(v <= max && count <= left, "invalid repeated levels")?;
            result.resize(result.len() + count, v);
        } else {
            ensure(count <= left.div_ceil(8), "excess packed levels")?;
            for &byte in take(&mut bytes, count * width)? {
                for shift in (0..8).step_by(width) {
                    if result.len() == n {
                        break;
                    }
                    let value = (byte >> shift) & ((1 << width) - 1);
                    ensure(value <= max, "invalid packed level")?;
                    result.push(value);
                }
            }
        }
    }
    ensure(bytes.is_empty(), "trailing level data")?;
    Ok(result)
}

pub(super) fn write(values: &[u8], out: &mut Vec<u8>) -> Result<()> {
    let start = out.len();
    out.extend([0; 4]);
    for &value in values {
        // One value per RLE run keeps every run exact without terminal padding.
        out.extend([2, value]);
    }
    let n = short(out.len() - start - 4)?;
    out[start..start + 4].copy_from_slice(&n.to_le_bytes());
    Ok(())
}
