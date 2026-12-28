// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The storage of the models over octets and the typed operands of their operations.

use super::{Algorithm, Code, Disposition, Feature};
use isotrip_value::Model;
use std::collections::BTreeSet;

/// The storage of the model of opaque octets.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct OctetsBinding {
    /// Ordered traversal. An empty sequence withdraws this direction.
    pub read: Vec<Algorithm>,
    /// Outer to inner operations for one generated representation.
    pub write: Vec<Algorithm>,
    /// Features refused by the publisher before consulting the receiver.
    pub exclusions: BTreeSet<Feature>,
    /// Operands of the member sequence. Present exactly where a chain holds it.
    pub members: Option<MemberSequence>,
}

/// The storage of the model of ordered lines of UTF-8 text.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct LinesBinding {
    /// Ordered traversal. An empty sequence withdraws this direction.
    pub read: Vec<Algorithm>,
    /// Outer to inner operations for one generated representation.
    pub write: Vec<Algorithm>,
    /// Features refused by the publisher before consulting the receiver.
    pub exclusions: BTreeSet<Feature>,
    /// Operands of the framing of lines.
    pub framing: LineFraming,
}

/// Operands of a sequence of compressed members. Whether a reader admits more
/// than one member is [`super::Feature::FurtherMember`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub struct MemberSequence {
    /// Compression level of the writer, 0 (stored) to 9 (densest).
    pub level: u8,
    /// What a reader does with the extra field, name, comment and time of each
    /// member header. [`Disposition::Skip`] validates the header and drops
    /// them. [`Disposition::Refuse`] refuses a member that has the flag of one
    /// of the first three set or a time other than zero. The writer emits none
    /// of them. The text flag, the extra flags octet and the system octet are
    /// hints of the encoder and are kept under neither disposition.
    pub metadata: Disposition,
}

impl MemberSequence {
    /// Check the range of each operand.
    /// # Errors
    /// Refuse a level above 9 with [`Code::Schema`], and [`Disposition::Read`]
    /// with [`Code::Capability`] because no operation uses the values.
    pub const fn check(self) -> Result<(), Code> {
        if self.level > 9 {
            Err(Code::Schema)
        } else if matches!(self.metadata, Disposition::Read) {
            Err(Code::Capability)
        } else {
            Ok(())
        }
    }
}

/// Operands of the framing of UTF-8 text as ordered lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub struct LineFraming {
    /// The ASCII octet that ends a line and stays part of it.
    pub separator: u8,
}

impl LineFraming {
    /// Check the range of each operand.
    /// # Errors
    /// Refuse a separator outside ASCII, which could divide a UTF-8 sequence.
    pub const fn check(self) -> Result<(), Code> {
        if self.separator.is_ascii() {
            Ok(())
        } else {
            Err(Code::Schema)
        }
    }
}
