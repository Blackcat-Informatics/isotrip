// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Local authority envelope. Only the host supplies the store, selected root,
//! withdrawn operations and ceilings. All artifacts are canonical typed CBOR.
use super::{
    Code, Context, Failure, Field, Fields, Object, Result, Value, decode, hex, members, product,
    string, strings,
};
use isotrip_columnar::{Delivery, Error, convert, describe, recover, verify};
use isotrip_format::{
    Amounts, Direction, Pin, Quantity, Registry, Store, bounded, canonical, unpack,
};
use thin_rust_sha2::Sha256;

impl From<isotrip_format::Code> for Failure {
    fn from(code: isotrip_format::Code) -> Self {
        Self {
            code: code.to_string(),
            record: None,
            offset: None,
        }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let record = match &error {
            Error::Excluded(pin, _) => Some(pin.id.clone()),
            Error::Profile(e) if e.code == isotrip_format::Code::Excluded => Some(e.pin.id.clone()),
            _ => None,
        };
        Self {
            code: error.code().to_string(),
            record,
            offset: error.offset().map(|n| n.to_string()),
        }
    }
}

impl From<isotrip_octets::Error> for Failure {
    fn from(error: isotrip_octets::Error) -> Self {
        let record = match &error {
            isotrip_octets::Error::Excluded { definition, .. } => Some(definition.id.clone()),
            _ => None,
        };
        Self {
            code: error.code().to_string(),
            record,
            offset: None,
        }
    }
}

impl From<&isotrip_tree::Error> for Failure {
    fn from(error: &isotrip_tree::Error) -> Self {
        match error {
            isotrip_tree::Error::Selection => Code::Selection.into(),
            isotrip_tree::Error::Route => Code::Route.into(),
            isotrip_tree::Error::Excluded(pin, _) => Self {
                code: error.code().to_string(),
                record: Some(pin.id.clone()),
                offset: None,
            },
            _ => error.code().into(),
        }
    }
}

fn pin(value: &str, limit: usize) -> Result<Pin> {
    if value.len() / 2 > limit {
        return Err(Code::Limit.into());
    }
    let bytes = decode(value).map_err(|_pin| Code::Bind)?;
    unpack(&bytes, limit).map_err(|code| match code {
        isotrip_format::Code::Limit => Code::Limit.into(),
        _ => Code::Bind.into(),
    })
}

fn authority(fields: &mut Fields) -> Result<crate::host::Local> {
    let mut host = crate::host::operations();
    for name in fields.defaulted("without", strings).ok_or(Code::Schema)? {
        let op = host
            .contracts()
            .find(|c| format!("{:?}", c.algorithm) == name)
            .ok_or(isotrip_format::Code::Capability)?
            .algorithm;
        host.remove(op);
    }
    let mut limits = Amounts::default();
    let mut tree_limits = isotrip_tree::ceilings();
    let mut matrix_limits = isotrip_matrix::ceilings();
    let mut document_limits = isotrip_tree::documents::ceilings();
    let mut dataset_limits = Amounts::MAX;
    let mut part_limits = isotrip_parts::ceilings();
    for (name, value) in fields
        .defaulted("limits", |v| members(v, string))
        .ok_or(Code::Schema)?
    {
        let quantity = limits.set_named(&name, &value)?;
        tree_limits.set(quantity, tree_limits[quantity].min(limits[quantity]));
        matrix_limits.set(quantity, matrix_limits[quantity].min(limits[quantity]));
        document_limits.set(quantity, document_limits[quantity].min(limits[quantity]));
        dataset_limits.set(quantity, limits[quantity]);
        part_limits.set(quantity, part_limits[quantity].min(limits[quantity]));
    }
    Ok(crate::host::Local {
        registry: host,
        limits,
        tree_limits,
        matrix_limits,
        document_limits,
        part_limits,
        dataset_limits,
        storage: Vec::new(),
    })
}

fn store(fields: &mut Fields, limits: Amounts) -> Result<Store> {
    let mut left = limits[Quantity::DeclarationBytes].min(limits[Quantity::Work]);
    let entries = fields
        .required("store", |v| members(v, string))
        .ok_or(Code::Bind)?;
    if entries.len() > limits[Quantity::Pins] {
        return Err(Code::Limit.into());
    }
    let mut store = Store::new();
    for (identity, bytes) in entries {
        let key = pin(&identity, limits[Quantity::DeclarationBytes])?;
        left = left.checked_sub(bytes.len() / 2).ok_or(Code::Limit)?;
        let bytes = decode(&bytes)?;
        if Sha256::digest(&bytes) != key.digest || store.insert(key, bytes).is_some() {
            return Err(Code::Bind.into());
        }
    }
    Ok(store)
}

/// Select the protocol of the exchange. Its operation cannot take the name of
/// one that the host runs itself.
fn select_protocol(
    registry: &mut Registry,
    key: &str,
    files: &Store,
    limits: &mut Amounts,
    stop: &crate::Cancellation,
) -> Result<()> {
    let root = pin(key, limits[Quantity::DeclarationBytes])?;
    registry.select_protocol(&root, files, limits, stop)?;
    let operation = &registry.declared_protocol()?.operation;
    if super::Command::NAMES.contains(&operation.as_str()) {
        return Err(isotrip_format::Code::Schema.into());
    }
    Ok(())
}

/// Select the definitions of a held table and of the losses of a conversion.
fn select_records(
    registry: &mut Registry,
    [table, losses]: [Option<String>; 2],
    files: &Store,
    limits: &mut Amounts,
    stop: &crate::Cancellation,
) -> Result<()> {
    if let Some(key) = table {
        let root = pin(&key, limits[Quantity::DeclarationBytes])?;
        registry.select_table(&root, files, limits, stop)?;
    }
    if let Some(key) = losses {
        let root = pin(&key, limits[Quantity::DeclarationBytes])?;
        registry.select_losses(&root, files, limits, stop)?;
    }
    Ok(())
}

pub(super) fn local(doc: &mut Value, stop: &crate::Cancellation) -> Result<crate::host::Local> {
    let editing = matches!(doc["op"].as_str(), Some("edit" | "rewrite" | "image"));
    let Some(value) = doc.as_object_mut().and_then(|obj| obj.remove("authority")) else {
        return Ok(crate::host::Local {
            tree_limits: isotrip_tree::ceilings(),
            matrix_limits: isotrip_matrix::ceilings(),
            document_limits: isotrip_tree::documents::ceilings(),
            part_limits: isotrip_parts::ceilings(),
            dataset_limits: Amounts::MAX,
            ..crate::host::Local::installed(Amounts::default())
        });
    };
    let mut fields = Fields::of(value).ok_or(Code::Schema)?;
    let mut local = authority(&mut fields)?;
    let registry = &mut local.registry;
    let storage = &mut local.storage;
    let limits = &mut local.limits;
    let work = limits[Quantity::Work];
    let aliases = fields
        .defaulted("storage", |v| members(v, string))
        .ok_or(Code::Schema)?;

    let catalog = fields.optional("catalog", string).ok_or(Code::Schema)?;
    let contract = fields.optional("contract", string).ok_or(Code::Schema)?;
    let protocol = fields.optional("protocol", string).ok_or(Code::Schema)?;
    let table = fields.optional("table", string).ok_or(Code::Schema)?;
    let losses = fields.optional("losses", string).ok_or(Code::Schema)?;
    let selected = [&catalog, &contract, &protocol, &table, &losses];
    if !aliases.is_empty() || selected.into_iter().any(Option::is_some) {
        let files = store(&mut fields, *limits)?;
        select_records(registry, [table, losses], &files, limits, stop)?;
        if let Some(key) = catalog {
            extend(registry, &key, &files, limits, stop)?;
        }
        if let Some(key) = protocol {
            select_protocol(registry, &key, &files, limits, stop)?;
        }
        if let Some(key) = contract {
            let root = pin(&key, limits[Quantity::DeclarationBytes])?;
            registry.select_contract(&root, &files, limits, stop)?;
        }
        for (name, root) in aliases {
            let alias = registry
                .carriers()
                .find(|(a, _)| a.name == name)
                .map(|(a, _)| a.clone())
                .ok_or(Code::Bind)?;
            let root = pin(&root, limits[Quantity::DeclarationBytes])?;
            let plan = if let Some((_, reader)) = storage.iter().find(|(_, p)| p.pin() == &root) {
                reader.clone()
            } else if let Some(spec) = registry.supplied(&root) {
                registry.compile(spec, Direction::Read)?
            } else {
                let (reader, left) =
                    registry.open(&root, &files, Direction::Read, *limits, stop)?;
                *limits = left;
                reader
            };
            plan.check_alias(&alias)?;
            storage.push((alias, plan));
        }
    }
    fields
        .close()
        .ok_or(if editing { Code::Route } else { Code::Schema })?;
    for budget in [
        &mut local.document_limits,
        &mut local.dataset_limits,
        &mut local.part_limits,
        &mut local.matrix_limits,
        &mut local.tree_limits,
    ] {
        budget
            .spend(Quantity::Work, work - limits[Quantity::Work])
            .map_err(|_q| Code::Limit)?;
    }
    Ok(local)
}

fn extend(
    registry: &mut Registry,
    key: &str,
    files: &Store,
    limits: &mut Amounts,
    stop: &crate::Cancellation,
) -> Result<()> {
    let root = pin(key, limits[Quantity::DeclarationBytes])?;
    registry.extend(isotrip_format::Library::open(&root, files, limits, stop)?)?;
    crate::host::validate(registry)?;
    Ok(())
}

fn extent(text: &str, left: &mut usize) -> Result<Vec<u8>> {
    *left = left.checked_sub(text.len() / 2).ok_or(Code::Limit)?;
    decode(text)
}

fn part(fields: &mut Fields, name: &str, role: &str, left: &mut usize) -> Result<Vec<u8>> {
    let parts = fields.required(role, Fields::of).ok_or(Code::Schema)?;
    let mut parts = parts;
    let bytes = parts.required(name, string).ok_or(Code::Bind)?;
    parts.close().ok_or(Code::Schema)?;
    extent(&bytes, left)
}

fn delivery(fields: &mut Fields, name: &str, left: &mut usize) -> Result<(Delivery, [u8; 32])> {
    let bytes = part(fields, name, "product", left)?;
    let report = extent(
        &fields.required("report", string).ok_or(Code::Evidence)?,
        left,
    )?;
    let witness = fields
        .optional("witness", string)
        .ok_or(Code::Evidence)?
        .as_deref()
        .map(|s| extent(s, left))
        .transpose()?;
    let seal = hex::decode_32_canonical(
        &fields
            .required("commitment", string)
            .ok_or(Code::Evidence)?,
    )
    .ok_or(Code::Evidence)?;
    Ok((
        Delivery {
            primary: bytes,
            witness,
            report,
        },
        seal,
    ))
}

impl Context<'_> {
    fn capabilities(&self, host: &Registry, limits: Amounts) -> Result<Vec<u8>> {
        let operations = host
            .contracts()
            .map(|c| {
                Value::from(
                    Object::new()
                        .with("operation", format!("{:?}", c.algorithm))
                        .with(
                            "extension",
                            c.extension.map_or(Value::Null, |(parent, feature)| {
                                Value::array([format!("{parent:?}"), format!("{feature:?}")])
                            }),
                        )
                        .with("version", usize::from(c.version))
                        .with("input", format!("{:?}", c.input))
                        .with("output", format!("{:?}", c.output))
                        .with("bound", format!("{:?}", c.bound))
                        .with("refusal", c.refusal.to_string()),
                )
            })
            .collect::<Vec<_>>();
        let mut ceilings = Object::new();
        for key in Quantity::ALL {
            ceilings.insert(format!("{key:?}"), limits[key].to_string());
        }
        let mut definitions = Object::new();
        for (alias, spec) in host.carriers() {
            let (pin, data) = isotrip_format::artifact(&spec.id, &spec.revision, spec.as_ref())?;
            let mut directions = Vec::new();
            // The headers of a unit file also decide its directions.
            let unit = match &spec.storage {
                isotrip_format::Storage::Unit(_) => Some(isotrip_wire::UnitFile::compile(
                    host,
                    alias.clone(),
                    spec.clone(),
                )?),
                _ => None,
            };
            for (direction, name) in [
                (Direction::Read, "read"),
                (Direction::Write, "write"),
                (Direction::Edit, "edit"),
            ] {
                let available = match (&unit, direction) {
                    (Some(file), _) => file.plan(direction).map(drop),
                    (None, Direction::Read | Direction::Edit) => {
                        host.compile(spec.clone(), direction).map(drop)
                    }
                    (None, Direction::Write) => {
                        isotrip_format::Directions::compile(host, spec.clone()).map(drop)
                    }
                };
                match available {
                    Ok(()) => directions.push(name),
                    Err(isotrip_format::Code::Capability) => (),
                    Err(error) => return Err(error.into()),
                }
            }
            definitions.insert(
                alias.name.as_str(),
                Object::new()
                    .with("pin", hex::encode(&canonical(&pin)?))
                    .with("bytes", hex::encode(&data))
                    .with("directions", Value::array(directions)),
            );
        }
        self.reply(&[
            ("definitions", Field::Value(&definitions.into())),
            ("limits", Field::Value(&ceilings.into())),
            ("operations", Field::Value(&Value::array(operations))),
        ])
    }

    fn plan_reply(&self, plan: &isotrip_format::ExchangePlan) -> Result<Vec<u8>> {
        let (input, output, _) = plan.directions();
        let omitted = plan.forecast().map_or(Value::Null, |forecast| {
            Value::array(
                forecast
                    .omitted
                    .iter()
                    .map(|&i| input.columns()[i].name.as_str())
                    .collect::<Vec<_>>(),
            )
        });
        self.reply(&[
            ("input", Field::Text(input.part())),
            ("omitted", Field::Value(&omitted)),
            ("output", Field::Text(output.part())),
            ("status", Field::Text("planned")),
        ])
    }

    fn format_discovery(
        &self,
        mut fields: Fields,
        mut host: Registry,
        mut limits: Amounts,
    ) -> Result<Vec<u8>> {
        if let Some(key) = fields.optional("catalog", string).ok_or(Code::Schema)? {
            let files = store(&mut fields, limits)?;
            extend(&mut host, &key, &files, &mut limits, self.stop)?;
        }
        fields.close().ok_or(Code::Schema)?;
        self.capabilities(&host, limits)
    }

    pub(super) fn formats(&self, doc: Value) -> Result<Vec<u8>> {
        let mut fields = Fields::of(doc).ok_or(Code::Schema)?;
        fields.required("op", string).ok_or(Code::Schema)?;
        let action = fields.required("action", string).ok_or(Code::Schema)?;
        let crate::host::Local {
            registry: host,
            limits,
            ..
        } = authority(&mut fields)?;
        if action == "discover" {
            return self.format_discovery(fields, host, limits);
        }
        let root = pin(
            &fields.required("root", string).ok_or(Code::Bind)?,
            limits[Quantity::DeclarationBytes],
        )?;
        let store = store(&mut fields, limits)?;
        let mut remaining = limits[Quantity::Input].min(limits[Quantity::Decoded]);
        if action == "describe" {
            let (plan, left) = host.open(&root, &store, Direction::Read, limits, self.stop)?;
            let bytes = part(&mut fields, plan.part(), "source", &mut remaining)?;
            fields.close().ok_or(Code::Schema)?;
            let (schema, rows) = describe(&plan, &bytes, left, self.stop)?;
            return self.reply(&[
                ("count", Field::Text(&rows.len().to_string())),
                (
                    "schema",
                    Field::Hex(&bounded(&schema, left[Quantity::Product])?),
                ),
                ("status", Field::Text("described")),
            ]);
        }
        let plan = host.resolve(&root, &store, limits, self.stop)?;
        let (input, output, _) = plan.directions();
        let source = if matches!(action.as_str(), "convert" | "verify") {
            part(&mut fields, input.part(), "source", &mut remaining)?
        } else {
            Vec::new()
        };
        match action.as_str() {
            "plan" => {
                fields.close().ok_or(Code::Schema)?;
                self.plan_reply(&plan)
            }
            "convert" => {
                fields.close().ok_or(Code::Schema)?;
                let result = convert(&plan, &source, self.stop)?;
                self.reply(&[
                    ("commitment", Field::Hex(&Sha256::digest(&result.report))),
                    (
                        "product",
                        Field::Record(&[(output.part(), Field::Hex(&result.primary))]),
                    ),
                    ("report", Field::Hex(&result.report)),
                    ("status", Field::Text("committed")),
                    ("witness", product(result.witness.as_deref())),
                ])
            }
            "verify" | "recover" => {
                let (result, commitment) = delivery(&mut fields, output.part(), &mut remaining)?;
                fields.close().ok_or(Code::Schema)?;
                if action == "verify" {
                    verify(&plan, &source, &result, &commitment, self.stop)?;
                    self.reply(&[("status", Field::Text("verified"))])
                } else {
                    let (schema, rows) = recover(&plan, &result, &commitment, self.stop)?;
                    let budget = limits[Quantity::Product];
                    let rows = bounded(&rows, budget)?;
                    let schema = bounded(&schema, budget - rows.len())?;
                    self.reply(&[
                        ("rows", Field::Hex(&rows)),
                        ("schema", Field::Hex(&schema)),
                        ("status", Field::Text("recovered")),
                    ])
                }
            }
            _ => Err(Code::Route.into()),
        }
    }
}
