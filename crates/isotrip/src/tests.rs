// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::*;
use crate::evidence::Document;
use std::error::Error;
use std::fs::read;

type Check = std::result::Result<(), Box<dyn Error>>;
const CSV: &[u8] = include_bytes!("../../../reference/isotrip-0.3/examples/input.csv");
const FILE: &[u8] = include_bytes!("../../../reference/isotrip-0.3/wire-00-02/query/annotated.itp");

fn kit(path: &str) -> std::io::Result<Vec<u8>> {
    read(format!("../../reference/isotrip-0.3/{path}"))
}

fn context<'a>(stop: &'a Cancellation, store: &'a PriorStore) -> Context<'a> {
    Context::portable(stop, store, &ORDER, &["csv-syntax"])
}

fn request(route: &str, from: &str, to: &str, scope: &str, equality: &str) -> Value {
    Object::new()
        .with("revision", "0.3")
        .with("id", "example")
        .with("route", route)
        .with("from", from)
        .with("to", to)
        .with("scope", scope)
        .with("requested", equality)
        .with("recover", equality)
        .with("methods", Value::array(["intrinsic"]))
        .with("allowLoss", Value::Array(Vec::new()))
        .with("input", Value::Null)
        .with("dependencies", Value::Array(Vec::new()))
        .with("pins", Object::new())
        .into()
}

fn tree(bytes: &[u8]) -> std::result::Result<Value, json::Error> {
    json::read_slice(bytes, json::Limits::DEFAULT)
}

fn committed(
    ctx: &Context<'_>,
    control: &[u8],
    source: &[u8],
) -> std::result::Result<Exchange, Box<dyn Error>> {
    let result = ctx.convert(control, source)?;
    assert!(result.primary.is_some(), "{:?}", result.plan.error);
    ctx.verify(control, source, result.artifacts())?;
    Ok(result)
}

#[test]
fn matrix_mapping_uses_its_endpoints_when_a_file_route_has_the_same_name() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let alias = isotrip_matrix::installed().alias();
    let mut spec = isotrip_format::definition(alias).ok_or("matrix definition")?;
    let isotrip_format::Storage::Matrix(controls) = &mut spec.storage else {
        return Err("matrix controls".into());
    };
    controls.mapping.forward = "itp-lift-1".into();
    let binding = isotrip_matrix::Binding::compile(
        &isotrip_matrix::registry(),
        alias.clone(),
        &spec.into(),
        isotrip_matrix::ceilings(),
    )?;
    let mut ctx = context(&stop, &store);
    ctx.file.unit.matrix = Some(&binding);
    let mut control = tree(&kit("examples/residual.request.json")?)?;
    control["route"] = "itp-lift-1".into();
    let control = json::write_compact(&control);
    let result = committed(&ctx, control.as_bytes(), CSV)?;
    assert_eq!(
        ctx.recover(
            control.as_bytes(),
            &result.report,
            result.primary.as_deref().ok_or("no primary")?,
            result.witness.as_deref()
        )?,
        CSV
    );
    Ok(())
}

#[test]
fn recovery_checks_the_text_definition_before_splitting_cells() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let alias = isotrip_matrix::installed().alias();
    let mut spec = isotrip_format::definition(alias).ok_or("matrix definition")?;
    let isotrip_format::Storage::Matrix(controls) = &mut spec.storage else {
        return Err("matrix controls".into());
    };
    controls.delimiter = b';';
    controls.quote_all = false;
    let binding = isotrip_matrix::Binding::compile(
        &isotrip_matrix::registry(),
        alias.clone(),
        &spec.into(),
        isotrip_matrix::ceilings(),
    )?;
    let mut ctx = context(&stop, &store);
    ctx.file.unit.matrix = Some(&binding);
    let control = json::write_compact(&request(
        "matrix-csv-1",
        "json-matrix",
        "csv-rect",
        "document",
        "view",
    ));
    let source = br#"[["a","b"]]"#;
    let result = committed(&ctx, control.as_bytes(), source)?;
    let primary = result.primary.as_deref().ok_or("no primary")?;
    assert_eq!(primary, b"a;b\r\n");
    assert_eq!(
        ctx.recover(control.as_bytes(), &result.report, primary, None)?,
        source
    );
    // The installed grammar would accept the same bytes as a single cell.
    assert_eq!(
        context(&stop, &store)
            .recover(control.as_bytes(), &result.report, primary, None)
            .expect_err("a different delimiter")
            .code,
        "E_EVIDENCE"
    );
    Ok(())
}

#[test]
fn exact_kit_reports_recovery_and_refusal() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let ctx = context(&stop, &store);
    for case in [
        "intrinsic",
        "residual",
        "archival",
        "irreversible",
        "refuse",
    ] {
        let control = kit(&format!("examples/{case}.request.json"))?;
        let source = kit(if case == "intrinsic" {
            "examples/canonical.csv"
        } else {
            "examples/input.csv"
        })?;
        let result = ctx.convert(&control, &source)?;
        assert_eq!(result.report, kit(&format!("examples/{case}.report.json"))?);
        context(&stop, &store).verify(&control, &source, result.artifacts())?;
        if case == "refuse" {
            assert!(result.primary.is_none() && result.witness.is_none());
            continue;
        }
        let primary = result.primary.as_deref().ok_or("absent")?;
        assert_eq!(primary, kit("examples/matrix.json")?);
        let recovered = ctx.recover(&control, &result.report, primary, result.witness.as_deref());
        if case == "irreversible" {
            assert_eq!(recovered.err().ok_or("expected refusal")?.code, "E_LOSS");
        } else {
            assert_eq!(recovered?, source);
        }
    }
    Ok(())
}

#[test]
fn verify_independently_serialized_ledgers_and_reject_substitution() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let ctx = context(&stop, &store);
    let control = kit("examples/residual.request.json")?;
    let artifacts = Artifacts {
        contract: &read("../../examples/ledgers/csv.request.json")?,
        projection: &read("../../examples/ledgers/csv.projected.json")?,
        realization: &read("../../examples/ledgers/csv.realized.json")?,
        primary: Some(&kit("examples/matrix.json")?),
        report: &kit("examples/residual.report.json")?,
        witness: Some(&kit("examples/shape.json")?),
    };
    ctx.verify(&control, CSV, artifacts)?;
    for bad in [
        Artifacts {
            primary: Some(b"[]"),
            ..artifacts
        },
        Artifacts {
            witness: None,
            ..artifacts
        },
        Artifacts {
            projection: b"{}",
            ..artifacts
        },
        Artifacts {
            witness: Some(b"[]"),
            ..artifacts
        },
    ] {
        assert_eq!(
            ctx.verify(&control, CSV, bad)
                .err()
                .ok_or("expected refusal")?
                .code,
            "E_EVIDENCE"
        );
    }
    let mut altered = control;
    altered.push(b' ');
    assert!(ctx.verify(&altered, CSV, artifacts).is_err());
    Ok(())
}

#[test]
fn reject_invalid_controls_missing_authority_and_cancellation() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let ctx = context(&stop, &store);
    let control = kit("examples/residual.request.json")?;
    let duplicate = std::str::from_utf8(&control)?.replacen('{', r#"{"\u0069d":"residual","#, 1);
    assert!(ctx.plan(duplicate.as_bytes(), CSV).is_err());
    let positional = br#"["0.3","x","csv-matrix-1","csv-rect","json-matrix","document","view","source",["residual"],[],null,[],{}]"#;
    assert!(ctx.plan(positional, CSV).is_err());
    let mut unknown = tree(&control)?;
    unknown["parameters"] = Object::new().with("ignored", true).into();
    assert_eq!(
        ctx.plan(&ctx.json(unknown.clone())?, CSV)?
            .error
            .ok_or("parameter")?
            .code,
        "E_ROUTE"
    );
    unknown["parameters"] = Object::new().into();
    unknown["allowLoss"] = Value::array(["csv-syntex"]);
    assert_eq!(
        ctx.plan(&ctx.json(unknown)?, CSV)?
            .error
            .ok_or("waiver")?
            .code,
        "E_SELECTION"
    );
    let irreversible = kit("examples/irreversible.request.json")?;
    let limited = Context::portable(&stop, &store, &ORDER, &[]);
    assert_eq!(
        limited
            .plan(&irreversible, CSV)?
            .error
            .ok_or("must refuse")?
            .code,
        "E_LOSS"
    );
    stop.cancel();
    assert_eq!(
        isotrip_matrix::installed().canonical_quote("a", true, &stop),
        Err(isotrip_format::Code::Cancel)
    );
    assert_eq!(
        ctx.convert(&control, CSV)
            .err()
            .ok_or("expected refusal")?
            .code,
        "E_CANCEL"
    );
    Ok(())
}

#[test]
fn typed_csv_unit_and_json_representative() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let ctx = context(&stop, &store);
    let input = kit("wire-00-02/gpd/spelling.itp")?;
    let value = kit("wire-00-02/gpd/spelling.values.json")?;
    let typed = tree(&value)?;
    for format in ["itp-s", "itp-a"] {
        let mut export = request("gpd-values", "itp-a", "gpd-values", "asset/1", "typed");
        export["pins"] = Object::new().with("1", typed[1].clone()).into();
        let result = committed(&ctx, &ctx.json(export.clone())?, &input)?;
        assert_eq!(result.primary.as_deref(), Some(value.as_slice()));
        let mut import = request("gpd-values", "gpd-values", format, "asset/1", "typed");
        import["pins"] = export["pins"].clone();
        let delivered = committed(&ctx, &ctx.json(import)?, &value)?;
        let primary = delivered.primary.ok_or("missing")?;
        export["from"] = format.into();
        assert_eq!(
            committed(&ctx, &ctx.json(export.clone())?, &primary)?.primary,
            result.primary
        );
        export["pins"]["1"] = "0".repeat(64).into();
        let bad = ctx.convert(&ctx.json(export)?, &primary)?;
        assert_eq!(bad.plan.error.ok_or("missing error")?.code, "E_BIND");
    }
    Ok(())
}

#[test]
fn file_copy_lift_extract_and_compact_refusal() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let ctx = context(&stop, &store);
    for mode in ["itp-a", "itp-s"] {
        let mut lift = request("itp-lift-1", "asset-02", mode, "asset/1", "source");
        lift["parameters"] = Object::new().with("media", "text/csv").into();
        let file = committed(&ctx, &ctx.json(lift)?, CSV)?
            .primary
            .ok_or("file")?;
        let copy = request("itp-copy-1", mode, mode, "file", "wire");
        assert_eq!(
            committed(&ctx, &ctx.json(copy)?, &file)?.primary.as_ref(),
            Some(&file)
        );
        let extract = request("itp-extract-1", mode, "asset-02", "asset/1", "source");
        assert_eq!(
            committed(&ctx, &ctx.json(extract)?, &file)?
                .primary
                .as_deref(),
            Some(CSV)
        );
        let compact = request("itp-repack-1", mode, "itp-c", "unit", "unit");
        let compact = ctx.json(compact)?;
        let refusal = ctx.convert(&compact, &file)?;
        assert!(refusal.primary.is_none());
        ctx.verify(&compact, &file, refusal.artifacts())?;
    }
    Ok(())
}

/// `report` as bytes, and `realization` linked to them.
fn relink(
    ctx: &Context<'_>,
    report: &Value,
    realization: &[u8],
) -> std::result::Result<(Vec<u8>, Vec<u8>), Box<dyn std::error::Error>> {
    let report = ctx.written(report, true)?;
    let mut doc = tree(realization)?;
    doc["report"] = ctx.hash(&report)?.into();
    Ok((report, ctx.json(doc)?))
}

#[test]
fn repack_chain_checks_order_and_reopens_units() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let ctx = context(&stop, &store);
    let outer = kit("chain/repack.request.json")?;
    let first = kit("examples/to-stream.request.json")?;
    let second = kit("examples/to-archive.request.json")?;
    let stream = kit("examples/to-stream.itp")?;
    let archive = kit("examples/to-archive.itp")?;
    let mut a = ctx.convert(&first, FILE)?;
    let mut b = ctx.convert(&second, &stream)?;
    for (leg, product, name) in [
        (&mut a, &stream, "to-stream"),
        (&mut b, &archive, "to-archive"),
    ] {
        leg.primary = Some(product.clone());
        leg.report = kit(&format!("examples/{name}.report.json"))?;
        let mut doc = tree(&leg.realization)?;
        doc["primary"] = ctx.hash(product)?.into();
        doc["report"] = ctx.hash(&leg.report)?.into();
        leg.realization = ctx.json(doc)?;
    }
    let mut steps = [
        Step {
            control: &first,
            artifacts: a.artifacts(),
        },
        Step {
            control: &second,
            artifacts: b.artifacts(),
        },
    ];
    let chain = ctx.compose(&outer, FILE, &steps)?;
    let kept = kit("chain/repack.report.json")?;
    ctx.same_document(Document::Report, &chain.exchange.report, &kept)?;
    ctx.verify_chain(
        &outer,
        FILE,
        &steps,
        &chain.steps,
        chain.exchange.artifacts(),
    )?;
    // The release 0.2.0 wrote the composed report in name order. Another
    // spelling of equal values verifies when its links hold.
    let mut report = tree(&chain.exchange.report)?;
    report.sort_keys();
    let mut respelled = ctx.compose(&outer, FILE, &steps)?;
    let realization = respelled.exchange.realization;
    (respelled.exchange.report, respelled.exchange.realization) =
        relink(&ctx, &report, &realization)?;
    assert_ne!(respelled.exchange.report, chain.exchange.report);
    let verify = |chain: &super::Chain| {
        ctx.verify_chain(
            &outer,
            FILE,
            &steps,
            &chain.steps,
            chain.exchange.artifacts(),
        )
    };
    verify(&respelled)?;
    report["steps"][0]["report"] = report["steps"][1]["report"].clone();
    (respelled.exchange.report, respelled.exchange.realization) =
        relink(&ctx, &report, &realization)?;
    assert_eq!(
        verify(&respelled).err().map(|e| e.code),
        Some("E_CHAIN".into())
    );
    let primary = chain.exchange.primary.as_deref().ok_or("missing primary")?;
    let recovered = ctx.recover(&outer, &chain.exchange.report, primary, None)?;
    let mut request = ctx.control(&outer)?;
    request.parameters.remove("via");
    ctx.returned(&request, FILE, &recovered)?;
    steps.reverse();
    assert_eq!(
        ctx.compose(&outer, FILE, &steps)
            .err()
            .ok_or("expected refusal")?
            .code,
        "E_CHAIN"
    );
    Ok(())
}

#[test]
fn native_dataset_endpoints_and_empty_graph_refusal() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let ctx = context(&stop, &store);
    let source = b"<https://s> <https://p> \"ok\" .\n";
    let names = ["trig12", "turtle12", "ntriples12", "nquads12"];
    let files = ["itp-a", "itp-s", "itp-c"];
    for from in names {
        for to in names.into_iter().chain(files) {
            let control = request("rdf-dataset-1", from, to, "explicit", "dataset");
            let product = committed(&ctx, &ctx.json(control)?, source)?
                .primary
                .ok_or("primary")?;
            if files.contains(&to) {
                let reverse = request("rdf-dataset-1", to, from, "explicit", "dataset");
                committed(&ctx, &ctx.json(reverse)?, &product)?;
            }
        }
    }
    let control = ctx.json(request(
        "rdf-dataset-1",
        "ntriples12",
        "itp-a",
        "explicit",
        "dataset",
    ))?;
    let archive = committed(&ctx, &control, source)?
        .primary
        .ok_or("archive")?;
    let mut restricted = context(&stop, &store);
    restricted.rdf.comparison.input.items = 0;
    let failure = restricted
        .forward(
            &ctx.control(&control)?,
            source,
            &archive,
            &mut routes::Side::default(),
        )
        .expect_err("native comparison must fit");
    assert_eq!(failure.code, "E_LIMIT");
    let control = request("rdf-dataset-1", "trig12", "nquads12", "explicit", "dataset");
    let denied = ctx.convert(&ctx.json(control)?, b"<https://g> {}")?;
    assert_eq!(denied.plan.error.ok_or("graph loss")?.code, "E_LOSS");
    Ok(())
}

#[test]
fn csv_chain_retains_first_loss_and_requires_outer_waiver() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let ctx = context(&stop, &store);
    let first = kit("examples/irreversible.request.json")?;
    let mut middle = request(
        "matrix-csv-1",
        "json-matrix",
        "csv-rect",
        "document",
        "view",
    );
    middle["id"] = "back".into();
    let second = ctx.json(middle)?;
    let third = kit("examples/intrinsic.request.json")?;
    let a = committed(&ctx, &first, CSV)?;
    let b = committed(&ctx, &second, a.primary.as_deref().ok_or("matrix")?)?;
    let c = committed(&ctx, &third, b.primary.as_deref().ok_or("csv")?)?;
    let mut outer = tree(&first)?;
    outer["id"] = "path".into();
    outer["methods"] = Value::array(["intrinsic", "irreversible"]);
    let via = Value::array([
        ctx.commit(&first)?,
        ctx.commit(&second)?,
        ctx.commit(&third)?,
    ]);
    outer["parameters"] = Object::new().with("via", via).into();
    let steps = [
        Step {
            control: &first,
            artifacts: a.artifacts(),
        },
        Step {
            control: &second,
            artifacts: b.artifacts(),
        },
        Step {
            control: &third,
            artifacts: c.artifacts(),
        },
    ];
    let chain = ctx.compose(&ctx.json(outer.clone())?, CSV, &steps)?;
    let report = tree(&chain.exchange.report)?;
    assert_eq!(report["losses"][0]["step"], "0");
    assert_eq!(report["recovery"], "irreversible");
    outer["allowLoss"] = Value::Array(Vec::new());
    assert!(ctx.compose(&ctx.json(outer)?, CSV, &steps).is_err());
    Ok(())
}

#[test]
fn receiver_budget_limits_candidates_before_selection() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let mut ctx = context(&stop, &store);
    ctx.limits.bytes = 8192;
    let source = format!("a\n{}", "\"b\"\r\n".repeat(500));
    let mut request = tree(&kit("examples/residual.request.json")?)?;
    request["input"] = Value::Null;
    request["methods"] = Value::array(["archival", "residual"]);
    let control = ctx.json(request)?;
    let delivered = committed(&ctx, &control, source.as_bytes())?;
    assert_eq!(delivered.plan.method, Some(Method::Archival));
    ctx.limits.items = 600;
    assert_eq!(
        ctx.plan(&control, source.as_bytes())?
            .error
            .ok_or("item limit")?
            .code,
        "E_LIMIT"
    );
    Ok(())
}

#[test]
fn controls_keep_their_number_range_and_variant_spellings() -> Check {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let ctx = context(&stop, &store);
    let source = b"<https://s> <https://p> \"ok\" .\n";
    let control = request("rdf-dataset-1", "nquads12", "trig12", "explicit", "dataset");
    let text = String::from_utf8(ctx.json(control)?)?;
    let with = |from: &str, to: &str| text.replacen(from, to, 1).into_bytes();
    let code = |bytes: &[u8]| match ctx.plan(bytes, source) {
        Ok(plan) => plan.error.map_or_else(String::new, |e| e.code),
        Err(e) => e.code,
    };
    for (base, expected) in [
        ("1", "E_CONTEXT"),
        ("1.7976931348623157e308", "E_CONTEXT"),
        ("1e400", "E_ROUTE"),
        ("-1e309", "E_ROUTE"),
        ("1e-400", "E_CONTEXT"),
    ] {
        let spelled = with(
            r#""pins":{}"#,
            &format!(r#""pins":{{}},"parameters":{{"base":{base}}}"#),
        );
        assert_eq!(code(&spelled), expected, "{base}");
    }
    assert_eq!(
        code(&with(r#"["intrinsic"]"#, r#"[{"intrinsic":null}]"#)),
        ""
    );
    assert_eq!(
        code(&with(r#"["intrinsic"]"#, r#"[{"intrinsic":1}]"#)),
        "E_ROUTE"
    );
    Ok(())
}

#[test]
fn transcode_replies_with_a_refusal_and_its_evidence() -> Check {
    let stop = Cancellation::default();
    let reply = |from: &str, to: &str, source: &[u8]| {
        let command: Value = Object::new()
            .with("op", "transcode")
            .with("from", from)
            .with("to", to)
            .with("source", hex::encode(source).as_str())
            .into();
        tree(&execute(json::write_compact(&command).as_bytes(), &stop))
    };
    // A table cell drops the datatype of a literal, which a strict policy
    // refuses. The reply names the refusal and holds its evidence.
    let typed = b"<urn:a> <urn:p> \"1\"^^<urn:t> .\n";
    let strict = reply("nt", "json+strict", typed)?;
    assert_eq!(strict["status"], "refused");
    assert_eq!(strict["error"]["code"], "E_LOSS");
    assert_eq!(strict["error"]["step"], 1_u64);
    assert_eq!(
        strict["error"]["reason"],
        "strict conversion would lose information"
    );
    assert_eq!(strict["error"]["occurrence"], "assertion 1");
    assert_eq!(strict["ledger"]["refusal"]["code"], "E_LOSS");
    assert_eq!(strict["ledger"]["steps"].as_array().map(Vec::len), Some(2));
    assert!(strict.get("primary").is_none() && strict.get("witness").is_none());
    // The default policy converts the same input and reports the loss.
    let useful = reply("nt", "json", typed)?;
    assert_eq!(useful["status"], "converted");
    assert_eq!(useful["ledger"]["status"], "committed");
    // A record that lacks a source cell and a target that cannot hold an
    // empty graph are refused by the writer, with the same reply.
    for (from, to, source, code, loss) in [
        ("csv", "json", &b"a,a\r\n1,2\r\n"[..], "E_LOSS", "cell"),
        ("trig", "nq", b"<urn:g> {}", "E_LOSS", "empty-named-graph"),
    ] {
        let refused = reply(from, to, source)?;
        assert_eq!(refused["status"], "refused", "{from} to {to}");
        assert_eq!(refused["error"]["code"], code);
        assert_eq!(refused["error"]["loss"], loss);
        assert_eq!(refused["ledger"]["steps"][1]["realized"], Value::Null);
    }
    // Any other failure keeps the plain error reply: an unknown target, and
    // a gzip layer that ends inside its header, which is corrupt.
    for (from, to, source, code) in [
        ("nt", "nowhere", &typed[..], "E_ROUTE"),
        ("nt.gz", "nt", b"\x1f\x8b\x08\0", "E_TYPE"),
    ] {
        let failed = reply(from, to, source)?;
        assert_eq!(failed["status"], "error", "{from} to {to}");
        assert_eq!(failed["error"]["code"], code);
    }
    Ok(())
}

/// A client of the facade runs bindings that a host supplies through a plan
/// that is prepared once and needs no solver, and a reverse request is refused.
#[test]
fn supplied_bindings_run_forward_and_a_reverse_request_is_refused()
-> std::result::Result<(), convert::Error> {
    use convert::{
        Carrier, Endpoint, Engine, Flow, Format, MapRefusal, Preset, QueryLimits, Schema, Selected,
        Supplied, SuppliedBinding, View,
    };
    let stop = std::sync::Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let turtle: Endpoint = engine.endpoint("ttl")?;
    let unit = engine.read(
        turtle.format,
        br#"<urn:a> <urn:title> "Alpha" . <urn:b> <urn:title> "Beta" ."#,
    )?;
    let bindings = [SuppliedBinding {
        terms: crate::convert::RecordTerms::default(),
        id: "title".into(),
        order: 1,
        source: "SELECT ?s ?t WHERE { ?s <urn:title> ?t }".into(),
        base: None,
        template: "CONSTRUCT { ?s <urn:title> ?t }".into(),
        selected: vec![Selected {
            field: "title".into(),
            subject: "s".into(),
            value: "t".into(),
        }],
        drops: vec![],
        residue: vec![],
        proofs: vec!["proof".into()],
        diagnostics: vec![],
    }];
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let mut supplied = Supplied {
        bindings: &bindings,
        schema: &schema,
        selection: View::Expanded,
        dependencies: &[],
        target: &target,
        preset: Preset::Useful,
        limits: convert::portable_limits().0,
        ceilings: QueryLimits {
            fuel: 1_000_000,
            answers: 1_000,
            cells: 100_000,
        },
        flow: Flow::Forward,
    };
    let plan = engine.prepare_supplied(&supplied)?;
    let carrier = Carrier::unit(&unit, View::Expanded);
    let execution = engine.execute(&plan, &carrier, Preset::Useful)?;
    assert_eq!(execution.product.primary, b"title\r\nAlpha\r\nBeta\r\n");
    assert_eq!(execution.notes[0].proofs, ["proof"]);
    // The plan reads no list, so its identity states no table definition.
    assert_eq!(
        thin_rust_hex::encode(&execution.plan),
        "a2e90af7bb9f3cc6a9bbe3508d7b58f1039d6d85a05207628edb865c3735de09"
    );
    supplied.flow = Flow::Reverse;
    let refused = engine.prepare_supplied(&supplied).expect_err("reverse");
    assert_eq!(
        refused.downcast_ref::<MapRefusal>(),
        Some(&MapRefusal::Reverse)
    );
    Ok(())
}

#[test]
fn a_wire_error_takes_the_code_of_a_refusal_of_the_lines_operation() {
    let wire = |source: Option<std::io::Error>| {
        Failure::from(isotrip_wire::Error {
            code: isotrip_wire::Code::Profile,
            offset: 7,
            record: Some(2),
            source,
        })
    };
    let refusal = isotrip_model::UnitError::Lines {
        key: 1,
        source: isotrip_model::LinesError::Excluded("excluded".into()),
    };
    // An exclusion of the operation itself names its definition.
    let definition = isotrip_format::Pin {
        id: "urn:example:lines".into(),
        revision: "1".into(),
        digest: [0; 32],
    };
    let named = isotrip_model::UnitError::Lines {
        key: 1,
        source: isotrip_model::LinesError::Excluded(Box::new(isotrip_octets::Error::Excluded {
            definition: Box::new(definition),
            reason: "a last line without a separator",
        })),
    };
    for (failure, code, record) in [
        (
            wire(Some(std::io::Error::other(named))),
            "E_EXCLUDED",
            "urn:example:lines",
        ),
        (
            wire(Some(std::io::Error::other(refusal))),
            "E_EXCLUDED",
            "2",
        ),
        (wire(None), "E_PROFILE", "2"),
    ] {
        assert_eq!(failure.code, code);
        assert_eq!(failure.record.as_deref(), Some(record));
        assert_eq!(failure.offset.as_deref(), Some("7"));
    }
}
