// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The Arrow matrix binding preserves the ordered scalar sequence in every cell.

use super::{Code, Context, Failure, Result};
use crate::csv::Matrix;
use isotrip_columnar::{Error, read_matrix, write_matrix};
use isotrip_profile::{Amounts, Quantity};

fn matrix_failure(error: &Error) -> Failure {
    match error {
        Error::Cancelled(_) => Code::Cancel,
        Error::Limit(_) => Code::Limit,
        Error::Excluded(..) | Error::Unsupported(_) | Error::Annotation(_) => Code::Route,
        Error::Contract(code) => return (*code).into(),
        Error::Utf8(_) => Code::Utf8,
        Error::Profile(_) => Code::Profile,
        Error::Invalid(_) | Error::Ipc(_) | Error::Parquet(_) => Code::Table,
    }
    .into()
}

impl Context<'_> {
    fn matrix_limits(&self) -> Amounts {
        let mut limits = Amounts::default();
        for q in [Quantity::Input, Quantity::Decoded, Quantity::Product] {
            limits.set(q, self.limits.bytes);
        }
        for q in [Quantity::Rows, Quantity::Cells] {
            limits.set(q, self.limits.items);
        }
        limits
    }

    pub(super) fn read_table(&self, format: &str, bytes: &[u8]) -> Result<Matrix> {
        self.input(bytes)?;
        match format {
            "json-matrix" => self.matrix(bytes),
            "arrow-matrix-1" => read_matrix(bytes, self.matrix_limits(), self.stop)
                .map_err(|error| matrix_failure(&error)),
            _ => Err(Code::Route.into()),
        }
    }

    /// Write `table`, read from `format`, in the opposite matrix format.
    pub(super) fn columnar_matrix(&self, table: &Matrix, format: &str) -> Result<Vec<u8>> {
        match format {
            "json-matrix" => write_matrix(table, self.matrix_limits(), self.stop)
                .map_err(|error| matrix_failure(&error)),
            "arrow-matrix-1" => self.cells(table),
            _ => Err(Code::Route.into()),
        }
    }
}
