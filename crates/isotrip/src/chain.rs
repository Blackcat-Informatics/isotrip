// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded composition with independent verification at each join.

use super::{Artifacts, Code, Context, Control, Exchange, Method, Recipe, Result};
use purrdf_lex::json::{Object, Value};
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
    pub(super) fn direct(&mut self, context: &Context<'_>, report: &mut Value) -> Result<()> {
        if let Some(via) = self.parameters.remove("via") {
            if self.route != "itp-repack-1" && context.spelling(self).is_none() {
                return Err(Code::Chain.into());
            }
            let path = via.as_array().ok_or(Code::Chain)?;
            let entries = report
                .as_object_mut()
                .and_then(|doc| doc.remove("steps"))
                .ok_or(Code::Chain)?;
            let entries = entries.as_array().ok_or(Code::Chain)?;
            if path.len() < 2 || path.len() != entries.len() {
                return Err(Code::Chain.into());
            }
            let valid = |value: &Value| {
                value
                    .as_str()
                    .and_then(|s| s.strip_prefix("file-sha256:"))
                    .is_some_and(super::control::digest)
            };
            let mut seen = BTreeSet::new();
            for (request, step) in path.iter().zip(entries) {
                if !valid(request)
                    || !seen.insert(request.as_str())
                    || step["request"] != *request
                    || !valid(&step["report"])
                    || step.as_object().is_none_or(|map| map.len() != 2)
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
    fn step_evidence(
        &self,
        step: &Step<'_>,
        reports: &mut Vec<Value>,
        ledgers: &mut Vec<Value>,
    ) -> Result<()> {
        let a = step.artifacts;
        let request = self.commit(step.control)?;
        let report = self.commit(a.report)?;
        reports.push(
            Object::new()
                .with("request", request)
                .with("report", report)
                .into(),
        );
        let contract = self.hash(a.contract)?;
        let projection = self.hash(a.projection)?;
        let realization = self.hash(a.realization)?;
        ledgers.push(Value::array([contract, projection, realization]));
        Ok(())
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
                .map_err(|e| match e.code.as_str() {
                    "E_LIMIT" | "E_CANCEL" => e,
                    _ => Code::Chain.into(),
                })?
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

    /// Verify and bind a repack path or alternating CSV and matrix path.
    /// The first step carries any syntax witness or waiver. Later steps
    /// must be intrinsic. The direct inverse consumes only the final
    /// product and the first step's declared witness, if any.
    ///
    /// # Errors
    /// Rejects invalid chains, unauthorized methods or dependencies, refused
    /// steps, changed controls or products, limits and failed comparisons.
    pub fn compose(&self, outer: &[u8], source: &[u8], steps: &[Step<'_>]) -> Result<Chain> {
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
        let (plan, mut digests) = self.forecast(&request, &recipe)?;
        let delivery = recipe.delivery()?;
        self.compare(&request.control, source, &delivery)?;
        let mut reports = Vec::new();
        let mut ledgers = Vec::new();
        for step in steps {
            self.step_evidence(step, &mut reports, &mut ledgers)?;
        }
        let triples = self.json(Value::Array(ledgers))?;
        let mut report =
            self.report_document(&request, &recipe.facts, &Ok(delivery), &mut digests)?;
        report.insert("steps", reports);
        let mut report = Value::from(report);
        report.sort_keys();
        let report = self.written(&report, true)?;
        let steps = self.hash(&triples)?;
        let realization =
            self.realize(&recipe, &plan.projection, &report, &digests, Some(&steps))?;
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

    /// Reopen all steps and compare the exact composed evidence to the declared path.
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
        let chain = self.compose(outer, source, steps)?;
        let expected = chain.exchange.artifacts();
        if chain.steps != triples
            || expected.report != artifacts.report
            || expected.primary != artifacts.primary
            || expected.witness != artifacts.witness
            || expected.contract != artifacts.contract
            || expected.projection != artifacts.projection
            || expected.realization != artifacts.realization
        {
            return Err(Code::Chain.into());
        }
        self.check()
    }
}
