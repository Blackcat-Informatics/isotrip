// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The host links byte operations. Neither a declaration nor a semantic
//! interpreter supplies executable code.
use super::{
    Amounts, Cancellation, Code, Column, Direction, FormatSpec, Plan, Registry, Row, Table,
};
use std::sync::Arc;

/// A receiver's implementations of the operations in its registry.
pub trait Tables {
    /// Read and check a structural table under an exact plan.
    /// # Errors
    /// Refuse a missing operation, a mismatched schema, bad data or exhausted resources.
    fn read(
        &self,
        reader: &Plan,
        columns: &[Column],
        bytes: &[u8],
        limits: Amounts,
        stop: &Cancellation,
    ) -> Result<Table, Code>;

    /// Write, reopen and compare every value.
    /// # Errors
    /// Refuse incompatible plans, mismatched values, invalid cells or exhausted resources.
    fn write(
        &self,
        pair: &Directions,
        columns: &[Column],
        rows: &[Row],
        limits: Amounts,
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Code>;
}

/// A writer and its compatible reader, compiled together under one authority.
#[derive(Debug, Clone)]
pub struct Directions {
    reader: Plan,
    writer: Plan,
}

impl Directions {
    /// Compile both directions before accepting any bytes.
    /// # Errors
    /// Reject an unsupported operation or a reader that cannot reopen the writer's output.
    pub fn compile(registry: &Registry, spec: impl Into<Arc<FormatSpec>>) -> Result<Self, Code> {
        let spec = spec.into();
        let reader = registry.compile(Arc::clone(&spec), Direction::Read)?;
        let writer = registry.compile(spec, Direction::Write)?;
        writer.check_reopen(&reader)?;
        Ok(Self { reader, writer })
    }

    /// Check the same declaration under this receiver's capabilities.
    /// # Errors
    /// Refuse a withdrawn operation or incompatible reader.
    pub fn reauthorize(&self, registry: &Registry) -> Result<Self, Code> {
        Self::compile(registry, self.reader.definition())
    }
    /// The checked reader.
    #[must_use]
    pub const fn reader(&self) -> &Plan {
        &self.reader
    }

    /// The checked writer.
    #[must_use]
    pub const fn writer(&self) -> &Plan {
        &self.writer
    }
}
