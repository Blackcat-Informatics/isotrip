// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exercise exact command documents and independent climate evidence.

use super::*;
use isotrip_columnar::{BINDINGS, write};
use isotrip_profile::Store;
use std::path::Path;

fn text(value: impl Into<Value>) -> Value {
    value.into()
}

fn list<const N: usize>(items: [&str; N]) -> Value {
    Value::array(items)
}

const ROWS: &[u8] = include_bytes!("../../../profiles/climate/rows.json");
const CONTRACT: &[u8] = include_bytes!("../../../examples/ledgers/climate.request.json");
const PRIMARY: &[u8] = include_bytes!("../../../examples/ledgers/climate.csv");

fn json_value(bytes: &[u8]) -> Value {
    json::read_slice(bytes, json::Limits::DEFAULT).expect("JSON")
}

fn written(value: &Value) -> Vec<u8> {
    encode(value.clone(), DocumentLimits::portable().bytes).expect("document")
}

fn bytes(field: &Value) -> Vec<u8> {
    decode(
        field.as_str().expect("hex"),
        DocumentLimits::portable().bytes,
    )
    .expect("bytes")
}

fn document(field: &Value) -> Value {
    json_value(&bytes(field))
}

fn command() -> Value {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profiles/climate");
    let catalog = json_value(include_bytes!("../../../profiles/climate/catalog.json"));
    let mut store = Vec::new();
    for entry in catalog.as_array().expect("catalog") {
        let path = entry[0].as_str().expect("path");
        let data = std::fs::read(root.join(path)).expect("authorized declaration");
        store.push(Value::Array(vec![
            entry[1].clone(),
            text(hex::encode(&data)),
        ]));
    }
    let contract = json_value(CONTRACT);
    Object::new()
        .with("op", "profile")
        .with("action", "convert")
        .with("roots", Value::Array(vec![contract["context"][2].clone()]))
        .with("methods", list(["residual", "archival"]))
        .with("contract", hex::encode(CONTRACT))
        .with("source", hex::encode(ROWS))
        .with("store", store)
        .into()
}

fn run(cmd: &Value, status: &str) -> Value {
    let reply = json_value(&execute(
        &written(cmd),
        &Receiver {
            documents: DocumentLimits::portable(),
            tables: &isotrip_columnar::Operations,
            registry: &isotrip_columnar::registry()
                .join(isotrip_rdf::registry())
                .and_then(|r| r.join(isotrip_tree::registry()))
                .and_then(|r| r.join(super::registry()))
                .expect("disjoint operations"),
            limits: isotrip_format::Amounts::PORTABLE,
            storage: &[],
        },
        &Cancellation::default(),
    ));
    assert_eq!(reply["status"], status, "{reply}");
    reply
}

#[test]
fn discovery_requires_reversible_command_and_contract_bindings() {
    use isotrip_format::{Direction, Storage, definition};
    let registry = isotrip_columnar::registry()
        .join(isotrip_rdf::registry())
        .and_then(|r| r.join(isotrip_tree::registry()))
        .and_then(|r| r.join(super::registry()))
        .expect("operations");
    let request = written(&physical(false));
    let docs = &registry.declared_protocol().expect("protocol").documents;
    for name in [&docs.command, &docs.contract] {
        let alias = Alias::lookup(name).expect("registered document");
        let mut spec = definition(&alias).expect("installed document");
        let Storage::Events(binding) = &mut spec.storage else {
            panic!("event definition");
        };
        binding.write.clear();
        let reader = registry.compile(spec, Direction::Read).expect("reader");
        let host = Receiver {
            documents: DocumentLimits::portable(),
            tables: &isotrip_columnar::Operations,
            registry: &registry,
            limits: Amounts::PORTABLE,
            storage: &[(alias, reader)],
        };
        let reply = json_value(&execute(&request, &host, &Cancellation::default()));
        assert_eq!(reply["error"]["code"], "E_CAPABILITY", "{name}");
        let discovered = host.discover();
        assert_eq!(discovered["directions"], json_value(b"{}"), "{name}");
        assert_eq!(discovered["actions"], list([]), "{name}");
    }
}

#[test]
fn discovery_and_execution_obey_the_same_receiver_ceilings() {
    let registry = isotrip_columnar::registry()
        .join(isotrip_rdf::registry())
        .and_then(|r| r.join(isotrip_tree::registry()))
        .and_then(|r| r.join(super::registry()))
        .expect("operations");
    let mut host = Receiver {
        documents: DocumentLimits::portable(),
        tables: &isotrip_columnar::Operations,
        registry: &registry,
        limits: Amounts::PORTABLE,
        storage: &[],
    };
    let request = written(&physical(false));
    let invoke = |receiver: &Receiver<'_>| {
        json_value(&execute(&request, receiver, &Cancellation::default()))
    };
    let delivery = invoke(&host);
    assert_eq!(delivery["status"], "committed");
    let verify = written(&replay(&json_value(&request), &delivery, "verify"));
    host.documents.rdf.input = 0;
    assert_eq!(
        json_value(&execute(&verify, &host, &Cancellation::default()))["error"]["code"],
        "E_LIMIT"
    );
    host.documents = DocumentLimits::portable();
    host.documents.bytes = request.len() - 1;
    assert_eq!(
        host.discover()["limits"]["command"],
        Value::from(request.len() - 1)
    );
    assert_eq!(invoke(&host)["error"]["code"], "E_LIMIT");
    host.documents = DocumentLimits::portable();
    host.limits.set(Quantity::Depth, 1);
    assert_eq!(host.discover()["limits"]["jsonDepth"], Value::from(1_usize));
    assert_eq!(invoke(&host)["error"]["code"], "E_LIMIT");
    host.limits = Amounts::PORTABLE;
    host.documents.values = 100;
    let refused = json_value(&execute(
        &written(&command()),
        &host,
        &Cancellation::default(),
    ));
    assert_eq!(refused["error"]["code"], "E_LIMIT");
    assert!(refused.get("primary").is_none());
    host.documents = DocumentLimits::portable();
    host.documents.rdf.parser_work = 0;
    assert_eq!(host.discover()["limits"]["parserWork"], Value::from(0_u64));
    assert_eq!(invoke(&host)["error"]["code"], "E_LIMIT");
}

fn replay(cmd: &Value, delivery: &Value, action: &str) -> Value {
    let mut request = cmd.clone();
    request["action"] = text(action);
    for field in [
        "primary",
        "witness",
        "projection",
        "realization",
        "commitment",
    ] {
        request[field] = delivery[field].clone();
    }
    if action == "verify" {
        for field in ["rows", "rdf"] {
            request[field] = delivery[field].clone();
        }
    } else {
        request["source"] = Value::Null;
    }
    request
}

fn update(cmd: &mut Value, key: &str, value: &Value) {
    let mut contract = document(&cmd["contract"]);
    contract[key] = value.clone();
    cmd["contract"] = text(hex::encode(&written(&contract)));
}

#[test]
fn climate_shape_forecast_and_instance_verification_match_the_published_ledgers() {
    let mut cmd = command();
    cmd["action"] = text("plan");
    let plan = run(&cmd, "planned");
    let projected = include_bytes!("../../../examples/ledgers/climate.projected.json");
    assert_eq!(document(&plan["projection"]), json_value(projected));
    cmd["action"] = text("convert");
    let result = run(&cmd, "committed");
    assert_eq!(result["projection"], plan["projection"]);
    assert_eq!(bytes(&result["primary"]), PRIMARY);
    let ledger = include_bytes!("../../../examples/ledgers/climate.realized.json");
    let witness = include_bytes!("../../../examples/ledgers/climate.context.json");
    assert_eq!(
        document(&result["realization"])["entries"],
        json_value(ledger)["entries"]
    );
    assert_eq!(document(&result["witness"]), json_value(witness));
    let mut check = replay(&cmd, &result, "verify");
    check["projection"] = text(hex::encode(projected));
    check["realization"] = text(hex::encode(ledger));
    check["witness"] = text(hex::encode(witness));
    check["commitment"] = text(digest(ledger));
    run(&check, "verified");
    let returned = run(&replay(&cmd, &result, "recover"), "recovered");
    assert_eq!(document(&returned["source"]), json_value(ROWS));
}

#[test]
fn archive_recovery_checks_primary_and_cannot_satisfy_method_in_primary() {
    let mut cmd = command();
    update(&mut cmd, "methods", &list(["archival"]));
    let archive = run(&cmd, "committed");
    assert_eq!(bytes(&archive["witness"]), ROWS);
    let returned = run(&replay(&cmd, &archive, "recover"), "recovered");
    assert_eq!(bytes(&returned["source"]), ROWS);
    let mut altered = replay(&cmd, &archive, "verify");
    let wrong = b"2026-06-01T12:00:00Z,289.120\n2026-06-01T12:00:00Z,289.300\n";
    altered["primary"] = text(hex::encode(wrong));
    change_report(&mut altered, "primary", &text(digest(wrong)));
    assert_eq!(run(&altered, "error")["error"]["code"], "E_EVIDENCE");
    update(
        &mut cmd,
        "forward",
        &list([
            "start",
            "temperature",
            "https://blackcatinformatics.ca/gmeow/observationMethod",
        ]),
    );
    cmd["action"] = text("plan");
    let planned = run(&cmd, "refused");
    let forecast = document(&planned["projection"]);
    assert!(
        planned["method"].is_null()
            && forecast["method"].is_null()
            && forecast["witness"].is_null()
            && forecast["entries"][0][4].is_null()
    );
    cmd["action"] = text("convert");
    let refusal = run(&cmd, "refused");
    assert_eq!(planned["projection"], refusal["projection"]);
    let report = document(&refusal["realization"]);
    assert_eq!(report["error"], "E_LOSS");
    assert!(
        report["method"].is_null() && refusal["primary"].is_null() && refusal["witness"].is_null()
    );
    run(&replay(&cmd, &refusal, "verify"), "verified");
}

fn change_report(cmd: &mut Value, field: &str, value: &Value) {
    let mut doc = document(&cmd["realization"]);
    doc[field] = value.clone();
    let encoded = written(&doc);
    cmd["realization"] = text(hex::encode(&encoded));
    cmd["commitment"] = text(digest(&encoded));
}

#[test]
fn absent_or_rehashed_swapped_context_and_forged_counts_are_rejected() {
    let cmd = command();
    let result = run(&cmd, "committed");
    let mut check = replay(&cmd, &result, "verify");
    check["witness"] = Value::Null;
    assert_eq!(run(&check, "error")["error"]["code"], "E_EVIDENCE");
    let mut items = document(&result["witness"]);
    items[1].as_array_mut().expect("items").swap(0, 1);
    let swapped = written(&items);
    check["witness"] = text(hex::encode(&swapped));
    change_report(
        &mut check,
        "witness",
        &list(["climate-context-1", &digest(&swapped)]),
    );
    assert_eq!(run(&check, "error")["error"]["code"], "E_EVIDENCE");
    let mut forged = replay(&cmd, &result, "verify");
    change_report(&mut forged, "entries", &Value::Array(Vec::new()));
    assert_eq!(run(&forged, "error")["error"]["code"], "E_EVIDENCE");
    let mut recover = replay(&cmd, &result, "recover");
    recover["commitment"] = text("00");
    assert_eq!(run(&recover, "error")["error"]["code"], "E_EVIDENCE");
}

fn physical(arrow_first: bool) -> Value {
    let stop = Cancellation::default();
    let mut cmd = command();
    let mut store = Store::new();
    for pair in cmd["store"].as_array().expect("store") {
        let pin = Pin {
            id: pair[0][0].as_str().expect("id").into(),
            revision: "1".into(),
            digest: hex::decode_32_canonical(pair[0][2].as_str().expect("digest")).expect("hash"),
        };
        store.insert(pin, bytes(&pair[1]));
    }
    let mut profiles = Vec::new();
    for name in if arrow_first {
        ["arrow", "parquet"]
    } else {
        ["parquet", "arrow"]
    } {
        let pin = store
            .keys()
            .find(|p| p.id.ends_with(name))
            .expect("endpoint");
        profiles.push(
            Profile::compile(pin, &store, &BINDINGS, None, Amounts::PORTABLE, &stop)
                .expect("compile"),
        );
    }
    let source = &profiles[0];
    let open = source
        .open(
            Source {
                codec: source.codec(),
                digest: Sha256::digest(ROWS),
                bytes: ROWS,
            },
            &stop,
        )
        .expect("open");
    let data = open.project_json(true).expect("climate");
    let input = write(source, data.rows(), true, &stop).expect("physical");
    let context = profiles
        .iter()
        .flat_map(Profile::closure)
        .map(|d| list([&d.pin.id, &d.pin.revision, &hex::encode(&d.pin.digest)]))
        .collect::<Vec<_>>();
    let mapping = if arrow_first {
        "arrow-parquet-1"
    } else {
        "parquet-arrow-1"
    };
    cmd["source"] = text(hex::encode(&input));
    cmd["methods"] = list(["intrinsic"]);
    cmd["roots"] = Value::Array(vec![context[2].clone(), context[5].clone()]);
    let mut req = json_value(CONTRACT);
    req["context"] = Value::Array(context);
    req["mapping"] = text(mapping);
    req["methods"] = cmd["methods"].clone();
    req["input"] = text(digest(&input));
    req["recover"] = text("isotrip-profile-1");
    req["forward"] = list(["isotrip-profile-1"]);
    cmd["contract"] = text(hex::encode(&written(&req)));
    cmd
}

#[test]
fn both_carriers_reopen_the_complete_semantic_view_and_invert_without_input() {
    for direction in [true, false] {
        let cmd = physical(direction);
        let result = run(&cmd, "committed");
        assert_eq!(document(&result["rows"]), json_value(ROWS));
        let mut check = replay(&cmd, &result, "verify");
        run(&check, "verified");
        let recovered = run(&replay(&cmd, &result, "recover"), "recovered");
        assert_eq!(cmd["source"], recovered["source"]);
        let mut rdf = bytes(&result["rdf"]);
        rdf.push(b' ');
        check["rdf"] = text(hex::encode(&rdf));
        assert_eq!(run(&check, "error")["error"]["code"], "E_EVIDENCE");
    }
}

#[test]
fn source_free_recovery_requires_the_same_authorized_physical_pins() {
    use isotrip_format::{Alias, Directions, definition};
    let registry = isotrip_columnar::registry()
        .join(isotrip_rdf::registry())
        .and_then(|r| r.join(isotrip_tree::registry()))
        .and_then(|r| r.join(super::registry()))
        .expect("disjoint operations");
    let mut spec =
        definition(&Alias::lookup("parquet").expect("installed carrier")).expect("shipped storage");
    spec.id = "urn:example:single-row-group".into();
    let isotrip_format::Storage::Rows(binding) = &mut spec.storage else {
        panic!("rows definition");
    };
    binding.group_rows = Some(1);
    let plans = Directions::compile(&registry, spec).expect("reopenable");
    let pin = plans.reader().pin();
    let exchange = isotrip_rdf::internal(isotrip_format::DatasetUse::Exchange).alias();
    let mut grammar = definition(exchange).expect("installed intermediary");
    grammar.id = "urn:example:intermediary".into();
    let dataset = Directions::compile(&registry, grammar).expect("registered grammar");
    let reader = dataset.reader();
    let mut cmd = physical(false);
    let delivery = run(&cmd, "committed");
    let run_with = |request: &Value| {
        json_value(&execute(
            &written(request),
            &Receiver {
                documents: DocumentLimits::portable(),
                tables: &isotrip_columnar::Operations,
                registry: &registry,
                limits: Amounts::PORTABLE,
                storage: &[
                    (
                        Alias::lookup("parquet").expect("installed carrier"),
                        plans.reader().clone(),
                    ),
                    (exchange.clone(), reader.clone()),
                ],
            },
            &Cancellation::default(),
        ))
    };
    let old = replay(&cmd, &delivery, "recover");
    assert_eq!(run_with(&old)["error"]["code"], "E_BIND");
    let mut contract = document(&cmd["contract"]);
    let mut context = contract["context"].as_array().expect("pins").clone();
    context.push(list([&pin.id, &pin.revision, &hex::encode(&pin.digest)]));
    contract["context"] = Value::Array(context.clone());
    cmd["contract"] = text(hex::encode(&written(&contract)));
    assert_eq!(run_with(&cmd)["error"]["code"], "E_BIND");
    let pin = reader.pin();
    context.push(list([&pin.id, &pin.revision, &hex::encode(&pin.digest)]));
    contract["context"] = Value::Array(context);
    cmd["contract"] = text(hex::encode(&written(&contract)));
    let changed = run_with(&cmd);
    assert_eq!(changed["status"], "committed", "{changed}");
    let recovered = replay(&cmd, &changed, "recover");
    assert_eq!(run_with(&recovered)["status"], "recovered");
    assert_eq!(run(&recovered, "error")["error"]["code"], "E_BIND");
}

#[test]
fn source_control_and_root_pins_are_separately_bound() {
    let mut positional = command();
    let request = json_value(CONTRACT);
    let tuple = [
        "language",
        "stage",
        "mapping",
        "input",
        "context",
        "scope",
        "forward",
        "recover",
        "methods",
        "allowLoss",
        "control",
        "exclusions",
    ]
    .map(|name| request[name].clone());
    positional["contract"] = text(hex::encode(&written(&Value::Array(tuple.into()))));
    assert_eq!(run(&positional, "error")["error"]["code"], "E_SCHEMA");
    let mut cmd = physical(false);
    let mut context = document(&cmd["contract"])["context"].clone();
    context.as_array_mut().expect("context").swap(0, 1);
    update(&mut cmd, "context", &context);
    assert_eq!(run(&cmd, "error")["error"]["code"], "E_BIND");
    let mut cmd = command();
    cmd["roots"][0][2] = text(digest(b"substitute"));
    assert_eq!(run(&cmd, "error")["error"]["code"], "E_BIND");
    let mut cmd = command();
    cmd["source"] = text(hex::encode(b"[]"));
    assert_eq!(run(&cmd, "error")["error"]["code"], "E_BIND");
    let mut cmd = command();
    cmd["methods"] = Value::Array(Vec::new());
    run(&cmd, "refused");
}

#[test]
fn an_open_value_keeps_integers_and_refuses_a_number_past_binary64() {
    let stop = Cancellation::default();
    let name = isotrip_format::ProtocolSpec::exchange().documents.command;
    let alias = Alias::lookup(&name).expect("command registration");
    let owner = isotrip_tree::events::installed(&alias.pin.id).expect("installed");
    let read = |text: &str| document::read(&owner, text.as_bytes(), &stop);
    for (written, kept) in [
        ("18446744073709551615", "18446744073709551615"),
        ("-9223372036854775809", "-9223372036854775809"),
        ("1E2", "100.0"),
        ("0.1000000000000000000000000055", "0.1"),
        ("1e-400", "0.0"),
    ] {
        let value = read(&format!(r#"{{"n":[{written}]}}"#)).expect(written);
        assert_eq!(json::write_compact(&value), format!(r#"{{"n":[{kept}]}}"#));
    }
    assert!(read("[1e400]").is_err());
}

/// A cancelled compilation of bindings is refused before it reads a
/// declaration, also when the command declares none.
#[test]
fn a_cancelled_compilation_of_bindings_is_refused_without_a_declaration() {
    let none = || Value::Array(Vec::new());
    let stop = Cancellation::default();
    assert!(
        bindings_in(
            none(),
            none(),
            &isotrip_format::Registry::default(),
            Amounts::PORTABLE,
            &stop
        )
        .is_ok_and(|profiles| profiles.is_empty())
    );
    stop.cancel();
    let Err(refused) = bindings_in(
        none(),
        none(),
        &isotrip_format::Registry::default(),
        Amounts::PORTABLE,
        &stop,
    ) else {
        panic!("a cancelled compilation returns no profiles");
    };
    assert_eq!(refused.code, "E_CANCEL");
}

/// INVARIANT: the logical rows of an exchange state each tree as the reader of
/// logical rows expects it, so the evidence opens under the same profile.
#[test]
fn logical_rows_state_a_tree_that_the_profile_reads() {
    use crate::logical::{Rows, Written};
    use isotrip_profile::{Pin, Profile, Source};
    let declaration = br#"{"language":"isotrip-profile-1","revision":"1","id":"urn:test:trees",
        "imports":[],"base":"https://example.org/trees/","codec":"arrow-ipc-1","key":"k",
        "fields":[["k",["text"],"urn:k","Semantic"],["b",["boolean"],"urn:b","Semantic"],
          ["n",["nullable",["integer"]],"urn:n","Semantic"],
          ["c",["choice",["l",["boolean"]],["r",["nullable",["text"]]]],"urn:c","Semantic"],
          ["r",["record",["a","?",["text"]],["s","!",["sequence",["rational"]]]],"urn:r","Semantic"]]}"#;
    let pin = Pin {
        id: "urn:test:trees".into(),
        revision: "1".into(),
        digest: Sha256::digest(declaration),
    };
    let store = Store::from([(pin.clone(), declaration.to_vec())]);
    let (stop, limits) = (Cancellation::default(), isotrip_format::Amounts::PORTABLE);
    let profile =
        Profile::compile(&pin, &store, &BINDINGS, None, limits, &stop).expect("typed profile");
    let text = concat!(
        r#"[["a",true,"-7",["l",false],[[],[["1/2"]]]],"#,
        r#"["b",false,null,["r",null],[["true"],[[]]]]]"#
    );
    let open = |bytes: &[u8]| {
        let source = Source::from_bytes(profile.codec(), bytes);
        let input = profile.open(source, &stop).expect("source");
        input.project_json(false).expect("logical rows")
    };
    let view = open(text.as_bytes());
    let rows: Rows<'_> = view
        .rows()
        .iter()
        .map(|row| {
            let cells = view.fields().iter().zip(row);
            cells
                .map(|(field, cell)| Written::of(field, cell, &stop).expect("admitted cell"))
                .collect()
        })
        .collect();
    let registry = isotrip_columnar::registry()
        .join(isotrip_rdf::registry())
        .and_then(|r| r.join(isotrip_tree::registry()))
        .and_then(|r| r.join(super::registry()))
        .expect("disjoint operations");
    let receiver = Receiver {
        documents: DocumentLimits::portable(),
        tables: &isotrip_columnar::Operations,
        registry: &registry,
        limits,
        storage: &[],
    };
    let records = receiver.records().expect("document definitions");
    let bytes = records.rows.encode(&rows, &stop).expect("rows document");
    assert_eq!(json_value(&bytes), json_value(text.as_bytes()));
    assert_eq!(open(&bytes).rows(), view.rows());
    let again: Rows<'_> = records.rows.decode(&bytes, &stop).expect("rows document");
    assert_eq!(records.rows.encode(&again, &stop).expect("rows"), bytes);
}
