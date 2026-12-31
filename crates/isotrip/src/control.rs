// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Closed edition 0.3 control records. Commitments always cover original bytes.

use super::evidence::{Delivered, Diagnostic, Document, Report, Selected, TypeBinding};
use super::{Code, Context, Digests, Result, commitment};
use isotrip_exchange::document::{Fields, items, members, string, strings, variant};
use isotrip_format::Alias;
use isotrip_value::Model;
use purrdf_lex::json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub use isotrip_format::Recovery as Method;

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
    thin_rust_hex::decode_32_canonical(value).is_some()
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

    /// Check the members under the definition that `owner` names. Its edition
    /// states the revision of a control record.
    pub(super) fn validate(&self, owner: &Alias) -> Result<()> {
        if owner.token != format!("{}-{}", owner.name, self.revision) {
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

/// A lost or excluded feature, with the step of a composed path that lost it.
#[derive(Debug, Clone, Model)]
pub(super) struct Feature {
    #[model(rename = "feature")]
    name: String,
    count: Option<String>,
    location: Option<String>,
    #[model(default, skip_if = Option::is_none)]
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

#[derive(Default, Debug)]
pub(super) struct Observations {
    pub losses: Vec<Feature>,
    pub exclusions: Vec<Feature>,
    pub dependencies: Vec<String>,
    pub types: Vec<TypeBinding>,
    pub asset: Option<Selected<'static>>,
}

impl Context<'_> {
    /// The report of one transfer.
    pub(super) fn report(
        &self,
        request: &super::Request<'_>,
        facts: &Observations,
        result: &Result<super::Delivery<'_>>,
        digests: &mut Digests,
    ) -> Result<Vec<u8>> {
        let report = self.report_record(request, facts, result, digests)?;
        self.document(Document::Report, &report)
    }

    /// The report of `request`. A delivery sets its product digests.
    pub(super) fn report_record<'a>(
        &self,
        request: &'a super::Request<'_>,
        facts: &'a Observations,
        result: &'a Result<super::Delivery<'_>>,
        digests: &mut Digests,
    ) -> Result<Report<'a>> {
        let c = &request.control;
        let success = result.as_ref().ok();
        let mut witnesses = Vec::new();
        if let Some(delivery) = success
            && let Some(w) = delivery.witness
        {
            let hex = digests.witness.insert(self.seal(request, &w.bytes)?);
            witnesses.push(Delivered {
                role: w.role.into(),
                format: w.format.as_str().into(),
                commitment: commitment(hex).into(),
            });
        }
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
        let (matrix, datasets) = if success.is_some() {
            (self.matrix_commitment(c)?, self.dataset_context(c)?)
        } else {
            (None, None)
        };
        let status = if success.is_some() {
            "committed"
        } else {
            "refused"
        };
        Ok(Report {
            revision: c.revision.as_str().into(),
            id: c.id.as_str().into(),
            route: c.route.as_str().into(),
            from: c.from.as_str().into(),
            to: c.to.as_str().into(),
            scope: c.scope.as_str().into(),
            requested: c.requested.as_str().into(),
            recover: c.recover.as_str().into(),
            input: request.input.as_str().into(),
            request: commitment(&digests.control).into(),
            status: status.into(),
            achieved: success.map(|_| c.requested.as_str().into()),
            recovery: success.map(|d| d.method.name().into()),
            commitment: primary.map(Into::into),
            witnesses,
            losses: facts.losses.clone(),
            exclusions: facts.exclusions.clone(),
            dependencies: facts
                .dependencies
                .iter()
                .map(|d| d.as_str().into())
                .collect(),
            types: facts.types.clone(),
            check: check.map(Into::into),
            error: result.as_ref().err().map(|failure| Diagnostic {
                code: failure.code.as_str().into(),
                record: failure.record.as_deref().map(Into::into),
                offset: failure.offset.as_deref().map(Into::into),
            }),
            asset: facts.asset.clone(),
            matrix_definition: matrix.map(Into::into),
            dataset_definitions: datasets,
            unit_definition: if success.is_some() {
                self.unit_commitment(c)?.map(Into::into)
            } else {
                None
            },
            steps: None,
        })
    }
}
