// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Close the mapping, feature set and delivery policy before reading source data.

use super::Receiver;
use super::document::{Fields, items, string, strings, tuple, variant};
use super::records::{Entry, Forecast, Gaps, Realized, Records};
use super::{
    Amounts, Cancellation, Digest, Error, Pin, Profile, Projection, Result, Value, decode, digest,
    ensure, hex,
};
use isotrip_format::{Binding, ContractSpec, Directions, ProjectionSpec, Quantity};
use isotrip_profile::Store;
use purrdf_lex::json::Object;
use std::borrow::Cow;
use std::collections::BTreeSet;

pub(super) use isotrip_format::Method;

/// The language that both ledgers state.
const LEDGER: &str = "isotrip-ledger-1";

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
    pub(super) records: Records,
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

    /// The contract of `bytes` under the declaration that the receiver selected
    /// and the methods that it permits.
    fn admitted(
        bytes: &[u8],
        permissions: &[Method],
        host: &Receiver<'_>,
        stop: &Cancellation,
    ) -> Result<Self> {
        let plan = host.registry.row_contract()?;
        let owner = host.record(&host.registry.declared_protocol()?.documents.contract)?;
        let value = host.documents.parse(&owner, bytes, stop)?;
        let contract = Self::read(value, &plan.rules).ok_or(Error::Schema)?;
        contract.validate(permissions, &plan.rules)?;
        if contract
            .methods
            .iter()
            .any(|m| !plan.rules.methods.contains(m))
        {
            return Err(Error::Excluded(Box::new(plan.pin.clone())));
        }
        Ok(contract)
    }

    fn validate(&self, permissions: &[Method], rules: &ContractSpec) -> Result<()> {
        if self.language != rules.discriminator
            || self.stage != rules.stage
            || self.scope != rules.scope
            || self.forward.is_empty()
            || !unique(&self.forward)
            || self.methods.is_empty()
            || !unique(&self.methods)
            || !unique(&self.allow_loss)
            || self
                .allow_loss
                .iter()
                .any(|loss| !rules.waivers.contains(loss))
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
        let req = Contract::admitted(bytes, &self.methods, host, stop)?;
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
            records: host.records()?,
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

    /// The ledger entries of `view`. `all` holds the ordinal of each row that
    /// a flat projection leaves without a dropped field.
    fn entries<'a>(
        &'a self,
        view: &Projection,
        verified: bool,
        all: &'a [usize],
    ) -> Result<Vec<Entry<'a>>> {
        let flat = self.to.is_none();
        let certainty = self.certainty(verified);
        // An entry is unknown without a gap list, or when the target profile
        // is incompatible.
        let entry = |kind: &str, key: &'a str, listed: Option<Cow<'a, [usize]>>| {
            let name = if flat {
                Cow::Borrowed(key)
            } else {
                format!("{kind}:{key}").into()
            };
            let listed = listed.filter(|_| flat || self.forward_ok).map(Gaps);
            let known = listed.is_some();
            let recovered = (known && self.method().is_some()).then(|| Gaps(Cow::default()));
            let certainty = if known { certainty } else { "unknown" };
            Entry(name, "0".into(), certainty.into(), listed, recovered)
        };
        let mut entries = Vec::new();
        for f in self.from.fields() {
            let none = !flat
                || self
                    .selection()?
                    .fields
                    .iter()
                    .any(|selected| selected.column.name == f.name);
            let listed = if none { &[] } else { all };
            entries.push(entry("field", &f.name, Some(listed.into())));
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
            entries.push(entry("fact", iri, Some(all.into())));
        }
        if let Some(iri) = &self.rule {
            let assessed = (!flat || verified).then(|| {
                let assessed = view.assessments().iter().filter(|_| flat);
                assessed.map(|a| a.target).collect::<Vec<_>>().into()
            });
            entries.push(entry("rule", iri, assessed));
        }
        Ok(entries)
    }

    /// The rows that a flat projection leaves without a dropped field.
    fn dropped(&self, view: &Projection) -> Vec<usize> {
        let rows = if self.to.is_none() {
            view.rows().len()
        } else {
            0
        };
        (0..rows).collect()
    }

    /// The pin of a request definition that the receiver supplied.
    fn definition(&self) -> Result<Option<[String; 3]>> {
        let pin = self.host.registry.row_contract()?.explicit_pin()?;
        Ok(pin.map(|pin| {
            [
                pin.id.clone(),
                pin.revision.clone(),
                hex::encode(&pin.digest),
            ]
        }))
    }

    /// The forecast ledger of `view`.
    pub(super) fn projection(&self, view: &Projection, stop: &Cancellation) -> Result<Vec<u8>> {
        let method = self.method();
        let all = self.dropped(view);
        let ledger = Forecast {
            contract_definition: self.definition()?,
            coverage: if self.to.is_none() {
                "shape"
            } else {
                "instance"
            }
            .into(),
            entries: self.entries(view, false, &all)?,
            language: LEDGER.into(),
            method: method.map(|m| m.name().into()),
            request: self.request.as_str().into(),
            stage: "stageProjected".into(),
            witness: method.and_then(|m| self.witness(m)).map(Cow::Borrowed),
        };
        Ok(self.records.projection.encode(&ledger, stop)?)
    }

    /// The realized ledger of `view` for the forecast whose hex SHA-256 is
    /// `projection` and the delivered files with SHA-256 `primary` and
    /// `witness`.
    pub(super) fn realization(
        &self,
        view: &Projection,
        projection: &str,
        primary: Option<&Digest>,
        witness: Option<&Digest>,
        stop: &Cancellation,
    ) -> Result<Vec<u8>> {
        let method = self.method();
        let committed = method.is_some();
        let format = method.and_then(|m| self.witness(m));
        ensure(committed == primary.is_some() && format.is_some() == witness.is_some())?;
        let all = self.dropped(view);
        let ledger = Realized {
            contract_definition: self.definition()?,
            coverage: if committed || self.to.is_some() {
                "instance"
            } else {
                "shape"
            }
            .into(),
            entries: self.entries(view, committed, &all)?,
            error: (!committed).then_some("E_LOSS".into()),
            language: LEDGER.into(),
            method: method.map(|m| m.name().into()),
            primary: primary.map(|sealed| hex::encode(sealed)),
            projection: projection.into(),
            report: None,
            request: self.request.as_str().into(),
            stage: "stageRealized".into(),
            status: if committed { "committed" } else { "refused" }.into(),
            witness: format
                .zip(witness)
                .map(|(format, sealed)| [format.to_owned(), hex::encode(sealed)]),
        };
        Ok(self.records.realization.encode(&ledger, stop)?)
    }

    pub(super) fn documents(
        &self,
        view: &Projection,
        primary: Option<&Digest>,
        witness: Option<&Digest>,
        stop: &Cancellation,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let documents = self.host.documents;
        let forecast = documents.evidence(self.projection(view, stop)?, stop)?;
        let realization = self.realization(view, &digest(&forecast), primary, witness, stop)?;
        Ok((forecast, documents.evidence(realization, stop)?))
    }
}
