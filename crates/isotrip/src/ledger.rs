// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ledger language 1 occurrence accounting for edition 0.3 operations.

use super::{Context, Method, Plan, Recipe, Request, Result};
use serde_json::{Value, json};

#[derive(Debug)]
pub(super) struct Gap {
    key: String,
    primary: Option<Vec<Vec<String>>>,
    remaining: Option<Vec<Vec<String>>>,
}

impl Gap {
    pub(super) fn new(key: &str, primary: Vec<Vec<String>>, method: Option<Method>) -> Self {
        let remaining = match method {
            None => None,
            Some(Method::Irreversible) => Some(primary.clone()),
            Some(_) => Some(Vec::new()),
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
            remaining: None,
        }
    }

    pub(super) fn omits(&self) -> bool {
        self.primary.as_ref().is_some_and(|gaps| !gaps.is_empty())
    }

    fn entry(&self, verified: bool) -> Value {
        let certainty = if verified {
            "verified"
        } else if self.primary.is_some() {
            "observed"
        } else {
            "unknown"
        };
        json!([self.key, "0", certainty, self.primary, self.remaining])
    }
}

impl Context<'_> {
    pub(super) fn forecast(&self, request: &Request<'_>, recipe: &Recipe) -> Result<Plan> {
        let c = &request.control;
        let forward = if c.route == "csv-matrix-1" {
            "cells"
        } else {
            c.requested.as_str()
        };
        let exclusions = recipe
            .facts
            .exclusions
            .iter()
            .map(super::control::Feature::key)
            .collect::<Vec<_>>();
        let contract = self.json(&json!({
            "language":"isotrip-ledger-1","stage":"stageContract","mapping":c.route,
            "context":[],"input":request.input.strip_prefix("file-sha256:"),
            "scope":c.scope,"forward":[forward],"recover":c.recover,
            "methods":c.methods,"allowLoss":c.allow_loss,"control":self.hash(request.bytes)?,
            "exclusions":exclusions,
        }))?;
        let projection=self.json(&json!({
            "language":"isotrip-ledger-1","stage":"stageProjected","request":self.hash(&contract)?,
            "coverage":recipe.coverage(),"method":recipe.method,"witness":recipe.witness.as_ref().map(|w|w.format),
            "entries":recipe.entries(false),
        }))?;
        Ok(Plan {
            contract,
            projection,
            method: recipe.method,
            error: recipe.failure.clone(),
        })
    }

    pub(super) fn realize(&self, plan: &Plan, recipe: &Recipe, report: &[u8]) -> Result<Vec<u8>> {
        let committed = recipe.failure.is_none();
        let witness = if let Some(w) = &recipe.witness {
            json!([w.format, self.hash(&w.bytes)?])
        } else {
            Value::Null
        };
        self.json(&json!({
            "language":"isotrip-ledger-1","stage":"stageRealized","request":self.hash(&plan.contract)?,
            "projection":self.hash(&plan.projection)?,"coverage":recipe.coverage(),
            "status":if committed {"committed"} else {"refused"},
            "error":recipe.failure.as_ref().map(|f|&f.code),"method":recipe.method,
            "primary":if committed {Some(self.hash(&recipe.primary)?)} else {None},
            "witness":witness,"report":self.hash(report)?,"entries":recipe.entries(committed),
        }))
    }
}

impl Recipe {
    fn coverage(&self) -> &'static str {
        if self.gaps.iter().any(|g| g.primary.is_none()) {
            "shape"
        } else {
            "instance"
        }
    }

    fn entries(&self, verified: bool) -> Vec<Value> {
        self.gaps.iter().map(|gap| gap.entry(verified)).collect()
    }
}
