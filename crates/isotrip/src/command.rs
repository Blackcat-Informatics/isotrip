// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stable byte-oriented boundary shared by file and foreign hosts.
mod formats;
mod images;
mod outlines;
use super::control::methods;
use super::{
    Artifacts, Cancellation, Code, Context, Exchange, Failure, Field, Members, Method, ORDER,
    PriorStore, Result, Step,
};
use isotrip_exchange::document::{Fields, items, members, string, strings};
use purrdf_lex::json::{Object, Value, record};
use std::collections::BTreeMap;
use thin_rust_hex as hex;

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

/// The delivered fields of a transcode, as a `recover_transcode` request
/// holds them.
struct Delivery {
    from: String,
    to: String,
    primary: String,
    witness: String,
    report: String,
    reader: Option<Value>,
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
    RecoverTranscode(Delivery),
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
    /// Whether the command runs on the physical codecs alone, without the
    /// dataset, tree and matrix bindings.
    const fn transcodes(&self) -> bool {
        matches!(self, Self::Transcode { .. } | Self::RecoverTranscode(_))
    }

    /// The operations that this host runs itself. A selected protocol cannot
    /// take one of their names.
    const NAMES: [&str; 17] = [
        "author",
        "compose",
        "convert",
        "discover",
        "edit",
        "format",
        "image",
        "inspect",
        "mask",
        "outline",
        "plan",
        "recover",
        "recover_transcode",
        "rewrite",
        "transcode",
        "verify",
        "verifychain",
    ];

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
            "recover_transcode" => Self::RecoverTranscode(Delivery {
                from: text("from")?,
                to: text("to")?,
                primary: text("primary")?,
                witness: text("witness")?,
                report: text("report")?,
                reader: fields.optional("documentReader", Some)?,
            }),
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
    /// The reply object with `members`, given in name order.
    fn reply(&self, members: &[(&str, Field<'_>)]) -> Result<Vec<u8>> {
        self.reply_within(self.command_bytes, members)
    }

    /// The reply object with `members`, given in name order, of at most
    /// `limit` bytes.
    fn reply_within(&self, limit: usize, members: &[(&str, Field<'_>)]) -> Result<Vec<u8>> {
        self.check()?;
        let reply = self
            .replies
            .write(&Members(members), limit, self.depth, self.stop)
            .map_err(|error| Failure::from(&error));
        self.check()?;
        reply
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

    /// The parsed JSON report of a conversion, with every object in name
    /// order.
    fn ledger_value(
        &self,
        definition: &isotrip_tree::events::Binding,
        text: std::result::Result<String, crate::convert::Error>,
    ) -> Result<Value> {
        let text = text.map_err(|error| unwritten(&error))?;
        if text.len() > self.command_bytes.min(self.limits.bytes) {
            return Err(Code::Limit.into());
        }
        let mut ledger = self.parse(definition, text.as_bytes(), Code::Evidence, Some)?;
        ledger.sort_keys();
        Ok(ledger)
    }

    /// The reply for a conversion that the ledger refused: the diagnostic in
    /// `error` and the evidence gathered before the refusal in `ledger`. No
    /// product accompanies it. Evidence that does not fit the reply, or that
    /// cannot be rendered, is `null`: the diagnostic is the part that the
    /// reply must keep.
    fn refusal(
        &self,
        definition: &isotrip_tree::events::Binding,
        refusal: &crate::convert::Refusal,
    ) -> Result<Vec<u8>> {
        self.refusal_within(self.command_bytes, definition, refusal)
    }

    /// [`Self::refusal`] with a reply of at most `limit` bytes.
    fn refusal_within(
        &self,
        limit: usize,
        definition: &isotrip_tree::events::Binding,
        refusal: &crate::convert::Refusal,
    ) -> Result<Vec<u8>> {
        let mut error = Value::from(
            Object::new()
                .with("code", refusal.code)
                .with("loss", refusal.loss.as_str())
                .with("occurrence", refusal.occurrence.as_str())
                .with("offset", None::<&str>)
                .with("reason", refusal.reason.as_str())
                .with("record", None::<&str>)
                .with("step", refusal.step),
        );
        error.sort_keys();
        let with_evidence = self
            .ledger_value(definition, refusal.records_under(definition))
            .and_then(|ledger| {
                self.reply_within(
                    limit,
                    &[
                        ("error", Field::Value(&error)),
                        ("ledger", Field::Value(&ledger)),
                        ("status", Field::Text("refused")),
                    ],
                )
            });
        match with_evidence {
            Err(failure) if failure.code != "E_CANCEL" => self.reply_within(
                limit,
                &[
                    ("error", Field::Value(&error)),
                    ("ledger", Field::Null),
                    ("status", Field::Text("refused")),
                ],
            ),
            reply => reply,
        }
    }

    /// Convert under the declared bindings of `roots` and `store`, which take
    /// the shapes, checks and refusal codes of the profile command. Both
    /// members are present or both are absent, and a `null` member counts
    /// as absent.
    fn transcode_reply(
        &self,
        (from, to, source): (&str, &str, &str),
        declared: (Option<Value>, Option<Value>),
        local: &crate::host::Local,
    ) -> Result<Vec<u8>> {
        if source.len() / 2 > local.limits[isotrip_format::Quantity::Input] {
            return Err(Code::Limit.into());
        }
        let bindings = match declared {
            (None, None) => Vec::new(),
            (Some(roots), Some(store)) => isotrip_exchange::bindings_in(
                roots,
                store,
                &local.registry,
                local.limits,
                self.stop,
            )
            .map_err(|refused| Failure {
                code: refused.code,
                record: None,
                offset: None,
            })?,
            _ => return Err(Code::Bind.into()),
        };
        let definition = local.report()?;
        let engine = self.transcode_engine(local)?;
        let converted =
            match crate::compound::transcode_with(engine, from, to, &decode(source)?, &bindings) {
                Ok(converted) => converted,
                Err(error) => return self.transcode_error(&definition, error),
            };
        let report = converted
            .ledger
            .records_under(&definition)
            .map_err(|error| unwritten(&error))?;
        let ledger = self.ledger_value(&definition, Ok(report.clone()))?;
        let reader = match converted.document_reader() {
            Some((alias, pin)) if converted.witness.is_some() => Value::from(
                Object::new()
                    .with("carrier", alias.name.as_str())
                    .with("pin", hex::encode(&isotrip_format::canonical(pin)?)),
            ),
            _ => Value::Null,
        };
        let mut fields = Vec::with_capacity(6);
        if reader != Value::Null {
            fields.push(("documentReader", Field::Value(&reader)));
        }
        fields.push(("ledger", Field::Value(&ledger)));
        fields.push(("primary", Field::Hex(&converted.primary)));
        // Only a reply with a witness can be recovered, so only it spends the
        // reply bound on the exact report bytes that recovery compares.
        if converted.witness.is_some() {
            fields.push(("report", Field::Hex(report.as_bytes())));
        }
        fields.push(("status", Field::Text("converted")));
        fields.push(("witness", product(converted.witness.as_deref())));
        self.reply(&fields)
    }

    /// The engine of a transcode: the physical codecs of the receiver with its
    /// file, RDF and document ceilings.
    fn transcode_engine(&self, local: &crate::host::Local) -> Result<crate::convert::Engine<'_>> {
        let mut engine = crate::convert::Engine::new(self.stop).with_physical(local.physical()?);
        engine.rdf = self.rdf;
        engine.file = self.file.into();
        engine.document = self.limits;
        Ok(engine)
    }

    /// Recover what the delivered primary, witness and report of a transcode
    /// restore, and check a named reader against the replay. The reply states
    /// what was restored and which claims of the report stay unchecked. A
    /// refused replay returns the refusal reply.
    fn recover_transcode(&self, delivery: Delivery, local: &crate::host::Local) -> Result<Vec<u8>> {
        let primary = decode(&delivery.primary)?;
        let witness = decode(&delivery.witness)?;
        let report = decode(&delivery.report)?;
        let definition = local.report()?;
        let engine = self.transcode_engine(local)?;
        let recovered = match Self::replay_transcode(
            &engine,
            (&delivery.from, &delivery.to),
            (&primary, &witness, &report),
            delivery.reader,
        ) {
            Ok(recovered) => recovered,
            Err(error) => return self.transcode_error(&definition, error),
        };
        let unchecked = recovered.unchecked.join("; ");
        let verification = if recovered.verified() {
            Field::Text("complete")
        } else {
            Field::Text("withheld")
        };
        let media = ("media", Field::Text(&recovered.media));
        let original = recovered.original();
        let mut fields = Vec::with_capacity(6);
        match (recovered.restored, original) {
            (crate::convert::Restored::Source, Some(asset)) => fields.extend([
                media,
                ("restored", Field::Text("source")),
                ("source", Field::Hex(&asset.source)),
            ]),
            (crate::convert::Restored::Content, Some(asset)) => fields.extend([
                ("content", Field::Hex(&asset.source)),
                media,
                ("restored", Field::Text("content")),
            ]),
            (crate::convert::Restored::Unit, _) => {
                fields.push(("restored", Field::Text("unit")));
            }
            (_, None) => return Err(Code::Evidence.into()),
        }
        fields.push(("status", Field::Text("recovered")));
        if !recovered.verified() {
            fields.push(("unchecked", Field::Text(&unchecked)));
        }
        if recovered.restored == crate::convert::Restored::Unit {
            fields.push(("unit", Field::Hex(&witness)));
        }
        fields.push(("verification", verification));
        self.reply(&fields)
    }

    /// Replay a transcode under the local engine and compare its reader with the
    /// delivered one.
    fn replay_transcode(
        engine: &crate::convert::Engine<'_>,
        (from, to): (&str, &str),
        (primary, witness, report): (&[u8], &[u8], &[u8]),
        reader: Option<Value>,
    ) -> std::result::Result<crate::convert::Recovered, crate::convert::Error> {
        let (name, policy) = to.split_once('+').unwrap_or((to, "useful"));
        let source = engine.endpoint(from)?;
        let target = engine.endpoint(name)?;
        let recovered = engine.recover_delivered(&crate::convert::Delivered {
            source: &source,
            target: &target,
            preset: policy.parse::<crate::convert::Preset>()?,
            primary,
            witness,
            report,
        })?;
        let expected = match &recovered.reader {
            Some((alias, pin)) => Value::from(
                Object::new()
                    .with("carrier", alias.name.as_str())
                    .with("pin", hex::encode(&isotrip_format::canonical(pin)?)),
            ),
            None => Value::Null,
        };
        // The report already holds the reader, so a request that names one is
        // only a cross-check. The request may omit it.
        if reader.is_some_and(|named| named != expected) {
            return Err(isotrip_format::Code::Evidence.into());
        }
        Ok(recovered)
    }

    fn transcode_error(
        &self,
        definition: &isotrip_tree::events::Binding,
        error: crate::convert::Error,
    ) -> Result<Vec<u8>> {
        let error = match error.downcast::<isotrip_columnar::Error>() {
            Ok(physical) => return Err((*physical).into()),
            Err(other) => other,
        };
        let error = match error.downcast::<isotrip_rdf::Error>() {
            Ok(e) => return Err((*e).into()),
            Err(other) => other,
        };
        let error = match error.downcast::<isotrip_model::UnitError>() {
            Ok(unit) => return Err((*unit).into()),
            Err(other) => other,
        };
        if let Some(interrupt) = error.downcast_ref::<isotrip_model::Interrupt>() {
            return Err((*interrupt).into());
        }
        if let Some(excluded) = error.downcast_ref::<isotrip_outline::Excluded>() {
            let mut failure = Failure::from(isotrip_format::Code::Excluded);
            failure.record = Some(excluded.0.id.clone());
            return Err(failure);
        }
        if let Some(parts) = error.downcast_ref::<isotrip_parts::Error>() {
            let mut failure = Failure::from(parts.code());
            if let isotrip_parts::Error::Excluded(pin) = parts {
                failure.record = Some(pin.id.clone());
            }
            return Err(failure);
        }
        if let Some(tree) = error.downcast_ref::<isotrip_tree::Error>() {
            return Err(tree.into());
        }
        let error = match error.downcast::<isotrip_octets::Error>() {
            Ok(octets) => return Err((*octets).into()),
            Err(other) => other,
        };
        let error = match error.downcast::<isotrip_format::Code>() {
            Ok(code) => return Err((*code).into()),
            Err(other) => other,
        };
        // Keep archive diagnostics for the selected reader and its limits.
        let error: crate::convert::Error = match error.downcast::<isotrip_wire::Error>() {
            Ok(wire)
                if matches!(
                    wire.code,
                    isotrip_wire::Code::Limit
                        | isotrip_wire::Code::Cancel
                        | isotrip_wire::Code::Utf8
                ) || super::lines_refusal(&wire).is_some()
                    || matches!(
                        wire.unit(),
                        Some(
                            isotrip_model::UnitError::Tree { .. }
                                | isotrip_model::UnitError::Matrix { .. }
                        )
                    ) =>
            {
                return Err((*wire).into());
            }
            Ok(wire) => wire,
            Err(other) => other,
        };
        match error.downcast_ref::<crate::convert::TypedRefusal>() {
            Some(crate::convert::TypedRefusal::Unsupplied { .. }) => {
                return Err(isotrip_format::Code::Capability.into());
            }
            Some(crate::convert::TypedRefusal::Excluded { definition, .. }) => {
                let mut failure = Failure::from(isotrip_format::Code::Excluded);
                failure.record = Some(definition.id.clone());
                return Err(failure);
            }
            _ => (),
        }
        let refusal = error
            .downcast::<crate::convert::Refusal>()
            .map_err(|_failure| Code::Route)?;
        self.refusal(definition, &refusal)
    }

    fn edit(&self, doc: Value, local: &crate::host::Local) -> Result<Vec<u8>> {
        let mut fields = Fields::of(doc).ok_or(Code::Route)?;
        fields.required("op", string).ok_or(Code::Route)?;
        let carrier = fields.required("carrier", string).ok_or(Code::Bind)?;
        let source = fields.required("source", string).ok_or(Code::Evidence)?;
        if let Some(binding) = local.outline(&carrier)? {
            return self.edit_outline(fields, &source, &binding);
        }
        let changes = fields
            .required("changes", |v| {
                if let record::Owned::Array(changes) = record::into_owned(v) {
                    Some(changes)
                } else {
                    None
                }
            })
            .ok_or(Code::Route)?;
        fields.close().ok_or(Code::Route)?;
        let binding = local.document_tree(&carrier)?;
        let limits = binding
            .as_ref()
            .map_or(&local.tree_limits, isotrip_tree::documents::Binding::limits);
        if source.len() / 2 > limits[isotrip_format::Quantity::Input] {
            return Err(Code::Limit.into());
        }
        let bytes = decode(&source)?;
        let product = if let Some(binding) = binding {
            binding.edit(&bytes, &changes, self.stop)
        } else {
            local.tree(&carrier)?.edit(&bytes, &changes, self.stop)
        }
        .map_err(|e| Failure::from(&e))?;
        self.reply(&[
            ("primary", Field::Hex(&product)),
            ("status", Field::Text("edited")),
        ])
    }

    fn rewrite(&self, doc: Value, local: &crate::host::Local) -> Result<Vec<u8>> {
        let mut fields = Fields::of(doc).ok_or(Code::Route)?;
        fields.required("op", string).ok_or(Code::Route)?;
        let carrier = fields.required("carrier", string).ok_or(Code::Bind)?;
        let source = fields.required("source", string).ok_or(Code::Evidence)?;
        let multiple = fields
            .defaulted("stream", |v| v.as_bool())
            .ok_or(Code::Route)?;
        fields.close().ok_or(Code::Route)?;
        let input = |limits: &isotrip_format::Amounts| {
            if source.len() / 2 > limits[isotrip_format::Quantity::Input] {
                return Err(Failure::from(Code::Limit));
            }
            decode(&source)
        };
        let product = if let Some(binding) = local.document_tree(&carrier)? {
            binding.rewrite(&input(binding.limits())?, multiple, self.stop)
        } else {
            if multiple {
                return Err(isotrip_format::Code::Capability.into());
            }
            let binding = local.events(&carrier)?;
            binding.rewrite(&input(binding.limits())?, self.stop)
        }
        .map_err(|e| Failure::from(&e))?;
        self.reply(&[
            ("primary", Field::Hex(&product)),
            ("status", Field::Text("rewritten")),
        ])
    }

    /// Recover under a control document and reply with the source bytes.
    fn recovery_reply(
        &self,
        (control, report, primary): (&str, &str, &str),
        witness: Option<&str>,
    ) -> Result<Vec<u8>> {
        let bytes = self.recover(
            &decode(control)?,
            &decode(report)?,
            &decode(primary)?,
            witness.map(decode).transpose()?.as_deref(),
        )?;
        self.reply(&[
            ("source", Field::Hex(&bytes)),
            ("status", Field::Text("recovered")),
        ])
    }

    fn dispatch(&self, command: Command, local: &crate::host::Local) -> Result<Vec<u8>> {
        match command {
            Command::Discover => self.discover_with(local),
            Command::Transcode {
                from,
                to,
                source,
                roots,
                store,
            } => self.transcode_reply((&from, &to, &source), (roots, store), local),
            Command::RecoverTranscode(delivery) => self.recover_transcode(delivery, local),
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
            } => self.recovery_reply((&control, &report, &primary), witness.as_deref()),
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

/// The reply that states `error`. It stands outside the ceilings and the
/// cancellation of its command.
fn refusal_reply(error: &Failure) -> Vec<u8> {
    let mut diagnostic = error.value();
    diagnostic.sort_keys();
    let members = [
        ("error", Field::Value(&diagnostic)),
        ("status", Field::Text("error")),
    ];
    #[expect(
        clippy::expect_used,
        reason = "The installed definition writes a record of three texts."
    )]
    super::ReplyDefinition::installed()
        .write(&Members(&members), usize::MAX, 4, &Cancellation::default())
        .expect("INVARIANT: the installed definition writes a diagnostic")
}

/// Why a report was not written: a ceiling or an exclusion of its definition,
/// or evidence that no report can state.
fn unwritten(error: &crate::convert::Error) -> Failure {
    match error.downcast_ref::<isotrip_tree::Error>() {
        Some(refused) => refused.into(),
        None => Code::Evidence.into(),
    }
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

/// Move the `priors` member of a command, when it has one, into `store`.
fn admit_priors(doc: &mut Value, store: &mut PriorStore) -> Result<()> {
    if doc.get("priors").is_none() {
        return Ok(());
    }
    let priors: BTreeMap<String, String> = parse_field(doc, "priors", |v| {
        Some(members(v, string)?.into_iter().collect())
    })?;
    for (pin, bytes) in priors {
        let digest = hex::decode_32_canonical(&pin).ok_or(Code::Prior)?;
        store.insert(digest, decode(&bytes)?);
    }
    Ok(())
}

fn run(command: &[u8], stop: &Cancellation, limits: &super::CommandLimits<'_>) -> Result<Vec<u8>> {
    let mut store = PriorStore::new();
    let mut parser = limits.context(stop, &store, &[], &[]);
    parser.limits.bytes = limits.bytes;
    let mut doc = parser.parse(super::evidence::commands(), command, Code::Route, Some)?;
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
    if doc["op"] == "format" {
        return parser.formats(doc);
    }
    let local = formats::local(&mut doc, stop)?;
    let replies = local.replies()?;
    parser.replies = &replies;
    if matches!(doc["op"].as_str(), Some("outline" | "author" | "mask")) {
        return parser.outline(doc, &local);
    }
    if doc["op"] == "rewrite" {
        return parser.rewrite(doc, &local);
    }
    if doc["op"] == "image" {
        return parser.image(doc, &local);
    }
    if doc["op"] == "edit" {
        return parser.edit(doc, &local);
    }
    if doc["op"] == local.registry.declared_protocol()?.operation {
        return Ok(isotrip_exchange::execute(
            &parser.written(&doc, false)?,
            &local.receiver(parser.exchange),
            stop,
        ));
    }
    let ordered = doc["op"] == "discover" || doc["op"] == "transcode";
    let recovers = doc["op"] == "recover_transcode";
    let (methods, waivers): (Vec<Method>, Vec<String>) = if ordered || recovers {
        (ORDER.to_vec(), Vec::new())
    } else {
        (
            parse_field(&mut doc, "methods", methods)?,
            parse_field(&mut doc, "waivers", strings)?,
        )
    };
    // A replay takes no prior data, so a recovery that names some is refused.
    if recovers && doc.get("priors").is_some() {
        return Err(Code::Evidence.into());
    }
    admit_priors(&mut doc, &mut store)?;
    let waivers = waivers.iter().map(String::as_str).collect::<Vec<_>>();
    let mut context = limits.context(stop, &store, &methods, &waivers);
    context.replies = &replies;
    let command = Command::read(doc).ok_or(Code::Route)?;
    let evidence = local.evidence();
    context.evidence = evidence.as_ref().map_err(|code| *code);
    let datasets;
    if !command.transcodes() {
        datasets = local.datasets()?;
        context.datasets = &datasets;
    }
    let tree;
    let matrix;
    let batches;
    if !(matches!(command, Command::Discover) || command.transcodes()) {
        tree = local.tree(&isotrip_format::tree_definition().0.name)?;
        context.file.unit.tree = Some(&tree);
        matrix = local.matrix()?;
        context.file.unit.matrix = Some(&matrix);
        batches = local.batches();
        context.batches = batches.as_ref().map_err(|code| *code);
    }
    context.dispatch(command, &local)
}

/// Process one bounded JSON host command. Exact documents use lowercase
/// hexadecimal. Permissions come from the invoking host, separately from
/// the supplied conversion control. Never execute an untrusted command as
/// a trusted policy. Invalid commands and cancellation return a JSON
/// diagnostic with status `error` and no products.
#[must_use]
pub fn execute(command: &[u8], stop: &Cancellation) -> Vec<u8> {
    super::CommandLimits::portable().execute(command, stop)
}

impl super::CommandLimits<'_> {
    /// Execute one locally authorized command under these budgets.
    /// As with [`execute`], treat the command as trusted authority.
    /// A refusal or cancellation returns a diagnostic without products.
    /// Error diagnostics are independent of the product byte budget.
    #[must_use]
    pub fn execute(&self, command: &[u8], stop: &Cancellation) -> Vec<u8> {
        match run(command, stop, self).and_then(|reply| {
            if reply.len() > self.bytes {
                Err(Code::Limit.into())
            } else {
                Ok(reply)
            }
        }) {
            Ok(bytes) => bytes,
            Err(error) => refusal_reply(&error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use purrdf_lex::json;

    type Check = std::result::Result<(), Box<dyn std::error::Error>>;

    fn written(command: Object) -> Vec<u8> {
        json::write_compact(&command.into()).into_bytes()
    }

    #[test]
    fn local_command_limits_apply_before_dispatch_and_to_complete_replies() -> Check {
        let stop = Cancellation::default();
        let request = br#"{"op":"discover"}"#;
        let mut limits = crate::CommandLimits::portable();
        // Keep the advertised exchange ceiling stable as the outer budget changes.
        limits.exchange.bytes = request.len();
        let full = limits.execute(request, &stop);
        assert!(full.len() > request.len());
        let refused = |limits: &crate::CommandLimits<'_>| -> Check {
            let reply = json::read_slice(&limits.execute(request, &stop), json::Limits::DEFAULT)?;
            assert_eq!(reply["error"]["code"], "E_LIMIT");
            assert!(reply.get("routes").is_none());
            Ok(())
        };
        limits.bytes = request.len() - 1;
        refused(&limits)?;
        limits.bytes = full.len() - 1;
        refused(&limits)?;
        limits.bytes = full.len();
        assert_eq!(limits.execute(request, &stop), full);
        limits.depth = 0;
        refused(&limits)
    }

    #[test]
    fn transcode_applies_the_wire_allowance_to_both_archive_directions() -> Check {
        let stop = Cancellation::default();
        let mut limits = crate::CommandLimits::portable();
        let run = |limits: &crate::CommandLimits<'_>, from: &str, to: &str, source: &str| {
            let command = written(
                Object::new()
                    .with("op", "transcode")
                    .with("from", from)
                    .with("to", to)
                    .with("source", source),
            );
            json::read_slice(&limits.execute(&command, &stop), json::Limits::DEFAULT)
        };
        let text = hex::encode(b"<urn:a> <urn:p> <urn:b> .");
        let product = run(&limits, "nt", "itp", &text)?;
        let archive = product["primary"].as_str().ok_or("archive")?;
        limits.file.frame.wire.bytes = 0;
        assert_eq!(
            run(&limits, "nt", "itp", &text)?["error"]["code"],
            "E_LIMIT"
        );
        assert_eq!(
            run(&limits, "itp", "nt", archive)?["error"]["code"],
            "E_LIMIT"
        );
        Ok(())
    }

    #[test]
    fn a_refusal_whose_evidence_exceeds_the_reply_bound_keeps_its_diagnostic() -> Check {
        let stop = Cancellation::default();
        let store = PriorStore::new();
        let context = Context::portable(&stop, &store, &[], &[]);
        // A strict conversion refuses the datatype of one typed row.
        let typed = b"<urn:a> <urn:p> \"1\"^^<urn:t> .\n";
        let refusal = crate::transcode(
            "nt",
            "json+strict",
            typed,
            &[],
            isotrip_format::Amounts::default(),
            &stop,
        )
        .expect_err("a strict conversion that loses a datatype")
        .downcast::<crate::convert::Refusal>()
        .map_err(|_other| "expected a refusal")?;
        let definition = isotrip_tree::events::installed(crate::convert::REPORT_DEFINITION)?;
        let whole = json::read_slice(
            &context.refusal(&definition, &refusal)?,
            json::Limits::DEFAULT,
        )?;
        assert_eq!(whole["status"], "refused");
        assert_eq!(whole["ledger"]["steps"].as_array().map(Vec::len), Some(2));
        // Under a bound of a few hundred bytes the evidence no longer fits,
        // and the reply keeps the same diagnostic with a `null` ledger.
        let bound = 400;
        let reply = context.refusal_within(bound, &definition, &refusal)?;
        assert!(reply.len() <= bound);
        let tight = json::read_slice(&reply, json::Limits::DEFAULT)?;
        assert_eq!(tight["status"], "refused");
        assert_eq!(tight["ledger"], Value::Null);
        assert_eq!(tight["error"], whole["error"]);
        assert_eq!(tight["error"]["code"], "E_LOSS");
        // A bound that the diagnostic itself exceeds is the plain limit.
        let failure = context
            .refusal_within(40, &definition, &refusal)
            .expect_err("a diagnostic that does not fit");
        assert_eq!(failure.code, "E_LIMIT");
        Ok(())
    }
}
