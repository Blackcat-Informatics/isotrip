// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded composition with independent verification at each join.

use super::evidence::{Document, Reference, Report};
use super::{
    Artifacts, Code, Context, Control, Digests, Exchange, Failure, Method, Recipe, Request, Result,
};
use purrdf_lex::json::Value;
use std::collections::BTreeSet;

/// An ordered handoff, including the evidence files at this step.
#[derive(Debug, Clone, Copy)]
pub struct Step<'a> {
    /// Exact inner request.
    pub control: &'a [u8],
    /// Reopened artifacts of this operation.
    pub artifacts: Artifacts<'a>,
}

/// A verified outer exchange and the ordered digest triples it requires.
#[derive(Debug)]
pub struct Chain {
    /// Outer report, ledgers and delivered products.
    pub exchange: Exchange,
    /// Exact ledger array bytes bound by the outer realization.
    pub steps: Vec<u8>,
}

impl Control {
    /// Take the path of this control and the steps of `report`, which must
    /// name the same requests, and check the direct route.
    pub(super) fn direct(&mut self, context: &Context<'_>, report: &mut Report<'_>) -> Result<()> {
        if let Some(via) = self.parameters.remove("via") {
            if self.route != "itp-repack-1" && context.spelling(self).is_none() {
                return Err(Code::Chain.into());
            }
            let path = via.as_array().ok_or(Code::Chain)?;
            let steps = report.steps.take().ok_or(Code::Chain)?;
            if path.len() < 2 || path.len() != steps.len() {
                return Err(Code::Chain.into());
            }
            let valid = |value: &str| {
                value
                    .strip_prefix("file-sha256:")
                    .is_some_and(super::control::digest)
            };
            let mut seen = BTreeSet::new();
            for (request, step) in path.iter().zip(&steps) {
                if *request != step.request.as_ref()
                    || !valid(&step.request)
                    || !seen.insert(&step.request)
                    || !valid(&step.report)
                {
                    return Err(Code::Chain.into());
                }
            }
        }
        self.route(context)
    }

    fn join(&self, context: &Context<'_>, inner: &Self, index: usize, format: &str) -> Result<()> {
        let compatible = if let Some(mapping) = context.spelling(self) {
            let expected = if index.is_multiple_of(2) {
                &mapping.forward
            } else {
                &mapping.reverse
            };
            &inner.route == expected
        } else {
            self.route == "itp-repack-1" && inner.route == self.route
        };
        if !compatible
            || format != inner.from
            || self.pins != inner.pins
            || self.scope != inner.scope
            || !inner
                .dependencies
                .iter()
                .all(|id| self.dependencies.contains(id))
            || !inner
                .allow_loss
                .iter()
                .all(|name| self.allow_loss.contains(name))
        {
            return Err(Code::Chain.into());
        }
        Ok(())
    }
}

impl Context<'_> {
    /// The digests of the contract, projection and realization of each step.
    fn step_digests(&self, steps: &[Step<'_>]) -> Result<Vec<u8>> {
        let digests = steps
            .iter()
            .map(|Step { artifacts: a, .. }| {
                Ok([
                    self.hash(a.contract)?,
                    self.hash(a.projection)?,
                    self.hash(a.realization)?,
                ])
            })
            .collect::<Result<Vec<_>>>()?;
        self.document(Document::Steps, &digests)
    }

    /// The report of a composed path, which names each step.
    fn composed_report(
        &self,
        request: &Request<'_>,
        recipe: &Recipe<'_>,
        steps: &[Step<'_>],
        digests: &mut Digests,
    ) -> Result<Vec<u8>> {
        let delivery = recipe.delivery();
        let mut report = self.report_record(request, &recipe.facts, &delivery, digests)?;
        let steps = steps.iter().map(|step| {
            Ok(Reference {
                request: self.commit(step.control)?.into(),
                report: self.commit(step.artifacts.report)?.into(),
            })
        });
        report.steps = Some(steps.collect::<Result<_>>()?);
        self.document(Document::Report, &report)
    }

    fn check_path<'a>(
        &self,
        c: &Control,
        via: &[Value],
        source: &'a [u8],
        steps: &[Step<'a>],
        recipe: &mut Recipe<'a>,
    ) -> Result<()> {
        let mut ids = BTreeSet::from([c.id.clone()]);
        let mut format = c.from.clone();
        let mut current = source;
        let mut budget = self.limits.start(self.stop);
        budget.charge(steps.len(), source.len())?;
        for (i, step) in steps.iter().enumerate() {
            let a = step.artifacts;
            let primary = a.primary.ok_or(Code::Chain)?;
            for bytes in [
                step.control,
                a.contract,
                a.projection,
                a.realization,
                a.report,
                primary,
                a.witness.unwrap_or_default(),
            ] {
                budget.charge(1, bytes.len())?;
            }
            if via[i] != self.commit(step.control)? {
                return Err(Code::Chain.into());
            }
            let inner = self.control(step.control)?;
            c.join(self, &inner, i, &format)?;
            if !ids.insert(inner.id) {
                return Err(Code::Chain.into());
            }
            let method = self
                .verified(step.control, current, a)
                .map_err(broken)?
                .ok_or(Code::Chain)?;
            if (i == 0 && Some(method) != recipe.method)
                || (i > 0 && method != Method::Intrinsic)
                || !c.methods.contains(&method)
            {
                return Err(Code::Chain.into());
            }
            if let Some(witness) = a.witness {
                let target = recipe.witness.as_mut().ok_or(Code::Chain)?;
                target.bytes = witness.into();
            }
            format = inner.to;
            current = primary;
        }
        if format != c.to {
            return Err(Code::Chain.into());
        }
        recipe.primary = current.into();
        for loss in &mut recipe.facts.losses {
            loss.step = Some("0".to_owned());
        }
        Ok(())
    }

    /// The verified path of `outer` from `source` through `steps`.
    fn path<'a>(
        &self,
        outer: &'a [u8],
        source: &'a [u8],
        steps: &[Step<'a>],
    ) -> Result<(Request<'a>, Recipe<'a>)> {
        let mut request = self.request(outer, source)?;
        let via = request
            .control
            .parameters
            .remove("via")
            .ok_or(Code::Chain)?;
        let via = via.as_array().ok_or(Code::Chain)?;
        if via.len() < 2 || via.len() != steps.len() {
            return Err(Code::Chain.into());
        }
        let mut recipe = self.evaluate(&request);
        if recipe.failure.is_some() {
            return Err(Code::Chain.into());
        }
        self.check_path(&request.control, via, source, steps, &mut recipe)?;
        self.compare(&request.control, source, &recipe.delivery()?)?;
        Ok((request, recipe))
    }

    /// Verify and bind a repack path or alternating CSV and matrix path.
    /// The first step carries any syntax witness or waiver. Later steps
    /// must be intrinsic. The direct inverse consumes only the final
    /// product and the first step's declared witness, if any.
    ///
    /// # Errors
    /// Rejects invalid chains, unauthorized methods or dependencies, refused
    /// steps, changed controls or products, limits and failed comparisons.
    pub fn compose(&self, outer: &[u8], source: &[u8], steps: &[Step<'_>]) -> Result<Chain> {
        let (request, recipe) = self.path(outer, source, steps)?;
        let (plan, mut digests) = self.forecast(&request, &recipe)?;
        let triples = self.step_digests(steps)?;
        let report = self.composed_report(&request, &recipe, steps, &mut digests)?;
        let bound = self.hash(&triples)?;
        let realization =
            self.realize(&recipe, &plan.projection, &report, &digests, Some(&bound))?;
        self.check()?;
        let exchange = Exchange {
            plan,
            report,
            realization,
            primary: Some(recipe.primary.into_owned()),
            witness: recipe.witness.map(|w| w.bytes.into_owned()),
        };
        Ok(Chain {
            exchange,
            steps: triples,
        })
    }

    /// Reopen all steps and compare the composed evidence with the declared
    /// path. The products must be equal in bytes. The documents must state
    /// equal values and link the delivered bytes, as [`Self::verify`] requires.
    ///
    /// # Errors
    /// Returns the same errors as [`Self::compose`] or a broken evidence link.
    pub fn verify_chain(
        &self,
        outer: &[u8],
        source: &[u8],
        steps: &[Step<'_>],
        triples: &[u8],
        artifacts: Artifacts<'_>,
    ) -> Result<()> {
        let (request, recipe) = self.path(outer, source, steps)?;
        let witness = recipe.witness.as_ref().map(|w| w.bytes.as_ref());
        if artifacts.primary != Some(recipe.primary.as_ref()) || artifacts.witness != witness {
            return Err(Code::Chain.into());
        }
        let (plan, mut digests) = self.forecast(&request, &recipe)?;
        let expected = self.step_digests(steps)?;
        self.same_document(Document::Steps, &expected, triples)
            .map_err(broken)?;
        self.linked(&recipe, plan, &mut digests, artifacts)
            .map_err(broken)?;
        let report = self.composed_report(&request, &recipe, steps, &mut digests)?;
        self.same_document(Document::Report, &report, artifacts.report)
            .map_err(broken)?;
        let realization = self.realize(
            &recipe,
            artifacts.projection,
            artifacts.report,
            &digests,
            Some(&self.hash(triples)?),
        )?;
        self.same_document(Document::Realization, &realization, artifacts.realization)
            .map_err(broken)?;
        self.check()
    }
}

/// The refusal of a path whose evidence fails with `failure`.
fn broken(failure: Failure) -> Failure {
    match failure.code.as_str() {
        "E_LIMIT" | "E_CANCEL" => failure,
        _ => Code::Chain.into(),
    }
}
