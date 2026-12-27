// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check the primary before using any witness. Invert without the source.

use super::document::{Fields, items, string, tuple, variant};
use super::{
    Adapter, COMPARE, Cancellation, Digest, Error, FILE, Profile, Projection, RDF, Result, Sha256,
    Source, Syntax, Value, bounded, canonical, climate,
    contract::{Authority, METHODS, Mapping, Method, pair, triple},
    decode, digest, ensure, hex, parse,
};
use isotrip_columnar::{read, write};
use purrdf_lex::json::Object;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Plan,
    Convert,
    Recover,
    Verify,
}

const ACTIONS: [(&str, Action); 4] = [
    ("plan", Action::Plan),
    ("convert", Action::Convert),
    ("recover", Action::Recover),
    ("verify", Action::Verify),
];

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
    fn read(value: Value) -> Option<Self> {
        let mut fields = Fields::of(value)?;
        let command = Self {
            op: fields.required("op", string)?,
            action: fields.required("action", |v| variant(&v, &ACTIONS))?,
            roots: fields.required("roots", |v| items(v, triple))?,
            methods: fields.required("methods", |v| items(v, |m| variant(&m, &METHODS)))?,
            store: fields.required("store", |v| items(v, entry))?,
            contract: fields.required("contract", string)?,
            source: fields.optional("source", string)?,
            primary: fields.optional("primary", string)?,
            witness: fields.optional("witness", string)?,
            projection: fields.optional("projection", string)?,
            realization: fields.optional("realization", string)?,
            commitment: fields.optional("commitment", string)?,
            rdf: fields.optional("rdf", string)?,
            rows: fields.optional("rows", string)?,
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

fn compare(left: &Projection, right: &Projection, stop: &Cancellation) -> Result<()> {
    ensure(left.view_equal(right, COMPARE, stop)?)
}

fn adapter(stop: &Cancellation) -> Adapter<'_> {
    Adapter { limits: RDF, stop }
}

/// Reopen `bytes`, whose SHA-256 is `digest`, under `profile`.
fn reopen(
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
    Ok(read(profile, source, false, stop)?)
}

fn graph(profile: &Profile, bytes: &[u8], stop: &Cancellation) -> Result<Projection> {
    let source = isotrip_rdf::Source {
        bytes,
        syntax: Syntax::TriG,
        base: None,
    };
    let data = adapter(stop).read(source)?;
    Ok(profile.recover(&data, false, stop)?)
}

impl Mapping {
    fn source(&self, bytes: &[u8], stop: &Cancellation) -> Result<Projection> {
        let input = Source {
            bytes,
            digest: self.input,
            codec: self.from.codec(),
        };
        if self.to.is_some() {
            Ok(read(&self.from, input, false, stop)?)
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
            let rdf = adapter(stop).write(view.dataset(), Syntax::TriG)?;
            let mapped = graph(to, &rdf, stop)?;
            compare(view, &mapped, stop)?;
            let primary = Hashed::new(write(to, mapped.rows(), false, stop)?);
            Ok((
                Delivery {
                    primary,
                    witness: None,
                },
                Some(rdf),
            ))
        } else {
            let primary = Hashed::new(climate::flat(view, stop)?);
            let evidence = match self.method() {
                Some(Method::Residual) => Hashed::new(climate::residual(view, stop)?),
                // `source` is the input `Mapping::source` opened under `input`.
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
            let delivered = reopen(to, &primary.bytes, primary.digest, stop)?;
            compare(source, &delivered, stop)?;
            Ok(Some(delivered))
        } else {
            climate::check(&primary.bytes, source, stop)?;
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
            let delivered =
                delivered.map_or_else(|| reopen(to, &primary.bytes, primary.digest, stop), Ok)?;
            let rdf = adapter(stop).write(delivered.dataset(), Syntax::TriG)?;
            let inverse = graph(&self.from, &rdf, stop)?;
            compare(&delivered, &inverse, stop)?;
            let recovered = write(&self.from, inverse.rows(), false, stop)?;
            let readback = reopen(&self.from, &recovered, Sha256::digest(&recovered), stop)?;
            compare(&inverse, &readback, stop)?;
            Ok((recovered, readback))
        } else {
            let witness = delivery.witness.as_ref().ok_or(Error::Evidence)?;
            climate::recover(
                &self.from,
                &primary.bytes,
                &witness.bytes,
                &witness.digest,
                self.method() == Some(Method::Archival),
                &self.input,
                stop,
            )
        }
    }

    fn convert(&self, view: &Projection, source: &[u8], stop: &Cancellation) -> Result<Object> {
        let mut reply = Object::new()
            .with("status", "refused")
            .with("primary", Value::Null)
            .with("witness", Value::Null);
        let files = if self.method().is_some() {
            let (delivery, rdf) = self.produce(view, source, stop)?;
            let delivered = self.forward(view, &delivery.primary, stop)?;
            let (_, returned) = self.inverse(&delivery, delivered, stop)?;
            compare(view, &returned, stop)?;
            ensure(view.same_authority(&returned))?;
            reply.insert("status", "committed");
            reply.insert("primary", hex::encode(&delivery.primary.bytes));
            let witness = delivery.witness.as_ref().map(|w| hex::encode(&w.bytes));
            reply.insert("witness", witness);
            if let Some(rdf) = rdf {
                reply.insert("rdf", hex::encode(&rdf));
                reply.insert("rows", hex::encode(&super::logical::rows(view, stop)?));
            }
            Some(delivery)
        } else {
            reply.insert("error", "E_LOSS");
            None
        };
        let (primary, witness) = seals(files.as_ref());
        let (projection, realization) = self.documents(view, primary, witness)?;
        reply.insert("projection", hex::encode(&projection));
        reply.insert("realization", hex::encode(&realization));
        reply.insert("commitment", digest(&realization));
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

fn required(field: Option<&str>) -> Result<Vec<u8>> {
    decode(field.ok_or(Error::Evidence)?)
}

impl Documents {
    fn read(cmd: &Command, map: &Mapping, stop: &Cancellation) -> Result<Self> {
        let forecast = required(cmd.projection.as_deref())?;
        let report = required(cmd.realization.as_deref())?;
        if cmd.action == Action::Recover || cmd.commitment.is_some() {
            ensure(cmd.commitment.as_deref() == Some(&digest(&report)))?;
        }
        let projected = parse(&forecast, stop)?;
        let realized = parse(&report, stop)?;
        let projection = digest(&forecast);
        ensure(
            realized["request"] == map.request
                && projected["request"] == map.request
                && realized["projection"] == projection,
        )?;
        let delivery = if let Some(method) = map.method() {
            let primary = Hashed::new(required(cmd.primary.as_deref())?);
            ensure(realized["primary"] == hex::encode(&primary.digest))?;
            let witness = cmd.witness.as_deref().map(decode).transpose()?;
            let witness = witness.map(Hashed::new);
            ensure(
                method.witness().is_some() == witness.is_some()
                    && realized["witness"]
                        == pair(method.witness(), witness.as_ref().map(|w| &w.digest)),
            )?;
            Some(Delivery { primary, witness })
        } else {
            ensure(cmd.primary.is_none() && cmd.witness.is_none())?;
            None
        };
        Ok(Self {
            projection,
            projected: canonical(projected),
            realized: canonical(realized),
            delivery,
        })
    }

    fn verify(&self, map: &Mapping, view: &Projection) -> Result<()> {
        let (primary, witness) = seals(self.delivery.as_ref());
        ensure(
            self.projected == map.projection(view)?
                && self.realized == map.realization(view, &self.projection, primary, witness)?,
        )
    }
}

fn verify(cmd: &Command, map: &Mapping, view: &Projection, stop: &Cancellation) -> Result<Value> {
    let docs = Documents::read(cmd, map, stop)?;
    docs.verify(map, view)?;
    if let Some(delivery) = &docs.delivery {
        let delivered = map.forward(view, &delivery.primary, stop)?;
        if map.to.is_some() {
            let rdf = required(cmd.rdf.as_deref())?;
            ensure(rdf == adapter(stop).write(view.dataset(), Syntax::TriG)?)?;
            compare(view, &graph(&map.from, &rdf, stop)?, stop)?;
            ensure(required(cmd.rows.as_deref())? == super::logical::rows(view, stop)?)?;
        } else {
            ensure(cmd.rows.is_none() && cmd.rdf.is_none())?;
        }
        let (_, returned) = map.inverse(delivery, delivered, stop)?;
        ensure(view.same_authority(&returned))?;
        compare(view, &returned, stop)?;
    } else {
        ensure(cmd.rows.is_none() && cmd.rdf.is_none())?;
    }
    Ok(Object::new().with("status", "verified").into())
}

fn evidence(error: Error) -> Error {
    match error.code().as_str() {
        "E_LIMIT" | "E_CANCEL" => error,
        _ => Error::Evidence,
    }
}

fn recover(cmd: &Command, map: &Mapping, stop: &Cancellation) -> Result<Value> {
    ensure(cmd.source.is_none() && cmd.rows.is_none() && cmd.rdf.is_none())?;
    let docs = Documents::read(cmd, map, stop)?;
    let delivery = docs.delivery.as_ref().ok_or(Error::Evidence)?;
    let (source, returned) = map.inverse(delivery, None, stop)?;
    docs.verify(map, &returned)?;
    Ok(Object::new()
        .with("status", "recovered")
        .with("source", hex::encode(&source))
        .into())
}

pub(super) fn run(bytes: &[u8], stop: &Cancellation) -> Result<Value> {
    let mut cmd = Command::read(super::object(bytes, stop)?).ok_or(Error::Schema)?;
    if cmd.op != "profile" {
        return Err(Error::Schema);
    }
    let contract = decode(&cmd.contract)?;
    let authority = Authority {
        roots: std::mem::take(&mut cmd.roots),
        store: std::mem::take(&mut cmd.store),
        methods: std::mem::take(&mut cmd.methods),
    };
    let map = authority.resolve(&contract, stop)?;
    if cmd.action == Action::Recover {
        return recover(&cmd, &map, stop).map_err(evidence);
    }
    let source = required(cmd.source.as_deref())?;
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
        let projected = bounded(map.projection(&view)?, FILE)?;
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
            .with("projection", hex::encode(&projected))
            .with("method", method.map(Method::name))
    } else {
        map.convert(&view, &source, stop)?
    };
    reply.insert("contract", cmd.contract);
    Ok(reply.into())
}
