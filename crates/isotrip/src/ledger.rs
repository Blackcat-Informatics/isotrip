// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ledger language 1 occurrence accounting for edition 0.3 operations.

use super::evidence::{Contract, Document, Entry, Forecast, Positions, Realized};
use super::{Code, Context, Failure, Method, Plan, Recipe, Request, Result};
use isotrip_format::{Amounts, Quantity};
use isotrip_tree::events::Binding;
use isotrip_value::{Decode, Encode};
use std::borrow::Cow;
use std::sync::Arc;

const LANGUAGE: &str = "isotrip-ledger-1";

/// A cell column or the line ending of a row.
#[derive(Debug, Clone, Copy)]
pub(super) enum Column {
    Cell(usize),
    Ending,
}

/// What of a gap's primary positions remains lost after delivery.
#[derive(Debug, Clone, Copy)]
enum Remaining {
    Unknown,
    Nothing,
    All,
}

#[derive(Debug)]
pub(super) struct Gap {
    key: String,
    primary: Option<Vec<(usize, Column)>>,
    remaining: Remaining,
}

impl Gap {
    pub(super) fn new(key: &str, primary: Vec<(usize, Column)>, method: Option<Method>) -> Self {
        let remaining = match method {
            None => Remaining::Unknown,
            Some(Method::Irreversible) => Remaining::All,
            Some(_) => Remaining::Nothing,
        };
        Self {
            key: key.to_owned(),
            primary: Some(primary),
            remaining,
        }
    }

    pub(super) fn intact(key: &str) -> Self {
        Self::new(key, Vec::new(), Some(Method::Intrinsic))
    }

    pub(super) fn unknown(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            primary: None,
            remaining: Remaining::Unknown,
        }
    }

    pub(super) fn omits(&self) -> bool {
        self.primary.as_ref().is_some_and(|gaps| !gaps.is_empty())
    }
}

/// Digests one operation computes, each from the document or product it names.
/// The realization links `contract`. The report computes the product digests of
/// a delivery, and the realization of the same delivery reads them.
#[derive(Debug)]
pub(super) struct Digests {
    pub(super) control: String,
    pub(super) contract: String,
    pub(super) primary: Option<String>,
    pub(super) witness: Option<String>,
}

/// Each gap as `[key, "0", certainty, primary, remaining]`.
fn entries(gaps: &[Gap], verified: bool) -> Vec<Entry<'_>> {
    let positions = |positions| Positions(Cow::Borrowed(positions));
    gaps.iter()
        .map(|gap| {
            let certainty = if verified {
                "verified"
            } else if gap.primary.is_some() {
                "observed"
            } else {
                "unknown"
            };
            let remaining = match gap.remaining {
                Remaining::Unknown => None,
                Remaining::Nothing => Some(&[][..]),
                Remaining::All => gap.primary.as_deref(),
            };
            Entry(
                gap.key.as_str().into(),
                "0".into(),
                certainty.into(),
                gap.primary.as_deref().map(positions),
                remaining.map(positions),
            )
        })
        .collect()
}

impl Context<'_> {
    /// The contract and projection of `recipe`, with the digests they link.
    pub(super) fn forecast(
        &self,
        request: &Request<'_>,
        recipe: &Recipe<'_>,
    ) -> Result<(Plan, Digests)> {
        let c = &request.control;
        let forward = self
            .spelling(c)
            .map_or(c.requested.as_str(), |m| m.cells.as_str());
        let exclusions = recipe
            .facts
            .exclusions
            .iter()
            .map(|feature| feature.key().into())
            .collect();
        let control = self.hash(request.bytes)?;
        let context = if recipe.failure.is_none() {
            self.dataset_context(c)?
        } else {
            None
        };
        let contract = Contract {
            allow_loss: c.allow_loss.iter().map(|k| k.as_str().into()).collect(),
            context: context.unwrap_or_default(),
            control: control.as_str().into(),
            exclusions,
            forward: [forward.into()],
            input: request
                .input
                .strip_prefix("file-sha256:")
                .map(Cow::Borrowed),
            language: LANGUAGE.into(),
            mapping: c.route.as_str().into(),
            methods: c.methods.iter().map(|m| m.name().into()).collect(),
            recover: c.recover.as_str().into(),
            scope: c.scope.as_str().into(),
            stage: "stageContract".into(),
        };
        let contract = self.document(Document::Contract, &contract)?;
        let digests = Digests {
            control,
            contract: self.hash(&contract)?,
            primary: None,
            witness: None,
        };
        let projection = self.projection(recipe, &digests.contract)?;
        let plan = Plan {
            contract,
            projection,
            method: recipe.method,
            error: recipe.failure.clone(),
        };
        Ok((plan, digests))
    }

    /// The projected ledger of `recipe` for the contract with digest `request`.
    pub(super) fn projection(&self, recipe: &Recipe<'_>, request: &str) -> Result<Vec<u8>> {
        let ledger = Forecast {
            coverage: recipe.coverage().into(),
            entries: entries(&recipe.gaps, false),
            language: LANGUAGE.into(),
            method: recipe.method.map(|m| m.name().into()),
            request: request.into(),
            stage: "stageProjected".into(),
            witness: recipe.witness.as_ref().map(|w| w.format.as_str().into()),
        };
        self.document(Document::Projection, &ledger)
    }

    /// The realized ledger linking the forecast contract, `projection` and `report`.
    /// A composed path also links the digest of its step triples.
    pub(super) fn realize(
        &self,
        recipe: &Recipe<'_>,
        projection: &[u8],
        report: &[u8],
        digests: &Digests,
        steps: Option<&str>,
    ) -> Result<Vec<u8>> {
        let committed = recipe.failure.is_none();
        let witness = match &recipe.witness {
            Some(w) => Some((
                w.format.as_str(),
                digests.witness.as_deref().ok_or(Code::Evidence)?,
            )),
            None => None,
        };
        let projection = self.hash(projection)?;
        let primary = if committed {
            Some(digests.primary.as_deref().ok_or(Code::Evidence)?)
        } else {
            None
        };
        let report = self.hash(report)?;
        let ledger = Realized {
            coverage: recipe.coverage().into(),
            entries: entries(&recipe.gaps, committed),
            error: recipe.failure.as_ref().map(|f| f.code.as_str().into()),
            language: LANGUAGE.into(),
            method: recipe.method.map(|m| m.name().into()),
            primary: primary.map(Cow::Borrowed),
            projection: projection.into(),
            report: report.into(),
            request: digests.contract.as_str().into(),
            stage: "stageRealized".into(),
            status: if committed { "committed" } else { "refused" }.into(),
            steps: steps.map(Cow::Borrowed),
            witness: witness.map(|(format, hex)| [format.into(), hex.into()]),
        };
        self.document(Document::Realization, &ledger)
    }
}

impl Context<'_> {
    fn evidence_binding(&self, document: Document) -> Result<Binding> {
        let definitions = self.evidence?;
        let (alias, spec) = &definitions.selected[document as usize];
        let mut limits = Amounts::MAX;
        limits.set(Quantity::Product, self.limits.bytes);
        limits.set(Quantity::Depth, self.depth);
        Ok(Binding::compile(
            &definitions.registry,
            alias.clone(),
            Arc::clone(spec),
            limits,
        )?)
    }

    /// Write `value` through the definition of `document` under the ceilings of
    /// this context, then check it reads back.
    pub(super) fn document(&self, document: Document, value: &impl Encode) -> Result<Vec<u8>> {
        self.check()?;
        let bytes = self
            .evidence_binding(document)?
            .encode(value, self.stop)
            .map_err(|error| Failure::from(&error));
        self.check()?;
        let bytes = bytes?;
        self.validate_json(&bytes, Code::Evidence)?;
        Ok(bytes)
    }

    /// Read `bytes`, which the caller admitted under the ceilings of this
    /// context, through the definition of `document`. A value outside its
    /// record is `E_EVIDENCE`.
    pub(super) fn evidence_of<'b, T: Decode<'b>>(
        &self,
        document: Document,
        bytes: &'b [u8],
    ) -> Result<T> {
        let read = self.evidence_binding(document)?.decode(bytes, self.stop);
        self.check()?;
        read.map_err(|error| match error.code() {
            isotrip_format::Code::Type => Code::Evidence.into(),
            _ => Failure::from(&error),
        })
    }
}

impl Recipe<'_> {
    fn coverage(&self) -> &'static str {
        if self.gaps.iter().any(|g| g.primary.is_none()) {
            "shape"
        } else {
            "instance"
        }
    }
}
