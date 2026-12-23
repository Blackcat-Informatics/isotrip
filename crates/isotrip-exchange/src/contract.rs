// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Close the mapping, feature set and delivery policy before reading source data.

use super::{
    Amounts, Cancellation, Error, Pin, Profile, Projection, Result, Value, decode, digest, encode,
    ensure, hex, json, object,
};
use isotrip_columnar::BINDINGS;
use isotrip_profile::{Codec, Store};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub(super) enum Method {
    Intrinsic,
    Residual,
    Archival,
}

impl Method {
    pub(super) fn witness(self) -> Option<&'static str> {
        match self {
            Self::Intrinsic => None,
            Self::Residual => Some("climate-context-1"),
            Self::Archival => Some("climate-rows-1"),
        }
    }
}

pub(super) struct Authority {
    pub(super) methods: Vec<Method>,
    pub(super) roots: Vec<[String; 3]>,
    pub(super) store: Vec<([String; 3], String)>,
}

fn pin([id, revision, hash]: [String; 3]) -> Result<Pin> {
    let digest = hex::decode_32_canonical(&hash).ok_or(Error::Bind)?;
    Ok(Pin {
        id,
        revision,
        digest,
    })
}

fn unique<T: Ord>(values: &[T]) -> bool {
    values.iter().collect::<BTreeSet<_>>().len() == values.len()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Contract {
    language: String,
    stage: String,
    mapping: String,
    input: String,
    context: Vec<[String; 3]>,
    scope: String,
    forward: Vec<String>,
    recover: String,
    methods: Vec<Method>,
    allow_loss: Vec<String>,
    #[serde(rename = "control")]
    _control: (),
    exclusions: Vec<String>,
}

pub(super) struct Mapping {
    pub(super) from: Profile,
    pub(super) to: Option<Profile>,
    pub(super) input: [u8; 32],
    pub(super) selected: Option<Method>,
    pub(super) request: String,
    pub(super) forward_ok: bool,
    facts: BTreeSet<String>,
    rule: Option<String>,
}

fn terms(profile: &Profile, member: &str) -> Result<BTreeSet<String>> {
    profile
        .contributions()
        .iter()
        .filter(|e| e.member == member)
        .map(|e| {
            e.value
                .as_array()
                .and_then(|parts| parts.get(1))
                .and_then(purrdf_lex::json::Value::as_str)
                .map(String::from)
                .ok_or(Error::Schema)
        })
        .collect()
}

impl Contract {
    fn validate(&self, permissions: &[Method]) -> Result<()> {
        if self.language != "isotrip-ledger-1"
            || self.stage != "stageContract"
            || self.scope != "rows"
            || self.forward.is_empty()
            || !unique(&self.forward)
            || self.methods.is_empty()
            || !unique(&self.methods)
            || !self.allow_loss.is_empty()
            || self.exclusions != ["Physical", "Lexical"]
            || !unique(permissions)
        {
            return Err(Error::Schema);
        }
        Ok(())
    }
}

impl Authority {
    pub(super) fn resolve(self, bytes: &[u8], stop: &Cancellation) -> Result<Mapping> {
        let req: Contract = object(bytes, stop)?;
        req.validate(&self.methods)?;
        let (codecs, allowed): (&[_], &[_]) = match req.mapping.as_str() {
            "parquet-arrow-1" => (&[Codec::Parquet, Codec::ArrowIpc], &[Method::Intrinsic]),
            "arrow-parquet-1" => (&[Codec::ArrowIpc, Codec::Parquet], &[Method::Intrinsic]),
            "climate-flat-1" => (&[Codec::Parquet], &[Method::Residual, Method::Archival]),
            _ => return Err(Error::Schema),
        };
        if self.roots.len() != codecs.len() {
            return Err(Error::Bind);
        }
        let mut store = Store::new();
        for (key, data) in self.store {
            stop.check()?;
            if store.insert(pin(key)?, decode(&data)?).is_some() {
                return Err(Error::Bind);
            }
        }
        let mut profiles = Vec::new();
        for (root, codec) in self.roots.into_iter().zip(codecs) {
            let p = Profile::compile(
                &pin(root)?,
                &store,
                &BINDINGS,
                None,
                Amounts::default(),
                stop,
            )?;
            if p.codec() != *codec {
                return Err(Error::Bind);
            }
            profiles.push(p);
        }
        let expected = profiles
            .iter()
            .flat_map(|p| p.closure().iter().map(|d| &d.pin));
        if !req
            .context
            .into_iter()
            .map(pin)
            .collect::<Result<Vec<_>>>()?
            .iter()
            .eq(expected)
        {
            return Err(Error::Bind);
        }
        let mut profiles = profiles.into_iter();
        let from = profiles.next().ok_or(Error::Bind)?;
        let to = profiles.next();
        let facts = terms(&from, "facts")?;
        let rule = terms(&from, "rule")?.into_iter().next();
        let forward_ok = if let Some(target) = &to {
            if req.recover != "isotrip-profile-1" || req.forward != ["isotrip-profile-1"] {
                return Err(Error::Schema);
            }
            compatible(&from, target)
        } else {
            super::climate::validate(&from, &facts, rule.as_deref(), &req.recover, &req.forward)?
        };
        let selected = allowed
            .iter()
            .copied()
            .find(|m| req.methods.contains(m) && self.methods.contains(m));
        Ok(Mapping {
            from,
            to,
            request: digest(bytes),
            selected,
            facts,
            rule,
            forward_ok,
            input: hex::decode_32_canonical(&req.input).ok_or(Error::Bind)?,
        })
    }
}

fn compatible(from: &Profile, to: &Profile) -> bool {
    fn obligations(profile: &Profile) -> impl Iterator<Item = (&str, &purrdf_lex::json::Value)> {
        profile
            .contributions()
            .iter()
            .filter(|c| c.member != "codec")
            .map(|c| (c.member, &c.value))
    }
    from.fields() == to.fields() && obligations(from).eq(obligations(to))
}

impl Mapping {
    pub(super) fn method(&self) -> Option<Method> {
        self.selected.filter(|_| self.forward_ok)
    }

    fn entries(&self, view: &Projection, verified: bool) -> Result<Vec<Value>> {
        let flat = self.to.is_none();
        let all = if flat {
            if view.rows().len() > super::FILE / 64 {
                return Err(Error::Limit);
            }
            (0..view.rows().len())
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut entries = Vec::new();
        let recovered = self.method().map(|_| Vec::<String>::new());
        let certainty = if verified {
            "verified"
        } else if flat {
            "conditional"
        } else {
            "observed"
        };
        let entry = |kind: &str, key: &str, gaps: &[String]| {
            let id = if flat {
                key.to_string()
            } else {
                format!("{kind}:{key}")
            };
            if !flat && !self.forward_ok {
                json!([id, "0", "unknown", null, null])
            } else {
                json!([id, "0", certainty, gaps, recovered])
            }
        };
        for f in self.from.fields() {
            let gaps: &[String] = if !flat || matches!(f.name.as_str(), "start" | "temperature") {
                &[]
            } else {
                &all
            };
            entries.push(entry("field", &f.name, gaps));
        }
        for iri in &self.facts {
            if verified
                && flat
                && !view
                    .facts()
                    .iter()
                    .filter(|f| &*f.predicate == iri)
                    .map(|f| f.row)
                    .eq(0..view.rows().len())
            {
                return Err(Error::Evidence);
            }
            entries.push(entry("fact", iri, &all));
        }
        if let Some(iri) = &self.rule {
            if flat && !verified {
                entries.push(json!([iri, "0", "unknown", null, null]));
            } else {
                let gaps = if flat {
                    view.assessments()
                        .iter()
                        .map(|a| a.target.to_string())
                        .collect()
                } else {
                    Vec::new()
                };
                entries.push(entry("rule", iri, &gaps));
            }
        }
        Ok(entries)
    }

    pub(super) fn projection(&self, view: &Projection) -> Result<Value> {
        Ok(
            json!({"language":"isotrip-ledger-1","stage":"stageProjected","request":self.request,
            "coverage":if self.to.is_none(){"shape"}else{"instance"},"method":self.method(),
            "witness":self.method().and_then(Method::witness), "entries":self.entries(view,false)?}),
        )
    }

    pub(super) fn realization(
        &self,
        view: &Projection,
        forecast: &[u8],
        primary: Option<&[u8]>,
        witness: Option<&[u8]>,
    ) -> Result<Value> {
        let method = self.method();
        let committed = method.is_some();
        let format = method.and_then(Method::witness);
        ensure(committed == primary.is_some() && format.is_some() == witness.is_some())?;
        let entries = self.entries(view, committed)?;
        Ok(
            json!({"language":"isotrip-ledger-1","stage":"stageRealized","request":self.request,
            "projection":digest(forecast),"coverage":if committed || self.to.is_some() {"instance"}else{"shape"},
            "status":if committed{"committed"}else{"refused"},"error":(!committed).then_some("E_LOSS"),
            "report":null,"method":method,"primary":primary.map(digest),
            "witness":format.zip(witness.map(digest)), "entries":entries}),
        )
    }

    pub(super) fn documents(
        &self,
        view: &Projection,
        primary: Option<&[u8]>,
        witness: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let forecast = encode(&self.projection(view)?)?;
        let report = encode(&self.realization(view, &forecast, primary, witness)?)?;
        Ok((forecast, report))
    }
}
