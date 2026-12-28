// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Native matrix exchange and independent spelling recovery.

use super::ledger::Column;
use super::routes::Side;
use super::{Code, Context, Failure, Gap, Method, Recipe, Result, Witness, once};
use isotrip_exchange::document::{items, string, tuple};
use isotrip_model::csv_reader;
use purrdf_lex::json::Value;
use std::borrow::Cow;

pub(super) type Matrix = Vec<Vec<String>>;

/// The octets of `table` as CSV under `shape`: every separator and line
/// ending, and for each cell that `shape` does not leave bare, its two quotes
/// and one more octet for each quote it holds.
fn extent(table: &Matrix, shape: Option<&Shape>) -> usize {
    let rows = table.iter().enumerate().map(|(i, row)| {
        let pattern = shape.and_then(|shape| shape.1.get(i));
        let cells = row.iter().enumerate().map(|(j, cell)| {
            if pattern.is_some_and(|(flags, _)| flags.as_bytes().get(j) == Some(&b'0')) {
                cell.len()
            } else {
                cell.len() + 2 + cell.bytes().filter(|&b| b == b'"').count()
            }
        });
        let ending = match pattern.map_or("crlf", |(_, ending)| ending.as_ref()) {
            "crlf" => 2,
            "lf" => 1,
            _ => 0,
        };
        cells.sum::<usize>() + row.len().saturating_sub(1) + ending
    });
    rows.sum()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Shape(Cow<'static, str>, Vec<(String, Cow<'static, str>)>);

impl Shape {
    /// The `[name, [[flags, ending], ...]]` witness.
    fn read(value: Value) -> Option<Self> {
        let [name, rows] = tuple(value)?;
        let rows = items(rows, |row| {
            let [flags, ending] = tuple(row)?;
            Some((string(flags)?, string(ending)?.into()))
        })?;
        Some(Self(string(name)?.into(), rows))
    }

    fn value(&self) -> Value {
        let rows = self
            .1
            .iter()
            .map(|(flags, ending)| Value::array([flags.as_str(), ending.as_ref()]));
        Value::Array(vec![self.0.as_ref().into(), Value::array(rows)])
    }
}

fn shape_error() -> Failure {
    Code::Evidence.into()
}

impl Context<'_> {
    fn csv(&self, bytes: &[u8]) -> Result<(Matrix, Shape)> {
        self.input(bytes)?;
        let text = std::str::from_utf8(bytes).map_err(|_invalid| Code::Utf8)?;
        let mut reader = csv_reader(text, 1).map_err(|_grammar| Code::Profile)?;
        let mut table = Vec::new();
        let mut flags = Vec::new();
        let mut at = 0;
        let mut remaining = self.limits.items;
        for record in reader.records() {
            self.check()?;
            let record = record.map_err(|_csv| Code::Profile)?;
            remaining = remaining.checked_sub(record.len()).ok_or(Code::Limit)?;
            if record.is_empty()
                || table
                    .first()
                    .is_some_and(|r: &Vec<String>| r.len() != record.len())
            {
                return Err(Code::Profile.into());
            }
            let mut row = Vec::with_capacity(record.len());
            let mut quotes = String::with_capacity(record.len());
            for (i, cell) in record.iter().enumerate() {
                if i != 0 {
                    if bytes.get(at) != Some(&b',') {
                        return Err(Code::Profile.into());
                    }
                    at += 1;
                }
                if bytes.get(at) == Some(&b'"') {
                    quotes.push('1');
                    at += 2 + cell.bytes().filter(|&b| b == b'"').count();
                } else {
                    quotes.push('0');
                }
                at += cell.len();
                row.push(cell.to_owned());
            }
            let ending = match bytes.get(at..) {
                Some([b'\r', b'\n', ..]) => {
                    at += 2;
                    "crlf"
                }
                Some([b'\n', ..]) => {
                    at += 1;
                    "lf"
                }
                Some([]) => "none",
                _ => return Err(Code::Profile.into()),
            };
            table.push(row);
            flags.push((quotes, ending.into()));
        }
        if at != bytes.len() {
            return Err(Code::Profile.into());
        }
        Ok((table, Shape("csv-shape-1".into(), flags)))
    }

    fn matrix_binding(&self) -> Result<isotrip_tree::Binding> {
        let binding = self
            .file
            .unit
            .tree
            .ok_or(isotrip_format::Code::Capability)?;
        Ok(binding.within(isotrip_tree::Bounds {
            max_values: u32::try_from(self.limits.items).unwrap_or(u32::MAX),
            ..binding.bounds()
        }))
    }

    pub(super) fn matrix(&self, bytes: &[u8]) -> Result<Matrix> {
        self.input(bytes)?;
        self.matrix_binding()?
            .matrix(bytes, self.stop)
            .map_err(|e| {
                if e.code() == isotrip_format::Code::Type {
                    Code::Profile.into()
                } else {
                    Failure::from(&e)
                }
            })
    }

    /// CSV text of `table`, all cells quoted unless `shape` states otherwise.
    pub(super) fn render_csv(&self, table: &Matrix, shape: Option<&Shape>) -> Result<Vec<u8>> {
        if let Some(Shape(name, rows)) = shape
            && (name != "csv-shape-1" || rows.len() != table.len())
        {
            return Err(shape_error());
        }
        let mut out = Vec::with_capacity(extent(table, shape).min(self.limits.bytes));
        for (i, row) in table.iter().enumerate() {
            self.check()?;
            let pattern = shape.map(|shape| &shape.1[i]);
            if pattern.is_some_and(|(flags, _)| flags.len() != row.len()) {
                return Err(shape_error());
            }
            for (j, cell) in row.iter().enumerate() {
                if j > 0 {
                    out.push(b',');
                }
                match pattern.map_or(b'1', |(flags, _)| flags.as_bytes()[j]) {
                    b'1' => {
                        out.push(b'"');
                        for (n, part) in cell.split('"').enumerate() {
                            if n != 0 {
                                out.extend_from_slice(b"\"\"");
                            }
                            out.extend_from_slice(part.as_bytes());
                        }
                        out.push(b'"');
                    }
                    b'0' if !cell
                        .bytes()
                        .any(|b| matches!(b, b',' | b'"' | b'\n' | b'\r')) =>
                    {
                        out.extend_from_slice(cell.as_bytes());
                    }
                    _ => return Err(shape_error()),
                }
                self.input(&out)?;
            }
            match pattern.map_or("crlf", |(_, ending)| ending.as_ref()) {
                "crlf" => out.extend_from_slice(b"\r\n"),
                "lf" => out.push(b'\n'),
                "none" if i + 1 == table.len() => {}
                _ => return Err(shape_error()),
            }
        }
        let (reparsed, actual) = self.csv(&out)?;
        if reparsed != *table || shape.is_some_and(|expected| *expected != actual) {
            return Err(shape_error());
        }
        Ok(out)
    }

    pub(super) fn csv_plan<'a>(
        &self,
        source: &'a [u8],
        control: &super::Control,
    ) -> Result<Recipe<'a>> {
        let (matrix, shape) = self.csv(source)?;
        let mut missing = Vec::new();
        for (i, (flags, ending)) in shape.1.iter().enumerate() {
            for (j, flag) in flags.bytes().enumerate() {
                if flag == b'0' {
                    missing.push((i, Column::Cell(j)));
                }
            }
            if ending != "crlf" {
                missing.push((i, Column::Ending));
            }
        }
        let primary = self.cells(&matrix)?;
        let exact = missing.is_empty();
        let mut residual = None;
        let mut exhausted = false;
        let mut method = None;
        for candidate in super::ORDER {
            if !control.methods.contains(&candidate) || !self.methods.contains(&candidate) {
                continue;
            }
            match candidate {
                Method::Intrinsic if !exact => continue,
                Method::Residual => match self.written(&shape.value(), true) {
                    Ok(bytes) => residual = Some(Witness::residual("csv-shape-1", bytes)),
                    Err(error) if error.code == "E_LIMIT" => {
                        exhausted = true;
                        continue;
                    }
                    Err(error) => return Err(error),
                },
                Method::Irreversible if exact || !self.permits_loss(control, "csv-syntax") => {
                    continue;
                }
                _ => {}
            }
            method = Some(candidate);
            break;
        }
        if method.is_none() && exhausted {
            return Err(Code::Limit.into());
        }
        let mut recipe = Recipe::new(primary.into(), method);
        recipe.gaps = vec![
            Gap::intact("cells"),
            Gap::new("csv-syntax", missing, method),
        ];
        recipe.witness = match method {
            Some(Method::Residual) => residual,
            Some(Method::Archival) => Some(Witness::archive("csv-rect", source)),
            _ => None,
        };
        Ok(recipe)
    }

    pub(super) fn csv_inverse<'a>(
        &self,
        primary: &[u8],
        method: Method,
        witness: Option<&'a [u8]>,
        delivered: &mut Side,
    ) -> Result<Cow<'a, [u8]>> {
        let matrix = once(&mut delivered.matrix, || self.matrix(primary))?;
        match (method, witness) {
            (Method::Intrinsic, None) => self.render_csv(matrix, None).map(Cow::Owned),
            (Method::Residual, Some(bytes)) => {
                let shape = self.parse(bytes, Code::Evidence, Shape::read)?;
                self.render_csv(matrix, Some(&shape)).map(Cow::Owned)
            }
            (Method::Archival, Some(bytes)) if self.csv(bytes)?.0 == *matrix => Ok(bytes.into()),
            _ => Err(shape_error()),
        }
    }

    /// The cells of CSV `bytes`.
    pub(super) fn csv_cells(&self, bytes: &[u8]) -> Result<Matrix> {
        Ok(self.csv(bytes)?.0)
    }

    /// Compact `[[cell, ...], ...]` text of a matrix.
    pub(super) fn cells(&self, rows: &[Vec<String>]) -> Result<Vec<u8>> {
        self.matrix_binding()?
            .cells(rows, self.limits.bytes, self.stop)
            .map_err(|e| Failure::from(&e))
    }
}
