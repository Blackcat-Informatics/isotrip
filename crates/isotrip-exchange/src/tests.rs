// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exercise exact command documents and independent climate evidence.

use super::*;
use isotrip_columnar::{BINDINGS, write};
use isotrip_profile::Store;
use std::path::Path;

const ROWS: &[u8] = include_bytes!("../../../profiles/climate/rows.json");
const CONTRACT: &[u8] = include_bytes!("../../../examples/ledgers/climate.request.json");
const PRIMARY: &[u8] = include_bytes!("../../../examples/ledgers/climate.csv");

fn json_value(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("JSON")
}

fn bytes(field: &Value) -> Vec<u8> {
    decode(field.as_str().expect("hex")).expect("bytes")
}

fn document(field: &Value) -> Value {
    json_value(&bytes(field))
}

fn command() -> Value {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profiles/climate");
    let catalog: Vec<(String, Value)> =
        serde_json::from_slice(include_bytes!("../../../profiles/climate/catalog.json"))
            .expect("catalog");
    let mut store = Vec::new();
    for (path, pin) in catalog {
        let data = std::fs::read(root.join(path)).expect("authorized declaration");
        store.push((pin, hex::encode(&data)));
    }
    let contract = json_value(CONTRACT);
    json!({"op":"profile","action":"convert","roots":[contract["context"][2]],
        "methods":["residual","archival"],"contract":hex::encode(CONTRACT),
        "source":hex::encode(ROWS),"store":store})
}

fn run(cmd: &Value, status: &str) -> Value {
    let reply = json_value(&execute(
        &encode(cmd).expect("request"),
        &Cancellation::default(),
    ));
    assert_eq!(reply["status"], status, "{reply}");
    reply
}

fn replay(cmd: &Value, delivery: &Value, action: &str) -> Value {
    let mut request = cmd.clone();
    request["action"] = json!(action);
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
    cmd["contract"] = json!(hex::encode(&encode(&contract).expect("contract")));
}

#[test]
fn climate_shape_forecast_and_instance_verification_match_the_published_ledgers() {
    let mut cmd = command();
    cmd["action"] = json!("plan");
    let plan = run(&cmd, "planned");
    let projected = include_bytes!("../../../examples/ledgers/climate.projected.json");
    assert_eq!(document(&plan["projection"]), json_value(projected));
    cmd["action"] = json!("convert");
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
    check["projection"] = json!(hex::encode(projected));
    check["realization"] = json!(hex::encode(ledger));
    check["witness"] = json!(hex::encode(witness));
    check["commitment"] = json!(digest(ledger));
    run(&check, "verified");
    let returned = run(&replay(&cmd, &result, "recover"), "recovered");
    assert_eq!(document(&returned["source"]), json_value(ROWS));
}

#[test]
fn archive_recovery_checks_primary_and_cannot_satisfy_method_in_primary() {
    let mut cmd = command();
    update(&mut cmd, "methods", &json!(["archival"]));
    let archive = run(&cmd, "committed");
    assert_eq!(bytes(&archive["witness"]), ROWS);
    let returned = run(&replay(&cmd, &archive, "recover"), "recovered");
    assert_eq!(bytes(&returned["source"]), ROWS);
    let mut altered = replay(&cmd, &archive, "verify");
    let wrong = b"2026-06-01T12:00:00Z,289.120\n2026-06-01T12:00:00Z,289.300\n";
    altered["primary"] = json!(hex::encode(wrong));
    change_report(&mut altered, "primary", &json!(digest(wrong)));
    assert_eq!(run(&altered, "error")["error"]["code"], "E_EVIDENCE");
    update(
        &mut cmd,
        "forward",
        &json!([
            "start",
            "temperature",
            "https://blackcatinformatics.ca/gmeow/observationMethod"
        ]),
    );
    cmd["action"] = json!("plan");
    let planned = run(&cmd, "refused");
    let forecast = document(&planned["projection"]);
    assert!(
        planned["method"].is_null()
            && forecast["method"].is_null()
            && forecast["witness"].is_null()
            && forecast["entries"][0][4].is_null()
    );
    cmd["action"] = json!("convert");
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
    let encoded = encode(&doc).expect("changed realization");
    cmd["realization"] = json!(hex::encode(&encoded));
    cmd["commitment"] = json!(digest(&encoded));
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
    let swapped = encode(&items).expect("swapped");
    check["witness"] = json!(hex::encode(&swapped));
    change_report(
        &mut check,
        "witness",
        &json!(["climate-context-1", digest(&swapped)]),
    );
    assert_eq!(run(&check, "error")["error"]["code"], "E_EVIDENCE");
    let mut forged = replay(&cmd, &result, "verify");
    change_report(&mut forged, "entries", &json!([]));
    assert_eq!(run(&forged, "error")["error"]["code"], "E_EVIDENCE");
    let mut recover = replay(&cmd, &result, "recover");
    recover["commitment"] = json!("00");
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
            Profile::compile(pin, &store, &BINDINGS, None, Amounts::default(), &stop)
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
        .map(|d| json!([d.pin.id, d.pin.revision, hex::encode(&d.pin.digest)]))
        .collect::<Vec<_>>();
    let mapping = if arrow_first {
        "arrow-parquet-1"
    } else {
        "parquet-arrow-1"
    };
    cmd["source"] = json!(hex::encode(&input));
    cmd["methods"] = json!(["intrinsic"]);
    cmd["roots"] = json!([context[2], context[5]]);
    let mut req = json_value(CONTRACT);
    req["context"] = json!(context);
    req["mapping"] = json!(mapping);
    req["methods"] = cmd["methods"].clone();
    req["input"] = json!(digest(&input));
    req["recover"] = json!("isotrip-profile-1");
    req["forward"] = json!(["isotrip-profile-1"]);
    cmd["contract"] = json!(hex::encode(&encode(&req).expect("contract")));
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
        check["rdf"] = json!(hex::encode(&rdf));
        assert_eq!(run(&check, "error")["error"]["code"], "E_EVIDENCE");
    }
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
    .map(|name| &request[name]);
    positional["contract"] = json!(hex::encode(&encode(&tuple).expect("closed tuple")));
    assert_eq!(run(&positional, "error")["error"]["code"], "E_SCHEMA");
    let mut cmd = physical(false);
    let mut context = document(&cmd["contract"])["context"].clone();
    context.as_array_mut().expect("context").swap(0, 1);
    update(&mut cmd, "context", &context);
    assert_eq!(run(&cmd, "error")["error"]["code"], "E_BIND");
    let mut cmd = command();
    cmd["roots"][0][2] = json!(digest(b"substitute"));
    assert_eq!(run(&cmd, "error")["error"]["code"], "E_BIND");
    let mut cmd = command();
    cmd["source"] = json!(hex::encode(b"[]"));
    assert_eq!(run(&cmd, "error")["error"]["code"], "E_BIND");
    let mut cmd = command();
    cmd["methods"] = json!([]);
    run(&cmd, "refused");
}
