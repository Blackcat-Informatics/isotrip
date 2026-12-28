// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reversible CSV columns. Numeric predictions are bounded by 255 integral
//! digits, 18 fractional digits, an optional sign and a decimal point.

use super::{
    AssetLimits, Cancellation, Code, Decoder, Error, Refusal, Source, cursor, debit,
    map::TablePart, storage, verify,
};
use std::fmt::NumBuffer;

struct Cell<'a> {
    quoted: bool,
    value: Value<'a>,
}

enum Value<'a> {
    Text(&'a str),
    Fixed {
        coefficient: i64,
        width: u8,
        scale: u8,
    },
}

impl Value<'_> {
    /// The cell's text, rendered into `scratch` when it is a coded number.
    fn text<'s>(&'s self, scratch: &'s mut String) -> &'s str {
        match *self {
            Self::Text(text) => text,
            Self::Fixed {
                coefficient,
                width,
                scale,
            } => {
                let mut digits = NumBuffer::new();
                let magnitude = coefficient.unsigned_abs().format_into(&mut digits);
                let padding =
                    (usize::from(width) + usize::from(scale)).saturating_sub(magnitude.len());
                scratch.clear();
                if coefficient < 0 {
                    scratch.push('-');
                }
                scratch.extend(std::iter::repeat_n('0', padding));
                scratch.push_str(magnitude);
                if scale != 0 {
                    scratch.insert(scratch.len() - usize::from(scale), '.');
                }
                scratch
            }
        }
    }
}

// Exact comparison in decimal. Keep the sign of a nonzero value, remove
// only leading integral and trailing fractional zeros.
fn normalized(text: &str) -> Option<(bool, &str, &str)> {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (integer, fraction) = match digits.split_once('.') {
        Some((_, "")) => return None,
        Some(pair) => pair,
        None => (digits, ""),
    };
    if integer.is_empty()
        || !integer
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let integer = integer.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    Some((
        text.starts_with('-') && (!integer.is_empty() || !fraction.is_empty()),
        integer,
        fraction,
    ))
}

fn overrides<'a>(input: &mut Decoder<'a, '_>, fields: &mut [Cell<'a>]) -> Result<(), Error> {
    let count_at = input.offset();
    let count = input.u()?;
    if count > fields.len() as u64 {
        return Err(Code::Table.at(count_at));
    }
    let mut next = 0;
    let mut scratch = String::new();
    for _ in 0..count {
        let at = input.offset();
        let row = usize::try_from(input.u()?).map_err(|_row| Code::Table.at(at))?;
        if row < next || row >= fields.len() {
            return Err(Code::Table.at(at));
        }
        next = row + 1;
        let at = input.offset();
        let spelling = input.t(usize::MAX)?;
        let field = &mut fields[row];
        let prediction = field.value.text(&mut scratch);
        if spelling == prediction || normalized(spelling) != normalized(prediction) {
            return Err(Code::Table.at(at));
        }
        field.value = Value::Text(spelling);
    }
    Ok(())
}

fn column<'a>(
    mut input: Decoder<'a, '_>,
    rows: usize,
    cells: &mut Vec<Cell<'a>>,
    binding: &isotrip_matrix::Binding,
    stop: &Cancellation,
) -> Result<(), Error> {
    let at = input.offset();
    let flags = input.take(rows.div_ceil(8))?;
    if rows % 8 != 0 && flags.last().is_some_and(|last| last >> (rows % 8) != 0) {
        return Err(Code::Table.at(input.offset() - 1));
    }
    let tag_at = input.offset();
    let tag = input.octet()?;
    let (scale, width) = match tag {
        0 => (0, 0),
        1 | 2 => {
            let scale = input.octet()?;
            if scale > 18 {
                return Err(Code::Table.at(tag_at + 1));
            }
            let width = input.octet()?;
            if width == 0 {
                return Err(Code::Table.at(tag_at + 2));
            }
            (scale, width)
        }
        _ => return Err(Code::Table.at(tag_at)),
    };
    let start = cells.len();
    let mut coefficient = 0i64;
    for i in 0..rows {
        let quoted = flags[i / 8] & (1 << (i % 8)) != 0;
        let value = if tag == 0 {
            let text = input.t(usize::MAX)?;
            if !quoted
                && binding
                    .requires_quotes(text, false, stop)
                    .map_err(|code| match code {
                        Refusal::Cancel => Code::Cancel.at(at),
                        Refusal::Limit => Code::Limit.at(at),
                        _ => Code::Table.at(at + i / 8),
                    })?
            {
                return Err(Code::Table.at(at + i / 8));
            }
            Value::Text(text)
        } else {
            let code_at = input.offset();
            let code = input.u()?;
            let magnitude = i64::from_le_bytes((code >> 1).to_le_bytes());
            let delta = if code & 1 == 0 { magnitude } else { !magnitude };
            coefficient = if tag == 1 {
                delta
            } else {
                coefficient
                    .checked_add(delta)
                    .ok_or_else(|| Code::Table.at(code_at))?
            };
            Value::Fixed {
                coefficient,
                width,
                scale,
            }
        };
        cells.push(Cell { quoted, value });
    }
    if tag != 0 {
        overrides(&mut input, &mut cells[start..])?;
    }
    input.finish()
}

struct Matrix<'a> {
    rows: usize,
    width: usize,
    endings: &'a [u8],
    cells: Vec<Cell<'a>>,
}

impl<'a> Matrix<'a> {
    fn parse(
        mut input: Decoder<'a, '_>,
        rows: usize,
        width: usize,
        stop: &Cancellation,
        binding: &isotrip_matrix::Binding,
    ) -> Result<Self, Error> {
        let at = input.offset();
        let endings = input.take(rows)?;
        for (i, &ending) in endings.iter().enumerate() {
            if ending > 2 || (ending == 0 && i + 1 != rows) {
                return Err(Code::Table.at(at + i));
            }
        }
        let mut cells = Vec::new();
        // Dimensions and the full descriptor allocation were admitted together.
        cells
            .try_reserve_exact(rows * width)
            .map_err(|_reserve| Code::Limit.at(input.offset()))?;
        for _ in 0..width {
            let bytes = input.b(usize::MAX)?;
            let col = cursor(bytes, input.offset() - bytes.len(), stop)?;
            column(col, rows, &mut cells, binding, stop)?;
        }
        input.finish()?;
        Ok(Self {
            rows,
            width,
            endings,
            cells,
        })
    }

    fn restore(
        &self,
        bytes: &mut [u8],
        at: usize,
        admission: Source<'_>,
        scratch_limit: usize,
    ) -> Result<(), Error> {
        use isotrip_matrix::Ending;
        let refuse = |code| match code {
            Refusal::Evidence => Code::Length.at(at),
            _ => admission.refused(code, at, Code::Profile),
        };
        let binding = admission.binding(scratch_limit, at)?;
        let mut writer = binding.restore(bytes, admission.stop).map_err(refuse)?;
        let mut scratch = String::new();
        for (i, &ending) in self.endings.iter().enumerate() {
            let end = match ending {
                1 => Ending::Lf,
                2 => Ending::CrLf,
                _ => Ending::None,
            };
            for j in 0..self.width {
                let cell = &self.cells[j * self.rows + i];
                let text = cell.value.text(&mut scratch);
                writer
                    .field(text, cell.quoted, (j + 1 == self.width).then_some(end))
                    .map_err(refuse)?;
            }
        }
        writer.finish().map_err(refuse)
    }

    fn reparse(
        &self,
        limits: &AssetLimits,
        bytes: &[u8],
        at: usize,
        admission: Source<'_>,
    ) -> Result<(), Error> {
        let mut scratch = String::new();
        let summary = admission.binding(limits.scratch, at)?.visit(
            bytes,
            false,
            admission.stop,
            |problem| admission.refused(problem.code(), at, Code::Profile),
            |field| {
                if field.row >= self.rows || field.column >= self.width {
                    return Err(Code::Profile.at(at));
                }
                let expected = &self.cells[field.column * self.rows + field.row];
                if expected.value.text(&mut scratch) != field.value
                    || expected.quoted != field.quoted
                {
                    return Err(Code::Profile.at(at));
                }
                Ok(())
            },
        )?;
        if (summary.records, summary.width.unwrap_or(0)) != (self.rows, self.width) {
            return Err(Code::Profile.at(at));
        }
        Ok(())
    }
}

impl AssetLimits {
    pub(super) fn table(
        &mut self,
        mut input: Decoder<'_, '_>,
        part: Option<TablePart>,
        source: &mut Vec<u8>,
        admission: Source<'_>,
    ) -> Result<(), Error> {
        let stop = admission.stop;
        let at = input.offset();
        let length = input.length(usize::MAX)?;
        let digest_at = input.offset();
        let digest = input.take(32)?;
        let rows_at = input.offset();
        let rows = input.length(usize::MAX)?;
        let width_at = input.offset();
        let width = input.length(usize::MAX)?;
        if (width == 0) != (rows == 0) {
            return Err(Code::Table.at(width_at));
        }
        let count = rows.checked_mul(width).ok_or_else(|| Code::Limit.at(at))?;
        if let Some(spec) = part {
            for (actual, expected, field) in [
                (length, spec.size, at),
                (rows, spec.rows, rows_at),
                (width, spec.width, width_at),
            ] {
                if actual != expected {
                    return Err(Code::Map.at(field));
                }
            }
        } else {
            debit(&mut self.assets.bytes, length, at)?;
            debit(&mut self.cells, count, at)?;
        }
        let mut local = *self;
        debit(&mut local.scratch, storage::<Cell<'_>>(count, at)?, at)?;
        let matrix = Matrix::parse(
            input,
            rows,
            width,
            stop,
            &admission.binding(local.scratch, at)?,
        )?;
        let start = source.len();
        source
            .try_reserve_exact(length)
            .map_err(|_reserve| Code::Limit.at(at))?;
        source.resize(start + length, 0);
        matrix.restore(&mut source[start..], at, admission, local.scratch)?;
        let bytes = &source[start..];
        verify(bytes, digest, digest_at, stop)?;
        matrix.reparse(&local, bytes, at, admission)
    }
}
