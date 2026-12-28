// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Close the mapping, feature set and delivery policy before reading source data.

use super::Receiver;
use super::document::{Fields, items, string, strings, tuple, variant};
use super::{
    Amounts, Cancellation, Digest, Error, Pin, Profile, Projection, Result, Value, decode, digest,
    ensure, hex,
};
use isotrip_format::{Binding, ContractSpec, Directions, ProjectionSpec, Quantity};
use isotrip_profile::Store;
use purrdf_lex::json::{self, Object};
use purrdf_lex::json_escape::{JsonEscapes, push_string};
use std::collections::BTreeSet;
use std::fmt::Write as _;

pub(super) use isotrip_format::Method;

pub(super) struct Authority {
    pub(super) methods: Vec<Method>,
    pub(super) roots: Vec<[String; 3]>,
    pub(super) store: Vec<([String; 3], String)>,
}

/// Bind the exact request grammar to discovery or committed evidence.
pub(super) fn identify(document: &mut Object, field: &str, pin: &Pin) {
    document.insert(
        field,
        Value::array([
            pin.id.clone(),
            pin.revision.clone(),
            hex::encode(&pin.digest),
        ]),
    );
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
    bindings: &[Binding],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Vec<Profile>> {
    stop.check()?;
    let mut declarations = Store::new();
    let mut left = limits[Quantity::DeclarationBytes];
    for (key, data) in store {
        stop.check()?;
        let bytes = decode(&data, left)?;
        left -= bytes.len();
        if declarations.insert(pin(key)?, bytes).is_some() {
            return Err(Error::Bind);
        }
    }
    roots
        .into_iter()
        .map(|root| {
            let root = pin(root)?;
            Ok(Profile::compile(
                &root,
                &declarations,
                bindings,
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

pub(super) struct Mapping<'a> {
    pub(super) intermediate: Option<isotrip_rdf::Binding>,
    pub(super) host: &'a Receiver<'a>,
    selection: Option<&'a ProjectionSpec>,
    pub(super) source_plan: Option<Directions>,
    pub(super) target_plan: Directions,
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
    fn read(value: Value, rules: &ContractSpec) -> Option<Self> {
        let keys = &rules.fields;
        let mut fields = Fields::of(value)?;
        let contract = Self {
            language: fields.required(&keys.language, string)?,
            stage: fields.required(&keys.stage, string)?,
            mapping: fields.required(&keys.mapping, string)?,
            input: fields.required(&keys.input, string)?,
            context: fields.required(&keys.context, |v| items(v, triple))?,
            scope: fields.required(&keys.scope, string)?,
            forward: fields.required(&keys.forward, strings)?,
            recover: fields.required(&keys.recover, string)?,
            methods: fields.required(&keys.methods, |v| {
                items(v, |m| variant(&m, &rules.vocabulary))
            })?,
            allow_loss: if rules.omit_empty_waivers {
                fields.defaulted(&keys.allow_loss, strings)?
            } else {
                fields.required(&keys.allow_loss, strings)?
            },
            exclusions: fields.required(&keys.exclusions, strings)?,
        };
        fields.required(&keys.control, |v| v.is_null().then_some(()))?;
        fields.close()?;
        Some(contract)
    }

    fn validate(&self, permissions: &[Method], rules: &ContractSpec) -> Result<()> {
        if self.language != rules.discriminator
            || self.stage != rules.stage
            || self.scope != rules.scope
            || self.forward.is_empty()
            || !unique(&self.forward)
            || self.methods.is_empty()
            || !unique(&self.methods)
            || !self.allow_loss.is_empty()
            || self.exclusions != rules.exclusions
            || !unique(permissions)
        {
            return Err(Error::Schema);
        }
        Ok(())
    }
}

fn check_context(
    profiles: &[Profile],
    codecs: &[String],
    library: Option<&Pin>,
    host: &Receiver<'_>,
    context: Vec<[String; 3]>,
    dataset: Option<&Pin>,
) -> Result<()> {
    if profiles
        .iter()
        .zip(codecs)
        .any(|(p, codec)| p.codec().name != *codec)
    {
        return Err(Error::Bind);
    }
    // Shipped carrier names already have immutable language 1 meanings.
    // A receiver override changes the permitted inverse, so bind its
    // independent physical pin into the committed context of both legs.
    let overrides = codecs.iter().filter_map(|alias| {
        host.storage
            .iter()
            .find(|(key, _)| key.name == *alias)
            .map(|(_, reader)| reader.pin())
    });
    let expected = profiles
        .iter()
        .flat_map(|p| p.closure().iter().map(|d| &d.pin))
        .chain(library)
        .chain(overrides)
        .chain(dataset);
    if !context
        .into_iter()
        .map(pin)
        .collect::<Result<Vec<_>>>()?
        .iter()
        .eq(expected)
    {
        return Err(Error::Bind);
    }
    Ok(())
}

fn plans(
    host: &Receiver<'_>,
    from: &Profile,
    to: Option<&Profile>,
    selection: Option<&ProjectionSpec>,
) -> Result<(Option<Directions>, Directions)> {
    if let Some(target) = to {
        return Ok((
            Some(host.directions(&from.codec())?),
            host.directions(&target.codec())?,
        ));
    }
    let layout = host
        .registry
        .projection(&selection.ok_or(Error::Bind)?.target)
        .ok_or(Error::Bind)?;
    Ok((None, Directions::compile(host.registry, layout)?))
}

impl Authority {
    pub(super) fn resolve<'a>(
        self,
        bytes: &[u8],
        host: &'a Receiver<'a>,
        stop: &Cancellation,
    ) -> Result<Mapping<'a>> {
        let plan = host.registry.row_contract()?;
        let rules = &plan.rules;
        let req =
            Contract::read(host.documents.object(bytes, stop)?, rules).ok_or(Error::Schema)?;
        req.validate(&self.methods, rules)?;
        if req.methods.iter().any(|m| !rules.methods.contains(m)) {
            return Err(Error::Excluded(Box::new(plan.pin.clone())));
        }
        let (import, library) = host
            .registry
            .imports()
            .find(|(entry, _)| entry.name == req.mapping)
            .ok_or(Error::Schema)?;
        let codecs = &import.roots;
        let selection = import.projection.as_ref();
        if self.roots.len() != codecs.len() {
            return Err(Error::Bind);
        }
        let profiles = compile(
            self.roots,
            self.store,
            &host.registry.bindings(),
            host.limits,
            stop,
        )?;
        let intermediate = (profiles.len() > 1)
            .then(|| host.intermediary())
            .transpose()?;
        let dataset = intermediate
            .as_ref()
            .map(|binding| {
                binding
                    .plan(isotrip_format::Direction::Read)
                    .map(|reader| (reader.pin() != &binding.alias().pin).then_some(reader.pin()))
            })
            .transpose()?
            .flatten();
        check_context(&profiles, codecs, library, host, req.context, dataset)?;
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
            super::climate::validate(
                selection.ok_or(Error::Bind)?,
                &from,
                &facts,
                rule.as_deref(),
                &req.recover,
                &req.forward,
            )?
        };
        let selected = import
            .methods
            .iter()
            .copied()
            .find(|m| req.methods.contains(m) && self.methods.contains(m));
        let (source_plan, target_plan) = plans(host, &from, to.as_ref(), selection)?;
        Ok(Mapping {
            intermediate,
            host,
            selection,
            source_plan,
            target_plan,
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
fn gaps(rows: impl IntoIterator<Item = usize>, limit: usize) -> Result<String> {
    let mut out = String::from("[");
    for row in rows {
        if out.len() > 1 {
            out.push(',');
        }
        let _ = write!(out, "\"{row}\"");
        if out.len() >= limit {
            return Err(Error::Limit);
        }
    }
    out.push(']');
    Ok(out)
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

impl Mapping<'_> {
    pub(super) fn selection(&self) -> Result<&ProjectionSpec> {
        self.selection.ok_or(Error::Bind)
    }

    pub(super) fn witness(&self, method: Method) -> Option<&str> {
        let selection = self.selection?;
        match method {
            Method::Intrinsic => None,
            Method::Residual => Some(&selection.residual),
            Method::Archival => Some(&selection.archive),
        }
    }

    pub(super) fn method(&self) -> Option<Method> {
        self.selected.filter(|_| self.forward_ok)
    }

    fn certainty(&self, verified: bool) -> &'static str {
        if verified {
            "verified"
        } else if self.to.is_none() {
            "conditional"
        } else {
            "observed"
        }
    }

    /// Append the JSON array of the ledger entries of `view` to `out`.
    fn entries(&self, view: &Projection, verified: bool, out: &mut String) -> Result<()> {
        let flat = self.to.is_none();
        let rows = view.rows().len();
        let limit = self.host.limits[Quantity::Product];
        let all = gaps(if flat { 0..rows } else { 0..0 }, limit)?;
        let recovered = if self.method().is_some() {
            "[]"
        } else {
            "null"
        };
        let certainty = self.certainty(verified);
        out.push('[');
        let start = out.len();
        // An entry is unknown without a gap list, or when the target profile
        // is incompatible.
        let entry = |out: &mut String, kind: &str, key: &str, listed: Option<&str>| -> Result<()> {
            if listed.is_some_and(|list| list.len() > limit.saturating_sub(out.len())) {
                return Err(Error::Limit);
            }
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
            if out.len() > limit {
                return Err(Error::Limit);
            }
            Ok(())
        };
        for f in self.from.fields() {
            let none = !flat
                || self
                    .selection()?
                    .fields
                    .iter()
                    .any(|selected| selected.column.name == f.name);
            entry(
                out,
                "field",
                &f.name,
                Some(if none { "[]" } else { all.as_str() }),
            )?;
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
            entry(out, "fact", iri, Some(&all))?;
        }
        if let Some(iri) = &self.rule {
            if flat && !verified {
                entry(out, "rule", iri, None)?;
            } else {
                let assessed = view.assessments().iter().filter(|_| flat);
                entry(
                    out,
                    "rule",
                    iri,
                    Some(&gaps(assessed.map(|a| a.target), limit)?),
                )?;
            }
        }
        out.push(']');
        Ok(())
    }

    /// The compact JSON of `document`, members in name order, with the ledger
    /// entries of `view` as its `entries` member.
    fn ledger(&self, mut document: Object, view: &Projection, verified: bool) -> Result<String> {
        if let Some(pin) = self.host.registry.row_contract()?.explicit_pin()? {
            identify(&mut document, "contractDefinition", pin);
        }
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
        if out.len() > self.host.limits[Quantity::Product] {
            return Err(Error::Limit);
        }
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
            .with("witness", method.and_then(|m| self.witness(m)))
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
        let format = method.and_then(|m| self.witness(m));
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
        stop: &Cancellation,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let documents = self.host.documents;
        let forecast = documents.evidence(self.projection(view)?, stop)?;
        let realization = self.realization(view, &digest(&forecast), primary, witness)?;
        Ok((forecast, documents.evidence(realization, stop)?))
    }
}
