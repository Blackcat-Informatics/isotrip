// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Supplied artifacts cross the same command boundary as the file and foreign hosts.
use crate::{Cancellation, execute, format::*, table};
use purrdf_lex::json::{self, Object, Value};
use thin_rust_hex as hex;
use thin_rust_sha2::Sha256;

type Check = Result<(), Box<dyn std::error::Error>>;

/// The rows storage of a definition that holds the rows model.
fn rows(spec: &mut FormatSpec) -> &mut isotrip_format::StorageBinding {
    let isotrip_format::Storage::Rows(binding) = &mut spec.storage else {
        panic!("a definition of the rows model");
    };
    binding
}

const DATA: &[u8] = include_bytes!("../tests/list-v2.parquet");

fn run(request: &Value) -> Value {
    let bytes = execute(
        json::write_compact(request).as_bytes(),
        &Cancellation::default(),
    );
    json::read_slice(&bytes, json::Limits::DEFAULT).expect("a complete command reply")
}

fn command(action: &str, pin: &Pin, store: &Store) -> Value {
    let mut files = Object::new();
    for (key, data) in store {
        files.insert(
            hex::encode(&canonical(key).expect("pin")),
            hex::encode(data),
        );
    }
    Object::new()
        .with("op", "format")
        .with("action", action)
        .with("root", hex::encode(&canonical(pin).expect("root")))
        .with("store", files)
        .into()
}

fn add(spec: &FormatSpec, store: &mut Store) -> Pin {
    let (key, data) = artifact(&spec.id, &spec.revision, spec).expect("format");
    store.insert(key.clone(), data);
    key
}

fn bind(
    from: &FormatSpec,
    to: &FormatSpec,
    fields: &[(&str, &str)],
    loss: Loss,
    inverse: Inverse,
) -> (Pin, Store) {
    let mut store = Store::new();
    let mapping = MappingSpec {
        language: 1,
        id: "urn:example:transfer".into(),
        revision: "1".into(),
        source: add(from, &mut store),
        target: add(to, &mut store),
        fields: fields
            .iter()
            .map(|&(source, target)| FieldBinding {
                source: source.into(),
                target: target.into(),
            })
            .collect(),
        loss,
        inverse,
    };
    let (root, data) = artifact(&mapping.id, &mapping.revision, &mapping).expect("mapping");
    store.insert(root.clone(), data);
    (root, store)
}

fn source(request: &mut Value, data: &[u8]) {
    request["source"] = Object::new().with("primary", hex::encode(data)).into();
}

#[test]
fn admission_is_selected_by_offline_bytes_and_host_capabilities() {
    let mut spec =
        definition(&Alias::lookup("parquet").expect("installed carrier")).expect("shipped");
    spec.id = "urn:example:supplied".into();
    let mut store = Store::new();
    let wide = add(&spec, &mut store);
    let mut request = command("describe", &wide, &store);
    source(&mut request, DATA);
    let reply = run(&request);
    assert_eq!(reply["status"], "described", "{reply}");
    request["without"] = Value::array(["LevelsV2"]);
    assert_eq!(run(&request)["error"]["code"], "E_CAPABILITY");
    spec.revision = "2".into();
    rows(&mut spec).read.retain(|op| *op != Algorithm::LevelsV2);
    let narrow = add(&spec, &mut store);
    let mut request = command("describe", &narrow, &store);
    source(&mut request, DATA);
    let reply = run(&request);
    assert_eq!(reply["error"]["code"], "E_EXCLUDED", "{reply}");
    assert_eq!(reply["error"]["record"], "urn:example:supplied");
    let mut required =
        definition(&Alias::lookup("parquet").expect("installed carrier")).expect("shipped");
    rows(&mut required).nullable = false;
    let key = add(&required, &mut store);
    let mut request = command("describe", &key, &store);
    source(&mut request, DATA);
    assert_eq!(run(&request)["error"]["code"], "E_EXCLUDED");
    store.insert(narrow.clone(), store[&wide].clone());
    let mut request = command("describe", &narrow, &store);
    source(&mut request, DATA);
    assert_eq!(run(&request)["error"]["code"], "E_BIND");
}

#[test]
fn native_directions_preserve_nulls_lists_and_order_without_semantic_authority() -> Check {
    let mut p = definition(&Alias::lookup("parquet")?).ok_or("missing definition")?;
    let mut a = definition(&Alias::lookup("arrow")?).ok_or("missing definition")?;
    rows(&mut p).group_rows = Some(2);
    rows(&mut a).group_rows = Some(1);
    let stop = Cancellation::default();
    let host = table::registry();
    let mut data = DATA.to_vec();
    let (schema, rows) = table::describe(
        &host.compile(p.clone(), Direction::Read)?,
        DATA,
        Amounts::PORTABLE,
        &stop,
    )?;
    for (input, output) in [(&p, &a), (&a, &p)] {
        let (pin, store) = bind(input, output, &[], Loss::Refuse, Inverse::Intrinsic);
        let plan = host.resolve(&pin, &store, Amounts::PORTABLE, &stop)?;
        let delivery = table::convert(&plan, &data, &stop)?;
        let digest = Sha256::digest(&delivery.report);
        assert!(delivery.witness.is_none());
        table::verify(&plan, &data, &delivery, &digest, &stop)?;
        let (fields, actual) = table::recover(&plan, &delivery, &digest, &stop)?;
        assert_eq!(fields, schema);
        assert_eq!(actual, rows);
        data = delivery.primary;
    }
    Ok(())
}

fn dialect(delimiter: u8, quote: u8) -> Dialect {
    Dialect {
        delimiter,
        quote,
        crlf: false,
        utc_seconds: false,
        null: None,
        decimal: isotrip_format::DecimalSpelling::Fixed,
        allow_plus: false,
    }
}

fn station_records() -> (FormatSpec, FormatSpec) {
    let mut from = records("urn:example:source".into(), dialect(b'|', b'\''));
    from.columns = vec![
        Column {
            name: "key".into(),
            kind: Kind::Text,
            nullable: true,
        },
        Column {
            name: "unit".into(),
            kind: Kind::Text,
            nullable: false,
        },
        Column {
            name: "amount".into(),
            kind: Kind::Scaled {
                scale: 2,
                low: -1000,
                high: 1000,
            },
            nullable: false,
        },
    ];
    let mut to = records("urn:example:target".into(), dialect(b';', b'~'));
    let layout = rows(&mut to);
    layout.read = vec![Algorithm::Prefix, Algorithm::Suffix, Algorithm::Delimited];
    layout.write.clone_from(&layout.read);
    layout.literals = vec![b"#station\n".to_vec(), b"#end\n".to_vec()];
    (from, to)
}

#[test]
fn mapping_charges_distinct_columns_and_every_reference() -> Check {
    let (from, mut to) = station_records();
    to.columns.clone_from(&from.columns);
    let stop = Cancellation::default();
    let registry = table::registry();
    for (target, count) in [(&from, 3), (&to, 6)] {
        let (root, store) = bind(&from, target, &[], Loss::Refuse, Inverse::Intrinsic);
        let mut limits = Amounts::PORTABLE;
        limits.set(Quantity::Edges, 2);
        limits.set(Quantity::Fields, count);
        let plan = registry.resolve(&root, &store, limits, &stop)?;
        let (_, _, left) = plan.mapping();
        assert_eq!((left[Quantity::Fields], left[Quantity::Edges]), (0, 0));
        limits.set(Quantity::Fields, count - 1);
        assert_eq!(
            registry
                .resolve(&root, &store, limits, &stop)
                .expect_err("aggregate fields"),
            Code::Limit
        );
    }
    Ok(())
}

#[test]
fn structural_commit_admits_verification_and_recovery_at_the_same_byte_limit() {
    let (from, to) = station_records();
    let data = b"station|K|0.01\n";
    let (root, store) = bind(
        &from,
        &to,
        &[("amount", "value")],
        Loss::Witness,
        Inverse::Ordinal,
    );
    let mut request = command("convert", &root, &store);
    source(&mut request, data);
    let result = run(&request);
    assert_eq!(result["status"], "committed", "{result}");
    let total = data.len()
        + [
            &result["product"]["primary"],
            &result["report"],
            &result["witness"],
        ]
        .into_iter()
        .map(|v| v.as_str().expect("hex extent").len() / 2)
        .sum::<usize>();
    for key in ["Input", "Decoded"] {
        request["limits"] = Object::new().with(key, (total - 1).to_string()).into();
        assert_eq!(run(&request)["error"]["code"], "E_LIMIT");
        request["limits"] = Object::new().with(key, total.to_string()).into();
        let delivery = run(&request);
        assert_eq!(delivery["status"], "committed", "{delivery}");
        let mut proof = command("recover", &root, &store);
        proof["limits"] = request["limits"].clone();
        for key in ["product", "witness", "commitment", "report"] {
            proof[key] = delivery[key].clone();
        }
        assert_eq!(run(&proof)["status"], "recovered");
        proof["action"] = "verify".into();
        source(&mut proof, data);
        assert_eq!(run(&proof)["status"], "verified");
    }
}

#[test]
fn supplied_structure_selects_fields_and_recovers_only_omissions_by_ordinal() -> Check {
    let (from, to) = station_records();
    let data = b"'a;~\nsecond'|K|-0.05\n|m|0.01\n''|s|1.00\n";
    let fields = [("amount", "value"), ("key", "label")];
    let (root, store) = bind(&from, &to, &fields, Loss::Witness, Inverse::Ordinal);
    let mut request = command("convert", &root, &store);
    source(&mut request, data);
    let result = run(&request);
    assert_eq!(result["status"], "committed", "{result}");
    let expected = hex::encode(b"#station\n-0.05;~a;~~\nsecond~\n0.01;\n1.00;~~\n#end\n");
    assert_eq!(result["product"]["primary"], expected.as_str());
    let mut proof = command("recover", &root, &store);
    for key in ["product", "witness", "commitment", "report"] {
        proof[key] = result[key].clone();
    }
    let reply = run(&proof);
    assert_eq!(reply["status"], "recovered", "{reply}");
    let actual: Table = unpack(
        &hex::decode_canonical(reply["rows"].as_str().ok_or("rows")?)?,
        4096,
    )?;
    assert_eq!(
        actual[0],
        vec![
            Cell::Text("a;~\nsecond".into()),
            Cell::Text("K".into()),
            Cell::Scaled(-5)
        ]
    );
    assert_eq!(actual[1][0], Cell::Null);
    assert_eq!(actual[2][0], Cell::Text(String::new()));
    let mut forged = proof.clone();
    let mut report: Evidence = unpack(
        &hex::decode_canonical(result["report"].as_str().ok_or("report")?)?,
        4096,
    )?;
    let mut entries: Vec<Residual> = unpack(
        &hex::decode_canonical(result["witness"].as_str().ok_or("witness")?)?,
        4096,
    )?;
    entries[0].cells[0] = Cell::Text("other".into());
    let wrong = canonical(&entries)?;
    report.witness = Some(Sha256::digest(&wrong));
    let changed = canonical(&report)?;
    forged["report"] = hex::encode(&changed).into();
    forged["commitment"] = hex::encode(&Sha256::digest(&changed)).into();
    forged["witness"] = hex::encode(&wrong).into();
    assert_eq!(run(&forged)["error"]["code"], "E_EVIDENCE");

    let (other, files) = bind(
        &from,
        &to,
        &[("unit", "label")],
        Loss::Witness,
        Inverse::Ordinal,
    );
    let mut other = command("convert", &other, &files);
    source(&mut other, data);
    assert_eq!(
        run(&other)["product"]["primary"],
        hex::encode(b"#station\nK\nm\ns\n#end\n").as_str()
    );
    proof["action"] = "verify".into();
    source(&mut proof, data);
    assert_eq!(run(&proof)["status"], "verified");
    proof["product"]["primary"] = "ff".into();
    assert_eq!(run(&proof)["error"]["code"], "E_EVIDENCE");
    let (bad, files) = bind(&from, &to, &fields, Loss::Witness, Inverse::Intrinsic);
    assert_eq!(
        run(&command("plan", &bad, &files))["error"]["code"],
        "E_CONFLICT"
    );
    let (strict, files) = bind(&from, &to, &fields, Loss::Refuse, Inverse::Intrinsic);
    let mut request = command("convert", &strict, &files);
    source(&mut request, data);
    assert_eq!(run(&request)["error"]["code"], "E_CONSTRAINT");
    Ok(())
}

#[test]
fn receiver_choices_apply_to_discovery_and_transcode() -> Check {
    let mut pages = definition(&Alias::lookup("parquet")?).ok_or("missing definition")?;
    let full = rows(&mut pages).read.clone();
    rows(&mut pages)
        .read
        .retain(|op| *op != Algorithm::LevelsV2);
    let mut store = Store::new();
    let narrow = add(&pages, &mut store);
    let definition = command("describe", &narrow, &store);
    let authority = Object::new()
        .with(
            "storage",
            Object::new().with("parquet", definition["root"].clone()),
        )
        .with("store", definition["store"].clone());
    let mut request = Value::from(
        Object::new()
            .with("op", "transcode")
            .with("from", "parquet")
            .with("to", "arrow")
            .with("source", hex::encode(DATA)),
    );
    assert_eq!(run(&request)["status"], "converted");
    request["authority"] = Object::new()
        .with("limits", Object::new().with("Input", "0"))
        .into();
    assert_eq!(run(&request)["error"]["code"], "E_LIMIT");
    request["authority"] = authority.into();
    assert_eq!(run(&request)["error"]["code"], "E_EXCLUDED");

    let mut mismatched = request.clone();
    mismatched["authority"]["storage"] = Object::new()
        .with("arrow", definition["root"].clone())
        .into();
    assert_eq!(run(&mismatched)["error"]["code"], "E_BIND");

    rows(&mut pages).read = full;
    rows(&mut pages).write.clear();
    let mut store = Store::new();
    let read = add(&pages, &mut store);
    let selected = command("describe", &read, &store);
    request["authority"]["storage"]["parquet"] = selected["root"].clone();
    request["authority"]["store"] = selected["store"].clone();
    let converted = run(&request);
    assert_eq!(converted["status"], "converted", "{converted}");
    request["source"] = converted["primary"].clone();
    request["from"] = "arrow".into();
    request["to"] = "parquet".into();
    assert_eq!(run(&request)["error"]["code"], "E_CAPABILITY");
    let without = Value::from(Object::new().with("without", Value::array(["Delimited", "Arrays"])));
    let discovery = run(&Object::new()
        .with("op", "discover")
        .with("authority", without)
        .into());
    // The file that is left converts to text and has no table to be written from.
    let [only] = discovery["columnar"]
        .as_array()
        .ok_or("directions")?
        .as_slice()
    else {
        return Err("one direction".into());
    };
    assert_eq!(
        (&only["format"], &only["direction"]),
        (&"parquet".into(), &"read".into())
    );
    assert!(
        discovery["profile"]["directions"]
            .as_object()
            .ok_or("profile")?
            .is_empty()
    );

    Ok(())
}

#[test]
fn explicit_unit_endpoints_cannot_shadow_another_interpretation() -> Check {
    let mut spec = definition(&Alias::lookup("itp")?).ok_or("unit definition")?;
    for (name, code) in [
        ("itp-a", "E_SCHEMA"),
        ("nq", "E_CONFLICT"),
        ("gzip", "E_CONFLICT"),
        ("csv-rect", "E_CONFLICT"),
        ("asset-02", "E_CONFLICT"),
    ] {
        let Storage::Unit(binding) = &mut spec.storage else {
            return Err("unit registration".into());
        };
        binding.endpoints.chain = name.into();
        if name == "gzip" {
            let file = isotrip_wire::UnitFile::compile(
                &crate::host::operations(),
                Alias::lookup("itp")?,
                spec.clone().into(),
            )?;
            let stop = Cancellation::default();
            let priors = crate::PriorStore::new();
            let mut context = crate::Context::portable(&stop, &priors, &[], &[]);
            context.unit_file = &file;
            assert!(context.discover().is_err());
        }
        let mut store = Store::new();
        let pin = add(&spec, &mut store);
        let selected = command("describe", &pin, &store);
        let authority = Object::new()
            .with(
                "storage",
                Object::new().with("itp", selected["root"].clone()),
            )
            .with("store", selected["store"].clone());
        let request = Object::new()
            .with("op", "discover")
            .with("authority", authority);
        assert_eq!(run(&request.into())["error"]["code"], code, "{name}");
    }
    Ok(())
}

#[test]
fn the_semantic_command_requires_its_declared_record_scanner() -> Check {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profiles/climate");
    let catalog = json::read_slice(
        &std::fs::read(root.join("catalog.json"))?,
        json::Limits::DEFAULT,
    )?;
    let mut declarations = Vec::new();
    for entry in catalog.as_array().ok_or("catalog")? {
        let bytes = std::fs::read(root.join(entry[0].as_str().ok_or("file")?))?;
        declarations.push(Value::Array(vec![
            entry[1].clone(),
            hex::encode(&bytes).into(),
        ]));
    }
    let file = include_bytes!("../../../examples/ledgers/climate.request.json");
    let contract = json::read_slice(file, json::Limits::DEFAULT)?;
    let mut cmd = Value::from(
        Object::new()
            .with("op", "profile")
            .with("action", "convert")
            .with("roots", Value::Array(vec![contract["context"][2].clone()]))
            .with("methods", Value::array(["residual", "archival"]))
            .with("contract", hex::encode(file))
            .with(
                "source",
                hex::encode(&std::fs::read(root.join("rows.json"))?),
            )
            .with("store", declarations),
    );
    let result = run(&cmd);
    assert_eq!(result["status"], "committed", "{result}");
    assert_eq!(
        result["primary"],
        hex::encode(include_bytes!("../../../examples/ledgers/climate.csv")).as_str()
    );
    cmd["authority"] = Object::new()
        .with("without", Value::array(["Delimited"]))
        .into();
    assert_eq!(run(&cmd)["error"]["code"], "E_CAPABILITY");
    Ok(())
}

#[test]
fn declared_part_names_and_receiver_ceilings_are_enforced() -> Check {
    let mut pages = definition(&Alias::lookup("parquet")?).ok_or("missing definition")?;
    pages.parts[0].name = "measurements".into();
    let mut store = Store::new();
    let root = add(&pages, &mut store);
    let mut cmd = command("describe", &root, &store);
    source(&mut cmd, DATA);
    assert_eq!(run(&cmd)["error"]["code"], "E_BIND");
    cmd["source"] = Object::new().with("measurements", hex::encode(DATA)).into();
    assert_eq!(run(&cmd)["status"], "described");
    for quantity in ["Input", "Product", "Rows", "Scratch", "Depth", "Work"] {
        cmd["limits"] = Object::new().with(quantity, "0").into();
        assert_eq!(run(&cmd)["error"]["code"], "E_LIMIT", "{quantity}");
    }
    Ok(())
}

#[test]
fn planning_checks_portable_cost_and_known_output_names_before_reading() -> Check {
    let pages = definition(&Alias::lookup("parquet")?).ok_or("shipped reader")?;
    let mut later = definition(&Alias::lookup("arrow")?).ok_or("shipped stream")?;
    later.edition = "independent-layout".into();
    let (root, files) = bind(&pages, &later, &[], Loss::Refuse, Inverse::Intrinsic);
    let mut new_edition = command("plan", &root, &files);
    assert_eq!(run(&new_edition)["status"], "planned");
    new_edition["without"] = Value::array(["TextList"]);
    assert_eq!(run(&new_edition)["error"]["code"], "E_CAPABILITY");
    let mut to = records("urn:example:text".into(), dialect(b';', b'~'));
    let (pin, store) = bind(
        &pages,
        &to,
        &[("region", "label")],
        Loss::Witness,
        Inverse::Ordinal,
    );
    let mut cmd = command("plan", &pin, &store);
    assert_eq!(run(&cmd)["status"], "planned");
    for quantity in ["Depth", "Text", "Values", "Scratch", "Digits"] {
        cmd["limits"] = Object::new().with(quantity, "0").into();
        assert_eq!(run(&cmd)["error"]["code"], "E_LIMIT", "{quantity}");
    }
    to.columns.push(Column {
        name: "other".into(),
        kind: Kind::Text,
        nullable: true,
    });
    let (pin, store) = bind(
        &pages,
        &to,
        &[("region", "label")],
        Loss::Witness,
        Inverse::Ordinal,
    );
    assert_eq!(
        run(&command("plan", &pin, &store))["error"]["code"],
        "E_CONFLICT"
    );
    Ok(())
}

fn check_read_only_selection(root: &Pin, store: &Store, reader: &Pin) -> Result<(), Code> {
    let supplied = command("describe", root, store);
    let read_pin = hex::encode(&canonical(reader)?);
    let authority = Object::new()
        .with("catalog", supplied["root"].clone())
        .with("store", supplied["store"].clone())
        .with("limits", Object::new().with("Pins", "2").with("Edges", "2"))
        .with("storage", Object::new().with("measurements", read_pin));
    let mut cmd = Value::from(
        Object::new()
            .with("op", "transcode")
            .with("from", "samples")
            .with("to", "arrow")
            .with("source", hex::encode(DATA))
            .with("authority", authority),
    );
    let converted = run(&cmd);
    assert_eq!(converted["status"], "converted", "{converted}");
    cmd["from"] = "arrow".into();
    cmd["to"] = "samples".into();
    cmd["source"] = converted["primary"].clone();
    assert_eq!(run(&cmd)["error"]["code"], "E_CAPABILITY");
    Ok(())
}

#[test]
fn a_local_read_only_carrier_uses_the_hosts_account() -> Result<(), crate::convert::Error> {
    let stop = std::sync::Arc::new(Cancellation::default());
    let mut store = Store::new();
    let mut spec = definition(&Alias::lookup("parquet")?).ok_or("missing carrier")?;
    spec.id = "urn:example:read-only".into();
    rows(&mut spec).write.clear();
    let mut publication = Catalog {
        language: 1,
        carriers: vec![Registration {
            time: isotrip_format::TimeDisplay::Rfc3339,
            name: "measurements".into(),
            alternate: Some("samples".into()),
            media: "application/x-measurements".into(),
            token: "measurements-v2".into(),
            pin: add(&spec, &mut store),
        }],
        imports: vec![],
    };
    publication.carriers.push(Registration {
        time: isotrip_format::TimeDisplay::Rfc3339,
        name: "observed".into(),
        alternate: None,
        media: "application/x-observed".into(),
        token: "observed-v2".into(),
        pin: publication.carriers[0].pin.clone(),
    });
    let (root, data) = artifact("urn:example:catalog", "1", &publication)?;
    store.insert(root.clone(), data);
    let mut account = Amounts::PORTABLE;
    account.set(Quantity::Pins, 2);
    for (quantity, limit) in [(Quantity::Path, 0), (Quantity::Edges, 1)] {
        let mut limited = account;
        limited.set(quantity, limit);
        assert_eq!(
            Library::open(&root, &store, &mut limited, &stop).expect_err("catalog limit"),
            Code::Limit
        );
    }
    account.set(Quantity::Edges, 2);
    check_read_only_selection(&root, &store, &publication.carriers[0].pin)?;
    let mut registry = table::registry();
    registry.extend(Library::open(&root, &store, &mut account, &stop)?)?;
    let host = crate::physical(registry, account)?;
    let engine = crate::convert::Engine::new(&stop).with_physical(host);
    let source = engine.endpoint("samples")?;
    assert_eq!(source.format.name(), "measurements");
    let directions = engine
        .routes()
        .into_iter()
        .filter(|r| r.format == source.format)
        .map(|r| r.direction)
        .collect::<Vec<_>>();
    assert_eq!(directions, [Direction::Read]);
    let product = crate::transcode_with(engine, "samples", "arrow", DATA, &[])?;
    let (fields, rows) = table::describe(
        table::shipped(&Alias::lookup("arrow")?, Direction::Read)?,
        &product.primary,
        Amounts::PORTABLE,
        &stop,
    )?;
    assert_eq!(rows.len(), 3);
    assert_eq!(
        fields
            .iter()
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>(),
        ["region", "comment"]
    );
    assert!(
        crate::engine(&stop, Amounts::PORTABLE)
            .endpoint("samples")
            .is_err()
    );

    Ok(())
}

#[test]
fn installed_engines_and_transcode_honor_the_receivers_row_limit()
-> Result<(), crate::convert::Error> {
    let stop = std::sync::Arc::new(Cancellation::default());
    let mut small = Amounts::PORTABLE;
    small.set(Quantity::Rows, 1);
    for engine in [
        crate::engine(&stop, small),
        crate::shared_engine(&stop, small),
    ] {
        let refused = engine
            .read(engine.endpoint("parquet")?.format, DATA)
            .expect_err("three rows");
        assert_eq!(
            refused
                .downcast_ref::<table::Error>()
                .map(table::Error::code),
            Some(Code::Limit)
        );
    }
    let refused =
        crate::transcode("parquet", "arrow", DATA, &[], small, &stop).expect_err("three rows");
    assert_eq!(
        refused
            .downcast_ref::<table::Error>()
            .map(table::Error::code),
        Some(Code::Limit)
    );
    Ok(())
}

/// A definition supplied for the compression layer decides whether further
/// members are read, and its refusal carries its identity. The shipped
/// definition reads the same input.
#[test]
fn a_supplied_layer_definition_that_excludes_further_members_refuses_by_identity() -> Check {
    let packed = run(&transcode("bytes", "bytes.gz", b"member"));
    let member = hex::decode(packed["primary"].as_str().ok_or("primary")?)?;
    let mut request = transcode("bytes.gz", "bytes", &[member.clone(), member].concat());
    let reply = run(&request);
    assert_eq!(reply["primary"], hex::encode(b"membermember"), "{reply}");

    let mut spec = definition(&Alias::lookup("gzip")?).ok_or("missing definition")?;
    spec.id = "urn:example:single-member".into();
    let isotrip_format::Storage::Octets(binding) = &mut spec.storage else {
        return Err("a definition of opaque octets".into());
    };
    binding.exclusions.insert(Feature::FurtherMember);
    let mut store = Store::new();
    let single = add(&spec, &mut store);
    let supplied = command("describe", &single, &store);
    request["authority"] = Object::new()
        .with(
            "storage",
            Object::new().with("gzip", supplied["root"].clone()),
        )
        .with("store", supplied["store"].clone())
        .into();
    let reply = run(&request);
    assert_eq!(reply["error"]["code"], "E_EXCLUDED", "{reply}");
    assert_eq!(reply["error"]["record"], "urn:example:single-member");
    Ok(())
}

/// The lines profile fixes where a line ends. A supplied definition of lines
/// with another framing does not qualify for it, so the archive finds no
/// operation of lines. The same definition with the framing of the profile
/// reads the archive.
#[test]
fn a_supplied_definition_of_lines_with_another_framing_serves_no_profile_source() -> Check {
    let archive = include_bytes!("../tests/unterminated-line.itp");
    let supplied = |separator: Option<u8>| -> Result<Value, Box<dyn std::error::Error>> {
        let mut spec = definition(&Alias::lookup("lines")?).ok_or("missing definition")?;
        spec.id = "urn:example:other-lines".into();
        let isotrip_format::Storage::Lines(binding) = &mut spec.storage else {
            return Err("a definition of lines".into());
        };
        if let Some(separator) = separator {
            binding.framing.separator = separator;
        }
        let mut store = Store::new();
        let pin = add(&spec, &mut store);
        let described = command("describe", &pin, &store);
        let mut request: Value = Object::new()
            .with("op", "transcode")
            .with("from", "itp")
            .with("to", "nq")
            .with("source", hex::encode(archive))
            .into();
        request["authority"] = Object::new()
            .with(
                "storage",
                Object::new().with("lines", described["root"].clone()),
            )
            .with("store", described["store"].clone())
            .into();
        Ok(run(&request))
    };
    let reply = supplied(None)?;
    assert_eq!(reply["status"], "converted", "{reply}");
    let reply = supplied(Some(b'\r'))?;
    assert_eq!(reply["error"]["code"], "E_CAPABILITY", "{reply}");
    Ok(())
}

/// The registrations decide which names are octets and layers: without them
/// both spellings are unknown, and two definitions that take the whole extent
/// leave no one name for the octets.
#[test]
fn octets_need_one_registered_definition_of_the_whole_extent() -> Check {
    let stop = Cancellation::default();
    let bare = crate::convert::Engine::new(&stop);
    for (name, refusal) in [
        ("csv.gz", "unknown encoding gz"),
        ("csv.gzip", "unknown encoding gzip"),
        ("bytes", "unknown format bytes"),
    ] {
        let error = bare.endpoint(name).expect_err("no registration");
        assert_eq!(error.to_string(), refusal);
    }

    let mut spec = definition(&Alias::lookup("bytes")?).ok_or("missing definition")?;
    spec.id = "urn:example:second-whole-extent".into();
    let mut read_only = spec.clone();
    let isotrip_format::Storage::Octets(binding) = &mut read_only.storage else {
        return Err("a definition of opaque octets".into());
    };
    binding.write.clear();
    for spec in [spec, read_only] {
        let mut store = Store::new();
        let root = octets_catalog(&[("opaque", &spec)], &mut store)?;
        let mut account = Amounts::PORTABLE;
        let mut registry = table::registry().join(isotrip_octets::registry())?;
        registry.extend(Library::open(&root, &store, &mut account, &stop)?)?;
        let engine = crate::convert::Engine::new(&stop)
            .with_physical(crate::physical(registry, Amounts::PORTABLE)?);
        for name in ["bytes", "opaque", "csv.gz"] {
            let error = engine.endpoint(name).expect_err("two candidates");
            assert_eq!(
                error.downcast_ref::<isotrip_format::Code>(),
                Some(&isotrip_format::Code::Conflict),
                "{name}: {error}"
            );
        }
    }
    Ok(())
}

fn transcode(from: &str, to: &str, data: &[u8]) -> Value {
    Object::new()
        .with("op", "transcode")
        .with("from", from)
        .with("to", to)
        .with("source", hex::encode(data))
        .into()
}

/// The root of a catalog that registers each definition under its name.
fn octets_catalog(entries: &[(&str, &FormatSpec)], store: &mut Store) -> Result<Pin, Code> {
    let carriers = entries
        .iter()
        .map(|(name, spec)| Registration {
            time: isotrip_format::TimeDisplay::Rfc3339,
            name: (*name).into(),
            alternate: None,
            media: format!("application/x-{name}"),
            token: format!("{name}-v1"),
            pin: add(spec, store),
        })
        .collect();
    let publication = Catalog {
        language: 1,
        carriers,
        imports: vec![],
    };
    let (root, data) = artifact("urn:example:catalog", "1", &publication)?;
    store.insert(root.clone(), data);
    Ok(root)
}

#[test]
fn image_operations_require_the_selected_layout_and_source_terms() -> Check {
    use isotrip_tree::image::Binding;
    use isotrip_value::layout::{Epoch, InstanceId};
    let stop = Cancellation::default();
    let data = include_bytes!("../../../examples/definitions/reading.cbor");
    let mut source: FormatSpec = unpack(data, data.len())?;
    let data = include_bytes!("../../../examples/definitions/reading-wide.cbor");
    let target: FormatSpec = unpack(data, data.len())?;
    let mut store = Store::new();
    let catalog = |spec: &FormatSpec, store: &mut Store| {
        octets_catalog(&[("reading", spec), ("wide", &target)], store)
    };
    let root = catalog(&source, &mut store)?;
    let library = Library::open(&root, &store, &mut Amounts::PORTABLE.clone(), &stop)?;
    let registry = crate::host::operations();
    let bind = |name| -> Result<Binding, Code> {
        let (alias, spec) = library
            .carriers()
            .find(|(a, _)| a.recognizes(name))
            .ok_or(Code::Bind)?;
        Binding::compile(
            &registry,
            alias.clone(),
            std::sync::Arc::clone(spec),
            Amounts::PORTABLE,
        )
    };
    let (reading, wide) = (bind("reading")?, bind("wide")?);
    let epoch = Epoch {
        instance: InstanceId([0; 16]),
        sequence: 0,
    };
    let bytes = [0xd8, 0xff, 0, 0, 0x55, 0xf8];
    let mut image = reading.open(bytes, epoch, &stop)?;
    let field = reading.field("temperature")?;
    for result in [
        wide.write(&mut image, field, 0, None),
        wide.read(&image, field, 0).map(drop),
        wide.present(&image, &stop),
        wide.relayout(&image, &reading, &stop).map(drop),
    ] {
        assert_eq!(result.expect_err("foreign image").code(), Code::Type);
    }
    assert_eq!(image.as_bytes(), bytes);

    // Moving a read-only source needs no source writer. Its presence map
    // must still have no term of its own.
    for (field, expected) in [(1, "image"), (2, "error")] {
        let Storage::Image(declaration) = &mut source.storage else {
            return Err("missing image definition".into());
        };
        declaration.write.clear();
        declaration.terms[0].field = field;
        let root = catalog(&source, &mut store)?;
        let supplied = command("describe", &root, &store);
        let request = Object::new()
            .with("op", "image")
            .with("carrier", "reading")
            .with("source", hex::encode(&bytes))
            .with("to", "wide")
            .with(
                "authority",
                Object::new()
                    .with("catalog", supplied["root"].clone())
                    .with("store", supplied["store"].clone()),
            );
        let reply = run(&request.into());
        assert_eq!(reply["status"], expected, "{reply}");
        if expected == "error" {
            assert_eq!(reply["error"]["code"], "E_SCHEMA", "{reply}");
        }
    }
    Ok(())
}

#[test]
fn discovery_requires_the_assets_of_an_indirect_table_route() -> Check {
    let mut spec = definition(&Alias::lookup("itp")?).ok_or("unit definition")?;
    let indirect = include_bytes!("../../../examples/definitions/table-unit-indirect.pin");
    let table: Pin = unpack(indirect, indirect.len())?;
    let data = include_bytes!("../../../examples/definitions/table-unit-indirect.cbor");
    let discover = |spec: &FormatSpec, direct: bool| {
        let mut store = Store::from([(table.clone(), data.to_vec())]);
        let pin = add(spec, &mut store);
        let supplied = command("describe", &pin, &store);
        let mut authority = Object::new()
            .with(
                "storage",
                Object::new().with("itp", supplied["root"].clone()),
            )
            .with("store", supplied["store"].clone());
        if !direct {
            authority = authority.with("table", hex::encode(indirect));
        }
        run(&Object::new()
            .with("op", "discover")
            .with("authority", authority)
            .into())
    };
    let Storage::Unit(unit) = &mut spec.storage else {
        return Err("unit storage".into());
    };
    let opaque = unit
        .assets
        .iter_mut()
        .find(|rule| rule.content == AssetContent::Opaque)
        .ok_or("source")?;
    opaque.media = Some(vec![Alias::lookup("parquet")?.media.clone()]);
    let reply = discover(&spec, false);
    let listed = reply["columnar"].as_array().ok_or("table directions")?;
    assert_eq!(listed.len(), 2, "{reply}");
    for route in listed {
        assert_eq!(route["direction"] == "read", route["format"] == "parquet");
    }
    let Storage::Unit(unit) = &mut spec.storage else {
        return Err("unit storage".into());
    };
    unit.assets
        .retain(|rule| rule.content != AssetContent::Rows);
    assert_eq!(
        discover(&spec, false)["columnar"]
            .as_array()
            .ok_or("indirect directions")?
            .as_slice(),
        [] as [Value; 0]
    );
    assert_eq!(
        discover(&spec, true)["columnar"]
            .as_array()
            .ok_or("direct directions")?
            .len(),
        4
    );
    Ok(())
}

/// Text beside a typed file is no spelling of its rows where a registration of
/// this receiver has its media type, whatever the model of that registration.
#[test]
fn the_registrations_of_a_command_name_the_text_beside_a_typed_file()
-> Result<(), crate::convert::Error> {
    use crate::convert::{Format, Preset, Unit, portable_limits};
    use isotrip_model::Asset;
    let stop = Cancellation::default();
    let asset = |media: &str, source: &[u8]| Asset {
        profile: 0,
        media: media.into(),
        source: source.to_vec(),
    };
    let assets = vec![
        asset(&Alias::lookup("parquet")?.media, DATA),
        asset("application/x-reading", b"a b"),
    ];
    let empty = purrdf_core::RdfDatasetBuilder::new().freeze()?;
    let unit = Unit::attach(empty, assets, portable_limits().2.unit, &stop)?;
    let engine = crate::engine(&stop, Amounts::PORTABLE);
    let archive = engine.export(&unit, &Format::unit().into(), Preset::Useful)?;
    let mut request = transcode("itp", "csv", &archive.primary);
    assert_eq!(run(&request)["error"]["code"], "E_EXCLUDED");

    let data = include_bytes!("../../../examples/definitions/reading.cbor");
    let spec: FormatSpec = unpack(data, data.len())?;
    let mut store = Store::new();
    let root = octets_catalog(&[("reading", &spec)], &mut store)?;
    let supplied = command("describe", &root, &store);
    request["authority"] = Object::new()
        .with("catalog", supplied["root"].clone())
        .with("store", supplied["store"].clone())
        .into();
    let reply = run(&request);
    assert_eq!(reply["status"], "converted", "{reply}");
    Ok(())
}

#[test]
fn supplied_dataset_targets_require_a_qualified_grammar_and_a_distinct_name() -> Check {
    let mut spec = definition(&Alias::lookup("trig")?).ok_or("dataset definition")?;
    let convert = |name: &str, spec: &FormatSpec| -> Result<Value, Code> {
        let mut store = Store::new();
        let root = octets_catalog(&[(name, spec)], &mut store)?;
        let supplied = command("describe", &root, &store);
        let authority = Object::new()
            .with("catalog", supplied["root"].clone())
            .with("store", supplied["store"].clone());
        let mut request = transcode("nt", name, b"<urn:s> <urn:p> <urn:o> .");
        request["authority"] = authority.into();
        Ok(run(&request))
    };
    let success = convert("graph-doc", &spec)?;
    assert_eq!(success["status"], "converted", "{success}");
    assert_eq!(convert("itp-a", &spec)?["status"], "error");
    let Storage::Dataset(rules) = &mut spec.storage else {
        return Err("dataset definition".into());
    };
    rules.relative = false;
    assert_eq!(convert("graph-doc", &spec)?["error"]["code"], "E_BIND");
    let mut line = definition(&Alias::lookup("nt")?).ok_or("line definition")?;
    let Storage::Dataset(rules) = &mut line.storage else {
        return Err("line grammar".into());
    };
    rules.parser_memory = Some(1);
    assert_eq!(convert("graph-doc", &line)?["error"]["code"], "E_BIND");
    Ok(())
}

#[test]
fn a_custom_matrix_name_cannot_claim_the_fixed_asset_registration()
-> Result<(), crate::convert::Error> {
    use crate::convert::{Engine, Physical};
    let stop = Cancellation::default();
    let mut store = Store::new();
    let spec = definition(isotrip_matrix::installed().alias()).ok_or("matrix definition")?;
    let root = octets_catalog(&[("other", &spec)], &mut store)?;
    let mut limits = Amounts::PORTABLE;
    let library = Library::open(&root, &store, &mut limits, &stop)?;
    let (alias, spec) = library.carriers().next().ok_or("registration")?;
    let binding =
        isotrip_matrix::Binding::compile(&isotrip_matrix::registry(), alias.clone(), spec, limits)?;
    let engine = Engine::new(&stop).with_physical(Physical::new(limits).matrices(vec![binding]));
    let source = engine.endpoint("other")?;
    let error = engine
        .read(source.format, b"a,b\r\n")
        .expect_err("other media");
    assert_eq!(error.downcast_ref::<Code>(), Some(&Code::Bind));
    Ok(())
}

#[test]
fn a_table_companion_cannot_supply_the_bytes_of_another_grammar()
-> Result<(), crate::convert::Error> {
    use crate::convert::{Engine, Format, Preset};
    let stop = Cancellation::default();
    let fixed = isotrip_matrix::installed();
    let mut spec = definition(fixed.alias()).ok_or("matrix definition")?;
    let Storage::Matrix(controls) = &mut spec.storage else {
        return Err("matrix controls".into());
    };
    controls.delimiter = b';';
    spec.id = "urn:example:semicolon".into();
    let mut store = Store::new();
    let carrier = Registration {
        name: "semicolon".into(),
        pin: add(&spec, &mut store),
        ..(**fixed.alias()).clone()
    };
    let catalog = Catalog {
        language: 1,
        carriers: vec![carrier],
        imports: vec![],
    };
    let (pin, bytes) = artifact("urn:example:catalog", "1", &catalog)?;
    store.insert(pin.clone(), bytes);
    let mut limits = Amounts::PORTABLE;
    let library = Library::open(&pin, &store, &mut limits, &stop)?;
    let (alias, spec) = library.carriers().next().ok_or("matrix registration")?;
    let writer =
        isotrip_matrix::Binding::compile(&isotrip_matrix::registry(), alias.clone(), spec, limits)?;
    let local = crate::host::Local::installed(limits);
    let mut table = local.registry.table()?;
    table.writer = Some(alias.clone());
    let physical = local
        .physical()?
        .matrices(vec![fixed.clone(), writer])
        .tables(Ok(table));
    let engine = Engine::new(&stop).with_physical(physical);
    let unit = engine.read(engine.endpoint("parquet")?.format, DATA)?;
    let target = Format::Matrix(alias.clone()).into();
    let product = engine.export(&unit, &target, Preset::Useful)?;
    assert!(product.primary.starts_with(b"region;comment\r\n"));
    Ok(())
}

#[test]
fn a_typed_companion_keeps_its_spelling_across_record_writer_changes()
-> Result<(), crate::convert::Error> {
    use crate::convert::{Engine, Preset};
    let stop = Cancellation::default();
    let alias = isotrip_matrix::installed().alias();
    let mut spec = definition(alias).ok_or("matrix definition")?;
    let Storage::Matrix(controls) = &mut spec.storage else {
        return Err("matrix controls".into());
    };
    controls.quote_empty = false;
    let mut local = crate::host::Local::installed(Amounts::PORTABLE);
    let plan = local.registry.compile(spec, Direction::Read)?;
    local.storage.push((alias.clone(), plan));
    let engine = Engine::new(&stop).with_physical(local.physical()?);
    let source = engine.endpoint("parquet")?;
    let unit = engine.read(source.format.clone(), DATA)?;
    let records = engine.export(&unit, &engine.endpoint("csv")?, Preset::Useful)?;
    assert_eq!(
        records.primary,
        b"region,comment\r\nAB,\"a, b\"\r\n,\r\n,\"y, \"\r\n"
    );
    let receiver = crate::engine(&stop, Amounts::PORTABLE);
    assert_eq!(
        receiver.export(&unit, &source, Preset::Strict)?.primary,
        DATA
    );
    Ok(())
}

#[test]
fn a_mapping_and_a_logical_binding_need_definitions_of_rows() -> Check {
    let stop = Cancellation::default();
    let host = table::registry().join(isotrip_octets::registry())?;
    let members = definition(&Alias::lookup("gzip")?).ok_or("missing definition")?;
    let pages = definition(&Alias::lookup("parquet")?).ok_or("missing definition")?;
    let batches = definition(&Alias::lookup("arrow")?).ok_or("missing definition")?;
    host.compile(members.clone(), Direction::Read)?;
    for (from, to) in [(&members, &members), (&pages, &members), (&members, &pages)] {
        let (root, store) = bind(from, to, &[], Loss::Refuse, Inverse::Intrinsic);
        assert_eq!(
            host.resolve(&root, &store, Amounts::PORTABLE, &stop)
                .expect_err("an endpoint without rows"),
            Code::Capability
        );
    }
    let (root, store) = bind(&pages, &batches, &[], Loss::Refuse, Inverse::Intrinsic);
    host.resolve(&root, &store, Amounts::PORTABLE, &stop)?;

    assert!(host.carriers().any(|(alias, _)| alias.name == "gzip"));
    let bound = host.bindings();
    assert!(bound.iter().any(|binding| binding.codec.name == "parquet"));
    assert!(bound.iter().all(|binding| {
        definition(&binding.codec).is_some_and(|spec| spec.storage.rows().is_some())
    }));
    Ok(())
}

#[test]
fn a_supplied_import_relates_definitions_of_rows_alone() -> Check {
    let stop = Cancellation::default();
    let members = definition(&Alias::lookup("gzip")?).ok_or("missing definition")?;
    let pages = definition(&Alias::lookup("parquet")?).ok_or("missing definition")?;
    let install = |import: Import, mut store: Store| -> Result<(), Code> {
        let publication = Catalog {
            language: 1,
            carriers: vec![],
            imports: vec![import],
        };
        let (root, data) = artifact("urn:example:catalog", "1", &publication).expect("catalog");
        store.insert(root.clone(), data);
        let mut account = Amounts::PORTABLE;
        let mut registry = table::registry().join(isotrip_octets::registry())?;
        registry.extend(Library::open(&root, &store, &mut account, &stop)?)
    };
    for (from, expected) in [("gzip", Err(Code::Capability)), ("parquet", Ok(()))] {
        let transfer = Import {
            name: "example-transfer".into(),
            roots: vec![from.into(), "arrow".into()],
            methods: vec![Method::Intrinsic],
            projection: None,
        };
        assert_eq!(install(transfer, Store::new()), expected, "{from}");
    }
    for (target, expected) in [(&members, Err(Code::Capability)), (&pages, Ok(()))] {
        let mut store = Store::new();
        let projection = Import {
            name: "example-projection".into(),
            roots: vec!["parquet".into()],
            methods: vec![Method::Residual],
            projection: Some(ProjectionSpec {
                target: add(target, &mut store),
                fields: vec![Selected {
                    column: Column {
                        name: "start".into(),
                        nullable: false,
                        kind: Kind::Utc,
                    },
                    predicate: "https://example.org/start".into(),
                }],
                property: "https://example.org/property".into(),
                unit: "https://example.org/unit".into(),
                residual: "https://example.org/residual".into(),
                archive: "https://example.org/archive".into(),
            }),
        };
        assert_eq!(install(projection, store), expected, "{}", target.id);
    }
    Ok(())
}

#[test]
fn a_definition_of_lines_without_a_reader_is_no_second_candidate() -> Check {
    let archive = include_bytes!("../tests/unterminated-line.itp");
    let added = |reads: bool| -> Result<Value, Box<dyn std::error::Error>> {
        let mut spec = definition(&Alias::lookup("lines")?).ok_or("missing definition")?;
        spec.id = "urn:example:second-lines".into();
        let isotrip_format::Storage::Lines(binding) = &mut spec.storage else {
            return Err("a definition of lines".into());
        };
        if !reads {
            binding.read.clear();
        }
        let mut store = Store::new();
        let publication = Catalog {
            language: 1,
            carriers: vec![Registration {
                time: isotrip_format::TimeDisplay::Rfc3339,
                name: "second".into(),
                alternate: None,
                media: "text/x-second".into(),
                token: "second-v1".into(),
                pin: add(&spec, &mut store),
            }],
            imports: vec![],
        };
        let (root, data) = artifact("urn:example:catalog", "1", &publication)?;
        store.insert(root.clone(), data);
        let supplied = command("describe", &root, &store);
        let authority = Object::new()
            .with("catalog", supplied["root"].clone())
            .with("store", supplied["store"].clone());
        Ok(run(&Value::from(
            Object::new()
                .with("op", "transcode")
                .with("from", "itp")
                .with("to", "nq")
                .with("source", hex::encode(archive))
                .with("authority", authority),
        )))
    };
    let reply = added(false)?;
    assert_eq!(reply["status"], "converted", "{reply}");
    let reply = added(true)?;
    assert_eq!(reply["error"]["code"], "E_CONFLICT", "{reply}");
    Ok(())
}

/// A supplied definition of `bytes` that withdraws its writer still names the
/// octets. A layer over other content reads, and the write of the octets
/// themselves finds no plan.
#[test]
fn a_whole_extent_without_a_writer_still_names_the_octets() -> Check {
    let triples = b"<urn:example:s> <urn:example:p> <urn:example:o> .\n";
    let packed = run(&transcode("nt", "nt.gz", triples));
    let member = hex::decode(
        packed["primary"]
            .as_str()
            .ok_or_else(|| packed.to_string())?,
    )?;

    let mut spec = definition(&Alias::lookup("bytes")?).ok_or("missing definition")?;
    spec.id = "urn:example:read-only-octets".into();
    let isotrip_format::Storage::Octets(binding) = &mut spec.storage else {
        return Err("a definition of opaque octets".into());
    };
    binding.write.clear();
    let mut store = Store::new();
    let pin = add(&spec, &mut store);
    let supplied = command("describe", &pin, &store);
    let authority: Value = Object::new()
        .with(
            "storage",
            Object::new().with("bytes", supplied["root"].clone()),
        )
        .with("store", supplied["store"].clone())
        .into();
    let mut read = transcode("nt.gz", "nt", &member);
    read["authority"] = authority.clone();
    let reply = run(&read);
    assert_eq!(reply["status"], "converted", "{reply}");
    let mut layer = transcode("nt", "nt.gz", triples);
    layer["authority"] = authority.clone();
    assert_eq!(run(&layer)["primary"], packed["primary"]);
    let mut write = transcode("bytes.gz", "bytes", &member);
    write["authority"] = authority;
    let reply = run(&write);
    assert_eq!(reply["error"]["code"], "E_CAPABILITY", "{reply}");
    Ok(())
}

/// A supplied catalog may give a definition of the build a second name. The
/// two registrations are one definition, so the lines profile and the octets
/// keep their one candidate.
#[test]
fn a_second_name_for_one_definition_is_no_second_candidate() -> Result<(), crate::convert::Error> {
    let shipped = |name: &str| -> Result<FormatSpec, crate::convert::Error> {
        Ok(definition(&Alias::lookup(name)?).ok_or("missing definition")?)
    };
    let (lines, bytes) = (shipped("lines")?, shipped("bytes")?);
    let mut store = Store::new();
    let tree = shipped("json")?;
    let root = octets_catalog(
        &[("second", &lines), ("opaque", &bytes), ("objects", &tree)],
        &mut store,
    )?;
    let supplied = command("describe", &root, &store);
    let authority: Value = Object::new()
        .with("catalog", supplied["root"].clone())
        .with("store", supplied["store"].clone())
        .into();
    let convert = |from: &str, to: &str, data: &[u8]| {
        let mut request = transcode(from, to, data);
        request["authority"] = authority.clone();
        run(&request)
    };
    let projected = convert("csv", "objects", b"key\r\nvalue\r\n");
    assert_eq!(projected["status"], "converted", "{projected}");
    assert_eq!(projected["primary"], hex::encode(br#"[{"key":"value"}]"#));
    let archive = include_bytes!("../tests/unterminated-line.itp");
    let reply = convert("itp", "nq", archive);
    assert_eq!(reply["status"], "converted", "{reply}");
    let packed = convert("bytes", "bytes.gz", b"member");
    let member = hex::decode(
        packed["primary"]
            .as_str()
            .ok_or_else(|| packed.to_string())?,
    )?;
    let reply = convert("bytes.gz", "bytes", &member);
    assert_eq!(reply["primary"], hex::encode(b"member"), "{reply}");
    // The second name is direct: no layer stands between it and the octets.
    let reply = convert("opaque", "opaque", b"member");
    let steps = reply["ledger"]["steps"].as_array().ok_or("steps")?;
    assert_eq!(steps.len(), 1, "{reply}");

    // An archive made across names carries the source registration's media.
    let stop = Cancellation::default();
    let mut account = Amounts::PORTABLE;
    let mut registry = isotrip_octets::registry().join(isotrip_wire::registry())?;
    registry.extend(Library::open(&root, &store, &mut account, &stop)?)?;
    let engine = crate::convert::Engine::new(&stop)
        .with_physical(crate::physical(registry, Amounts::PORTABLE)?);
    let source = engine.endpoint("opaque")?;
    let target = engine.endpoint("bytes.gz")?;
    let product = engine.convert(&source, b"member", &target, crate::convert::Preset::Archive)?;
    let original = engine.recover(&product, &target)?;
    assert_eq!(original.assets()[0].media, "application/x-opaque");
    assert_eq!(original.assets()[0].source, b"member");
    Ok(())
}

/// The first unit file of a receiver carries each witness, and the RDF report
/// states its registered name.
#[test]
fn a_witness_takes_the_name_of_its_registration() -> Result<(), crate::convert::Error> {
    let mut spec = definition(&Alias::lookup("itp")?).ok_or("missing definition")?;
    spec.id = "urn:example:bundle".into();
    let mut store = Store::new();
    let root = octets_catalog(&[("bundle", &spec)], &mut store)?;
    let stop = Cancellation::default();
    let mut registry = isotrip_wire::registry();
    registry.extend(Library::open(
        &root,
        &store,
        &mut Amounts::PORTABLE.clone(),
        &stop,
    )?)?;
    let (alias, spec) = registry
        .carriers()
        .find(|(alias, _)| alias.name == "bundle")
        .ok_or("no registration")?;
    let file = isotrip_wire::UnitFile::compile(&registry, alias.clone(), spec.clone())?;
    let host = crate::convert::Physical::new(Amounts::PORTABLE)
        .datasets(isotrip_rdf::installed().to_vec())
        .matrices(vec![isotrip_matrix::installed().clone()])
        .units(vec![file]);
    let engine = crate::convert::Engine::new(&stop).with_physical(host);
    let bundle = engine.endpoint("bundle")?;
    let text = engine.endpoint("trig")?;
    let source = engine
        .convert(
            &text,
            b"<urn:a> <urn:b> <urn:c> .\n",
            &bundle,
            crate::convert::Preset::Useful,
        )?
        .primary;
    let product = engine.convert(&bundle, &source, &text, crate::convert::Preset::Archive)?;
    let trig = product.ledger.trig()?;
    assert!(trig.contains("\"bundle\""), "{trig}");
    assert!(!trig.contains("\"itp\""), "{trig}");
    let report = product.ledger.json()?;
    let recovered = engine.recover_delivered(&crate::convert::Delivered {
        source: &bundle,
        target: &text,
        preset: crate::convert::Preset::Archive,
        primary: &product.primary,
        witness: product.witness.as_deref().ok_or("a witness")?,
        report: report.as_bytes(),
    })?;
    assert_eq!(recovered.media, alias.media);

    // The product holds the pin of its witness, so a receiver that has another
    // definition under the same name does not recover it.
    let named = Alias::lookup("itp")?;
    let same = isotrip_wire::UnitFile::compile(&registry, named, spec.clone())?;
    let engine = crate::convert::Engine::new(&stop).with_physical(
        crate::convert::Physical::new(Amounts::PORTABLE)
            .matrices(vec![isotrip_matrix::installed().clone()])
            .units(vec![same]),
    );
    let other = crate::convert::Engine::new(&stop);
    let rows = other.endpoint("csv")?;
    let table = engine.convert(&rows, b"a\nb\n", &rows, crate::convert::Preset::Archive)?;
    engine.recover(&table, &rows)?;
    let refused = other
        .recover(&table, &rows)
        .expect_err("another definition");
    assert!(
        refused.to_string().contains("evidence mismatch"),
        "{refused}"
    );
    Ok(())
}

/// The archive of octets holds the media type of a registration. The order in
/// which a supplied catalog lists two names of one definition selects neither.
#[test]
fn the_order_of_a_catalog_does_not_name_the_octets() -> Check {
    let bytes = definition(&Alias::lookup("bytes")?).ok_or("missing definition")?;
    // Another definition takes the place of the installed one, so the two
    // supplied names alone take the whole extent.
    let mut other = bytes.clone();
    other.id = "urn:example:whole-extent-twice".into();
    let isotrip_format::Storage::Octets(binding) = &mut other.storage else {
        return Err("a definition of opaque octets".into());
    };
    binding.read.push(isotrip_format::Algorithm::WholeExtent);
    binding.write.clear();
    let member = include_bytes!("../tests/two-members.gz");
    let mut outcomes = Vec::new();
    for names in [["first", "second"], ["second", "first"]] {
        let mut store = Store::new();
        let entries = names.map(|name| (name, &bytes));
        let root = octets_catalog(&entries, &mut store)?;
        let replaced = add(&other, &mut store);
        let supplied = command("describe", &root, &store);
        let mut replies = Vec::new();
        for (from, to, data) in [
            ("first", "first+archive", b"member".as_slice()),
            ("second", "second+archive", b"member"),
            ("gzip", "gzip+archive", member),
        ] {
            let mut request = transcode(from, to, data);
            request["authority"] = Object::new()
                .with("catalog", supplied["root"].clone())
                .with(
                    "storage",
                    Object::new().with("bytes", hex::encode(&canonical(&replaced)?)),
                )
                .with("store", supplied["store"].clone())
                .into();
            let reply = run(&request);
            assert_eq!(reply["status"], "converted", "{from}: {reply}");
            if from == "gzip" {
                assert_eq!(reply["ledger"]["steps"][0]["to"], "first", "{reply}");
            }
            replies.push(
                reply["witness"]
                    .as_str()
                    .ok_or("missing witness")?
                    .to_owned(),
            );
        }
        outcomes.push(replies);
    }
    assert_eq!(outcomes[0], outcomes[1]);
    Ok(())
}

fn tree_request(bytes: &[u8], changes: Vec<Value>) -> Value {
    Value::from(
        Object::new()
            .with("op", "edit")
            .with("carrier", "json")
            .with("source", hex::encode(bytes))
            .with("changes", Value::Array(changes)),
    )
}

#[test]
fn edits_select_the_original_tree_and_commit_only_a_reopened_product() {
    let change = |text: &str| json::read(text).expect("change");
    let replace = change(
        r#"{"change":"set","at":{"path":[{"key":"a/b"},{"index":"0"}]},"value":{"text":"x\"y"}}"#,
    );
    let insert =
        change(r#"{"change":"insert","at":{"path":[]},"name":"n","value":{"float":"-1.20e2"}}"#);
    let source = br#" { "a\/b": ["old",null] } "#;
    let edit = tree_request(source, vec![replace.clone(), insert.clone()]);
    let result = run(&edit);
    assert_eq!(
        result["primary"],
        hex::encode(br#" { "a\/b": ["x\"y",null] ,"n":-1.20e2} "#),
        "{result}"
    );
    assert_eq!(result["status"], "edited");
    assert_eq!(
        run(&tree_request(source, vec![]))["primary"],
        hex::encode(source)
    );
    let set = change(r#"{"change":"set","at":{"path":[{"key":"a"}]},"value":{"integer":"3"}}"#);
    for (request, code) in [
        (tree_request(b"{", vec![]), "E_TYPE"),
        (
            tree_request(source, vec![replace.clone(), replace]),
            "E_SELECTION",
        ),
        (
            tree_request(source, vec![insert.clone(), insert.clone()]),
            "E_SELECTION",
        ),
        (tree_request(br#"{"n":null}"#, vec![insert]), "E_SELECTION"),
        (
            tree_request(br#"{"a":1,"\u0061":2}"#, vec![set.clone()]),
            "E_SELECTION",
        ),
        (tree_request(b"[]", vec![set.clone()]), "E_SELECTION"),
        (tree_request(br#"{"a":[]}"#, vec![set]), "E_CAPABILITY"),
    ] {
        let reply = run(&request);
        assert_eq!(reply["error"]["code"], code, "{request} gave {reply}");
        assert!(reply.get("primary").is_none());
    }
    check_edit_authority(edit);
}

fn check_edit_authority(mut edit: Value) {
    let change = |text: &str| json::read(text).expect("authority");
    for (quantity, limit) in [
        ("Input", "1"),
        ("Product", "1"),
        ("Depth", "1"),
        ("Scratch", "1"),
        ("Values", "4"),
        ("Work", "5"),
    ] {
        edit["authority"] = Object::new()
            .with("limits", Object::new().with(quantity, limit))
            .into();
        let reply = run(&edit);
        assert_eq!(reply["error"]["code"], "E_LIMIT", "{quantity} gave {reply}");
    }
    edit["authority"] = Object::new()
        .with("without", Value::array(["ReplaceScalar"]))
        .into();
    assert_eq!(run(&edit)["error"]["code"], "E_CAPABILITY");
    edit["authority"] = change(r#"{"storage":{"json":"00"},"store":{}}"#);
    assert_eq!(run(&edit)["error"]["code"], "E_BIND");
    edit["authority"] = change(r#"{"unknown":true}"#);
    assert_eq!(run(&edit)["error"]["code"], "E_ROUTE");
    edit["authority"] = Object::new().into();
    edit["carrier"] = "missing".into();
    assert_eq!(run(&edit)["error"]["code"], "E_BIND");
}

#[test]
fn editing_refuses_unavailable_actions_and_invalid_content() {
    let change = |text: &str| json::read(text).expect("change");
    for (request, code) in [
        (
            tree_request(
                b"1",
                vec![change(r#"{"change":"remove","at":{"path":[]}}"#)],
            ),
            "E_CAPABILITY",
        ),
        (
            tree_request(
                b"1",
                vec![change(
                    r#"{"change":"set","at":{"path":[]},"value":{"integer":"01"}}"#,
                )],
            ),
            "E_TYPE",
        ),
        (
            tree_request(
                b"1",
                vec![change(
                    r#"{"change":"set","at":{"path":[]},"value":{"null":null}}"#,
                )],
            ),
            "E_CAPABILITY",
        ),
        (
            tree_request(
                b"1",
                vec![change(
                    r#"{"change":"set","at":{"path":[]},"value":{"other":1}}"#,
                )],
            ),
            "E_CAPABILITY",
        ),
    ] {
        let reply = run(&request);
        assert_eq!(reply["error"]["code"], code, "{request} gave {reply}");
        assert!(reply.get("primary").is_none());
    }
}

#[test]
fn ordered_documents_honor_local_limits_and_do_not_gate_unrelated_reads()
-> std::result::Result<(), crate::convert::Error> {
    use crate::convert::{Engine, Format, Physical, Preset};
    let stop = Cancellation::default();
    let mut limits = Amounts::PORTABLE;
    limits.set(Quantity::Input, 0);
    let engine = crate::engine(&stop, limits);
    assert!(engine.read(Format::tree(), b"1").is_err());
    limits.set(Quantity::Input, 1);
    limits.set(Quantity::Product, 0);
    let engine = crate::engine(&stop, limits);
    let source = engine.read(Format::tree(), b"1")?;
    assert!(
        engine
            .export(&source, &Format::tree().into(), Preset::Strict)
            .is_err()
    );
    let engine = Engine::new(&stop).with_physical(Physical::new(limits));
    assert!(engine.endpoint("nq").is_err());
    let engine = Engine::new(&stop)
        .with_physical(Physical::new(limits).datasets(isotrip_rdf::installed().to_vec()));
    engine.read(engine.endpoint("nq")?.format, b"")?;
    assert!(engine.endpoint("json").is_err());
    let mut spec = definition(isotrip_format::tree_definition().0).ok_or("tree definition")?;
    let isotrip_format::Storage::Tree(ref mut controls) = spec.storage else {
        return Err("expected tree storage".into());
    };
    controls.write.clear();
    let mut store = Store::new();
    let supplied = command("describe", &add(&spec, &mut store), &store);
    let discovery = run(&Object::new()
        .with("op", "discover")
        .with(
            "authority",
            Object::new()
                .with(
                    "storage",
                    Object::new().with("json", supplied["root"].clone()),
                )
                .with("store", supplied["store"].clone()),
        )
        .into());
    assert!(
        discovery["routes"]
            .as_array()
            .ok_or("routes")?
            .iter()
            .all(|route| route[1] != "json-matrix" && route[2] != "json-matrix")
    );
    let deep = format!("{}0{}", "[".repeat(33), "]".repeat(33));
    let mut request = transcode("json", "json", deep.as_bytes());
    assert_eq!(run(&request)["status"], "converted");
    request["authority"] = Object::new()
        .with("limits", Object::new().with("Depth", "32"))
        .into();
    assert_eq!(run(&request)["error"]["code"], "E_LIMIT");
    Ok(())
}
