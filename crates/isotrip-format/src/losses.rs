// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The losses that a conversion can state: their codes, their meaning and the
//! targets that can realize them.
use super::contract::{Record, RecordChoice};
use super::{Amounts, Cancellation, Code, Pin, Quantity, RecordPlan, Registry, Storage, Store};
use isotrip_value::Model;
use std::{collections::BTreeSet, sync::Arc};

/// One loss that an operation of a conversion can find.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Model)]
pub enum ConversionLoss {
    /// The bytes and the membership of a source asset.
    Asset,
    /// The kind of an RDF term.
    Term,
    /// The datatype of a literal.
    Datatype,
    /// The language tag of a literal.
    Language,
    /// The base direction of a literal.
    Direction,
    /// A named graph without an assertion.
    EmptyGraph,
    /// The structure of a triple term.
    TripleTerm,
    /// An assertion that no selected field carries.
    Unmapped,
    /// The subject and the graph of a record.
    Identity,
    /// The absence of a value.
    Missing,
    /// The types and the nullability of the fields.
    Schema,
    /// A null cell.
    Null,
    /// The boundaries and the nulls of a list cell.
    List,
    /// The spelling of a decimal value.
    Scale,
}

/// The kind of distinction that a loss takes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
pub enum Distinction {
    /// Between two files or two sets of assets.
    Physical,
    /// Between two spellings.
    Lexical,
    /// Between two datatypes.
    Datatype,
    /// Between two contexts of a reading, such as its language.
    Contextual,
    /// Between two structures.
    Structural,
}

/// The model of a target that can realize a loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
pub enum LossTarget {
    /// A physical table with typed columns.
    Rows,
    /// Named records as text or as an ordered document.
    Records,
    /// An RDF dataset.
    Dataset,
}

impl LossTarget {
    /// The target that a definition with `storage` is, or `None` for a model to
    /// which no conversion loses anything.
    #[must_use]
    pub const fn of(storage: &Storage) -> Option<Self> {
        match storage {
            Storage::Rows(_) => Some(Self::Rows),
            Storage::Matrix(_) | Storage::Tree(_) => Some(Self::Records),
            Storage::Dataset(_) => Some(Self::Dataset),
            _ => None,
        }
    }
}

/// The code and the meaning of one loss.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct LossRule {
    /// The loss that the rule states.
    pub loss: ConversionLoss,
    /// Its code in a report: lower-case ASCII letters, digits and hyphens.
    pub code: String,
    /// Its meaning in a report.
    pub note: String,
    /// The kind of distinction that it takes away.
    pub distinction: Distinction,
    /// The targets that can realize it. Another target is refused where a
    /// conversion to it needs this loss.
    pub targets: BTreeSet<LossTarget>,
}

/// The losses that the conversions of one receiver can state.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct LossSpec {
    /// Declaration language edition.
    pub language: u8,
    /// Each stated loss once. A loss without a rule is refused.
    pub losses: Vec<LossRule>,
}

impl LossSpec {
    /// The rule of `loss` for `target`, if the definition admits it there.
    #[must_use]
    pub fn rule(&self, loss: ConversionLoss, target: LossTarget) -> Option<&LossRule> {
        self.losses
            .iter()
            .find(|rule| rule.loss == loss && rule.targets.contains(&target))
    }

    /// The rule that states `code`.
    #[must_use]
    pub fn stated(&self, code: &str) -> Option<&LossRule> {
        self.losses.iter().find(|rule| rule.code == code)
    }
}

impl Record for LossSpec {
    fn validate(&self, left: &mut Amounts) -> Result<(), Code> {
        left.spend(Quantity::Fields, self.losses.len())
            .map_err(|_quantity| Code::Limit)?;
        let losses: BTreeSet<_> = self.losses.iter().map(|rule| rule.loss).collect();
        let codes: BTreeSet<_> = self.losses.iter().map(|rule| &rule.code).collect();
        let spelled = |code: &str| {
            !code.is_empty()
                && code
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        if self.language != 1
            || losses.len() != self.losses.len()
            || codes.len() != self.losses.len()
            || !self
                .losses
                .iter()
                .all(|rule| spelled(&rule.code) && !rule.note.is_empty())
        {
            return Err(Code::Schema);
        }
        Ok(())
    }
}

/// The loss definition of one receiver.
pub type LossPlan = RecordChoice<LossSpec>;

impl Registry {
    /// Select the definition of the losses of a conversion.
    /// # Errors
    /// Refuse a second selection, an invalid pin, a malformed record, an
    /// exhausted budget and cancellation.
    pub fn select_losses(
        &mut self,
        pin: &Pin,
        store: &Store,
        left: &mut Amounts,
        stop: &Cancellation,
    ) -> Result<(), Code> {
        if self.losses.is_some() {
            return Err(Code::Conflict);
        }
        self.losses = Some(Arc::new(RecordPlan::open(pin, store, left, stop)?));
        Ok(())
    }

    /// The loss definition of this receiver.
    #[must_use]
    pub fn losses(&self) -> LossPlan {
        RecordChoice::new(self.losses.as_ref(), super::shipped::losses)
    }
}
