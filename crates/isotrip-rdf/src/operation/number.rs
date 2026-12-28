// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

/// Inclusive range of a field with one through 64 bits.
pub(crate) fn integer_range(bits: u8, signed: bool) -> (i128, i128) {
    if signed {
        let half = 1_i128 << (bits - 1);
        (-half, half - 1)
    } else {
        (0, (1_i128 << bits) - 1)
    }
}

/// The whole count of `10^exponent` units in a canonical decimal spelling,
/// or `None` when it is fractional or the count is outside 128 bits.
///
/// The scale is applied to the digits before they are narrowed, so a value
/// whose spelling is wider than 128 bits still has a count that fits, and a
/// zero has the count zero at every exponent.
pub(crate) fn decimal_count(lexical: &str, exponent: i8) -> Option<i128> {
    let (negative, unsigned) = match lexical.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, lexical.strip_prefix('+').unwrap_or(lexical)),
    };
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let fraction = fraction.trim_end_matches('0');
    // The digits are walked in place: a spelling of any length costs no scratch.
    let all = whole.as_bytes().iter().chain(fraction.as_bytes());
    let leading = all.clone().take_while(|digit| **digit == b'0').count();
    let length = whole.len() + fraction.len() - leading;
    if length == 0 {
        return Some(0);
    }
    let digits = all.skip(leading);
    if !digits.clone().all(u8::is_ascii_digit) {
        return None;
    }
    // value = digits * 10^-fraction_len; count = value * 10^-exponent.
    let shift = -i64::try_from(fraction.len()).ok()? - i64::from(exponent);
    let (kept, zeros) = if shift >= 0 {
        (length, usize::try_from(shift).ok()?)
    } else {
        let dropped = usize::try_from(-shift).ok()?;
        let keep = length.checked_sub(dropped)?;
        if digits.clone().skip(keep).any(|digit| *digit != b'0') {
            return None;
        }
        (keep, 0)
    };
    // i128 holds 39 decimal digits at most.
    if kept.checked_add(zeros)? > 39 {
        return None;
    }
    let mut magnitude: i128 = 0;
    for digit in digits.take(kept) {
        magnitude = magnitude
            .checked_mul(10)?
            .checked_add(i128::from(digit - b'0'))?;
    }
    for _ in 0..zeros {
        magnitude = magnitude.checked_mul(10)?;
    }
    Some(if negative { -magnitude } else { magnitude })
}
