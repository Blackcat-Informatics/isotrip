// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Closed edition 0.3 control records. Commitments always cover original bytes.

use super::{Code, Context, Failure, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Return procedure in Core preference order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    /// Primary alone under authorized interpretation.
    Intrinsic,
    /// Primary plus missing distinctions.
    Residual,
    /// Independently complete source witness.
    Archival,
    /// Explicitly waived return losses.
    Irreversible,
}

pub(super) const ORDER: [Method; 4] = [
    Method::Intrinsic,
    Method::Residual,
    Method::Archival,
    Method::Irreversible,
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Control {
    pub revision: String,
    pub id: String,
    pub route: String,
    pub from: String,
    pub to: String,
    pub scope: String,
    pub requested: String,
    pub recover: String,
    pub methods: Vec<Method>,
    pub allow_loss: Vec<String>,
    pub input: Value,
    pub dependencies: Vec<String>,
    pub pins: BTreeMap<String, String>,
    #[serde(default)]
    pub parameters: BTreeMap<String, Value>,
}

fn distinct(values: &[String]) -> bool {
    values
        .iter()
        .all(|name| !name.is_empty() && !name.contains('*'))
        && values.iter().collect::<BTreeSet<_>>().len() == values.len()
}

pub(super) fn key(value: &str) -> Result<usize> {
    value
        .parse::<usize>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == value)
        .ok_or_else(|| Code::Selection.into())
}

pub(super) fn digest(value: &str) -> bool {
    purrdf_hash::hex::decode_32_canonical(value).is_some()
}

impl Control {
    pub(super) fn validate(&self) -> Result<()> {
        if self.revision != "0.3" {
            return Err(Code::Version.into());
        }
        let ok = [
            &self.id,
            &self.from,
            &self.to,
            &self.route,
            &self.scope,
            &self.requested,
            &self.recover,
        ]
        .iter()
        .all(|s| !s.is_empty())
            && !self.methods.is_empty()
            && self.methods.iter().collect::<BTreeSet<_>>().len() == self.methods.len()
            && distinct(&self.allow_loss)
            && distinct(&self.dependencies)
            && self.dependencies.iter().all(|id| {
                id.strip_prefix("prior:")
                    .or_else(|| id.strip_prefix("context:"))
                    .is_some_and(digest)
            })
            && self.pins.iter().all(|(k, p)| key(k).is_ok() && digest(p))
            && (self.input.is_null()
                || self
                    .input
                    .as_str()
                    .and_then(|s| s.strip_prefix("file-sha256:"))
                    .is_some_and(digest));
        if !ok {
            return Err(Code::Route.into());
        }
        Ok(())
    }

    pub(super) fn select(
        &self,
        scope: &str,
        requested: &str,
        recover: &str,
        parameters: &[&str],
    ) -> Result<()> {
        if self.scope != scope || self.requested != requested || self.recover != recover {
            return Err(Code::Selection.into());
        }
        if self
            .parameters
            .keys()
            .any(|k| !parameters.contains(&k.as_str()))
        {
            return Err(Code::Route.into());
        }
        Ok(())
    }

    pub(super) fn asset(&self) -> Result<usize> {
        key(self.scope.strip_prefix("asset/").ok_or(Code::Selection)?)
    }
}

#[derive(Debug, Serialize, Clone)]
pub(super) struct Feature {
    #[serde(rename = "feature")]
    name: String,
    count: Option<String>,
    location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
}

impl Feature {
    pub(super) fn key(&self) -> &str {
        &self.name
    }
    pub(super) fn new(feature: &str, count: Option<usize>) -> Self {
        Self {
            name: feature.to_owned(),
            count: count.map(|n| n.to_string()),
            location: None,
            step: None,
        }
    }
}

#[derive(Debug, Serialize)]
struct Delivery<'a> {
    role: &'a str,
    format: &'a str,
    commitment: String,
}

#[derive(Debug, Serialize)]
struct Report<'a> {
    revision: &'a str,
    id: &'a str,
    route: &'a str,
    from: &'a str,
    to: &'a str,
    scope: &'a str,
    requested: &'a str,
    recover: &'a str,
    input: String,
    request: String,
    status: &'a str,
    achieved: Option<&'a str>,
    recovery: Option<Method>,
    commitment: Option<String>,
    witnesses: Vec<Delivery<'a>>,
    losses: &'a [Feature],
    exclusions: &'a [Feature],
    dependencies: &'a [String],
    types: &'a [Value],
    check: Option<&'a str>,
    error: Option<&'a Failure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    asset: Option<&'a Value>,
}

#[derive(Default, Debug)]
pub(super) struct Observations {
    pub losses: Vec<Feature>,
    pub exclusions: Vec<Feature>,
    pub dependencies: Vec<String>,
    pub types: Vec<Value>,
    pub asset: Option<Value>,
}

impl Context<'_> {
    pub(super) fn report(
        &self,
        request: &super::Request<'_>,
        facts: &Observations,
        result: &Result<super::Delivery<'_>>,
    ) -> Result<Vec<u8>> {
        let c = &request.control;
        let success = result.as_ref().ok();
        let mut witnesses = Vec::new();
        if let Some(delivery) = success
            && let Some(w) = delivery.witness
        {
            witnesses.push(Delivery {
                role: w.role,
                format: w.format,
                commitment: self.commit(&w.bytes)?,
            });
        }
        let report = Report {
            revision: &c.revision,
            id: &c.id,
            route: &c.route,
            from: &c.from,
            to: &c.to,
            scope: &c.scope,
            requested: &c.requested,
            recover: &c.recover,
            input: request.input.clone(),
            request: self.commit(request.bytes)?,
            status: if success.is_some() {
                "committed"
            } else {
                "refused"
            },
            achieved: success.map(|_| c.requested.as_str()),
            recovery: success.map(|d| d.method),
            commitment: success.map(|d| self.commit(d.primary)).transpose()?,
            witnesses,
            losses: &facts.losses,
            exclusions: &facts.exclusions,
            dependencies: &facts.dependencies,
            types: &facts.types,
            check: success.map(|d| {
                if d.method == Method::Irreversible {
                    "forward"
                } else {
                    "inverse"
                }
            }),
            error: result.as_ref().err(),
            asset: facts.asset.as_ref(),
        };
        self.pretty(&report)
    }
}
