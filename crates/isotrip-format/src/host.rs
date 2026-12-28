// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The host links byte operations. Neither a declaration nor a semantic
//! interpreter supplies executable code.
use super::{
    Alias, Amounts, Cancellation, Code, Column, Direction, FormatSpec, Plan, Registry, Row, Table,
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

/// The available directions of one document registration. A missing reader
/// also withdraws the directions that must reopen their products.
#[derive(Debug)]
pub struct Traversals {
    alias: Alias,
    reader: Option<Plan>,
    writer: Option<Plan>,
    edit: Option<Plan>,
}

impl Traversals {
    /// Compile each available direction and require a matching reader for writes.
    /// # Errors
    /// Reject an incompatible registration or invalid traversal.
    pub fn compile(registry: &Registry, alias: Alias, spec: Arc<FormatSpec>) -> Result<Self, Code> {
        let compile = |spec, direction| match registry.compile(spec, direction) {
            Ok(plan) => Ok(Some(plan)),
            Err(Code::Capability) => Ok(None),
            Err(code) => Err(code),
        };
        let reader = compile(Arc::clone(&spec), Direction::Read)?;
        let (writer, edit) = if let Some(read) = &reader {
            read.check_alias(&alias)?;
            let writer = compile(Arc::clone(&spec), Direction::Write)?;
            if let Some(write) = &writer {
                write.check_reopen(read)?;
            }
            let edit = if spec.storage.edit().is_empty() {
                None
            } else {
                compile(spec, Direction::Edit)?
            };
            (writer, edit)
        } else {
            (None, None)
        };
        Ok(Self {
            alias,
            reader,
            writer,
            edit,
        })
    }

    /// The name, media and original storage pin of this registration.
    #[must_use]
    pub fn alias(&self) -> &Alias {
        &self.alias
    }

    /// Select one admitted direction.
    /// # Errors
    /// Refuse a direction withdrawn by the definition or receiver.
    pub fn plan(&self, direction: Direction) -> Result<&Plan, Code> {
        match direction {
            Direction::Read => self.reader.as_ref(),
            Direction::Write => self.writer.as_ref(),
            Direction::Edit => self.edit.as_ref(),
        }
        .ok_or(Code::Capability)
    }

    /// Admit an exact copy of an already checked document.
    /// # Errors
    /// Refuse a missing writer or a copy larger than the receiver permits.
    pub fn check_product(&self, bytes: &[u8], limits: &Amounts) -> Result<(), Code> {
        self.plan(Direction::Write)?;
        if bytes.len() > limits[super::Quantity::Product] {
            return Err(Code::Limit);
        }
        Ok(())
    }
}
