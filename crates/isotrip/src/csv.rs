// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Native matrix exchange and independent spelling recovery.

use super::{Code, Context, Failure, Gap, Method, Recipe, Result, Witness};
use isotrip_model::csv_reader;
use serde::{Deserialize, Serialize};

pub(super) type Matrix = Vec<Vec<String>>;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Shape(String, Vec<(String, String)>);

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
            let mut row = Vec::new();
            let mut quotes = String::new();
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
            flags.push((quotes, ending.to_owned()));
        }
        if at != bytes.len() {
            return Err(Code::Profile.into());
        }
        Ok((table, Shape("csv-shape-1".to_owned(), flags)))
    }

    pub(super) fn matrix(&self, bytes: &[u8]) -> Result<Matrix> {
        let rows: Matrix = self.parse(bytes, Code::Profile)?;
        let width = rows.first().map_or(0, Vec::len);
        if rows.iter().any(|row| width == 0 || row.len() != width) {
            return Err(Code::Profile.into());
        }
        Ok(rows)
    }

    fn render_csv(&self, table: &Matrix, shape: Option<&Shape>) -> Result<Vec<u8>> {
        if let Some(Shape(name, rows)) = shape
            && (name != "csv-shape-1" || rows.len() != table.len())
        {
            return Err(shape_error());
        }
        let mut out = Vec::new();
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
                        for ch in cell.bytes() {
                            if ch == b'"' {
                                out.push(ch);
                            }
                            out.push(ch);
                        }
                        out.push(b'"');
                    }
                    b'0' if !cell.contains([',', '"', '\n', '\r']) => {
                        out.extend_from_slice(cell.as_bytes());
                    }
                    _ => return Err(shape_error()),
                }
                self.input(&out)?;
            }
            match pattern.map_or("crlf", |(_, ending)| ending.as_str()) {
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

    pub(super) fn csv_plan(&self, source: &[u8], control: &super::Control) -> Result<Recipe> {
        let (matrix, shape) = self.csv(source)?;
        let mut missing = Vec::new();
        for (i, (flags, ending)) in shape.1.iter().enumerate() {
            for (j, flag) in flags.bytes().enumerate() {
                if flag == b'0' {
                    missing.push(vec![i.to_string(), j.to_string()]);
                }
            }
            if ending != "crlf" {
                missing.push(vec![i.to_string(), "ending".to_owned()]);
            }
        }
        let primary = self.json(&matrix)?;
        self.matrix(&primary)?;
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
                Method::Residual => {
                    let encoded = self.pretty(&shape).and_then(|bytes| {
                        self.parse::<Shape>(&bytes, Code::Evidence)?;
                        Ok(bytes)
                    });
                    match encoded {
                        Ok(bytes) => residual = Some(Witness::residual("csv-shape-1", bytes)),
                        Err(error) if error.code == "E_LIMIT" => {
                            exhausted = true;
                            continue;
                        }
                        Err(error) => return Err(error),
                    }
                }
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
        let mut recipe = Recipe::new(primary, method);
        recipe.gaps = vec![
            Gap::intact("cells"),
            Gap::new("csv-syntax", missing, method),
        ];
        recipe.witness = match method {
            Some(Method::Residual) => residual,
            Some(Method::Archival) => Some(Witness::archive("csv-rect", source.to_vec())),
            _ => None,
        };
        Ok(recipe)
    }

    pub(super) fn csv_inverse(
        &self,
        primary: &[u8],
        method: Method,
        witness: Option<&[u8]>,
    ) -> Result<Vec<u8>> {
        let matrix = self.matrix(primary)?;
        match (method, witness) {
            (Method::Intrinsic, None) => self.render_csv(&matrix, None),
            (Method::Residual, Some(bytes)) => {
                let shape = self.parse(bytes, Code::Evidence)?;
                self.render_csv(&matrix, Some(&shape))
            }
            (Method::Archival, Some(bytes)) if self.csv(bytes)?.0 == matrix => Ok(bytes.to_vec()),
            _ => Err(shape_error()),
        }
    }

    pub(super) fn check_csv(&self, source: &[u8], primary: &[u8]) -> Result<()> {
        if self.csv(source)?.0 != self.matrix(primary)? {
            return Err(Code::Loss.into());
        }
        Ok(())
    }

    pub(super) fn matrix_csv(&self, source: &[u8]) -> Result<Vec<u8>> {
        self.render_csv(&self.matrix(source)?, None)
    }

    pub(super) fn csv_matrix(&self, source: &[u8]) -> Result<Vec<u8>> {
        self.json(&self.csv(source)?.0)
    }
}
