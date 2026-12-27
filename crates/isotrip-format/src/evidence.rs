// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Evidence for a structural comparison. Physical equality has no implicit claim.
use super::{Amounts, Cancellation, Code, Column, Digest, Pin, Quantity, Row, bounded, portable};
use isotrip_value::Model;

/// A loss entry for each omitted column covers every ordinal below the row count.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct Evidence {
    /// Mapping identity, including its definition pins by reference.
    pub mapping: Pin,
    /// Digest of the original bytes.
    pub input: Digest,
    /// Ordered source schema for reconstruction.
    pub schema: Vec<Column>,
    /// Number of rows actually visited.
    pub count: u64,
    /// Source column identities absent from the primary, in original order.
    pub omitted: Vec<String>,
    /// Digest of all original ordered cells, including nulls and repeated items.
    pub cells: Digest,
    /// Commitment to the primary.
    pub primary: Digest,
    /// Commitment to the residual, if required.
    pub witness: Option<Digest>,
}

impl Evidence {
    /// Encode the report and charge its publication and subsequent replay.
    /// The account already includes the source, primary and any witness.
    /// # Errors
    /// Reject invalid data, exhausted allowances or cancellation. Discard
    /// the account after a failure.
    pub fn publish(&self, left: &mut Amounts, stop: &Cancellation) -> Result<Vec<u8>, Code> {
        let bytes = bounded(self, left[Quantity::Product])?;
        for key in [Quantity::Product, Quantity::Input, Quantity::Decoded] {
            left.spend(key, bytes.len())
                .map_err(|_quantity| Code::Limit)?;
        }
        portable::charge(&bytes, left, stop)?;
        Ok(bytes)
    }
}

/// Only the original cells omitted at a single zero-based row ordinal.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct Residual {
    /// Ordinal in the input traversal.
    pub ordinal: u64,
    /// One cell for each omitted source column.
    pub cells: Row,
}
