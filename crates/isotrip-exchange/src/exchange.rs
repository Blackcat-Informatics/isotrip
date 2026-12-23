// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check the primary before using any witness. Invert without the source.

use super::{
    Adapter, COMPARE, Cancellation, Error, Profile, Projection, RDF, Result, Source, Syntax, Value,
    climate,
    contract::{Authority, Mapping, Method},
    decode, digest, encode, ensure, hex, json, parse,
};
use isotrip_columnar::{read, write};
use purrdf_hash::sha2::Sha256;
use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Action {
    Plan,
    Convert,
    Recover,
    Verify,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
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

struct Delivery {
    primary: Vec<u8>,
    witness: Option<Vec<u8>>,
}

fn compare(left: &Projection, right: &Projection, stop: &Cancellation) -> Result<()> {
    ensure(left.view_equal(right, COMPARE, stop)?)
}

fn adapter(stop: &Cancellation) -> Adapter<'_> {
    Adapter { limits: RDF, stop }
}

fn reopen(profile: &Profile, bytes: &[u8], stop: &Cancellation) -> Result<Projection> {
    let source = Source {
        bytes,
        codec: profile.codec(),
        digest: Sha256::digest(bytes),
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
            let primary = write(to, mapped.rows(), false, stop)?;
            Ok((
                Delivery {
                    primary,
                    witness: None,
                },
                Some(rdf),
            ))
        } else {
            let primary = climate::flat(view, stop)?;
            let evidence = match self.method() {
                Some(Method::Residual) => climate::residual(view, stop)?,
                Some(Method::Archival) => source.to_vec(),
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

    fn forward(&self, source: &Projection, primary: &[u8], stop: &Cancellation) -> Result<()> {
        if let Some(to) = &self.to {
            compare(source, &reopen(to, primary, stop)?, stop)
        } else {
            climate::check(primary, source, stop)
        }
    }

    fn inverse(&self, delivery: &Delivery, stop: &Cancellation) -> Result<(Vec<u8>, Projection)> {
        let primary = &delivery.primary;
        if let Some(to) = &self.to {
            ensure(delivery.witness.is_none())?;
            let delivered = reopen(to, primary, stop)?;
            let rdf = adapter(stop).write(delivered.dataset(), Syntax::TriG)?;
            let inverse = graph(&self.from, &rdf, stop)?;
            compare(&delivered, &inverse, stop)?;
            let recovered = write(&self.from, inverse.rows(), false, stop)?;
            let readback = reopen(&self.from, &recovered, stop)?;
            compare(&inverse, &readback, stop)?;
            Ok((recovered, readback))
        } else {
            let witness = delivery.witness.as_deref().ok_or(Error::Evidence)?;
            climate::recover(
                &self.from,
                primary,
                witness,
                self.method() == Some(Method::Archival),
                &self.input,
                stop,
            )
        }
    }

    fn convert(&self, view: &Projection, source: &[u8], stop: &Cancellation) -> Result<Value> {
        let mut reply = json!({"status":"refused","primary":null,"witness":null});
        let files = if self.method().is_some() {
            let (delivery, rdf) = self.produce(view, source, stop)?;
            self.forward(view, &delivery.primary, stop)?;
            let (_, returned) = self.inverse(&delivery, stop)?;
            compare(view, &returned, stop)?;
            ensure(view.same_authority(&returned))?;
            reply["status"] = json!("committed");
            reply["primary"] = json!(hex::encode(&delivery.primary));
            reply["witness"] = json!(delivery.witness.as_deref().map(hex::encode));
            if let Some(rdf) = rdf {
                reply["rdf"] = json!(hex::encode(&rdf));
                reply["rows"] = json!(hex::encode(&super::logical::rows(view, stop)?));
            }
            Some(delivery)
        } else {
            reply["error"] = json!("E_LOSS");
            None
        };
        let (projection, realization) = self.documents(
            view,
            files.as_ref().map(|d| d.primary.as_slice()),
            files.as_ref().and_then(|d| d.witness.as_deref()),
        )?;
        reply["projection"] = json!(hex::encode(&projection));
        reply["realization"] = json!(hex::encode(&realization));
        reply["commitment"] = json!(digest(&realization));
        Ok(reply)
    }
}

struct Documents {
    forecast: Vec<u8>,
    projected: Value,
    realized: Value,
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
        let projected: Value = parse(&forecast, stop)?;
        let realized: Value = parse(&report, stop)?;
        ensure(
            realized["request"] == map.request
                && projected["request"] == map.request
                && realized["projection"] == digest(&forecast),
        )?;
        let delivery = if let Some(method) = map.method() {
            let primary = required(cmd.primary.as_deref())?;
            ensure(realized["primary"] == digest(&primary))?;
            let witness = cmd.witness.as_deref().map(decode).transpose()?;
            ensure(
                method.witness().is_some() == witness.is_some()
                    && realized["witness"]
                        == json!(method.witness().zip(witness.as_deref().map(digest))),
            )?;
            Some(Delivery { primary, witness })
        } else {
            ensure(cmd.primary.is_none() && cmd.witness.is_none())?;
            None
        };
        Ok(Self {
            forecast,
            projected,
            realized,
            delivery,
        })
    }

    fn verify(&self, map: &Mapping, view: &Projection) -> Result<()> {
        ensure(
            self.projected == map.projection(view)?
                && self.realized
                    == map.realization(
                        view,
                        &self.forecast,
                        self.delivery.as_ref().map(|d| d.primary.as_slice()),
                        self.delivery.as_ref().and_then(|d| d.witness.as_deref()),
                    )?,
        )
    }
}

fn verify(cmd: &Command, map: &Mapping, view: &Projection, stop: &Cancellation) -> Result<Value> {
    let docs = Documents::read(cmd, map, stop)?;
    docs.verify(map, view)?;
    if let Some(delivery) = &docs.delivery {
        map.forward(view, &delivery.primary, stop)?;
        if map.to.is_some() {
            let rdf = required(cmd.rdf.as_deref())?;
            ensure(rdf == adapter(stop).write(view.dataset(), Syntax::TriG)?)?;
            compare(view, &graph(&map.from, &rdf, stop)?, stop)?;
            ensure(required(cmd.rows.as_deref())? == super::logical::rows(view, stop)?)?;
        } else {
            ensure(cmd.rows.is_none() && cmd.rdf.is_none())?;
        }
        let (_, returned) = map.inverse(delivery, stop)?;
        ensure(view.same_authority(&returned))?;
        compare(view, &returned, stop)?;
    } else {
        ensure(cmd.rows.is_none() && cmd.rdf.is_none())?;
    }
    Ok(json!({"status":"verified"}))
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
    let (source, returned) = map.inverse(delivery, stop)?;
    docs.verify(map, &returned)?;
    Ok(json!({"status":"recovered","source":hex::encode(&source)}))
}

pub(super) fn run(bytes: &[u8], stop: &Cancellation) -> Result<Value> {
    let mut cmd: Command = super::object(bytes, stop)?;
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
        let projected = encode(&map.projection(&view)?)?;
        json!({"status": if map.method().is_some(){"planned"}else{"refused"},
           "error":map.method().is_none().then_some("E_LOSS"),
           "projection":hex::encode(&projected),"method":map.method()})
    } else {
        map.convert(&view, &source, stop)?
    };
    reply["contract"] = json!(cmd.contract);
    Ok(reply)
}
