// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Pinned, closed requests for interpreted row transfers.
use super::{
    Algorithm, Amounts, Cancellation, Code, Method, Pin, Quantity, Registry, Store, artifact, load,
};
use isotrip_value::Model;
use std::{
    collections::BTreeSet,
    sync::{Arc, LazyLock},
};

/// Member names for a closed request. Each role has one distinct name.
#[derive(Clone, Debug, PartialEq, Eq, Model)]
pub struct ContractFields {
    /// Language discriminator.
    pub language: String,
    /// Stage discriminator.
    pub stage: String,
    /// Mapping name.
    pub mapping: String,
    /// Commitment to the complete input.
    pub input: String,
    /// Ordered interpretation and storage pins.
    pub context: String,
    /// Comparison domain.
    pub scope: String,
    /// Required features in the primary.
    pub forward: String,
    /// Return comparator.
    pub recover: String,
    /// Requested recovery methods.
    pub methods: String,
    /// Explicit return waivers.
    pub allow_loss: String,
    /// Distinctions outside comparison.
    pub exclusions: String,
    /// Related control commitment, null for a row transfer.
    pub control: String,
}

/// A reversible row contract. The two exclusion labels denote physical
/// representation and lexical spelling in that order. All mapped values
/// must return, even when the primary omits them.
#[derive(Clone, Debug, PartialEq, Eq, Model)]
pub struct ContractSpec {
    /// Structural language edition.
    pub language: u8,
    /// Operation that admits this record.
    pub read: Algorithm,
    /// Member assignment for the entire request.
    pub fields: ContractFields,
    /// Required language discriminator in the request.
    pub discriminator: String,
    /// Required contract stage discriminator.
    pub stage: String,
    /// Name for the complete ordered row domain.
    pub scope: String,
    /// Labels for physical and lexical exclusions.
    pub exclusions: Vec<String>,
    /// Request spellings for recovery methods, independent of local permission names.
    pub vocabulary: Vec<(String, Method)>,
    /// Methods the request may name. The host must authorize them separately.
    pub methods: BTreeSet<Method>,
    /// Whether the empty waiver list may be omitted.
    pub omit_empty_waivers: bool,
}

impl ContractSpec {
    /// Definition of the installed preservation request.
    #[must_use]
    pub fn rows() -> Self {
        Self {
            language: 1,
            read: Algorithm::ClosedRecord,
            fields: ContractFields {
                language: "language".into(),
                stage: "stage".into(),
                mapping: "mapping".into(),
                input: "input".into(),
                context: "context".into(),
                scope: "scope".into(),
                forward: "forward".into(),
                recover: "recover".into(),
                methods: "methods".into(),
                allow_loss: "allowLoss".into(),
                exclusions: "exclusions".into(),
                control: "control".into(),
            },
            discriminator: "isotrip-ledger-1".into(),
            stage: "stageContract".into(),
            scope: "rows".into(),
            exclusions: vec!["Physical".into(), "Lexical".into()],
            vocabulary: Method::PERMISSIONS
                .map(|(name, method)| (name.into(), method))
                .into(),
            methods: Method::PERMISSIONS
                .into_iter()
                .map(|(_, method)| method)
                .collect(),
            omit_empty_waivers: false,
        }
    }

    fn check(&self, left: &mut Amounts) -> Result<(), Code> {
        let f = &self.fields;
        let names = [
            &f.language,
            &f.stage,
            &f.mapping,
            &f.input,
            &f.context,
            &f.scope,
            &f.forward,
            &f.recover,
            &f.methods,
            &f.allow_loss,
            &f.exclusions,
            &f.control,
        ];
        left.spend(Quantity::Fields, names.len())
            .map_err(|_q| Code::Limit)?;
        if self.language != 1
            || self.read != Algorithm::ClosedRecord
            || self.methods.is_empty()
            || self.vocabulary.len() > Method::PERMISSIONS.len()
            || self
                .vocabulary
                .iter()
                .enumerate()
                .any(|(i, (label, method))| {
                    self.vocabulary[..i]
                        .iter()
                        .any(|(other, known)| other == label || known == method)
                })
            || !self
                .methods
                .iter()
                .all(|m| self.vocabulary.iter().any(|(_, known)| m == known))
            || names
                .iter()
                .enumerate()
                .any(|(i, name)| names[..i].contains(name))
            || self.exclusions.len() != 2
            || self.exclusions[0] == self.exclusions[1]
            || names
                .into_iter()
                .chain([&self.scope, &self.stage, &self.discriminator])
                .chain(&self.exclusions)
                .chain(self.vocabulary.iter().map(|(key, _)| key))
                .any(|s| s.is_empty() || s.chars().any(char::is_control))
        {
            return Err(Code::Schema);
        }
        Ok(())
    }
}

/// A checked declaration and its exact portable identity.
#[derive(Debug)]
#[non_exhaustive]
pub struct ContractPlan {
    /// Exact declaration required for replay.
    pub pin: Pin,
    /// Checked request structure and admission rules.
    pub rules: ContractSpec,
}

impl ContractPlan {
    fn open(
        pin: &Pin,
        store: &Store,
        left: &mut Amounts,
        stop: &Cancellation,
    ) -> Result<Self, Code> {
        let spec: ContractSpec = load(pin, store, left, stop)?;
        spec.check(left)?;
        Ok(Self {
            pin: pin.clone(),
            rules: spec,
        })
    }
}

static INSTALLED: LazyLock<Result<ContractPlan, Code>> = LazyLock::new(|| {
    let (pin, bytes) = artifact(
        "https://isotrip.dev/contract/rows",
        "1",
        &ContractSpec::rows(),
    )?;
    let store = Store::from([(pin.clone(), bytes)]);
    let mut left = Amounts::PORTABLE;
    ContractPlan::open(&pin, &store, &mut left, &Cancellation::default())
});

impl Registry {
    /// Select a receiver-authorized request grammar and charge the declaration.
    /// Check operation availability when resolving [`Self::row_contract`] so
    /// unrelated directions remain discoverable after capability withdrawal.
    /// # Errors
    /// Refuse conflicting selections, invalid pins,
    /// malformed records, exhausted budgets and cancellation.
    pub fn select_contract(
        &mut self,
        pin: &Pin,
        store: &Store,
        left: &mut Amounts,
        stop: &Cancellation,
    ) -> Result<(), Code> {
        if self.contract.is_some() {
            return Err(Code::Conflict);
        }
        let plan = ContractPlan::open(pin, store, left, stop)?;
        self.contract = Some(Arc::new(plan));
        Ok(())
    }

    fn require_contract(&self, plan: &ContractPlan) -> Result<(), Code> {
        if !self.contracts().any(|op| op.algorithm == plan.rules.read) {
            return Err(Code::Capability);
        }
        Ok(())
    }

    /// Resolve the current request definition under the active capabilities.
    /// # Errors
    /// Refuse a missing operation or an invalid installed declaration.
    pub fn row_contract(&self) -> Result<&ContractPlan, Code> {
        let plan = match &self.contract {
            Some(plan) => plan.as_ref(),
            None => INSTALLED.as_ref().map_err(|code| *code)?,
        };
        self.require_contract(plan)?;
        Ok(plan)
    }
}

impl ContractPlan {
    /// The installed pin is implicit in the original ledger edition.
    /// # Errors
    /// Refuse an invalid installed declaration.
    pub fn explicit_pin(&self) -> Result<Option<&Pin>, Code> {
        let installed = INSTALLED.as_ref().map_err(|code| *code)?;
        Ok((self.pin != installed.pin).then_some(&self.pin))
    }
}
