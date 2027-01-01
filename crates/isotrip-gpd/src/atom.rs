// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exact lexical and mathematical admission, with no floating-point path.

use super::{Domain, Engine, Error, Integer, Json, Rational, Result, Value, value::Form};
use purrdf_lex::json::Number;
use std::{borrow::Cow, fmt::Write as _};
use thin_rust_base64::{Whitespace, decode_to_slice, decoded_len, encode_to_slice, encoded_len};

fn digits(text: &str) -> bool {
    use purrdf_lex::scan::ByteClass;
    const NON_DIGIT: ByteClass<2> = {
        let mut table = [1; 256];
        let mut digit = b'0';
        while digit <= b'9' {
            table[digit as usize] = 0;
            digit += 1;
        }
        ByteClass::from_table(table)
    };
    !text.is_empty() && NON_DIGIT.find_first(text.as_bytes()).is_none()
}

fn power(scale: u8) -> Integer {
    Integer::from(10).pow(u32::from(scale))
}

// The coefficient of a decimal whose digits fit a machine integer.
fn machine_coefficient(negative: bool, whole: &str, kept: &str, scale: usize) -> Option<i128> {
    let shift = |count: usize| 10_i128.checked_pow(u32::try_from(count).ok()?);
    let head = whole.parse::<i128>().ok()?.checked_mul(shift(scale)?)?;
    let tail = if kept.is_empty() {
        0
    } else {
        kept.parse::<i128>()
            .ok()?
            .checked_mul(shift(scale.checked_sub(kept.len())?)?)?
    };
    let magnitude = head.checked_add(tail)?;
    Some(if negative { -magnitude } else { magnitude })
}

/// Whether the exact spelling denotes an admitted UTC second in §U.6.
#[must_use]
pub fn utc(text: &str) -> bool {
    text.as_bytes().strip_suffix(b"Z").is_some_and(second)
}

/// Whether the exact spelling denotes a UTC instant in the years of [`utc`]
/// with three fractional digits, `YYYY-MM-DDThh:mm:ss.sssZ`.
#[must_use]
pub fn instant(text: &str) -> bool {
    matches!(
        text.as_bytes().split_last_chunk(),
        Some((date_time, [b'.', a, b, c, b'Z']))
            if [a, b, c].iter().all(|digit| digit.is_ascii_digit()) && second(date_time)
    )
}

/// Whether the octets are `YYYY-MM-DDThh:mm:ss` for a valid second.
fn second(b: &[u8]) -> bool {
    if b.len() != 19
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return false;
    }
    // Every position outside the separators holds one ASCII digit.
    let pair = |at: usize| {
        let high = b.get(at)?.wrapping_sub(b'0');
        let low = b.get(at + 1)?.wrapping_sub(b'0');
        (high < 10 && low < 10).then(|| u32::from(high) * 10 + u32::from(low))
    };
    let [
        Some(century),
        Some(within),
        Some(month),
        Some(day),
        Some(hour),
        Some(minute),
        Some(second),
    ] = [0, 2, 5, 8, 11, 14, 17].map(pair)
    else {
        return false;
    };
    let year = century * 100 + within;
    let days = match month {
        2 if year.is_multiple_of(400) || (year.is_multiple_of(4) && !year.is_multiple_of(100)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return false,
    };
    year > 0 && (1..=days).contains(&day) && hour < 24 && minute < 60 && second < 60
}

impl Engine<'_, '_> {
    fn check_digits(&self, count: usize) -> Result<()> {
        if count > self.bounds.digits {
            Err(Error::Limit("numeric digits"))
        } else {
            self.widest.set(self.widest.get().max(count));
            Ok(())
        }
    }

    pub(super) fn check_integer(&self, n: &Integer) -> Result<usize> {
        // Every complete lower limb contributes at least 19 decimal
        // digits. Reject oversized external values before base conversion.
        if n.limb_len() > (self.bounds.digits as u64).div_ceil(19) {
            return Err(Error::Limit("numeric digits"));
        }
        let count =
            usize::try_from(n.decimal_digits()).map_err(|_e| Error::Limit("numeric digits"))?;
        self.check_digits(count)?;
        Ok(count)
    }

    fn integer(&self, text: &str) -> Result<Integer> {
        let magnitude = text.strip_prefix(['+', '-']).unwrap_or(text);
        if !digits(magnitude) {
            return Err(Error::Type("invalid integer"));
        }
        self.check_digits(magnitude.len())?;
        // The checked spelling is also the machine grammar; a wider value overflows it.
        if let Ok(value) = text.parse::<i128>() {
            return Ok(Integer::from_i128(value));
        }
        text.parse()
            .map_err(|_storage| Error::Limit("integer storage"))
    }

    pub(super) fn bound(&self, text: &str) -> Result<Integer> {
        let n = self.integer(text).map_err(|e| match e {
            Error::Type(_) => Error::Schema("expected decimal bound"),
            other => other,
        })?;
        if text != n.to_string() {
            return Err(Error::Schema("noncanonical bound"));
        }
        Ok(n)
    }

    fn coefficient(&self, text: &str, scale: u8) -> Result<Integer> {
        let (whole, frac) = match text.split_once('.') {
            Some((a, b)) if digits(b) => (a, b),
            Some(_) => return Err(Error::Type("invalid fraction")),
            None => (text, ""),
        };
        let whole_digits = whole.strip_prefix(['+', '-']).unwrap_or(whole);
        if !digits(whole_digits) {
            return Err(Error::Type("invalid decimal"));
        }
        self.check_digits(whole_digits.len() + frac.len())?;
        let scale = usize::from(scale);
        let (kept, tail) = frac.split_at(frac.len().min(scale));
        if tail.bytes().any(|b| b != b'0') {
            return Err(Error::Type("inexact rescaling"));
        }
        let negative = whole.starts_with('-');
        let n = if let Some(value) = machine_coefficient(negative, whole_digits, kept, scale) {
            Integer::from_i128(value)
        } else {
            let mut raw = String::with_capacity(whole.len() + scale);
            raw.push_str(whole);
            raw.push_str(kept);
            raw.extend(std::iter::repeat_n('0', scale - kept.len()));
            raw.parse()
                .map_err(|_storage| Error::Limit("coefficient storage"))?
        };
        self.check_integer(&n)?;
        Ok(n)
    }

    pub(super) fn atom(&mut self, t: &Domain, input: &Json, form: Form) -> Result<Value> {
        let fail = Error::Type("invalid atomic value");
        if matches!(t, Domain::Boolean) {
            return match input {
                Json::Bool(b) => Ok(Value::Boolean(*b)),
                _ => Err(fail),
            };
        }
        let numeric = matches!(t, Domain::Integer | Domain::Range(..) | Domain::Scaled(..));
        let text = match (input, form, numeric) {
            (Json::Number(n), Form::Native, true) => n.lexeme(),
            (Json::String(s), Form::Tree, _) | (Json::String(s), Form::Native, false) => s.as_str(),
            _ => return Err(fail),
        };
        self.text_atom(t, text, form)
    }

    // CSV cells use the native decimal spelling and spell booleans as text.
    pub(super) fn text_atom(&mut self, t: &Domain, text: &str, form: Form) -> Result<Value> {
        self.hold::<u8>(text.len())?;
        if let Domain::Enum(labels) = t {
            self.search(labels.len())?;
        }
        Ok(match t {
            Domain::Boolean if matches!(text, "true" | "false") => Value::Boolean(text == "true"),
            Domain::Integer | Domain::Range(..) | Domain::Scaled(..) => {
                let scale = if let Domain::Scaled(f, ..) = t { *f } else { 0 };
                let n = if matches!(t, Domain::Scaled(..)) && form != Form::Tree {
                    self.coefficient(text, scale)?
                } else {
                    self.integer(text)?
                };
                t.check_range(&n)?;
                Value::Number(if scale == 0 {
                    Rational::from_integer(n)
                } else {
                    Rational::new(n, power(scale)).map_err(|_e| Error::Type("invalid scale"))?
                })
            }
            Domain::Rational => {
                let (num, den) = text
                    .split_once('/')
                    .filter(|(_, den)| digits(den))
                    .ok_or(Error::Type("expected fraction"))?;
                Value::Number(
                    Rational::new(self.integer(num)?, self.integer(den)?)
                        .map_err(|_e| Error::Type("zero denominator"))?,
                )
            }
            Domain::Text => Value::Text(text.to_owned()),
            Domain::Enum(labels) if labels.iter().any(|s| s == text) => {
                Value::State(text.to_owned())
            }
            Domain::Utc if utc(text) => Value::Utc(text.to_owned()),
            Domain::Instant if instant(text) => Value::Instant(text.to_owned()),
            Domain::Octets => {
                // The strict reader admits one spelling of each byte string.
                let text = text.as_bytes();
                let mut bytes = vec![0; text.len() / 4 * 3];
                let n =
                    decode_to_slice(text, Whitespace::Refuse, &mut bytes).map_err(|_base64| {
                        Error::Type(if decoded_len(text, Whitespace::Skip).is_ok() {
                            "noncanonical Base64"
                        } else {
                            "invalid Base64"
                        })
                    })?;
                bytes.truncate(n);
                Value::Octets(bytes)
            }
            _ => return Err(Error::Type("invalid atomic value")),
        })
    }

    /// Admit the text of a value that its type states as text.
    fn stated(&mut self, t: &Domain, text: &String) -> Result<()> {
        self.budget.charge(0, text.len())?;
        let (valid, refusal) = match t {
            Domain::Enum(labels) => {
                self.search(labels.len())?;
                (labels.contains(text), "unknown state")
            }
            Domain::Utc => (utc(text), "invalid UTC second"),
            Domain::Instant => (instant(text), "invalid UTC millisecond"),
            _ => (true, ""),
        };
        if valid {
            Ok(())
        } else {
            Err(Error::Type(refusal))
        }
    }

    pub(super) fn render_atom(&mut self, t: &Domain, value: &Value, tree: bool) -> Result<Json> {
        if let (Domain::Boolean, Value::Boolean(b)) = (t, value) {
            return Ok(Json::Bool(*b));
        }
        let text = self.atom_text(t, value, tree)?;
        let numeric = matches!(t, Domain::Integer | Domain::Range(..) | Domain::Scaled(..));
        if tree || !numeric {
            return Ok(Json::String(text));
        }
        Ok(Json::Number(Number::from_lexeme(text).map_err(
            |_invalid| Error::Type("invalid representative"),
        )?))
    }

    /// The text of an atom other than a truth value. The budget admits it once.
    pub(super) fn atom_text(&mut self, t: &Domain, value: &Value, tree: bool) -> Result<String> {
        Ok(match (t, value) {
            (Domain::Text, Value::Text(text))
            | (Domain::Utc, Value::Utc(text))
            | (Domain::Instant, Value::Instant(text))
            | (Domain::Enum(_), Value::State(text)) => {
                self.stated(t, text)?;
                text.clone()
            }
            (Domain::Octets, Value::Octets(bytes)) => {
                let width = encoded_len(bytes.len()).ok_or(Error::Limit("Base64 width"))?;
                self.budget.charge(0, width)?;
                let mut text = vec![0; width];
                encode_to_slice(bytes, &mut text)
                    .map_err(|_base64| Error::Limit("Base64 width"))?;
                String::from_utf8(text).map_err(|_utf8| Error::Type("invalid Base64"))?
            }
            (Domain::Rational, Value::Number(q)) => {
                let top = self.check_integer(q.numerator())?;
                let bottom = self.check_integer(q.denominator())?;
                self.budget
                    .charge(0, top + usize::from(q.numerator().is_negative()))?;
                self.budget.charge(0, bottom + 1)?;
                q.to_string()
            }
            (Domain::Integer | Domain::Range(..) | Domain::Scaled(..), Value::Number(q)) => {
                let scale = if let Domain::Scaled(f, ..) = t { *f } else { 0 };
                self.check_integer(q.numerator())?;
                // A reduced fraction times 10^scale is an integer exactly when
                // its denominator divides 10^scale.
                let (multiple, remainder) = power(scale)
                    .div_rem(q.denominator())
                    .map_err(|_zero| Error::Type("inexact rescaling"))?;
                if !remainder.is_zero() {
                    return Err(Error::Type("inexact rescaling"));
                }
                let scaled = if multiple == Integer::ONE {
                    Cow::Borrowed(q.numerator())
                } else {
                    Cow::Owned(q.numerator() * &multiple)
                };
                let n: &Integer = &scaled;
                let count = self.check_integer(n)?;
                t.check_range(n)?;
                let f = usize::from(scale);
                let width = if tree { count } else { count.max(f + 1) };
                self.check_digits(width)?;
                self.budget.charge(
                    0,
                    width + usize::from(n.is_negative()) + usize::from(!tree && f != 0),
                )?;
                if tree {
                    return Ok(n.to_string());
                }
                let sign = usize::from(n.is_negative());
                let mut lexeme = String::with_capacity(sign + width + 1);
                if sign != 0 {
                    lexeme.push('-');
                }
                lexeme.extend(std::iter::repeat_n('0', width - count));
                write!(lexeme, "{}", n.abs())
                    .map_err(|_format| Error::Type("invalid representative"))?;
                if f != 0 {
                    lexeme.insert(sign + width - f, '.');
                }
                lexeme
            }
            _ => return Err(Error::Type("atom and declaration disagree")),
        })
    }
}

impl Domain {
    fn check_range(&self, n: &Integer) -> Result<()> {
        match self {
            Self::Scaled(_, lo, hi) | Self::Range(lo, hi) if n < lo || n > hi => {
                Err(Error::Type("out of range"))
            }
            _ => Ok(()),
        }
    }
}
