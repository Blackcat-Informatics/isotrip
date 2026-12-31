// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check the primary before using any witness. Invert without the source.

use super::Receiver;
use super::document::{Fields, items, string, tuple, variant};
use super::{
    Cancellation, Digest, Error, Profile, Projection, RdfLimits, Result, Sha256, Source, Value,
    canonical, climate,
    contract::{Authority, Mapping, Method, pair, triple},
    decode, digest, ensure, hex,
};
use isotrip_format::{Directions, Interpretation, Quantity};
use purrdf_lex::json::Object;

use isotrip_format::{ExchangeAction as Action, ProtocolSpec};

struct Command {
    op: String,
    action: Action,
    roots: Vec<[String; 3]>,
    methods: Vec<Method>,
    store: Vec<([String; 3], String)>,
    contract: String,
    source: Option<String>,
    primary: Option<String>,
    witness: Option<String>,
    projection: Option<String>,
    realization: Option<String>,
    commitment: Option<String>,
    rdf: Option<String>,
    rows: Option<String>,
}

/// A `[[id, revision, digest], declaration]` store entry.
pub(super) fn entry(value: Value) -> Option<([String; 3], String)> {
    let [key, data] = tuple(value)?;
    Some((triple(key)?, string(data)?))
}

impl Command {
    fn read(value: Value, protocol: &ProtocolSpec) -> Option<Self> {
        let mut fields = Fields::of(value)?;
        let command = Self {
            op: fields.required("op", string)?,
            action: fields.required(&protocol.action, |v| variant(&v, &protocol.actions))?,
            roots: fields.required("roots", |v| items(v, triple))?,
            methods: fields.required("methods", |v| {
                items(v, |m| variant(&m, &Method::PERMISSIONS))
            })?,
            store: fields.required("store", |v| items(v, entry))?,
            contract: fields.required(&protocol.contract, string)?,
            source: fields.optional(&protocol.source, string)?,
            primary: fields.optional(&protocol.primary, string)?,
            witness: fields.optional(&protocol.witness, string)?,
            projection: fields.optional(&protocol.projection, string)?,
            realization: fields.optional(&protocol.realization, string)?,
            commitment: fields.optional(&protocol.commitment, string)?,
            rdf: fields.optional(&protocol.rdf, string)?,
            rows: fields.optional(&protocol.rows, string)?,
        };
        fields.close()?;
        Some(command)
    }
}

/// A delivered file and its SHA-256, computed once per operation.
struct Hashed {
    bytes: Vec<u8>,
    digest: Digest,
}

impl Hashed {
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            digest: Sha256::digest(&bytes),
            bytes,
        }
    }
}

struct Delivery {
    primary: Hashed,
    witness: Option<Hashed>,
}

/// The digests of a delivery's primary and witness.
fn seals(delivery: Option<&Delivery>) -> (Option<&Digest>, Option<&Digest>) {
    let witness = delivery.and_then(|d| d.witness.as_ref());
    (
        delivery.map(|d| &d.primary.digest),
        witness.map(|w| &w.digest),
    )
}

impl Mapping<'_> {
    fn compare(&self, left: &Projection, right: &Projection, stop: &Cancellation) -> Result<()> {
        let comparison = if let Some(binding) = &self.intermediate {
            binding.restrict(self.host.documents.rdf)?.comparison
        } else {
            self.host.documents.rdf.comparison
        };
        ensure(left.view_equal(right, comparison, stop)?)
    }
}

/// Reopen `bytes`, whose SHA-256 is `digest`, under `profile`.
fn reopen(
    host: &Receiver<'_>,
    plans: &Directions,
    profile: &Profile,
    bytes: &[u8],
    digest: Digest,
    stop: &Cancellation,
) -> Result<Projection> {
    let source = Source {
        bytes,
        digest,
        codec: profile.codec(),
    };
    let project = profile.authorize(source, false, stop)?;
    let rows = host
        .tables
        .read(
            plans.reader(),
            profile.binding().columns,
            bytes,
            *profile.limits(),
            stop,
        )
        .map_err(|code| Error::physical(plans, code))?;
    Ok(project(rows)?)
}

fn graph(
    syntax: &isotrip_rdf::Binding,
    profile: &Profile,
    bytes: &[u8],
    limits: RdfLimits,
    stop: &Cancellation,
) -> Result<Projection> {
    let data = limits.adapter(stop).reopen(syntax, bytes)?;
    Ok(profile.recover(&data, false, stop)?)
}

impl Mapping<'_> {
    fn syntax(&self) -> Result<&isotrip_rdf::Binding> {
        self.intermediate.as_ref().ok_or(Error::Bind)
    }

    fn write(
        &self,
        profile: &Profile,
        plans: &Directions,
        view: &Projection,
        stop: &Cancellation,
    ) -> Result<Vec<u8>> {
        let bytes = self
            .host
            .tables
            .write(
                plans,
                profile.binding().columns,
                view.rows(),
                *profile.limits(),
                stop,
            )
            .map_err(|code| Error::physical(plans, code))?;
        profile.verify_rows(view.rows().to_vec(), bytes.len(), false, stop)?;
        Ok(bytes)
    }

    fn source(&self, bytes: &[u8], stop: &Cancellation) -> Result<Projection> {
        let input = Source {
            bytes,
            digest: self.input,
            codec: self.from.codec(),
        };
        if let Some(pair) = &self.source_plan {
            reopen(self.host, pair, &self.from, bytes, self.input, stop)
        } else {
            Ok(self.from.open(input, stop)?.project_json(false)?)
        }
    }

    fn produce(
        &self,
        view: &Projection,
        source: &[u8],
        stop: &Cancellation,
    ) -> Result<(Delivery, Option<Vec<u8>>)> {
        if let Some(to) = &self.to {
            let rdf = self
                .host
                .documents
                .rdf
                .adapter(stop)
                .write(view.dataset(), self.syntax()?)?;
            let mapped = graph(self.syntax()?, to, &rdf, self.host.documents.rdf, stop)?;
            self.compare(view, &mapped, stop)?;
            let primary = Hashed::new(self.write(to, &self.target_plan, &mapped, stop)?);
            Ok((
                Delivery {
                    primary,
                    witness: None,
                },
                Some(rdf),
            ))
        } else {
            let primary = Hashed::new(climate::flat(self, view, stop)?);
            let evidence = match self.method() {
                Some(Method::Residual) => Hashed::new(climate::residual(self, view, stop)?),
                // `source` is the input `Mapping::source` opened under `input`.
                Some(Method::Archival)
                    if source.len() > self.host.limits[isotrip_format::Quantity::Product] =>
                {
                    return Err(Error::Limit);
                }
                Some(Method::Archival) => Hashed {
                    bytes: source.to_vec(),
                    digest: self.input,
                },
                _ => return Err(Error::Schema),
            };
            Ok((
                Delivery {
                    primary,
                    witness: Some(evidence),
                },
                None,
            ))
        }
    }

    /// Check the delivered `primary` against `source`. Returns the reopened
    /// primary of a profile carrier for [`Self::inverse`].
    fn forward(
        &self,
        source: &Projection,
        primary: &Hashed,
        stop: &Cancellation,
    ) -> Result<Option<Projection>> {
        if let Some(to) = &self.to {
            let delivered = reopen(
                self.host,
                &self.target_plan,
                to,
                &primary.bytes,
                primary.digest,
                stop,
            )?;
            self.compare(source, &delivered, stop)?;
            Ok(Some(delivered))
        } else {
            climate::check(self, &primary.bytes, source, stop)?;
            Ok(None)
        }
    }

    /// Recover the source from `delivery` alone. `delivered` is the primary
    /// [`Self::forward`] reopened, if it ran.
    fn inverse(
        &self,
        delivery: &Delivery,
        delivered: Option<Projection>,
        stop: &Cancellation,
    ) -> Result<(Vec<u8>, Projection)> {
        let primary = &delivery.primary;
        if let Some(to) = &self.to {
            ensure(delivery.witness.is_none())?;
            let delivered = delivered.map_or_else(
                || {
                    reopen(
                        self.host,
                        &self.target_plan,
                        to,
                        &primary.bytes,
                        primary.digest,
                        stop,
                    )
                },
                Ok,
            )?;
            let rdf = self
                .host
                .documents
                .rdf
                .adapter(stop)
                .write(delivered.dataset(), self.syntax()?)?;
            let inverse = graph(
                self.syntax()?,
                &self.from,
                &rdf,
                self.host.documents.rdf,
                stop,
            )?;
            self.compare(&delivered, &inverse, stop)?;
            let plans = self.source_plan.as_ref().ok_or(Error::Bind)?;
            let recovered = self.write(&self.from, plans, &inverse, stop)?;
            let readback = reopen(
                self.host,
                plans,
                &self.from,
                &recovered,
                Sha256::digest(&recovered),
                stop,
            )?;
            self.compare(&inverse, &readback, stop)?;
            Ok((recovered, readback))
        } else {
            let witness = delivery.witness.as_ref().ok_or(Error::Evidence)?;
            climate::recover(
                self,
                &primary.bytes,
                &witness.bytes,
                &witness.digest,
                self.method() == Some(Method::Archival),
                &self.input,
                stop,
            )
        }
    }

    fn convert(
        &self,
        protocol: &ProtocolSpec,
        view: &Projection,
        source: &[u8],
        stop: &Cancellation,
    ) -> Result<Object> {
        let mut reply = Object::new()
            .with("status", "refused")
            .with(protocol.primary.as_str(), Value::Null)
            .with(protocol.witness.as_str(), Value::Null);
        let files = if self.method().is_some() {
            let (delivery, rdf) = self.produce(view, source, stop)?;
            let delivered = self.forward(view, &delivery.primary, stop)?;
            let (_, returned) = self.inverse(&delivery, delivered, stop)?;
            self.compare(view, &returned, stop)?;
            ensure(view.same_authority(&returned))?;
            reply.insert("status", "committed");
            reply.insert(
                protocol.primary.as_str(),
                hex::encode(&delivery.primary.bytes),
            );
            let witness = delivery.witness.as_ref().map(|w| hex::encode(&w.bytes));
            reply.insert(protocol.witness.as_str(), witness);
            if let Some(rdf) = rdf {
                reply.insert(protocol.rdf.as_str(), hex::encode(&rdf));
                reply.insert(
                    protocol.rows.as_str(),
                    hex::encode(&super::logical::rows(self, view, stop)?),
                );
            }
            Some(delivery)
        } else {
            reply.insert("error", "E_LOSS");
            None
        };
        let (primary, witness) = seals(files.as_ref());
        let (projection, realization) = self.documents(view, primary, witness, stop)?;
        reply.insert(protocol.projection.as_str(), hex::encode(&projection));
        reply.insert(protocol.realization.as_str(), hex::encode(&realization));
        reply.insert(protocol.commitment.as_str(), digest(&realization));
        Ok(reply)
    }
}

/// The ledgers and delivery a `verify` or `recover` command supplies.
struct Documents {
    /// The hex SHA-256 of the forecast.
    projection: String,
    /// The forecast and the report as compact JSON with sorted members. Equal
    /// text is equal JSON for a ledger, which holds no number and no nested
    /// object, so the check against the expected ledgers stays semantic.
    projected: String,
    realized: String,
    delivery: Option<Delivery>,
}

fn required(field: Option<&str>, limit: usize) -> Result<Vec<u8>> {
    decode(field.ok_or(Error::Evidence)?, limit)
}

impl Documents {
    fn read(cmd: &Command, map: &Mapping<'_>, stop: &Cancellation) -> Result<Self> {
        let limit = map.host.limits[Quantity::Product];
        let forecast = required(cmd.projection.as_deref(), limit)?;
        let report = required(cmd.realization.as_deref(), limit)?;
        if cmd.action == Action::Recover || cmd.commitment.is_some() {
            ensure(cmd.commitment.as_deref() == Some(&digest(&report)))?;
        }
        let projected = map
            .host
            .documents
            .parse(&map.records.projection, &forecast, stop)?;
        let realized = map
            .host
            .documents
            .parse(&map.records.realization, &report, stop)?;
        let projection = digest(&forecast);
        ensure(
            realized["request"] == map.request
                && projected["request"] == map.request
                && realized["projection"] == projection,
        )?;
        let delivery = if let Some(method) = map.method() {
            let primary = Hashed::new(required(cmd.primary.as_deref(), limit)?);
            ensure(realized["primary"] == hex::encode(&primary.digest))?;
            let witness = cmd
                .witness
                .as_deref()
                .map(|data| decode(data, limit))
                .transpose()?;
            let witness = witness.map(Hashed::new);
            ensure(
                map.witness(method).is_some() == witness.is_some()
                    && realized["witness"]
                        == pair(map.witness(method), witness.as_ref().map(|w| &w.digest)),
            )?;
            Some(Delivery { primary, witness })
        } else {
            ensure(cmd.primary.is_none() && cmd.witness.is_none())?;
            None
        };
        Ok(Self {
            projection,
            projected: canonical(projected, limit)?,
            realized: canonical(realized, limit)?,
            delivery,
        })
    }

    fn verify(&self, map: &Mapping<'_>, view: &Projection, stop: &Cancellation) -> Result<()> {
        let (primary, witness) = seals(self.delivery.as_ref());
        // The receiver declares the white space of a ledger, so both sides
        // take one spelling before they are compared.
        let spelled = |owner, ledger: Vec<u8>| {
            let ledger = map.host.documents.parse(owner, &ledger, stop)?;
            canonical(ledger, map.host.limits[Quantity::Product])
        };
        let realized = map.realization(view, &self.projection, primary, witness, stop)?;
        ensure(
            self.projected == spelled(&map.records.projection, map.projection(view, stop)?)?
                && self.realized == spelled(&map.records.realization, realized)?,
        )
    }
}

fn verify(
    cmd: &Command,
    map: &Mapping<'_>,
    view: &Projection,
    stop: &Cancellation,
) -> Result<Object> {
    let docs = Documents::read(cmd, map, stop)?;
    docs.verify(map, view, stop)?;
    if let Some(delivery) = &docs.delivery {
        let delivered = map.forward(view, &delivery.primary, stop)?;
        if map.to.is_some() {
            let limit = map.host.limits[Quantity::Product];
            let rdf = required(cmd.rdf.as_deref(), map.host.documents.rdf.input)?;
            ensure(
                rdf == map
                    .host
                    .documents
                    .rdf
                    .adapter(stop)
                    .write(view.dataset(), map.syntax()?)?,
            )?;
            map.compare(
                view,
                &graph(map.syntax()?, &map.from, &rdf, map.host.documents.rdf, stop)?,
                stop,
            )?;
            ensure(
                required(cmd.rows.as_deref(), limit)? == super::logical::rows(map, view, stop)?,
            )?;
        } else {
            ensure(cmd.rows.is_none() && cmd.rdf.is_none())?;
        }
        let (_, returned) = map.inverse(delivery, delivered, stop)?;
        ensure(view.same_authority(&returned))?;
        map.compare(view, &returned, stop)?;
    } else {
        ensure(cmd.rows.is_none() && cmd.rdf.is_none())?;
    }
    Ok(Object::new().with("status", "verified"))
}

fn evidence(error: Error) -> Error {
    match error.code().as_str() {
        "E_LIMIT" | "E_CANCEL" | "E_EXCLUDED" | "E_CAPABILITY" => error,
        _ => Error::Evidence,
    }
}

fn recover(
    protocol: &ProtocolSpec,
    cmd: &Command,
    map: &Mapping<'_>,
    stop: &Cancellation,
) -> Result<Object> {
    ensure(cmd.source.is_none() && cmd.rows.is_none() && cmd.rdf.is_none())?;
    let docs = Documents::read(cmd, map, stop)?;
    let delivery = docs.delivery.as_ref().ok_or(Error::Evidence)?;
    let (source, returned) = map.inverse(delivery, None, stop)?;
    docs.verify(map, &returned, stop)?;
    Ok(Object::new()
        .with("status", "recovered")
        .with(protocol.source.as_str(), hex::encode(&source)))
}

pub(super) fn run(bytes: &[u8], host: &Receiver<'_>, stop: &Cancellation) -> Result<Object> {
    let protocol = &host.registry.exchange_protocol()?.rules;
    let value = host
        .documents
        .parse(&host.record(&protocol.documents.command)?, bytes, stop)?;
    let mut cmd = Command::read(value, protocol).ok_or(Error::Schema)?;
    if cmd.op != protocol.operation {
        return Err(Error::Schema);
    }
    let contract = decode(&cmd.contract, host.limits[Quantity::DeclarationBytes])?;
    let authority = Authority {
        roots: std::mem::take(&mut cmd.roots),
        store: std::mem::take(&mut cmd.store),
        methods: std::mem::take(&mut cmd.methods),
    };
    let map = authority.resolve(&contract, host, stop)?;
    if cmd.action == Action::Recover {
        return recover(protocol, &cmd, &map, stop).map_err(evidence);
    }
    let source = required(cmd.source.as_deref(), host.limits[Quantity::Input])?;
    let view = map.source(&source, stop)?;
    if cmd.action == Action::Verify {
        return verify(&cmd, &map, &view, stop).map_err(evidence);
    }
    if cmd.primary.is_some()
        || cmd.witness.is_some()
        || cmd.projection.is_some()
        || cmd.realization.is_some()
        || cmd.commitment.is_some()
        || cmd.rdf.is_some()
        || cmd.rows.is_some()
    {
        return Err(Error::Schema);
    }
    let mut reply = if cmd.action == Action::Plan {
        let projected = host
            .documents
            .evidence(map.projection(&view, stop)?, stop)?;
        let method = map.method();
        Object::new()
            .with(
                "status",
                if method.is_some() {
                    "planned"
                } else {
                    "refused"
                },
            )
            .with("error", method.is_none().then_some("E_LOSS"))
            .with(protocol.projection.as_str(), hex::encode(&projected))
            .with(protocol.method.as_str(), method.map(Method::name))
    } else {
        map.convert(protocol, &view, &source, stop)?
    };
    reply.insert(protocol.contract.as_str(), cmd.contract);
    Ok(reply)
}
