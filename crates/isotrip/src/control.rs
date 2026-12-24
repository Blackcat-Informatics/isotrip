// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Closed edition 0.3 control records. Commitments always cover original bytes.

use super::{Code, Context, Digests, Result, commitment};
use isotrip_exchange::document::{Fields, items, members, string, strings, variant};
use purrdf_lex::json::{Object, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Return procedure in Core preference order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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

/// Each method under its lowercase JSON name.
pub(super) const METHODS: [(&str, Method); 4] = [
    ("intrinsic", Method::Intrinsic),
    ("residual", Method::Residual),
    ("archival", Method::Archival),
    ("irreversible", Method::Irreversible),
];

impl Method {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Intrinsic => "intrinsic",
            Self::Residual => "residual",
            Self::Archival => "archival",
            Self::Irreversible => "irreversible",
        }
    }
}

/// A method list in its JSON spellings.
pub(super) fn methods(value: Value) -> Option<Vec<Method>> {
    items(value, |method| variant(&method, &METHODS))
}

#[derive(Debug)]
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
    /// The closed control record; `parameters` may be absent.
    pub(super) fn read(value: Value) -> Option<Self> {
        let mut fields = Fields::of(value)?;
        let control = Self {
            revision: fields.required("revision", string)?,
            id: fields.required("id", string)?,
            route: fields.required("route", string)?,
            from: fields.required("from", string)?,
            to: fields.required("to", string)?,
            scope: fields.required("scope", string)?,
            requested: fields.required("requested", string)?,
            recover: fields.required("recover", string)?,
            methods: fields.required("methods", methods)?,
            allow_loss: fields.required("allowLoss", strings)?,
            input: fields.required("input", Some)?,
            dependencies: fields.required("dependencies", strings)?,
            pins: fields
                .required("pins", |v| members(v, string))?
                .into_iter()
                .collect(),
            parameters: fields.defaulted("parameters", |v| {
                Some(members(v, Some)?.into_iter().collect())
            })?,
        };
        fields.close()?;
        Some(control)
    }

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

#[derive(Debug, Clone)]
pub(super) struct Feature {
    name: String,
    count: Option<String>,
    location: Option<String>,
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

    /// `feature`, `count`, `location`, and `step` when present.
    fn value(&self) -> Value {
        let mut out = Object::new()
            .with("feature", self.name.as_str())
            .with("count", self.count.as_deref())
            .with("location", self.location.as_deref());
        if let Some(step) = &self.step {
            out.push("step", step.as_str());
        }
        out.into()
    }
}

fn features(list: &[Feature]) -> Value {
    Value::array(list.iter().map(Feature::value))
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
    /// The pretty report, members in report order.
    pub(super) fn report(
        &self,
        request: &super::Request<'_>,
        facts: &Observations,
        result: &Result<super::Delivery<'_>>,
        digests: &mut Digests,
    ) -> Result<Vec<u8>> {
        let report = self.report_document(request, facts, result, digests)?;
        self.written(&report.into(), true)
    }

    /// The report members in report order. A delivery sets its product digests.
    pub(super) fn report_document(
        &self,
        request: &super::Request<'_>,
        facts: &Observations,
        result: &Result<super::Delivery<'_>>,
        digests: &mut Digests,
    ) -> Result<Object> {
        let c = &request.control;
        let success = result.as_ref().ok();
        let mut witnesses = Vec::new();
        if let Some(delivery) = success
            && let Some(w) = delivery.witness
        {
            let hex = digests.witness.insert(self.seal(request, &w.bytes)?);
            let entry = Object::new()
                .with("role", w.role)
                .with("format", w.format)
                .with("commitment", commitment(hex));
            witnesses.push(Value::from(entry));
        }
        let request_commitment = commitment(&digests.control);
        let primary = match success {
            Some(d) => Some(commitment(
                digests.primary.insert(self.seal(request, d.primary)?),
            )),
            None => None,
        };
        let check = success.map(|d| {
            if d.method == Method::Irreversible {
                "forward"
            } else {
                "inverse"
            }
        });
        let mut report = Object::new()
            .with("revision", c.revision.as_str())
            .with("id", c.id.as_str())
            .with("route", c.route.as_str())
            .with("from", c.from.as_str())
            .with("to", c.to.as_str())
            .with("scope", c.scope.as_str())
            .with("requested", c.requested.as_str())
            .with("recover", c.recover.as_str())
            .with("input", request.input.as_str())
            .with("request", request_commitment)
            .with(
                "status",
                if success.is_some() {
                    "committed"
                } else {
                    "refused"
                },
            )
            .with("achieved", success.map(|_| c.requested.as_str()))
            .with("recovery", success.map(|d| d.method.name()))
            .with("commitment", primary)
            .with("witnesses", witnesses)
            .with("losses", features(&facts.losses))
            .with("exclusions", features(&facts.exclusions))
            .with("dependencies", Value::array(facts.dependencies.iter()))
            .with("types", facts.types.clone())
            .with("check", check)
            .with("error", result.as_ref().err().map(super::Failure::value));
        if let Some(asset) = &facts.asset {
            report.push("asset", asset.clone());
        }
        Ok(report)
    }
}
