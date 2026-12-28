// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Record framing and decimal admission with a bounded significand.

/// Check the root before allocating any members. The reader checks the full grammar.
pub(super) fn object_start(bytes: &[u8]) -> bool {
    bytes.trim_ascii_start().starts_with(b"{")
}

/// The next decimal place of `significand`, or `None` past `u64`.
fn place(significand: u64, digit: u8) -> Option<u64> {
    significand
        .checked_mul(10)?
        .checked_add(u64::from(digit - b'0'))
}

/// What a number lexeme reads as.
pub(super) enum Reading {
    /// An integer kept as written.
    Kept,
    /// Any other number, as a finite `binary64`.
    Float(f64),
    /// A magnitude past the `binary64` range.
    Overflow,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "The admitted value rounds the truncated significand to binary64."
)]
pub(super) fn reading(lexeme: &str) -> Reading {
    let (positive, unsigned) = lexeme
        .strip_prefix('-')
        .map_or((true, lexeme), |rest| (false, rest));
    let mut bytes = unsigned.bytes().peekable();
    let (mut significand, mut exponent, mut integer) = (0_u64, 0_i32, true);
    while let Some(digit) = bytes.next_if(u8::is_ascii_digit) {
        if let Some(next) = place(significand, digit).filter(|_| integer) {
            significand = next;
        } else {
            integer = false;
            exponent = exponent.saturating_add(1);
        }
    }
    if bytes.next_if_eq(&b'.').is_some() {
        integer = false;
        let mut kept = true;
        while let Some(digit) = bytes.next_if(u8::is_ascii_digit) {
            if let Some(next) = place(significand, digit).filter(|_| kept) {
                significand = next;
                exponent = exponent.saturating_sub(1);
            } else {
                kept = false;
            }
        }
    }
    let sign = |magnitude: f64| if positive { magnitude } else { -magnitude };
    if bytes.next_if(|b| matches!(b, b'e' | b'E')).is_some() {
        let ascending = bytes.next_if(|b| matches!(b, b'+' | b'-')) != Some(b'-');
        let mut power = 0_i32;
        for digit in bytes {
            let Some(next) = power
                .checked_mul(10)
                .and_then(|p| p.checked_add(i32::from(digit - b'0')))
            else {
                return if significand == 0 || !ascending {
                    Reading::Float(sign(0.0))
                } else {
                    Reading::Overflow
                };
            };
            power = next;
        }
        exponent = if ascending {
            exponent.saturating_add(power)
        } else {
            exponent.saturating_sub(power)
        };
    } else if integer {
        return if positive || (1..=i64::MIN.unsigned_abs()).contains(&significand) {
            Reading::Kept
        } else {
            Reading::Float(sign(significand as f64))
        };
    }
    scaled(significand as f64, exponent).map_or(Reading::Overflow, |m| Reading::Float(sign(m)))
}

/// `10^power` correctly rounded, for `power` up to `f64::MAX_10_EXP`.
fn ten(power: u32) -> Option<f64> {
    let mut text = *b"1e000";
    for (slot, unit) in text[2..].iter_mut().zip([100, 10, 1]) {
        *slot = b'0' + u8::try_from(power / unit % 10).ok()?;
    }
    str::from_utf8(&text).ok()?.parse().ok()
}

/// Scale by `10^exponent` in table steps, refusing overflow to infinity.
fn scaled(mut float: f64, mut exponent: i32) -> Option<f64> {
    let table = f64::MAX_10_EXP.unsigned_abs();
    loop {
        let magnitude = exponent.unsigned_abs();
        if magnitude <= table {
            let power = ten(magnitude)?;
            if exponent < 0 {
                return Some(float / power);
            }
            float *= power;
            return float.is_finite().then_some(float);
        }
        if float == 0.0 {
            return Some(float);
        }
        if exponent >= 0 {
            return None;
        }
        float /= ten(table)?;
        exponent = exponent.saturating_add(f64::MAX_10_EXP);
    }
}
