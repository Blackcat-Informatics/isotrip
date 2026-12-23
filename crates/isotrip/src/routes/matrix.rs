// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The Arrow matrix binding preserves the ordered scalar sequence in every cell.

use super::{Code, Context, Control, Failure, Result, equal};
use crate::csv::Matrix;
use isotrip_columnar::{Error, read_matrix, write_matrix};
use isotrip_profile::{Amounts, Quantity};

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::Cancelled(_) => Code::Cancel,
            Error::Limit(_) => Code::Limit,
            Error::Unsupported(_) => Code::Route,
            Error::Utf8(_) => Code::Utf8,
            Error::Profile(_) => Code::Profile,
            Error::Invalid(_) | Error::Ipc(_) | Error::Parquet(_) => Code::Table,
        }
        .into()
    }
}

impl Context<'_> {
    fn matrix_limits(&self) -> Amounts {
        let mut limits = Amounts::default();
        for q in [Quantity::Input, Quantity::Decoded, Quantity::Product] {
            limits[q] = self.limits.bytes;
        }
        for q in [Quantity::Rows, Quantity::Cells] {
            limits[q] = self.limits.items;
        }
        limits
    }

    fn read_table(&self, format: &str, bytes: &[u8]) -> Result<Matrix> {
        self.input(bytes)?;
        match format {
            "json-matrix" => self.matrix(bytes),
            "arrow-matrix-1" => Ok(read_matrix(bytes, self.matrix_limits(), self.stop)?),
            _ => Err(Code::Route.into()),
        }
    }

    pub(super) fn columnar_matrix(&self, source: &[u8], format: &str) -> Result<Vec<u8>> {
        let table = self.read_table(format, source)?;
        match format {
            "json-matrix" => Ok(write_matrix(&table, self.matrix_limits(), self.stop)?),
            "arrow-matrix-1" => self.json(&table),
            _ => Err(Code::Route.into()),
        }
    }

    pub(super) fn matrix_equal(
        &self,
        c: &Control,
        source: &[u8],
        other: &[u8],
        target: &str,
    ) -> Result<()> {
        equal(self.read_table(&c.from, source)? == self.read_table(target, other)?)
    }
}
