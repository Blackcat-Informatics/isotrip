// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Close the mapping, feature set and delivery policy before reading source data.

use super::document::{Fields, items, string, strings, tuple, variant};
use super::{
    Amounts, Cancellation, Digest, Error, FILE, Pin, Profile, Projection, Result, Value, bounded,
    decode, digest, ensure, hex, object,
};
use isotrip_columnar::BINDINGS;
use isotrip_profile::{Codec, Store};
use purrdf_lex::json::{self, Object};
use purrdf_lex::json_escape::{JsonEscapes, push_string};
use std::collections::BTreeSet;
use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Method {
    Intrinsic,
    Residual,
    Archival,
}

pub(super) const METHODS: [(&str, Method); 3] = [
    ("intrinsic", Method::Intrinsic),
    ("residual", Method::Residual),
    ("archival", Method::Archival),
];

impl Method {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Intrinsic => "intrinsic",
            Self::Residual => "residual",
            Self::Archival => "archival",
        }
    }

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

/// A `[id, revision, digest]` triple of strings.
pub(super) fn triple(value: Value) -> Option<[String; 3]> {
    let [id, revision, hash] = tuple(value)?.map(string);
    Some([id?, revision?, hash?])
}

/// The `[format, digest]` pair of a delivered witness with SHA-256 `sealed`,
/// or `null`.
pub(super) fn pair(format: Option<&str>, sealed: Option<&Digest>) -> Value {
    format.zip(sealed).map_or(Value::Null, |(format, sealed)| {
        Value::array([format.to_owned(), hex::encode(sealed)])
    })
}

fn pin([id, revision, hash]: [String; 3]) -> Result<Pin> {
    let digest = hex::decode_32_canonical(&hash).ok_or(Error::Bind)?;
    Ok(Pin {
        id,
        revision,
        digest,
    })
}

/// Compile each receiver-selected root against the trusted declarations of
/// `store`, in root order. A repeated store pin is refused.
pub(super) fn compile(
    roots: Vec<[String; 3]>,
    store: Vec<([String; 3], String)>,
    stop: &Cancellation,
) -> Result<Vec<Profile>> {
    stop.check()?;
    let mut declarations = Store::new();
    for (key, data) in store {
        stop.check()?;
        if declarations.insert(pin(key)?, decode(&data)?).is_some() {
            return Err(Error::Bind);
        }
    }
    roots
        .into_iter()
        .map(|root| {
            let root = pin(root)?;
            let limits = Amounts::default();
            Ok(Profile::compile(
                &root,
                &declarations,
                &BINDINGS,
                None,
                limits,
                stop,
            )?)
        })
        .collect()
}

fn unique<T: Ord>(values: &[T]) -> bool {
    values.iter().collect::<BTreeSet<_>>().len() == values.len()
}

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
    /// The closed contract record; `control` must be present and `null`.
    fn read(value: Value) -> Option<Self> {
        let mut fields = Fields::of(value)?;
        let contract = Self {
            language: fields.required("language", string)?,
            stage: fields.required("stage", string)?,
            mapping: fields.required("mapping", string)?,
            input: fields.required("input", string)?,
            context: fields.required("context", |v| items(v, triple))?,
            scope: fields.required("scope", string)?,
            forward: fields.required("forward", strings)?,
            recover: fields.required("recover", string)?,
            methods: fields.required("methods", |v| items(v, |m| variant(&m, &METHODS)))?,
            allow_loss: fields.required("allowLoss", strings)?,
            exclusions: fields.required("exclusions", strings)?,
        };
        fields.required("control", |v| v.is_null().then_some(()))?;
        fields.close()?;
        Some(contract)
    }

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
        let req = Contract::read(object(bytes, stop)?).ok_or(Error::Schema)?;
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
        let profiles = compile(self.roots, self.store, stop)?;
        if profiles
            .iter()
            .zip(codecs)
            .any(|(p, codec)| p.codec() != *codec)
        {
            return Err(Error::Bind);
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

/// The JSON array of `rows`, each as a decimal string.
fn gaps(rows: impl IntoIterator<Item = usize>) -> String {
    let mut out = String::from("[");
    for row in rows {
        if out.len() > 1 {
            out.push(',');
        }
        let _ = write!(out, "\"{row}\"");
    }
    out.push(']');
    out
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

    /// Append the JSON array of the ledger entries of `view` to `out`.
    fn entries(&self, view: &Projection, verified: bool, out: &mut String) -> Result<()> {
        let flat = self.to.is_none();
        let rows = view.rows().len();
        if flat && rows > FILE / 64 {
            return Err(Error::Limit);
        }
        let all = gaps(if flat { 0..rows } else { 0..0 });
        let recovered = if self.method().is_some() {
            "[]"
        } else {
            "null"
        };
        let certainty = if verified {
            "verified"
        } else if flat {
            "conditional"
        } else {
            "observed"
        };
        out.push('[');
        let start = out.len();
        // An entry is unknown without a gap list, or when the target profile
        // is incompatible.
        let entry = |out: &mut String, kind: &str, key: &str, listed: Option<&str>| {
            if out.len() > start {
                out.push(',');
            }
            out.push('[');
            if flat {
                push_string(out, key, JsonEscapes::ShortForms);
            } else {
                push_string(out, &format!("{kind}:{key}"), JsonEscapes::ShortForms);
            }
            match listed.filter(|_| flat || self.forward_ok) {
                Some(listed) => {
                    let _ = write!(out, ",\"0\",\"{certainty}\",{listed},{recovered}]");
                }
                None => out.push_str(",\"0\",\"unknown\",null,null]"),
            }
        };
        for f in self.from.fields() {
            let none = !flat || matches!(f.name.as_str(), "start" | "temperature");
            entry(
                out,
                "field",
                &f.name,
                Some(if none { "[]" } else { all.as_str() }),
            );
        }
        for iri in &self.facts {
            if verified
                && flat
                && !view
                    .facts()
                    .iter()
                    .filter(|f| &*f.predicate == iri)
                    .map(|f| f.row)
                    .eq(0..rows)
            {
                return Err(Error::Evidence);
            }
            entry(out, "fact", iri, Some(&all));
        }
        if let Some(iri) = &self.rule {
            if flat && !verified {
                entry(out, "rule", iri, None);
            } else {
                let assessed = view.assessments().iter().filter(|_| flat);
                entry(out, "rule", iri, Some(&gaps(assessed.map(|a| a.target))));
            }
        }
        out.push(']');
        Ok(())
    }

    /// The compact JSON of `document`, members in name order, with the ledger
    /// entries of `view` as its `entries` member.
    fn ledger(&self, mut document: Object, view: &Projection, verified: bool) -> Result<String> {
        document.sort_keys();
        let mut out = String::from("{");
        for (name, value) in document.iter() {
            if out.len() > 1 {
                out.push(',');
            }
            push_string(&mut out, name, JsonEscapes::ShortForms);
            out.push(':');
            if name == "entries" {
                self.entries(view, verified, &mut out)?;
            } else {
                json::write_into(&mut out, value, json::Format::COMPACT);
            }
        }
        out.push('}');
        Ok(out)
    }

    /// The forecast ledger of `view`, as compact JSON with sorted members.
    pub(super) fn projection(&self, view: &Projection) -> Result<String> {
        let method = self.method();
        let document = Object::new()
            .with("language", "isotrip-ledger-1")
            .with("stage", "stageProjected")
            .with("request", self.request.as_str())
            .with(
                "coverage",
                if self.to.is_none() {
                    "shape"
                } else {
                    "instance"
                },
            )
            .with("method", method.map(Method::name))
            .with("witness", method.and_then(Method::witness))
            .with("entries", Value::Null);
        self.ledger(document, view, false)
    }

    /// The realized ledger of `view`, as compact JSON with sorted members, for
    /// the forecast whose hex SHA-256 is `projection` and the delivered files
    /// with SHA-256 `primary` and `witness`.
    pub(super) fn realization(
        &self,
        view: &Projection,
        projection: &str,
        primary: Option<&Digest>,
        witness: Option<&Digest>,
    ) -> Result<String> {
        let method = self.method();
        let committed = method.is_some();
        let format = method.and_then(Method::witness);
        ensure(committed == primary.is_some() && format.is_some() == witness.is_some())?;
        let coverage = if committed || self.to.is_some() {
            "instance"
        } else {
            "shape"
        };
        let document = Object::new()
            .with("language", "isotrip-ledger-1")
            .with("stage", "stageRealized")
            .with("request", self.request.as_str())
            .with("projection", projection)
            .with("coverage", coverage)
            .with("status", if committed { "committed" } else { "refused" })
            .with("error", (!committed).then_some("E_LOSS"))
            .with("report", Value::Null)
            .with("method", method.map(Method::name))
            .with("primary", primary.map(|sealed| hex::encode(sealed)))
            .with("witness", pair(format, witness))
            .with("entries", Value::Null);
        self.ledger(document, view, committed)
    }

    pub(super) fn documents(
        &self,
        view: &Projection,
        primary: Option<&Digest>,
        witness: Option<&Digest>,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let forecast = bounded(self.projection(view)?, FILE)?;
        let realization = self.realization(view, &digest(&forecast), primary, witness)?;
        Ok((forecast, bounded(realization, FILE)?))
    }
}
