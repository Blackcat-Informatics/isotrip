// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stable byte-oriented boundary shared by file and foreign hosts.
use super::{
    Artifacts, Cancellation, Code, Context, Exchange, Method, ORDER, PriorStore, Result, Step,
};
use purrdf_hash::hex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const COMMAND_BYTES: usize = 64 << 20;

fn decode(text: &str) -> Result<Vec<u8>> {
    hex::decode_canonical(text).map_err(|_invalid| Code::Evidence.into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Files {
    control: String,
    report: String,
    contract: String,
    projection: String,
    realization: String,
    primary: Option<String>,
    witness: Option<String>,
}

struct Decoded {
    control: Vec<u8>,
    report: Vec<u8>,
    contract: Vec<u8>,
    projection: Vec<u8>,
    realization: Vec<u8>,
    primary: Option<Vec<u8>>,
    witness: Option<Vec<u8>>,
}

impl Files {
    fn read(&self) -> Result<Decoded> {
        Ok(Decoded {
            control: decode(&self.control)?,
            report: decode(&self.report)?,
            contract: decode(&self.contract)?,
            projection: decode(&self.projection)?,
            realization: decode(&self.realization)?,
            primary: self.primary.as_deref().map(decode).transpose()?,
            witness: self.witness.as_deref().map(decode).transpose()?,
        })
    }
}

impl Decoded {
    fn step(&self) -> Step<'_> {
        Step {
            control: &self.control,
            artifacts: Artifacts {
                contract: &self.contract,
                projection: &self.projection,
                realization: &self.realization,
                report: &self.report,
                primary: self.primary.as_deref(),
                witness: self.witness.as_deref(),
            },
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Command {
    Discover {},
    Transcode {
        from: String,
        to: String,
        source: String,
    },
    Inspect {
        control: String,
        source: String,
    },
    Plan {
        control: String,
        source: String,
    },
    Convert {
        control: String,
        source: String,
    },
    Recover {
        control: String,
        report: String,
        primary: String,
        witness: Option<String>,
    },
    Verify {
        source: String,
        control: String,
        contract: String,
        projection: String,
        realization: String,
        report: String,
        primary: Option<String>,
        witness: Option<String>,
    },
    Compose {
        control: String,
        source: String,
        steps: Vec<Files>,
    },
    VerifyChain {
        source: String,
        outer: Files,
        steps: Vec<Files>,
        triples: String,
    },
}

fn result(exchange: &Exchange) -> Value {
    json!({
        "status":if exchange.primary.is_some() {"committed"}else{"refused"},
        "report":hex::encode(&exchange.report),"contract":hex::encode(&exchange.plan.contract),
        "projection":hex::encode(&exchange.plan.projection),"realization":hex::encode(&exchange.realization),
        "primary":exchange.primary.as_deref().map(hex::encode),"witness":exchange.witness.as_deref().map(hex::encode)
    })
}

impl Context<'_> {
    fn selection(&self, control: &str, source: &str) -> Result<Value> {
        let plan = self.plan(&decode(control)?, &decode(source)?)?;
        Ok(
            json!({"status":if plan.error.is_none() {"planned"}else{"refused"},
            "method":plan.method,"error":plan.error,
            "contract":hex::encode(&plan.contract),"projection":hex::encode(&plan.projection)}),
        )
    }

    fn chain_reply(&self, control: &str, source: &str, steps: &[Files]) -> Result<Value> {
        let docs = steps.iter().map(Files::read).collect::<Result<Vec<_>>>()?;
        let path = docs.iter().map(Decoded::step).collect::<Vec<_>>();
        let chain = self.compose(&decode(control)?, &decode(source)?, &path)?;
        let mut delivery = result(&chain.exchange);
        delivery["triples"] = Value::String(hex::encode(&chain.steps));
        Ok(delivery)
    }

    fn transcode_reply(&self, from: &str, to: &str, source: &str) -> Result<Value> {
        let product = crate::transcode(from, to, &decode(source)?, self.stop)
            .map_err(|_failure| Code::Route)?;
        let ledger = product.ledger.json().map_err(|_conflict| Code::Evidence)?;
        let ledger: Value = serde_json::from_str(&ledger).map_err(|_malformed| Code::Evidence)?;
        Ok(
            json!({"status":"converted","primary":hex::encode(&product.primary),
                    "witness":product.witness.map(|bytes|hex::encode(&bytes)),"ledger":ledger}),
        )
    }

    fn dispatch(&self, command: Command) -> Result<Vec<u8>> {
        let reply = match command {
            Command::Discover {} => return self.discover(),
            Command::Transcode { from, to, source } => self.transcode_reply(&from, &to, &source)?,
            Command::Inspect { control, source } => {
                return self.inspect(&decode(&control)?, &decode(&source)?);
            }
            Command::Plan { control, source } => self.selection(&control, &source)?,
            Command::Convert { control, source } => {
                result(&self.convert(&decode(&control)?, &decode(&source)?)?)
            }
            Command::Recover {
                control,
                report,
                primary,
                witness,
            } => {
                let bytes = self.recover(
                    &decode(&control)?,
                    &decode(&report)?,
                    &decode(&primary)?,
                    witness.as_deref().map(decode).transpose()?.as_deref(),
                )?;
                json!({"status":"recovered","source":hex::encode(&bytes)})
            }
            Command::Verify {
                control,
                source,
                report,
                contract,
                projection,
                realization,
                primary,
                witness,
            } => {
                let files = Files {
                    control,
                    report,
                    contract,
                    projection,
                    realization,
                    primary,
                    witness,
                }
                .read()?;
                self.verify(&files.control, &decode(&source)?, files.step().artifacts)?;
                json!({"status":"verified"})
            }
            Command::Compose {
                control,
                source,
                steps,
            } => self.chain_reply(&control, &source, &steps)?,
            Command::VerifyChain {
                source,
                outer,
                steps,
                triples,
            } => {
                let docs = steps.iter().map(Files::read).collect::<Result<Vec<_>>>()?;
                let path = docs.iter().map(Decoded::step).collect::<Vec<_>>();
                let files = outer.read()?;
                self.verify_chain(
                    &files.control,
                    &decode(&source)?,
                    &path,
                    &decode(&triples)?,
                    files.step().artifacts,
                )?;
                json!({"status":"verified"})
            }
        };
        let bytes = reply.to_string().into_bytes();
        if bytes.len() > COMMAND_BYTES {
            return Err(Code::Limit.into());
        }
        self.check()?;
        Ok(bytes)
    }
}

fn parse_field<T: serde::de::DeserializeOwned>(doc: &mut Value, name: &str) -> Result<T> {
    let value = doc
        .as_object_mut()
        .and_then(|m| m.remove(name))
        .ok_or(Code::Route)?;
    serde_json::from_value(value).map_err(|_invalid| Code::Route.into())
}

fn run(command: &[u8], stop: &Cancellation) -> Result<Vec<u8>> {
    let mut store = PriorStore::new();
    let mut parser = Context::portable(stop, &store, &[], &[]);
    parser.limits.bytes = COMMAND_BYTES;
    let mut doc: Value = parser.parse(command, Code::Route)?;
    if !doc.is_object()
        || doc.get("outer").is_some_and(|outer| !outer.is_object())
        || doc["steps"]
            .as_array()
            .is_some_and(|steps| steps.iter().any(|step| !step.is_object()))
    {
        return Err(Code::Route.into());
    }
    if doc["op"] == "profile" {
        return Ok(isotrip_exchange::execute(command, stop));
    }
    let (methods, waivers): (Vec<Method>, Vec<String>) =
        if doc["op"] == "discover" || doc["op"] == "transcode" {
            (ORDER.to_vec(), Vec::new())
        } else {
            (
                parse_field(&mut doc, "methods")?,
                parse_field(&mut doc, "waivers")?,
            )
        };
    if doc.get("priors").is_some() {
        let priors: BTreeMap<String, String> = parse_field(&mut doc, "priors")?;
        for (pin, bytes) in priors {
            let digest = hex::decode_32_canonical(&pin).ok_or(Code::Prior)?;
            store.insert(digest, decode(&bytes)?);
        }
    }
    let waivers = waivers.iter().map(String::as_str).collect::<Vec<_>>();
    let context = Context::portable(stop, &store, &methods, &waivers);
    let command = serde_json::from_value(doc).map_err(|_invalid| Code::Route)?;
    context.dispatch(command)
}

/// Process one bounded JSON host command. Exact documents use lowercase
/// hexadecimal. Permissions come from the invoking host, separately from
/// the supplied conversion control. Never execute an untrusted command as
/// a trusted policy. Invalid commands and cancellation return a JSON
/// diagnostic with status `error` and no products.
#[must_use]
pub fn execute(command: &[u8], stop: &Cancellation) -> Vec<u8> {
    match run(command, stop) {
        Ok(bytes) => bytes,
        Err(error) => json!({"status":"error","error":error})
            .to_string()
            .into_bytes(),
    }
}
