// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stage, compare and commit. Verification takes a new set of exact artifacts.

use super::control::Feature;
use super::{Code, Context, Control, Delivery, Failure, Gap, Method, Recipe, Request, Result};
use serde_json::{Value, json};

/// Instance-level preservation decision. No delivery is implied.
#[derive(Debug)]
pub struct Plan {
    /// Exact ledger contract bytes.
    pub contract: Vec<u8>,
    /// Exact projected ledger bytes.
    pub projection: Vec<u8>,
    /// First feasible authorized method, or none.
    pub method: Option<Method>,
    /// Refusal when no delivery is possible.
    pub error: Option<Failure>,
}

/// Atomic outcome including the exact evidence documents.
#[derive(Debug)]
pub struct Exchange {
    /// Contract and prospective entries for the selected direction.
    pub plan: Plan,
    /// Actual target bytes, including a possible zero-byte product.
    pub primary: Option<Vec<u8>>,
    /// Companion bytes for residual or archival return only.
    pub witness: Option<Vec<u8>>,
    /// Core report bound to request, source and delivered bytes.
    pub report: Vec<u8>,
    /// Realized ledger bound to the plan and report.
    pub realization: Vec<u8>,
}

/// Exact artifacts reopened independently of a producer.
#[derive(Debug, Copy, Clone)]
pub struct Artifacts<'a> {
    /// Complete contract.
    pub contract: &'a [u8],
    /// Complete forecast.
    pub projection: &'a [u8],
    /// Complete realized ledger.
    pub realization: &'a [u8],
    /// Core report.
    pub report: &'a [u8],
    /// Absent on refusal.
    pub primary: Option<&'a [u8]>,
    /// Absent for intrinsic, irreversible and refused attempts.
    pub witness: Option<&'a [u8]>,
}

impl Exchange {
    /// Borrow all products and controls. Persist the exact bytes separately.
    #[must_use]
    pub fn artifacts(&self) -> Artifacts<'_> {
        Artifacts {
            contract: &self.plan.contract,
            projection: &self.plan.projection,
            realization: &self.realization,
            report: &self.report,
            primary: self.primary.as_deref(),
            witness: self.witness.as_deref(),
        }
    }
}

impl Recipe {
    fn refusal(c: &Control, failure: Failure) -> Self {
        let mut out = Self::new(Vec::new(), None);
        out.failure = Some(failure);
        out.gaps.push(Gap::unknown(if c.route == "csv-matrix-1" {
            "cells"
        } else {
            &c.requested
        }));
        if c.route == "csv-matrix-1" {
            out.gaps.push(Gap::unknown("csv-syntax"));
        }
        out
    }

    pub(super) fn delivery(&self) -> Result<Delivery<'_>> {
        if let Some(e) = &self.failure {
            return Err(e.clone());
        }
        Ok(Delivery {
            method: self.method.ok_or(Code::Evidence)?,
            primary: &self.primary,
            witness: self.witness.as_ref(),
        })
    }
}

impl Context<'_> {
    pub(super) fn evaluate(&self, request: &Request<'_>, source: &[u8]) -> Recipe {
        let c = &request.control;
        if !c.input.is_null() && c.input != request.input {
            return Recipe::refusal(c, Code::Evidence.into());
        }
        let mut facts = super::Observations::default();
        let mut proposal = match self.prepare(c, source, &mut facts) {
            Ok(recipe) => recipe,
            Err(e) => {
                facts.required_types(c, &e);
                return Recipe {
                    facts,
                    ..Recipe::refusal(c, e)
                };
            }
        };
        proposal.facts = facts;
        if proposal.gaps.is_empty() {
            proposal.gaps.push(Gap::intact(&c.requested));
        }
        if c.route == "csv-matrix-1"
            && proposal.gaps.iter().any(Gap::omits)
            && matches!(proposal.method, None | Some(Method::Irreversible))
        {
            proposal.facts.losses.push(Feature::new("csv-syntax", None));
        }
        if proposal.method.is_none() {
            proposal.primary.clear();
            proposal.witness = None;
            proposal.failure = Some(Code::Loss.into());
        }
        proposal
    }

    /// Check the complete input and evaluate the requested mapping without publishing products.
    ///
    /// # Errors
    /// Returns malformed-control, resource or cancellation errors. Bound refusals are in the plan.
    pub fn plan(&self, control: &[u8], source: &[u8]) -> Result<Plan> {
        let request = self.request(control, source)?;
        self.forecast(&request, &self.evaluate(&request, source))
    }

    /// Stage and reopen every product. A refusal returns a report and no products.
    ///
    /// # Errors
    /// Returns malformed-control, cancellation or evidence failures that prevent a bound result.
    pub fn convert(&self, control: &[u8], source: &[u8]) -> Result<Exchange> {
        let request = self.request(control, source)?;
        let mut recipe = self.evaluate(&request, source);
        let plan = self.forecast(&request, &recipe)?;
        if let Ok(delivery) = recipe.delivery() {
            self.compare(&request.control, source, &delivery)?;
        }
        let report = self.report(&request, &recipe.facts, &recipe.delivery())?;
        let realization = self.realize(&plan, &recipe, &report)?;
        self.check()?;
        Ok(Exchange {
            plan,
            report,
            realization,
            primary: recipe.failure.is_none().then_some(recipe.primary),
            witness: recipe.witness.take().map(|w| w.bytes),
        })
    }

    pub(super) fn compare(
        &self,
        c: &Control,
        source: &[u8],
        delivery: &Delivery<'_>,
    ) -> Result<()> {
        self.forward(c, source, delivery.primary)?;
        if delivery.method != Method::Irreversible {
            let recovered = self.inverse(
                c,
                delivery.primary,
                delivery.method,
                delivery.witness.map(|w| w.bytes.as_slice()),
            )?;
            self.returned(c, source, &recovered)?;
        }
        self.check()
    }

    fn report_fields(&self, c: &Control, doc: &Value) -> Result<()> {
        let echo = [
            ("revision", &c.revision),
            ("id", &c.id),
            ("from", &c.from),
            ("to", &c.to),
            ("route", &c.route),
            ("scope", &c.scope),
            ("requested", &c.requested),
            ("recover", &c.recover),
            ("achieved", &c.requested),
        ];
        let expects_asset = matches!(c.route.as_str(), "itp-extract-1" | "itp-lift-1");
        let input = doc["input"]
            .as_str()
            .and_then(|s| s.strip_prefix("file-sha256:"));
        if echo.iter().any(|(k, v)| doc[*k] != v.as_str())
            || !input.is_some_and(super::control::digest)
            || doc["check"] != "inverse"
            || doc.get("error") != Some(&Value::Null)
            || doc["losses"] != json!([])
            || !doc["exclusions"].is_array()
            || !doc["types"].is_array()
            || doc.get("asset").is_some() != expects_asset
            || doc
                .as_object()
                .is_none_or(|d| d.len() != 21 + usize::from(expects_asset))
        {
            return Err(Code::Evidence.into());
        }
        let ids = doc["dependencies"].as_array().ok_or(Code::Evidence)?;
        let mut seen = std::collections::BTreeSet::new();
        for entry in ids {
            let id = entry.as_str().ok_or(Code::Evidence)?;
            if !seen.insert(id) || !c.dependencies.iter().any(|p| p == id) {
                return Err(Code::Evidence.into());
            }
        }
        if expects_asset {
            let key = c.asset()?;
            let profile = if c.route == "itp-extract-1" {
                &c.to
            } else {
                &c.from
            };
            let media = doc["asset"]["media"].as_str().ok_or(Code::Evidence)?;
            if c.parameters.get("media").is_some_and(|m| m != media)
                || doc["asset"]
                    != json!({"key":key.to_string(),"media":media,"profile":super::routes::profile(profile)?.to_string()})
            {
                return Err(Code::Evidence.into());
            }
        }
        self.check()
    }

    /// Reconstruct only the selected return object, using the request, report and delivered
    /// artifacts. The original is neither an argument nor retrieved by its digest.
    ///
    /// # Errors
    /// Rejects unapproved methods, mismatched commitments, missing or invalid witnesses,
    /// failed inverse, cancellation and resource exhaustion. Use [`Self::verify`] for both comparisons.
    pub fn recover(
        &self,
        control: &[u8],
        report: &[u8],
        primary: &[u8],
        witness: Option<&[u8]>,
    ) -> Result<Vec<u8>> {
        let mut c = self.control(control)?;
        let mut doc: Value = self.parse(report, Code::Evidence)?;
        c.direct(&mut doc)?;
        let method: Method =
            serde_json::from_value(doc["recovery"].clone()).map_err(|_method| Code::Evidence)?;
        if !self.methods.contains(&method)
            || !c.methods.contains(&method)
            || method == Method::Irreversible
        {
            return Err(Code::Loss.into());
        }
        self.report_fields(&c, &doc)?;
        if doc["status"] != "committed"
            || doc["request"] != self.commit(control)?
            || doc["commitment"] != self.commit(primary)?
            || (!c.input.is_null() && c.input != doc["input"])
        {
            return Err(Code::Evidence.into());
        }
        let entries = doc["witnesses"].as_array().ok_or(Code::Evidence)?;
        match (method, witness, entries.as_slice()) {
            (Method::Intrinsic, None, []) => {}
            (Method::Residual | Method::Archival, Some(bytes), [entry])
                if c.route == "csv-matrix-1" =>
            {
                let (role, format) = if method == Method::Residual {
                    ("residual", "csv-shape-1")
                } else {
                    ("archive", "csv-rect")
                };
                if *entry != json!({"commitment":self.commit(bytes)?,"role":role,"format":format}) {
                    return Err(Code::Evidence.into());
                }
            }
            _ => return Err(Code::Evidence.into()),
        }
        let recovered = self.inverse(&c, primary, method, witness)?;
        if matches!(c.recover.as_str(), "source" | "wire")
            && c.route != "itp-extract-1"
            && self.commit(&recovered)? != doc["input"]
        {
            return Err(Code::Evidence.into());
        }
        Ok(recovered)
    }

    pub(super) fn same_document(&self, expected: &[u8], claimed: &[u8]) -> Result<()> {
        if self.parse::<Value>(expected, Code::Evidence)?
            != self.parse::<Value>(claimed, Code::Evidence)?
        {
            return Err(Code::Evidence.into());
        }
        Ok(())
    }

    /// Verify exact ledger links, permission, selection, actual products, inverse and classification
    /// in a fresh context. A verified refusal remains a refusal.
    ///
    /// # Errors
    /// Rejects any discrepancy, missing evidence, cancellation or inconclusive comparison.
    pub fn verify(&self, control: &[u8], source: &[u8], artifacts: Artifacts<'_>) -> Result<()> {
        let request = self.request(control, source)?;
        let mut recipe = self.evaluate(&request, source);
        let mut plan = self.forecast(&request, &recipe)?;
        self.same_document(&plan.contract, artifacts.contract)?;
        plan.contract = artifacts.contract.to_vec();
        let mut forecast: Value = self.parse(&plan.projection, Code::Evidence)?;
        forecast["request"] = Value::String(self.hash(&plan.contract)?);
        self.same_document(&self.json(&forecast)?, artifacts.projection)?;
        plan.projection = artifacts.projection.to_vec();
        match (&recipe.failure, artifacts.primary) {
            (Some(_), None) => {}
            (None, Some(bytes)) => {
                self.input(bytes)?;
                recipe.primary = bytes.to_vec();
            }
            _ => return Err(Code::Evidence.into()),
        }
        match (&mut recipe.witness, artifacts.witness) {
            (None, None) => {}
            (Some(w), Some(bytes)) => {
                self.input(bytes)?;
                w.bytes = bytes.to_vec();
            }
            _ => return Err(Code::Evidence.into()),
        }
        let expected = self.report(&request, &recipe.facts, &recipe.delivery())?;
        self.same_document(&expected, artifacts.report)?;
        self.same_document(
            &self.realize(&plan, &recipe, artifacts.report)?,
            artifacts.realization,
        )?;
        if let Ok(delivery) = recipe.delivery() {
            self.compare(&request.control, source, &delivery)?;
        }
        self.check()
    }
}
