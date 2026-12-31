// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stage, compare and commit. Verification takes a new set of exact artifacts.

use super::control::{Feature, METHODS};
use super::evidence::{Delivered, Document, Report};
use super::routes::Side;
use super::{
    Code, Context, Control, Delivery, Digests, Failure, Gap, Method, Recipe, Request, Result,
};
use std::borrow::Cow;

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

impl Recipe<'_> {
    fn refusal(context: &Context<'_>, c: &Control, failure: Failure) -> Self {
        let mut out = Self::new(Cow::default(), None);
        out.failure = Some(failure);
        if let Some(mapping) = context.spelling(c) {
            out.gaps.push(Gap::unknown(&mapping.cells));
            out.gaps.push(Gap::unknown(&mapping.spelling));
        } else {
            out.gaps.push(Gap::unknown(&c.requested));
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
    pub(super) fn evaluate<'a>(&self, request: &Request<'a>) -> Recipe<'a> {
        let c = &request.control;
        if !c.input.is_null() && c.input != request.input {
            return Recipe::refusal(self, c, Code::Evidence.into());
        }
        let mut facts = super::Observations::default();
        let mut proposal = match self.prepare(c, request.source, &mut facts) {
            Ok(recipe) => recipe,
            Err(e) => {
                facts.required_types(c, &e);
                return Recipe {
                    facts,
                    ..Recipe::refusal(self, c, e)
                };
            }
        };
        proposal.facts = facts;
        if proposal.gaps.is_empty() {
            proposal.gaps.push(Gap::intact(&c.requested));
        }
        if let Some(mapping) = self.spelling(c)
            && proposal.gaps.iter().any(Gap::omits)
            && matches!(proposal.method, None | Some(Method::Irreversible))
        {
            proposal
                .facts
                .losses
                .push(Feature::new(&mapping.spelling, None));
        }
        if proposal.method.is_none() {
            proposal.primary = Cow::default();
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
        let (plan, _digests) = self.forecast(&request, &self.evaluate(&request))?;
        Ok(plan)
    }

    /// Stage and reopen every product. A refusal returns a report and no products.
    ///
    /// # Errors
    /// Returns malformed-control, cancellation or evidence failures that prevent a bound result.
    pub fn convert(&self, control: &[u8], source: &[u8]) -> Result<Exchange> {
        let request = self.request(control, source)?;
        let recipe = self.evaluate(&request);
        let (plan, mut digests) = self.forecast(&request, &recipe)?;
        if let Ok(delivery) = recipe.delivery() {
            self.compare(&request.control, source, &delivery)?;
        }
        let report = self.report(&request, &recipe.facts, &recipe.delivery(), &mut digests)?;
        let realization = self.realize(&recipe, &plan.projection, &report, &digests, None)?;
        self.check()?;
        Ok(Exchange {
            plan,
            report,
            realization,
            witness: recipe.witness.map(|w| w.bytes.into_owned()),
            primary: recipe
                .failure
                .is_none()
                .then(|| recipe.primary.into_owned()),
        })
    }

    /// Check `delivery` against `source`. The primary is opened from its bytes
    /// once. The source is opened for each check and released after it, so the
    /// inverse holds only the primary.
    pub(super) fn compare(
        &self,
        c: &Control,
        source: &[u8],
        delivery: &Delivery<'_>,
    ) -> Result<()> {
        let mut delivered = Side::default();
        self.forward(c, source, delivery.primary, &mut delivered)?;
        if delivery.method != Method::Irreversible {
            let recovered = self.inverse(
                c,
                delivery.primary,
                delivery.method,
                delivery.witness.map(|w| w.bytes.as_ref()),
                delivered,
            )?;
            self.returned(c, source, &recovered)?;
        }
        self.check()
    }

    /// Read a report through its definition. Anything but a closed report
    /// record is `E_EVIDENCE`.
    fn report_record_of<'b>(&self, bytes: &'b [u8]) -> Result<Report<'b>> {
        self.hold_document(bytes, Code::Evidence)?;
        self.evidence_of(Document::Report, bytes)
    }

    fn report_fields(&self, c: &Control, doc: &Report<'_>) -> Result<()> {
        let echo = [
            (&doc.revision, &c.revision),
            (&doc.id, &c.id),
            (&doc.from, &c.from),
            (&doc.to, &c.to),
            (&doc.route, &c.route),
            (&doc.scope, &c.scope),
            (&doc.requested, &c.requested),
            (&doc.recover, &c.recover),
        ];
        let expects_asset = self.matrix_route(c)?.is_none()
            && !self.native_route(c)?
            && matches!(c.route.as_str(), "itp-extract-1" | "itp-lift-1");
        let input = doc.input.strip_prefix("file-sha256:");
        if doc.dataset_definitions != self.dataset_context(c)?
            || doc.unit_definition.as_deref() != self.unit_commitment(c)?.as_deref()
            || doc.matrix_definition.as_deref() != self.matrix_commitment(c)?.as_deref()
            || echo.iter().any(|(stated, asked)| stated != asked)
            || doc.achieved.as_deref() != Some(&c.requested)
            || !input.is_some_and(super::control::digest)
            || doc.check.as_deref() != Some("inverse")
            || doc.error.is_some()
            || doc.steps.is_some()
            || !doc.losses.is_empty()
            || doc.asset.is_some() != expects_asset
        {
            return Err(Code::Evidence.into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for id in &doc.dependencies {
            if !seen.insert(id) || !c.dependencies.iter().any(|p| p == id) {
                return Err(Code::Evidence.into());
            }
        }
        if let Some(asset) = &doc.asset {
            let profile = if c.route == "itp-extract-1" {
                &c.to
            } else {
                &c.from
            };
            if c.parameters
                .get("media")
                .is_some_and(|m| m != asset.media.as_ref())
                || asset.key != c.asset()?.to_string()
                || asset.profile != super::routes::profile(profile)?.to_string()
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
        let mut doc = self.report_record_of(report)?;
        c.direct(self, &mut doc)?;
        let method = METHODS
            .into_iter()
            .find_map(|(name, method)| (doc.recovery.as_deref() == Some(name)).then_some(method))
            .ok_or(Code::Evidence)?;
        if !self.methods.contains(&method)
            || !c.methods.contains(&method)
            || method == Method::Irreversible
        {
            return Err(Code::Loss.into());
        }
        self.report_fields(&c, &doc)?;
        if doc.status != "committed"
            || doc.request != self.commit(control)?
            || doc.commitment.as_deref() != Some(&self.commit(primary)?)
            || (!c.input.is_null() && c.input != doc.input.as_ref())
        {
            return Err(Code::Evidence.into());
        }
        match (method, witness, doc.witnesses.as_slice()) {
            (Method::Intrinsic, None, []) => {}
            (Method::Residual | Method::Archival, Some(bytes), [entry]) => {
                let mapping = self.spelling(&c).ok_or(Code::Evidence)?;
                let (role, format) = if method == Method::Residual {
                    ("residual", mapping.witness.as_str())
                } else {
                    ("archive", mapping.text.as_str())
                };
                let expected = Delivered {
                    role: role.into(),
                    format: format.into(),
                    commitment: self.commit(bytes)?.into(),
                };
                if *entry != expected {
                    return Err(Code::Evidence.into());
                }
            }
            _ => return Err(Code::Evidence.into()),
        }
        let recovered = self.inverse(&c, primary, method, witness, Side::default())?;
        if matches!(c.recover.as_str(), "source" | "wire")
            && (self.spelling(&c).is_some() || c.route != "itp-extract-1")
            && doc.input != self.commit(&recovered)?
        {
            return Err(Code::Evidence.into());
        }
        Ok(recovered.into_owned())
    }

    /// Compare a `document` this operation wrote with a claimed one, member
    /// order and spacing aside.
    pub(super) fn same_document(
        &self,
        document: Document,
        expected: &[u8],
        claimed: &[u8],
    ) -> Result<()> {
        self.check()?;
        // `expected` was read back under these limits when it was written.
        if expected == claimed {
            return Ok(());
        }
        let owner = self.evidence_binding(document)?;
        if self.parse(&owner, expected, Code::Evidence, Some)?
            != self.parse(&owner, claimed, Code::Evidence, Some)?
        {
            return Err(Code::Evidence.into());
        }
        Ok(())
    }

    /// Compare the delivered contract and projection with `plan`. The projection
    /// links the delivered contract bytes, and `digests` keeps their digest.
    pub(super) fn linked(
        &self,
        recipe: &Recipe<'_>,
        plan: Plan,
        digests: &mut Digests,
        artifacts: Artifacts<'_>,
    ) -> Result<()> {
        self.same_document(Document::Contract, &plan.contract, artifacts.contract)?;
        let projection = if plan.contract == artifacts.contract {
            plan.projection
        } else {
            digests.contract = self.hash(artifacts.contract)?;
            self.projection(recipe, &digests.contract)?
        };
        self.same_document(Document::Projection, &projection, artifacts.projection)
    }

    /// Verify exact ledger links, permission, selection, actual products, inverse and classification
    /// in a fresh context. A verified refusal remains a refusal.
    ///
    /// # Errors
    /// Rejects any discrepancy, missing evidence, cancellation or inconclusive comparison.
    pub fn verify(&self, control: &[u8], source: &[u8], artifacts: Artifacts<'_>) -> Result<()> {
        self.verified(control, source, artifacts).map(drop)
    }

    /// [`Self::verify`], returning the method the verified report states as its
    /// recovery, or `None` for a verified refusal.
    pub(super) fn verified(
        &self,
        control: &[u8],
        source: &[u8],
        artifacts: Artifacts<'_>,
    ) -> Result<Option<Method>> {
        let request = self.request(control, source)?;
        let mut recipe = self.evaluate(&request);
        let (plan, mut digests) = self.forecast(&request, &recipe)?;
        self.linked(&recipe, plan, &mut digests, artifacts)?;
        match (&recipe.failure, artifacts.primary) {
            (Some(_), None) => {}
            (None, Some(bytes)) => {
                self.input(bytes)?;
                recipe.primary = bytes.into();
            }
            _ => return Err(Code::Evidence.into()),
        }
        match (&mut recipe.witness, artifacts.witness) {
            (None, None) => {}
            (Some(w), Some(bytes)) => {
                self.input(bytes)?;
                w.bytes = bytes.into();
            }
            _ => return Err(Code::Evidence.into()),
        }
        let expected = self.report(&request, &recipe.facts, &recipe.delivery(), &mut digests)?;
        self.same_document(Document::Report, &expected, artifacts.report)?;
        let realization = self.realize(
            &recipe,
            artifacts.projection,
            artifacts.report,
            &digests,
            None,
        )?;
        self.same_document(Document::Realization, &realization, artifacts.realization)?;
        if let Ok(delivery) = recipe.delivery() {
            self.compare(&request.control, source, &delivery)?;
        }
        self.check()?;
        Ok(recipe.failure.is_none().then_some(recipe.method).flatten())
    }
}
