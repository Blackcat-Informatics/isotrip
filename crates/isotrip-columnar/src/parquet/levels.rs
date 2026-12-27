// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Parquet hybrid runs. The final packed run can contain padding groups.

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

/// The `n` levels of a stream, or none when `max` is 0: such a column
/// stores no levels, and each of its `n` levels is 0.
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
        return Ok(Vec::new());
    }
    // V1 prefixes each level stream with its size. V2 carries both sizes
    // in the page header and starts directly with the hybrid runs.
    let len = match length {
        Some(size) => size,
        None => number(input)?,
    };
    let mut bytes = take(input, len)?;
    if let Some(levels) = singles(bytes, max, n) {
        meter.stop.check()?;
        return Ok(levels);
    }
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
            // The run length in values fits a signed 32-bit integer.
            // Consume the entire run, including any final padding, and
            // visit only the bytes needed for the remaining levels.
            ensure(count <= i32::MAX as usize / 8, "level run overflow")?;
            let packed = take(&mut bytes, count * width)?;
            for &byte in packed.iter().take(left.div_ceil(8 / width)) {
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

/// The `n` levels of a stream made only of the two-octet single-value runs
/// that [`write`] emits. `None` leaves every other stream to the run decoder.
fn singles(bytes: &[u8], max: u8, n: usize) -> Option<Vec<u8>> {
    let (runs, []) = bytes.as_chunks::<2>() else {
        return None;
    };
    if n == 0 || runs.len() != n {
        return None;
    }
    let refused = runs.iter().fold(0, |seen, &[run, level]| {
        seen | (run ^ 2) | u8::from(level > max)
    });
    (refused == 0).then(|| runs.iter().map(|&[_, level]| level).collect())
}

/// Fill `out`, which holds four octets plus two per level, with the stream
/// length and one run per level.
pub(super) fn write(values: &[u8], out: &mut [u8]) -> Result<()> {
    let (length, runs) = out.split_at_mut(4);
    length.copy_from_slice(&short(runs.len())?.to_le_bytes());
    for (run, &value) in runs.as_chunks_mut::<2>().0.iter_mut().zip(values) {
        // One value per RLE run keeps every run exact without terminal padding.
        *run = [2, value];
    }
    Ok(())
}
