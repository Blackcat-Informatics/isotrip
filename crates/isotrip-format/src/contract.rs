// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Closed requests, commands and replies for interpreted row transfers.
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
    /// Losses the request may waive. Recovery stays complete under a waiver.
    pub waivers: BTreeSet<String>,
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
            waivers: BTreeSet::new(),
        }
    }
}

impl Record for ContractSpec {
    fn validate(&self, left: &mut Amounts) -> Result<(), Code> {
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
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecordPlan<T> {
    /// Exact declaration chosen by the receiver.
    pub pin: Pin,
    /// Checked structure and admission rules.
    pub rules: T,
}

/// A checked preservation request grammar.
pub type ContractPlan = RecordPlan<ContractSpec>;

pub(crate) trait Record: isotrip_value::Encode + for<'a> isotrip_value::Decode<'a> {
    fn validate(&self, left: &mut Amounts) -> Result<(), Code>;
}

impl<T> RecordPlan<T> {
    pub(crate) fn open(
        pin: &Pin,
        store: &Store,
        left: &mut Amounts,
        stop: &Cancellation,
    ) -> Result<Self, Code>
    where
        T: Record,
    {
        let rules: T = load(pin, store, left, stop)?;
        rules.validate(left)?;
        Ok(Self {
            pin: pin.clone(),
            rules,
        })
    }

    fn installed(id: &str, rules: &T) -> Result<Self, Code>
    where
        T: Record,
    {
        let (pin, bytes) = artifact(id, "1", rules)?;
        let store = Store::from([(pin.clone(), bytes)]);
        let mut left = Amounts::PORTABLE;
        Self::open(&pin, &store, &mut left, &Cancellation::default())
    }
}

/// The declaration that one receiver uses: the one that it supplied, or the
/// installed one.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecordChoice<T> {
    /// The checked declaration and its pin.
    pub plan: Arc<RecordPlan<T>>,
    supplied: bool,
}

impl<T> Clone for RecordChoice<T> {
    fn clone(&self) -> Self {
        Self {
            plan: Arc::clone(&self.plan),
            supplied: self.supplied,
        }
    }
}

impl<T> RecordChoice<T> {
    pub(crate) fn new(
        supplied: Option<&Arc<RecordPlan<T>>>,
        installed: fn() -> Arc<RecordPlan<T>>,
    ) -> Self {
        Self {
            plan: supplied.map_or_else(installed, Arc::clone),
            supplied: supplied.is_some(),
        }
    }

    /// The checked declaration.
    #[must_use]
    pub fn rules(&self) -> &T {
        &self.plan.rules
    }

    /// The pin of a declaration that the receiver supplied. The installed one
    /// is implicit.
    #[must_use]
    pub fn explicit_pin(&self) -> Option<&Pin> {
        self.supplied.then_some(&self.plan.pin)
    }
}

static INSTALLED: LazyLock<Result<ContractPlan, Code>> = LazyLock::new(|| {
    RecordPlan::installed("https://isotrip.dev/contract/rows", &ContractSpec::rows())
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

    fn require_record(&self, operation: Algorithm) -> Result<(), Code> {
        if !self.contracts().any(|op| op.algorithm == operation) {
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
        self.require_record(plan.rules.read)?;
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

/// Operation requested by an exchange command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum ExchangeAction {
    /// Forecast the delivery.
    Plan,
    /// Produce the delivery and its evidence.
    Convert,
    /// Check evidence against the source.
    Verify,
    /// Reconstruct the source view from the delivery.
    Recover,
}

/// Registrations for the six documents of an exchange. Each carries a
/// single root with named members.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct ExchangeDocuments {
    /// Request envelope.
    pub command: String,
    /// Preservation request.
    pub contract: String,
    /// Forecast of losses.
    pub projection: String,
    /// Observed losses.
    pub realization: String,
    /// Logical rows.
    pub rows: String,
    /// Information needed to reverse a projection.
    pub residual: String,
}

impl ExchangeDocuments {
    fn names(&self) -> [&str; 6] {
        [
            &self.command,
            &self.contract,
            &self.projection,
            &self.realization,
            &self.rows,
            &self.residual,
        ]
    }
}

/// Closed exchange payload shared by commands and replies. The host owns
/// routing, grants, status and error diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct ProtocolSpec {
    /// Declaration language edition.
    pub language: u8,
    /// Admit the command.
    pub read: Algorithm,
    /// Encode a successful reply.
    pub write: Algorithm,
    /// Name of the operation that routes a command to the exchange.
    pub operation: String,
    /// Carrier registrations by document role.
    pub documents: ExchangeDocuments,
    /// Action selector member.
    pub action: String,
    /// Admitted actions and their command spellings in discovery order.
    pub actions: Vec<(String, ExchangeAction)>,
    /// Preservation request.
    pub contract: String,
    /// Original or recovered input.
    pub source: String,
    /// Delivered file.
    pub primary: String,
    /// Supplement for recovery.
    pub witness: String,
    /// Projected account of preservation.
    pub projection: String,
    /// Realized account of preservation.
    pub realization: String,
    /// Commitment to the realization.
    pub commitment: String,
    /// Intermediate dataset.
    pub rdf: String,
    /// Logical rows.
    pub rows: String,
    /// Selected recovery method in a forecast.
    pub method: String,
}

impl ProtocolSpec {
    /// Installed exchange payload and action names.
    #[must_use]
    pub fn exchange() -> Self {
        use ExchangeAction::{Convert, Plan, Recover, Verify};
        Self {
            language: 1,
            read: Algorithm::ClosedRecord,
            write: Algorithm::WriteRecord,
            operation: "profile".into(),
            documents: ExchangeDocuments {
                command: "exchange-command".into(),
                contract: "exchange-contract".into(),
                projection: "exchange-projection".into(),
                realization: "exchange-realization".into(),
                rows: "exchange-rows".into(),
                residual: "exchange-residual".into(),
            },
            action: "action".into(),
            actions: vec![
                ("plan".into(), Plan),
                ("convert".into(), Convert),
                ("verify".into(), Verify),
                ("recover".into(), Recover),
            ],
            contract: "contract".into(),
            source: "source".into(),
            primary: "primary".into(),
            witness: "witness".into(),
            projection: "projection".into(),
            realization: "realization".into(),
            commitment: "commitment".into(),
            rdf: "rdf".into(),
            rows: "rows".into(),
            method: "method".into(),
        }
    }
}

impl Record for ProtocolSpec {
    fn validate(&self, left: &mut Amounts) -> Result<(), Code> {
        let fields = [
            &self.action,
            &self.contract,
            &self.source,
            &self.primary,
            &self.witness,
            &self.projection,
            &self.realization,
            &self.commitment,
            &self.rdf,
            &self.rows,
            &self.method,
        ];
        left.spend(
            Quantity::Fields,
            fields.len() + self.documents.names().len(),
        )
        .map_err(|_q| Code::Limit)?;
        if self.language != 1
            || self.read != Algorithm::ClosedRecord
            || self.write != Algorithm::WriteRecord
            || self.actions.is_empty()
            || self.actions.len() > 4
            || self.actions.iter().enumerate().any(|(i, (name, action))| {
                self.actions[..i]
                    .iter()
                    .any(|(n, a)| n == name || a == action)
            })
            || fields.iter().enumerate().any(|(i, key)| {
                fields[..i].contains(key)
                    || matches!(
                        key.as_str(),
                        "op" | "authority"
                            | "roots"
                            | "methods"
                            | "store"
                            | "status"
                            | "error"
                            | "outer"
                            | "steps"
                    )
            })
            || fields
                .into_iter()
                .chain(self.actions.iter().map(|(k, _)| k))
                .chain([&self.operation])
                .any(|s| s.is_empty() || s.chars().any(char::is_control))
        {
            return Err(Code::Schema);
        }
        Ok(())
    }
}

static PROTOCOL: LazyLock<Result<RecordPlan<ProtocolSpec>, Code>> = LazyLock::new(|| {
    RecordPlan::installed(
        "https://isotrip.dev/protocol/exchange",
        &ProtocolSpec::exchange(),
    )
});

impl Registry {
    /// Select a pinned grammar for the exchange command and reply payload.
    /// # Errors
    /// Reject duplicate selections, invalid pins, ambiguous or reserved names,
    /// exhausted budgets and cancellation. Return `E_BIND` for a document
    /// without a registered single root of named members.
    pub fn select_protocol(
        &mut self,
        pin: &Pin,
        store: &Store,
        left: &mut Amounts,
        stop: &Cancellation,
    ) -> Result<(), Code> {
        if self.protocol.is_some() {
            return Err(Code::Conflict);
        }
        let plan = RecordPlan::<ProtocolSpec>::open(pin, store, left, stop)?;
        for name in plan.rules.documents.names() {
            let (_, spec) = self
                .carriers()
                .find(|(a, _)| a.name == name)
                .ok_or(Code::Bind)?;
            if !matches!(&spec.storage, super::Storage::Events(events)
                if events.framing.is_none() && matches!(events.rules, super::EventRules::Members(_)))
            {
                return Err(Code::Bind);
            }
        }
        self.protocol = Some(Arc::new(plan));
        Ok(())
    }

    /// The selected declaration of the exchange, also when this receiver
    /// withdraws its operations.
    /// # Errors
    /// Refuse an invalid installed declaration.
    pub fn declared_protocol(&self) -> Result<&ProtocolSpec, Code> {
        self.selected_protocol().map(|plan| &plan.rules)
    }

    fn selected_protocol(&self) -> Result<&RecordPlan<ProtocolSpec>, Code> {
        match &self.protocol {
            Some(plan) => Ok(plan.as_ref()),
            None => PROTOCOL.as_ref().map_err(|code| *code),
        }
    }

    /// Resolve the command and reply payload under current permissions.
    /// # Errors
    /// Refuse an unavailable operation or an invalid installed declaration.
    pub fn exchange_protocol(&self) -> Result<&RecordPlan<ProtocolSpec>, Code> {
        let plan = self.selected_protocol()?;
        self.require_record(plan.rules.read)?;
        self.require_record(plan.rules.write)?;
        Ok(plan)
    }
}
