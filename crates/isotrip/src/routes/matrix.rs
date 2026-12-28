// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The Arrow matrix binding preserves the ordered scalar sequence in every cell.

use super::{Code, Context, Failure, Result};
use crate::Control;
use crate::delimited::Matrix;
use isotrip_columnar::Error;
use isotrip_format::{Direction, MatrixMapping};

fn matrix_failure(error: Error) -> Failure {
    match error {
        Error::Cancelled(_) => Code::Cancel,
        Error::Limit(_) => Code::Limit,
        Error::Excluded(..) | Error::Unsupported(_) | Error::Annotation(_) => return error.into(),
        Error::Contract(code) => return code.into(),
        Error::Utf8(_) => Code::Utf8,
        Error::Profile(_) => Code::Profile,
        Error::Invalid(_) | Error::Ipc(_) | Error::Parquet(_) => Code::Table,
    }
    .into()
}

impl Context<'_> {
    fn selected_matrix(&self) -> Result<&isotrip_matrix::Binding> {
        self.file
            .unit
            .matrix
            .ok_or_else(|| isotrip_format::Code::Capability.into())
    }

    pub(crate) fn text_matrix(&self) -> Result<isotrip_matrix::Binding> {
        Ok(self
            .selected_matrix()?
            .within(self.limits.bytes, self.limits.items))
    }

    pub(crate) fn mapping(&self) -> Option<&MatrixMapping> {
        self.file.unit.matrix.map(|b| &b.controls().mapping)
    }

    pub(crate) fn spelling(&self, control: &Control) -> Option<&MatrixMapping> {
        self.mapping().filter(|m| {
            m.forward == control.route && m.text == control.from && m.sequences == control.to
        })
    }

    /// A supplied text definition can change cell boundaries without changing
    /// either endpoint name. Installed mappings retain their standard reports.
    pub(crate) fn matrix_commitment(&self, control: &Control) -> Result<Option<String>> {
        if !matches!(
            self.matrix_route(control)?,
            Some(Flow::Project | Flow::Render)
        ) {
            return Ok(None);
        }
        let pin = self.selected_matrix()?.plan(Direction::Read)?.pin();
        Ok((pin != &isotrip_matrix::installed().alias().pin)
            .then(|| crate::commitment(&thin_rust_hex::encode(&pin.digest))))
    }

    pub(crate) fn matrix_route(&self, c: &Control) -> Result<Option<Flow>> {
        let Some(m) = self.mapping() else {
            return Ok(None);
        };
        let (a, b) = (&c.from, &c.to);
        let flow = if c.route == m.forward && (a, b) == (&m.text, &m.sequences) {
            Flow::Project
        } else if c.route == m.reverse && (a, b) == (&m.sequences, &m.text) {
            Flow::Render
        } else if c.route == m.columns
            && ((a, b) == (&m.batches, &m.sequences) || (a, b) == (&m.sequences, &m.batches))
        {
            Flow::Columns
        } else {
            return Ok(None);
        };
        let tree = self
            .file
            .unit
            .tree
            .ok_or(isotrip_format::Code::Capability)?;
        tree.plan(Direction::Read)?;
        tree.plan(Direction::Write)?;
        match flow {
            Flow::Columns => {
                self.batches?;
            }
            Flow::Project | Flow::Render => {
                self.selected_matrix()?.plan(Direction::Write)?;
            }
        }
        Ok(Some(flow))
    }

    pub(super) fn read_table(&self, format: &str, bytes: &[u8]) -> Result<Matrix> {
        self.input(bytes)?;
        let binding = self.selected_matrix()?;
        let m = &binding.controls().mapping;
        if format == m.sequences {
            self.matrix(bytes)
        } else if format == m.batches {
            self.batches?
                .read(
                    bytes,
                    binding.limits(self.limits.bytes, self.limits.items),
                    self.stop,
                )
                .map_err(matrix_failure)
        } else {
            Err(Code::Route.into())
        }
    }

    /// Render the opposite endpoint of the batch mapping.
    pub(super) fn columnar_matrix(&self, table: &Matrix, format: &str) -> Result<Vec<u8>> {
        let binding = self.selected_matrix()?;
        let m = &binding.controls().mapping;
        if format == m.sequences {
            self.batches?
                .write(
                    table,
                    binding.limits(self.limits.bytes, self.limits.items),
                    self.stop,
                )
                .map_err(matrix_failure)
        } else if format == m.batches {
            self.cells(table)
        } else {
            Err(Code::Route.into())
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Project,
    Render,
    Columns,
}
