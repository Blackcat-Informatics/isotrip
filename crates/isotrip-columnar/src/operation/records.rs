// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Canonical spelling of scaled coefficients.
use super::{Error, Result};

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

// The scale fixes the number of fractional digits. Check the spelling on
// the borrowed text so a numeric field never needs an owned string.
pub(crate) fn coefficient(text: &str, scale: u8) -> Option<i32> {
    let sign = text.starts_with('-');
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = if scale == 0 {
        (unsigned, "")
    } else {
        unsigned.split_once('.')?
    };
    if whole.is_empty()
        || (whole.starts_with('0') && whole.len() > 1)
        || fraction.len() != usize::from(scale)
        || scale > 9
    {
        return None;
    }
    let mut value = 0_i32;
    for digit in whole.bytes().chain(fraction.bytes()) {
        if !digit.is_ascii_digit() {
            return None;
        }
        let n = i32::from(digit - b'0');
        value = value.checked_mul(10).and_then(|v| {
            if sign {
                v.checked_sub(n)
            } else {
                v.checked_add(n)
            }
        })?;
    }
    if sign && value == 0 {
        return None;
    }
    Some(value)
}

pub(crate) fn unsigned(text: &str) -> &str {
    if text.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
        text.strip_prefix('+').unwrap_or(text)
    } else {
        text
    }
}
