// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stable byte-oriented boundary shared by file and foreign hosts.
use super::control::methods;
use super::{
    Artifacts, Cancellation, Code, Context, Exchange, Failure, Field, Method, ORDER, PriorStore,
    Result, Sink, Step,
};
use isotrip_exchange::document::{self, Fields, items, members, string, strings};
use purrdf_hash::hex;
use purrdf_lex::allocation::{Memory, Resident};
use purrdf_lex::json::{self, Object, Value, record};
use std::collections::BTreeMap;

const COMMAND_BYTES: usize = 64 << 20;

fn decode(text: &str) -> Result<Vec<u8>> {
    hex::decode_canonical(text).map_err(|_invalid| Code::Evidence.into())
}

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
    /// The closed record of one step's hexadecimal documents.
    fn record(value: Value) -> Option<Self> {
        let mut fields = Fields::of(value)?;
        let files = Self {
            control: fields.required("control", string)?,
            report: fields.required("report", string)?,
            contract: fields.required("contract", string)?,
            projection: fields.required("projection", string)?,
            realization: fields.required("realization", string)?,
            primary: fields.optional("primary", string)?,
            witness: fields.optional("witness", string)?,
        };
        fields.close()?;
        Some(files)
    }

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

enum Command {
    Discover,
    Transcode {
        from: String,
        to: String,
        source: String,
        roots: Option<Value>,
        store: Option<Value>,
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

impl Command {
    /// The command named by its `op` member, with its closed member set.
    fn read(value: Value) -> Option<Self> {
        let mut fields = Fields::of(value)?;
        let op = fields.required("op", string)?;
        let mut text = |name: &str| fields.required(name, string);
        let command = match op.as_str() {
            "discover" => Self::Discover,
            "transcode" => Self::Transcode {
                from: text("from")?,
                to: text("to")?,
                source: text("source")?,
                roots: fields.optional("roots", Some)?,
                store: fields.optional("store", Some)?,
            },
            "inspect" => Self::Inspect {
                control: text("control")?,
                source: text("source")?,
            },
            "plan" => Self::Plan {
                control: text("control")?,
                source: text("source")?,
            },
            "convert" => Self::Convert {
                control: text("control")?,
                source: text("source")?,
            },
            "recover" => Self::Recover {
                control: text("control")?,
                report: text("report")?,
                primary: text("primary")?,
                witness: fields.optional("witness", string)?,
            },
            "verify" => Self::Verify {
                source: text("source")?,
                control: text("control")?,
                contract: text("contract")?,
                projection: text("projection")?,
                realization: text("realization")?,
                report: text("report")?,
                primary: fields.optional("primary", string)?,
                witness: fields.optional("witness", string)?,
            },
            "compose" => Self::Compose {
                control: text("control")?,
                source: text("source")?,
                steps: fields.required("steps", |v| items(v, Files::record))?,
            },
            "verifychain" => Self::VerifyChain {
                source: text("source")?,
                outer: fields.required("outer", Files::record)?,
                steps: fields.required("steps", |v| items(v, Files::record))?,
                triples: fields.required("triples", string)?,
            },
            _ => return None,
        };
        fields.close()?;
        Some(command)
    }
}

/// A product in hexadecimal, `null` when absent.
fn product(bytes: Option<&[u8]>) -> Field<'_> {
    bytes.map_or(Field::Null, Field::Hex)
}

impl Context<'_> {
    /// The compact reply object with `members`, given in name order.
    fn reply(&self, members: &[(&str, Field<'_>)]) -> Result<Vec<u8>> {
        let size = members.iter().fold(2_usize, |size, (name, field)| {
            size.saturating_add(name.len() + 4)
                .saturating_add(field.reserve())
        });
        let mut out = String::with_capacity(size.min(COMMAND_BYTES));
        let mut resident = Resident;
        let written = Sink {
            limit: COMMAND_BYTES as u64,
            memory: &mut Memory::resume(&mut resident, out.capacity()),
            out: &mut out,
        }
        .object(members);
        written.map_err(|_refused| Code::Limit)?;
        self.check()?;
        Ok(out.into_bytes())
    }

    /// The reply for `exchange`, with the step `triples` of a composed path.
    fn delivery(&self, exchange: &Exchange, triples: Option<&[u8]>) -> Result<Vec<u8>> {
        let status = if exchange.primary.is_some() {
            "committed"
        } else {
            "refused"
        };
        let mut members = vec![
            ("contract", Field::Hex(&exchange.plan.contract)),
            ("primary", product(exchange.primary.as_deref())),
            ("projection", Field::Hex(&exchange.plan.projection)),
            ("realization", Field::Hex(&exchange.realization)),
            ("report", Field::Hex(&exchange.report)),
            ("status", Field::Text(status)),
        ];
        if let Some(triples) = triples {
            members.push(("triples", Field::Hex(triples)));
        }
        members.push(("witness", product(exchange.witness.as_deref())));
        self.reply(&members)
    }

    fn selection(&self, control: &str, source: &str) -> Result<Vec<u8>> {
        let plan = self.plan(&decode(control)?, &decode(source)?)?;
        let status = if plan.error.is_none() {
            "planned"
        } else {
            "refused"
        };
        let mut error = Value::from(plan.error.as_ref().map(super::Failure::value));
        error.sort_keys();
        self.reply(&[
            ("contract", Field::Hex(&plan.contract)),
            ("error", Field::Value(&error)),
            ("method", plan.method.map(Method::name).into()),
            ("projection", Field::Hex(&plan.projection)),
            ("status", Field::Text(status)),
        ])
    }

    fn chain_reply(&self, control: &str, source: &str, steps: &[Files]) -> Result<Vec<u8>> {
        let docs = steps.iter().map(Files::read).collect::<Result<Vec<_>>>()?;
        let path = docs.iter().map(Decoded::step).collect::<Vec<_>>();
        let chain = self.compose(&decode(control)?, &decode(source)?, &path)?;
        self.delivery(&chain.exchange, Some(&chain.steps))
    }

    /// Convert under the declared bindings of `roots` and `store`, which take
    /// the shapes, checks and refusal codes of the profile command. Both
    /// members are present or both are absent.
    fn transcode_reply(
        &self,
        (from, to, source): (&str, &str, &str),
        declared: (Option<Value>, Option<Value>),
    ) -> Result<Vec<u8>> {
        let bindings = match declared {
            (None, None) => Vec::new(),
            (Some(roots), Some(store)) => isotrip_exchange::bindings(roots, store, self.stop)
                .map_err(|refused| Failure {
                    code: refused.code,
                    record: None,
                    offset: None,
                })?,
            _ => return Err(Code::Bind.into()),
        };
        let converted = crate::transcode(from, to, &decode(source)?, &bindings, self.stop)
            .map_err(|_failure| Code::Route)?;
        let text = converted
            .ledger
            .json()
            .map_err(|_conflict| Code::Evidence)?;
        let mut ledger = document::read(&text, json::Limits::DEFAULT, self.stop).map_err(
            |refusal| match refusal {
                document::Refusal::Cancelled => Code::Cancel,
                _ => Code::Evidence,
            },
        )?;
        record::sorted_last_wins(&mut ledger);
        self.reply(&[
            ("ledger", Field::Value(&ledger)),
            ("primary", Field::Hex(&converted.primary)),
            ("status", Field::Text("converted")),
            ("witness", product(converted.witness.as_deref())),
        ])
    }

    fn dispatch(&self, command: Command) -> Result<Vec<u8>> {
        match command {
            Command::Discover => self.discover(),
            Command::Transcode {
                from,
                to,
                source,
                roots,
                store,
            } => self.transcode_reply((&from, &to, &source), (roots, store)),
            Command::Inspect { control, source } => {
                self.inspect(&decode(&control)?, &decode(&source)?)
            }
            Command::Plan { control, source } => self.selection(&control, &source),
            Command::Convert { control, source } => {
                self.delivery(&self.convert(&decode(&control)?, &decode(&source)?)?, None)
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
                self.reply(&[
                    ("source", Field::Hex(&bytes)),
                    ("status", Field::Text("recovered")),
                ])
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
                self.reply(&[("status", Field::Text("verified"))])
            }
            Command::Compose {
                control,
                source,
                steps,
            } => self.chain_reply(&control, &source, &steps),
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
                self.reply(&[("status", Field::Text("verified"))])
            }
        }
    }
}

/// Compact reply bytes with every object in name order.
fn compact(reply: Object) -> Vec<u8> {
    let mut reply = Value::from(reply);
    reply.sort_keys();
    json::write_compact(&reply).into_bytes()
}

/// Remove the member `name` and decode it; absence and refusal are `E_ROUTE`.
fn parse_field<T>(
    doc: &mut Value,
    name: &str,
    decode: impl FnOnce(Value) -> Option<T>,
) -> Result<T> {
    doc.as_object_mut()
        .and_then(|m| m.remove(name))
        .and_then(decode)
        .ok_or_else(|| Code::Route.into())
}

fn run(command: &[u8], stop: &Cancellation) -> Result<Vec<u8>> {
    let mut store = PriorStore::new();
    let mut parser = Context::portable(stop, &store, &[], &[]);
    parser.limits.bytes = COMMAND_BYTES;
    let mut doc = parser.parse(command, Code::Route, Some)?;
    if doc.as_object().is_none()
        || doc
            .get("outer")
            .is_some_and(|outer| outer.as_object().is_none())
        || doc["steps"]
            .as_array()
            .is_some_and(|steps| steps.iter().any(|step| step.as_object().is_none()))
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
                parse_field(&mut doc, "methods", methods)?,
                parse_field(&mut doc, "waivers", strings)?,
            )
        };
    if doc.get("priors").is_some() {
        let priors: BTreeMap<String, String> = parse_field(&mut doc, "priors", |v| {
            Some(members(v, string)?.into_iter().collect())
        })?;
        for (pin, bytes) in priors {
            let digest = hex::decode_32_canonical(&pin).ok_or(Code::Prior)?;
            store.insert(digest, decode(&bytes)?);
        }
    }
    let waivers = waivers.iter().map(String::as_str).collect::<Vec<_>>();
    let context = Context::portable(stop, &store, &methods, &waivers);
    let command = Command::read(doc).ok_or(Code::Route)?;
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
        Err(error) => compact(
            Object::new()
                .with("error", error.value())
                .with("status", "error"),
        ),
    }
}
