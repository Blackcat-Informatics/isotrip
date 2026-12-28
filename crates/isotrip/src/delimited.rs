// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Native matrix exchange and independent spelling recovery.

use super::Value;
use super::ledger::Column;
use super::routes::Side;
use super::{Code, Context, Failure, Gap, Method, Recipe, Result, Witness, once};
use isotrip_exchange::document::{items, string, tuple};
use isotrip_matrix::{Ending, Render, Spelling};
use std::borrow::Cow;

pub(super) use isotrip_matrix::Matrix;

#[derive(Debug)]
pub(super) struct Shape(String, Vec<Spelling>);

impl Shape {
    /// The `[name, [[flags, ending], ...]]` witness.
    fn read(value: Value) -> Option<Self> {
        let [name, rows] = tuple(value)?;
        let rows = items(rows, |row| {
            let [flags, ending] = tuple(row)?;
            let quoted = string(flags)?
                .bytes()
                .map(|flag| match flag {
                    b'0' => Some(false),
                    b'1' => Some(true),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            let ending = match ending.as_str()? {
                "lf" => Ending::Lf,
                "crlf" => Ending::CrLf,
                "none" => Ending::None,
                _ => return None,
            };
            Some(Spelling { quoted, ending })
        })?;
        Some(Self(string(name)?, rows))
    }

    fn value(&self) -> Value {
        let rows = self.1.iter().map(|row| {
            let flags: String = row
                .quoted
                .iter()
                .map(|&q| if q { '1' } else { '0' })
                .collect();
            let ending = match row.ending {
                Ending::CrLf => "crlf",
                Ending::Lf => "lf",
                Ending::None => "none",
            };
            Value::array([flags.as_str(), ending])
        });
        Value::Array(vec![self.0.as_str().into(), Value::array(rows)])
    }
}

fn shape_error() -> Failure {
    Code::Evidence.into()
}

impl Context<'_> {
    fn delimited(&self, bytes: &[u8], spelling: bool) -> Result<(Matrix, Vec<Spelling>)> {
        self.input(bytes)?;
        std::str::from_utf8(bytes).map_err(|_invalid| Code::Utf8)?;
        let binding = self.text_matrix()?;
        binding
            .read(bytes, spelling, self.stop)
            .map_err(|code| match code {
                isotrip_format::Code::Type => Code::Profile.into(),
                isotrip_format::Code::Excluded => Failure {
                    code: code.to_string(),
                    record: binding
                        .plan(isotrip_format::Direction::Read)
                        .ok()
                        .map(|plan| plan.pin().id.clone()),
                    offset: None,
                },
                _ => code.into(),
            })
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

    /// Render the canonical text or recover the admitted spelling.
    pub(super) fn render_text(&self, table: &Matrix, shape: Option<&Shape>) -> Result<Vec<u8>> {
        let binding = self.text_matrix()?;
        let render = match shape {
            Some(Shape(name, rows)) if name == &binding.controls().mapping.witness => {
                Render::Recover(rows)
            }
            Some(_) => return Err(shape_error()),
            None => Render::Matrix,
        };
        Ok(binding.write(table, render, self.stop)?)
    }

    pub(super) fn matrix_plan<'a>(
        &self,
        source: &'a [u8],
        control: &super::Control,
    ) -> Result<Recipe<'a>> {
        let binding = self.text_matrix()?;
        let mapping = &binding.controls().mapping;
        let (matrix, rows) = self.delimited(source, true)?;
        let mut missing = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            self.check()?;
            for (j, quoted) in row.quoted.iter().enumerate() {
                if *quoted != binding.canonical_quote(&matrix[i][j], i == 0 && j == 0, self.stop)? {
                    missing.push((i, Column::Cell(j)));
                }
            }
            if row.ending != binding.canonical_ending() {
                missing.push((i, Column::Ending));
            }
        }
        let shape = Shape(mapping.witness.clone(), rows);
        let primary = self.cells(&matrix)?;
        let exact = missing.is_empty();
        let cells = matrix
            .len()
            .checked_mul(matrix.first().map_or(0, Vec::len))
            .ok_or(Code::Limit)?;
        let mut residual = None;
        let mut exhausted = false;
        let mut method = None;
        for &candidate in &mapping.recovery {
            if !control.methods.contains(&candidate) || !self.methods.contains(&candidate) {
                continue;
            }
            if candidate == Method::Intrinsic && !exact {
                continue;
            }
            if matches!(candidate, Method::Intrinsic | Method::Residual) {
                match binding.check_replay(source, cells) {
                    Ok(()) => (),
                    Err(isotrip_format::Code::Limit) => {
                        exhausted = true;
                        continue;
                    }
                    Err(code) => return Err(code.into()),
                }
            }
            match candidate {
                Method::Residual => match self.write_shape(&shape) {
                    Ok(bytes) => residual = Some(Witness::residual(&mapping.witness, bytes)),
                    Err(error) if error.code == "E_LIMIT" => {
                        exhausted = true;
                        continue;
                    }
                    Err(error) => return Err(error),
                },
                Method::Irreversible if exact || !self.permits_loss(control, &mapping.spelling) => {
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
            Gap::intact(&mapping.cells),
            Gap::new(&mapping.spelling, missing, method),
        ];
        recipe.witness = match method {
            Some(Method::Residual) => residual,
            Some(Method::Archival) => Some(Witness::archive(&mapping.text, source)),
            _ => None,
        };
        Ok(recipe)
    }

    fn write_shape(&self, shape: &Shape) -> Result<Vec<u8>> {
        let bytes = self.written(&shape.value(), true)?;
        self.check_shape(&bytes)?;
        Ok(bytes)
    }

    fn check_shape(&self, bytes: &[u8]) -> Result<()> {
        let binding = self.matrix_binding()?;
        binding.check_product(bytes)?;
        binding.read(bytes, self.stop).map_err(|e| {
            if e.code() == isotrip_format::Code::Type {
                shape_error()
            } else {
                Failure::from(&e)
            }
        })?;
        Ok(())
    }

    pub(super) fn matrix_inverse<'a>(
        &self,
        primary: &[u8],
        method: Method,
        witness: Option<&'a [u8]>,
        delivered: &mut Side,
    ) -> Result<Cow<'a, [u8]>> {
        let mapping = self.mapping().ok_or(isotrip_format::Code::Capability)?;
        if !mapping.recovery.contains(&method) {
            return Err(Code::Loss.into());
        }
        let matrix = once(&mut delivered.matrix, || self.matrix(primary))?;
        match (method, witness) {
            (Method::Intrinsic, None) => self.render_text(matrix, None).map(Cow::Owned),
            (Method::Residual, Some(bytes)) => {
                self.check_shape(bytes)?;
                let shape = self.parse(bytes, Code::Evidence, Shape::read)?;
                self.render_text(matrix, Some(&shape)).map(Cow::Owned)
            }
            (Method::Archival, Some(bytes)) if self.delimited(bytes, false)?.0 == *matrix => {
                Ok(bytes.into())
            }
            _ => Err(shape_error()),
        }
    }

    /// The cells of a delimited source.
    pub(super) fn text_cells(&self, bytes: &[u8]) -> Result<Matrix> {
        Ok(self.delimited(bytes, false)?.0)
    }

    /// Compact `[[cell, ...], ...]` text of a matrix.
    pub(super) fn cells(&self, rows: &[Vec<String>]) -> Result<Vec<u8>> {
        self.matrix_binding()?
            .cells(rows, self.limits.bytes, self.stop)
            .map_err(|e| Failure::from(&e))
    }
}
