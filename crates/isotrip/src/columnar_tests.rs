// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Profiled Arrow IPC and Parquet in ordinary conversion, through the real
//! physical codecs. The independent reader of these files is the `PyArrow`
//! observer in `conformance/conversion.py`.

use crate::convert::{
    Alias, Cancellation, Carrier, Column, Direction, Engine, Error, Execution, Field, Flow, Format,
    Mapping, Mismatch, Operation, Physical, Prepared, Preset, Product, Profile, QueryLimits,
    Refusal, Resolution, Schema, Selected, Step, Supplied, SuppliedBinding, Typed, TypedRefusal,
    Unit, View, loss, portable_limits,
};
use crate::{Context, PriorStore, engine, execute, shared_engine, transcode};
use isotrip_columnar::{BINDINGS, read, write};
use isotrip_profile::{Amounts, Binding, Cell, Code, Pin, Quantity, Source, Store};
use purrdf_lex::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use thin_rust_hex as hex;
use thin_rust_sha2::Sha256;

type Outcome<T = ()> = Result<T, Error>;

fn carrier(name: &str) -> Format {
    Format::Typed(Alias::lookup(name).expect("installed carrier"))
}

const EVENTS: &str = r#"[
    ["id",["text"],"urn:test:id","Semantic"],
    ["value",["scaled","2","-999","999"],"urn:test:value","Datatype"],
    ["when",["utc"],"urn:test:when","Contextual"],
    ["names",["nullable",["sequence",["nullable",["text"]]]],"urn:test:names","Structural"]
]"#;

const FLAT: &str = r#"[
    ["id",["text"],"urn:test:id","Semantic"],
    ["value",["nullable",["scaled","2","-999","999"]],"urn:test:value","Datatype"],
    ["when",["utc"],"urn:test:when","Contextual"]
]"#;

/// A pinned declaration of the table `id` for the binding `token`.
fn declaration(id: &str, token: &str, fields: &str) -> (Pin, Vec<u8>) {
    let bytes = format!(
        r#"{{"language":"isotrip-profile-1","id":"{id}","revision":"1","imports":[],
        "base":"https://example.org/table/","key":"id","codec":"{token}","fields":{fields}}}"#
    )
    .into_bytes();
    let pin = Pin {
        id: id.into(),
        revision: "1".into(),
        digest: Sha256::digest(&bytes),
    };
    (pin, bytes)
}

fn compile(token: &str, fields: &str, bindings: &[Binding], limits: Amounts) -> Profile {
    let (pin, bytes) = declaration("urn:test:table", token, fields);
    let store = Store::from([(pin.clone(), bytes)]);
    Profile::compile(
        &pin,
        &store,
        bindings,
        None,
        limits,
        &Cancellation::default(),
    )
    .expect("declared binding")
}

fn bound(token: &str, fields: &str) -> Profile {
    compile(token, fields, &BINDINGS, Amounts::PORTABLE)
}

/// A null list, an empty list and a list with a null, an empty and a repeated element.
fn events() -> Vec<Vec<Cell>> {
    let names = vec![
        None,
        Some(String::new()),
        Some("é".into()),
        Some("é".into()),
    ];
    [Cell::Null, Cell::List(vec![]), Cell::List(names)]
        .into_iter()
        .zip(["A", "B", "C"])
        .map(|(list, id)| {
            vec![
                Cell::Text(id.into()),
                Cell::Scaled(-201),
                Cell::Utc(-1000),
                list,
            ]
        })
        .collect()
}

fn files(parquet: &Profile, arrow: &Profile) -> Outcome<(Vec<u8>, Vec<u8>)> {
    let stop = Cancellation::default();
    let rows = events();
    Ok((
        write(parquet, &rows, false, &stop)?,
        write(arrow, &rows, false, &stop)?,
    ))
}

/// The one-based cell numbers of every occurrence of a loss in a step.
fn origins(step: &Step, code: &str) -> Vec<usize> {
    let mut cells: Vec<usize> = step
        .realized
        .as_deref()
        .expect("an observed step")
        .entries()
        .iter()
        .filter(|entry| entry.code == code)
        .filter_map(|entry| match &entry.subject {
            loss::LossSubject::Resource { identifier, .. } => identifier.parse().ok(),
            _ => None,
        })
        .collect();
    cells.sort_unstable();
    cells
}

/// The profile error inside a refusal of the physical codec.
fn codec_error(error: &Error) -> &isotrip_profile::Error {
    match error.downcast_ref::<isotrip_columnar::Error>() {
        Some(isotrip_columnar::Error::Profile(cause)) => cause,
        _ => panic!("expected a refusal of the physical codec, got {error}"),
    }
}

fn refusal(error: &Error) -> &TypedRefusal {
    error
        .downcast_ref::<TypedRefusal>()
        .unwrap_or_else(|| panic!("a typed refusal, not {error}"))
}

/// Parquet becomes `csv.gz` with a sidecar whose archive restores the file
/// byte for byte, and each null and list occurrence sits at its own cell.
#[test]
fn parquet_converts_to_csv_gz_with_a_sidecar_that_restores_the_original() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let (parquet, _) = files(&parquet_binding, &arrow_binding)?;
    let stop = Cancellation::default();
    let engine = engine(&stop, Amounts::PORTABLE).with_binding(&parquet_binding)?;
    let target = engine.endpoint("csv.gz")?;
    let product = engine.convert(
        &carrier("parquet").into(),
        &parquet,
        &target,
        Preset::Sidecar,
    )?;
    assert_eq!(&product.primary[..2], [0x1f, 0x8b]);
    let operations: Vec<_> = product.ledger.steps().iter().map(|s| s.operation).collect();
    assert_eq!(
        operations,
        [Operation::Exact, Operation::Projection, Operation::Exact]
    );
    let projection = &product.ledger.steps()[1];
    assert_eq!(origins(projection, "null-cell-empty"), [4]);
    assert_eq!(origins(projection, "list-cell-joined"), [8, 12]);
    assert_eq!(origins(projection, "record-schema-omitted"), [1]);
    assert!(product.witness.is_some());

    let restored = engine.recover(&product, &target)?;
    let delivered = engine.export(&restored, &carrier("parquet").into(), Preset::Strict)?;
    assert_eq!(delivered.primary, parquet);
    assert_eq!(delivered.ledger.steps()[0].operation, Operation::Original);
    Ok(())
}

/// An Arrow IPC stream supplies its own structural schema in row order.
#[test]
fn arrow_ipc_preserves_the_same_records_with_or_without_a_domain_binding() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let (_, arrow) = files(&parquet_binding, &arrow_binding)?;
    let stop = Cancellation::default();
    let unbound = engine(&stop, Amounts::PORTABLE).convert(
        &carrier("arrow").into(),
        &arrow,
        &Format::tree().into(),
        Preset::Useful,
    );
    let structural = unbound?;
    let engine = engine(&stop, Amounts::PORTABLE).with_binding(&arrow_binding)?;
    let product = engine.convert(
        &carrier("arrow").into(),
        &arrow,
        &Format::tree().into(),
        Preset::Useful,
    )?;
    assert_eq!(structural.primary, product.primary);
    let records = json::read(std::str::from_utf8(&product.primary)?)?;
    let records = records.as_array().expect("an array of records");
    let ids: Vec<_> = records.iter().map(|r| r["id"].as_str()).collect();
    assert_eq!(ids, [Some("A"), Some("B"), Some("C")]);
    assert_eq!(records[0]["value"], "-2.01");
    assert_eq!(records[0]["when"], "1969-12-31T23:59:59Z");
    assert_eq!(records[2]["names"], ", , é, é");
    let projected = &product.ledger.steps()[1];
    assert_eq!(origins(projected, "null-cell-empty"), [4]);
    assert_eq!(origins(projected, "list-cell-joined"), [8, 12]);
    Ok(())
}

const TRIG: &str = r#"
<urn:r:1> <urn:test:id> "A" .
<urn:r:1> <urn:test:value> "1.5"^^<http://www.w3.org/2001/XMLSchema#decimal> .
<urn:r:1> <urn:test:when> "2026-06-01T12:00:00Z"^^<http://www.w3.org/2001/XMLSchema#dateTime> .
<urn:r:2> <urn:test:id> "B" .
<urn:r:2> <urn:test:when> "2026-06-02T00:00:00Z"^^<http://www.w3.org/2001/XMLSchema#dateTime> .
"#;

fn mapping() -> Vec<Field> {
    ["id", "value", "when"]
        .map(|name| Field {
            name: name.into(),
            property: format!("urn:test:{name}"),
        })
        .to_vec()
}

fn mapped_unit(engine: &Engine<'_>, trig: &str) -> Outcome<Unit> {
    engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        trig.as_bytes(),
    )
}

/// The typed rows of `TRIG` under `FLAT`: the absent value is a null.
fn flat_rows() -> Vec<Vec<Cell>> {
    vec![
        vec![
            Cell::Text("A".into()),
            Cell::Scaled(150),
            Cell::Utc(1_780_315_200_000),
        ],
        vec![
            Cell::Text("B".into()),
            Cell::Null,
            Cell::Utc(1_780_358_400_000),
        ],
    ]
}

/// A typed mapping writes a new Parquet file and a new Arrow IPC stream. Each
/// reopens to the same typed rows, the absent value is a null and the spelling
/// that the cell does not keep is a loss at its cell.
#[test]
fn typed_mapping_writes_both_files_and_reports_losses_at_their_cells() -> Outcome {
    let expected = flat_rows();
    let stop = Cancellation::default();
    for (name, codec, token) in [
        ("parquet", Alias::lookup("parquet")?, "parquet-1"),
        ("arrow", Alias::lookup("arrow")?, "arrow-ipc-1"),
    ] {
        let binding = bound(token, FLAT);
        let engine = engine(&stop, Amounts::PORTABLE).with_binding(&binding)?;
        let unit = mapped_unit(&engine, TRIG)?;
        let product = engine.mapped(
            &unit,
            &Resolution::default(),
            &mapping(),
            &engine.endpoint(name)?,
            Preset::Useful,
        )?;
        let reopened = read(
            &binding,
            Source::from_bytes(codec, &product.primary),
            false,
            &stop,
        )?;
        assert_eq!(reopened.rows(), expected, "{name}");
        let written = &product.ledger.steps()[0];
        assert_eq!(written.operation, Operation::Typed);
        assert_eq!(
            origins(written, "decimal-spelling-normalized"),
            [2],
            "{name}"
        );
        assert_eq!(
            origins(written, "record-identity-omitted"),
            [1, 2],
            "{name}"
        );
        assert!(origins(written, "missing-field-empty").is_empty(), "{name}");
        assert!(
            origins(written, "record-schema-omitted").is_empty(),
            "{name}"
        );

        // The RDF report classifies the spelling loss as lexical.
        let trig = product.ledger.trig()?;
        let report = engine.read(
            Format::Rdf(isotrip_format::Alias::lookup("trig")?),
            trig.as_bytes(),
        )?;
        let data = report.explicit();
        let ends = |id, suffix: &str| matches!(data.resolve(id), purrdf_core::TermRef::Iri(iri) if iri.ends_with(suffix));
        assert!(
            data.quads().any(|q| {
                ends(q.s, ":step:0:realized:decimal-spelling-normalized")
                    && ends(q.p, "/affectedFeature")
                    && ends(q.o, "/distinctionLexical")
            }),
            "{name}"
        );
    }
    Ok(())
}

/// A typed mapping charges its rows, cells and text bytes to the ceilings of
/// the target binding and copies no value beyond a ceiling. At the mapped
/// amount the engine hands every row to the writer of the host. One below it
/// the engine refuses and the writer does not run. The writer of this host
/// keeps no account of its own, so each outcome is the engine's.
#[test]
fn a_typed_mapping_stays_within_the_ceilings_of_its_binding() -> Outcome {
    let stop = Cancellation::default();
    let host = Physical::new(Amounts::PORTABLE)
        .datasets(isotrip_rdf::installed().to_vec())
        .writing(Alias::lookup("parquet")?, rows_written);
    let typed = |error: Error| {
        error
            .downcast::<TypedRefusal>()
            .ok()
            .map(|refusal| *refusal)
    };
    // Compilation charges the text of the declaration to the same ceiling, so
    // the two identifiers of the unit hold one byte more than that text.
    let declared = bound("parquet-1", FLAT).charges()[Quantity::Text];
    let trig = TRIG.replace("\"A\"", &format!("\"{}\"", "A".repeat(declared)));
    for (quantity, mapped) in [
        (Quantity::Rows, 2),
        (Quantity::Cells, 6),
        (Quantity::Text, declared + 1),
    ] {
        let ceiling = TypedRefusal::Ceiling {
            format: carrier("parquet"),
            quantity,
        };
        for (limit, expected) in [
            (mapped, Ok(b"2 rows".to_vec())),
            (mapped - 1, Err(Some(ceiling))),
        ] {
            let mut ceilings = Amounts::PORTABLE;
            ceilings.set(quantity, limit);
            let binding = compile("parquet-1", FLAT, &BINDINGS, ceilings);
            let engine = Engine::new(&stop)
                .with_physical(host.clone())
                .with_binding(&binding)?;
            let unit = mapped_unit(&engine, &trig)?;
            let outcome = engine
                .mapped(
                    &unit,
                    &Resolution::default(),
                    &mapping(),
                    &engine.endpoint("parquet")?,
                    Preset::Useful,
                )
                .map(|product| product.primary)
                .map_err(typed);
            assert_eq!(outcome, expected, "{quantity:?} at {limit}");
        }
    }
    Ok(())
}

/// A table definition that states the text of a list can read one. Each element
/// then counts toward the cell ceiling of the target binding, and the text of
/// each that is not null toward the text ceiling. The installed
/// definition states no text, so the column refuses the value.
#[test]
fn a_mapping_reads_a_list_only_as_the_table_definition_states() -> Outcome {
    let stop = Cancellation::default();
    let fields = r#"[["id",["text"],"urn:test:id","Semantic"],
        ["names",["nullable",["sequence",["nullable",["text"]]]],"urn:test:names","Structural"]]"#;
    // Compilation charges the text of the declaration to the same ceiling, so
    // the first element alone holds as much.
    let long = "a".repeat(bound("parquet-1", fields).charges()[Quantity::Text]);
    let trig =
        format!(r#"<urn:r:1> <urn:test:id> "A" . <urn:r:1> <urn:test:names> "{long}|-||b, c" ."#);
    let mapping = ["id", "names"].map(|name| Field {
        name: name.into(),
        property: format!("urn:test:{name}"),
    });
    let pin = include_bytes!("../../../examples/definitions/table-unit-spelled.pin");
    let pin: Pin = isotrip_format::unpack(pin, pin.len())?;
    let data = include_bytes!("../../../examples/definitions/table-unit-spelled.cbor");
    let store = Store::from([(pin.clone(), data.to_vec())]);
    let run = |supplied: bool, quantity: Quantity, limit: usize| -> Outcome {
        let mut registry = isotrip_format::Registry::default();
        if supplied {
            registry.select_table(&pin, &store, &mut Amounts::PORTABLE.clone(), &stop)?;
        }
        let mut ceilings = Amounts::PORTABLE;
        ceilings.set(quantity, limit);
        let binding = compile("parquet-1", fields, &BINDINGS, ceilings);
        let host = Physical::new(Amounts::PORTABLE)
            .datasets(isotrip_rdf::installed().to_vec())
            .tables(registry.table())
            .writing(Alias::lookup("parquet")?, |_, rows, _| {
                let Cell::List(items) = &rows[0][1] else {
                    return Err("expected a list".into());
                };
                Ok(format!("{items:?}").into_bytes())
            });
        let engine = Engine::new(&stop)
            .with_physical(host)
            .with_binding(&binding)?;
        let unit = mapped_unit(&engine, &trig)?;
        let target = engine.endpoint("parquet")?;
        let made = engine.mapped(
            &unit,
            &Resolution::default(),
            &mapping,
            &target,
            Preset::Useful,
        )?;
        let names = [Some(long.as_str()), None, Some(""), Some("b, c")];
        assert_eq!(made.primary, format!("{names:?}").into_bytes());
        Ok(())
    };
    // One row of two columns and the four elements of its list, then the text
    // of the identifier and of the three elements that are not null.
    for (quantity, held) in [(Quantity::Cells, 6), (Quantity::Text, long.len() + 5)] {
        run(true, quantity, held)?;
        let error = run(true, quantity, held - 1).expect_err("a list beyond a ceiling");
        assert_eq!(
            refusal(&error),
            &TypedRefusal::Ceiling {
                format: carrier("parquet"),
                quantity
            }
        );
    }
    let error = run(false, Quantity::Cells, 6).expect_err("the installed definition reads no list");
    assert!(matches!(refusal(&error),
        TypedRefusal::Value { column, row: 0, .. } if column == "names"));
    Ok(())
}

/// REGRESSION: a mapping reads a text as a tree under the ceilings of its
/// target from the first value, and names the ceiling that is exhausted. All
/// trees of a file share one allowance of work, and a fixed tree meets the same
/// ceilings when the plan is prepared.
#[test]
fn a_mapping_reads_a_tree_under_the_ceilings_of_its_target() -> Outcome {
    let stop = Cancellation::default();
    let fields = r#"[["id",["text"],"urn:test:id","Semantic"],
        ["counts",["sequence",["integer"]],"urn:test:counts","Structural"]]"#;
    let schema = Schema::new(["id", "counts"].map(|name| format!("urn:test:{name}")));
    let id = Column::forward("id", "urn:test:id");
    let read = [id.clone(), Column::forward("counts", "urn:test:counts")];
    // The outcome of the preparation, and then of the run over one row for each tree.
    let run = |columns: &[Column], trees: &[&str], key, ceiling| -> Outcome<Outcome<Vec<u8>>> {
        let mut ceilings = Amounts::PORTABLE;
        ceilings.set(key, ceiling);
        let binding = compile("parquet-1", fields, &BINDINGS, ceilings);
        let host = Physical::new(Amounts::PORTABLE)
            .datasets(isotrip_rdf::installed().to_vec())
            .writing(Alias::lookup("parquet")?, |_, rows, _| {
                let Cell::Text(tree) = &rows[0][1] else {
                    return Err("expected a tree".into());
                };
                Ok(tree.clone().into_bytes())
            });
        let engine = Engine::new(&stop)
            .with_physical(host)
            .with_binding(&binding)?;
        let row = |(r, tree): (usize, &&str)| {
            let tree = tree.replace('"', "\\\"");
            format!(r#"<urn:r:{r}> <urn:test:id> "{r}" ; <urn:test:counts> "{tree}" ."#)
        };
        let trig = trees
            .iter()
            .enumerate()
            .map(row)
            .collect::<Vec<_>>()
            .concat();
        let unit = mapped_unit(&engine, &trig)?;
        let scope = (View::Expanded, Preset::Useful);
        let bytes = portable_limits().0.bytes;
        let plan = direct_plan(&engine, (columns, &schema), "parquet", scope, bytes)?;
        let carrier = Carrier::unit(&unit, View::Expanded);
        Ok(engine
            .execute(&plan, &carrier, Preset::Useful)
            .map(|made| made.product.primary))
    };
    let exhausted = |error: &Error, quantity| {
        let format = carrier("parquet");
        assert_eq!(refusal(error), &TypedRefusal::Ceiling { format, quantity });
    };
    let most = Amounts::PORTABLE[Quantity::Digits];
    let exact = format!(r#"["{}"]"#, "9".repeat(most));
    assert_eq!(
        run(&read, &[&exact], Quantity::Digits, most)??,
        exact.as_bytes()
    );
    let wide = format!(r#"["{}"]"#, "9".repeat(most + 1));
    let many = format!("[{}]", vec![r#""7""#; 2_000].join(","));
    for (tree, key, ceiling) in [
        (&wide, Quantity::Digits, most),
        (&many, Quantity::Work, 1_000),
        (&many, Quantity::Scratch, 50_000),
    ] {
        let error = run(&read, &[tree], key, ceiling)?.expect_err("beyond a ceiling");
        exhausted(&error, key);
        let fixed = [id.clone(), Column::fixed("counts", tree)];
        let error = run(&fixed, &["[]"], key, ceiling).expect_err("a fixed tree");
        exhausted(&error, key);
    }
    let small = r#"["7","8"]"#;
    run(&read, &[small], Quantity::Work, 1_000)??;
    let error = run(&read, &[small; 200], Quantity::Work, 1_000)?.expect_err("shared work");
    exhausted(&error, Quantity::Work);
    let error = run(&read, &["[7]"], Quantity::Digits, most)?.expect_err("another spelling");
    assert!(matches!(refusal(&error),
        TypedRefusal::Value { column, row: 0, .. } if column == "counts"));
    Ok(())
}

/// The text that a table definition states and adds to the values of a table
/// stays within the scratch ceiling of the receiver. A definition that states
/// none is not charged.
#[test]
fn the_text_of_a_list_stays_within_the_scratch_ceiling() {
    let stop = Cancellation::default();
    let pin = include_bytes!("../../../examples/definitions/table-unit-spelled.pin");
    let pin: Pin = isotrip_format::unpack(pin, pin.len()).expect("a pin");
    let data = include_bytes!("../../../examples/definitions/table-unit-spelled.cbor");
    let store = Store::from([(pin.clone(), data.to_vec())]);
    let run = |supplied: bool, scratch: usize| -> Outcome<Product> {
        let mut registry = isotrip_format::Registry::default();
        if supplied {
            registry.select_table(&pin, &store, &mut Amounts::PORTABLE.clone(), &stop)?;
        }
        let mut limits = Amounts::PORTABLE;
        limits.set(Quantity::Scratch, scratch);
        let host = Physical::new(limits)
            .matrices(vec![isotrip_matrix::installed().clone()])
            .tables(registry.table())
            .inferring(Alias::lookup("parquet")?, |_, _, _, _| {
                Ok(Typed {
                    fields: vec![isotrip_format::Column {
                        name: "names".into(),
                        nullable: false,
                        kind: isotrip_format::Kind::List,
                    }],
                    rows: vec![vec![Cell::List(vec![Some("a".into()), None])]],
                    dataset: None,
                })
            });
        let engine = Engine::new(&stop).with_physical(host);
        let target = engine.endpoint("csv")?;
        engine.convert(&carrier("parquet").into(), b"rows", &target, Preset::Useful)
    };
    // One separator and one null element of one octet each.
    assert!(run(true, 2).is_ok());
    assert!(run(false, 0).is_ok());
    let error = run(true, 1).expect_err("text beyond the ceiling");
    assert_eq!(
        error.downcast_ref::<isotrip_format::Code>(),
        Some(&isotrip_format::Code::Limit)
    );
}

/// A typed file written from Parquet rows claims no bytes of the original, and
/// the original file still returns byte for byte from its own unit.
#[test]
fn a_matching_table_never_claims_the_original_bytes() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let (parquet, arrow) = files(&parquet_binding, &arrow_binding)?;
    let stop = Cancellation::default();
    let engine = engine(&stop, Amounts::PORTABLE)
        .with_binding(&parquet_binding)?
        .with_binding(&arrow_binding)?;
    let target = engine.endpoint("arrow")?;
    let product = engine.convert(
        &carrier("parquet").into(),
        &parquet,
        &target,
        Preset::Useful,
    )?;
    assert_eq!(product.primary, arrow);
    let operations: Vec<_> = product.ledger.steps().iter().map(|s| s.operation).collect();
    assert_eq!(operations, [Operation::Exact, Operation::Typed]);
    assert_eq!(
        origins(&product.ledger.steps()[1], "source-cover-omitted"),
        [1, 2]
    );
    assert!(product.witness.is_none());
    // The transfer omits the source assets, so a strict request is refused
    // with evidence that counts from the admission step.
    let error = engine
        .convert(
            &carrier("parquet").into(),
            &parquet,
            &target,
            Preset::Strict,
        )
        .expect_err("a strict transfer");
    let refused = error
        .downcast_ref::<crate::convert::Refusal>()
        .expect("a refusal with evidence");
    assert_eq!((refused.code, refused.step), ("E_LOSS", 1));
    assert_eq!(refused.evidence.steps().len(), 2);

    let unit = engine.read(carrier("parquet"), &parquet)?;
    let original = engine.export(&unit, &carrier("parquet").into(), Preset::Strict)?;
    assert_eq!(original.primary, parquet);
    assert_eq!(original.ledger.steps()[0].operation, Operation::Original);
    Ok(())
}

/// A sidecar archive replays a typed transfer from the archived source file.
#[test]
fn a_typed_transfer_recovers_from_its_sidecar() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let (parquet, _) = files(&parquet_binding, &arrow_binding)?;
    let stop = Cancellation::default();
    let engine = engine(&stop, Amounts::PORTABLE)
        .with_binding(&parquet_binding)?
        .with_binding(&arrow_binding)?;
    let target = engine.endpoint("arrow")?;
    let product = engine.convert(
        &carrier("parquet").into(),
        &parquet,
        &target,
        Preset::Sidecar,
    )?;
    assert!(product.witness.is_some());
    let restored = engine.recover(&product, &target)?;
    let original = engine.export(&restored, &carrier("parquet").into(), Preset::Strict)?;
    assert_eq!(original.primary, parquet);
    Ok(())
}

fn useful(engine: &Engine<'_>, from: Format, bytes: &[u8]) -> Outcome<Product> {
    engine.convert(&from.into(), bytes, &Format::tree().into(), Preset::Useful)
}

/// A binding for another schema and a pin whose digest differs from its
/// declaration each refuse, so no product exists.
#[test]
fn a_wrong_binding_or_pin_refuses_without_a_product() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let (parquet, arrow) = files(&parquet_binding, &arrow_binding)?;
    let stop = Cancellation::default();

    let other = r#"[["id",["text"],"urn:test:id","Semantic"],
        ["value",["scaled","3","-999","999"],"urn:test:value","Datatype"],
        ["when",["utc"],"urn:test:when","Contextual"],
        ["names",["nullable",["sequence",["nullable",["text"]]]],"urn:test:names","Structural"]]"#;
    for (token, bytes, from) in [
        ("parquet-1", &parquet, carrier("parquet")),
        ("arrow-ipc-1", &arrow, carrier("arrow")),
    ] {
        let wrong = bound(token, other);
        let error = useful(
            &engine(&stop, Amounts::PORTABLE).with_binding(&wrong)?,
            from,
            bytes,
        )
        .expect_err("another schema");
        let cause = codec_error(&error);
        assert_eq!(
            (cause.code, cause.location.field),
            (Code::Type, Some(1)),
            "{token}"
        );
    }

    // A pin whose digest differs from its declaration is not authorized.
    let declared = br#"{"language":"isotrip-profile-1"}"#.to_vec();
    let pin = Pin {
        id: "urn:test:table".into(),
        revision: "1".into(),
        digest: Sha256::digest(b"another declaration"),
    };
    let refused = Profile::compile(
        &pin,
        &Store::from([(pin.clone(), declared)]),
        &BINDINGS,
        None,
        Amounts::PORTABLE,
        &stop,
    )
    .expect_err("digest mismatch");
    assert_eq!(refused.code, Code::Bind);
    Ok(())
}

/// A binding that does not authorize writing and a value that the column
/// type cannot hold exactly each refuse the mapping, so no product exists.
#[test]
fn an_incompatible_direction_or_unsupported_value_refuses_without_a_product() -> Outcome {
    let stop = Cancellation::default();
    let reading = compile(
        "parquet-1",
        FLAT,
        &[Binding {
            codec: Alias::lookup("parquet")?,
            direction: Direction::Read,
        }],
        Amounts::PORTABLE,
    );
    let engine_reading = engine(&stop, Amounts::PORTABLE).with_binding(&reading)?;
    let unit = mapped_unit(&engine_reading, TRIG)?;
    let error = engine_reading
        .mapped(
            &unit,
            &Resolution::default(),
            &mapping(),
            &engine_reading.endpoint("parquet")?,
            Preset::Useful,
        )
        .expect_err("a read-only binding");
    assert_eq!(
        refusal(&error),
        &TypedRefusal::Incompatible {
            format: carrier("parquet"),
            direction: Direction::Write
        }
    );

    // A value that the type cannot hold exactly is refused at its record.
    let flat = bound("parquet-1", FLAT);
    let engine_flat = engine(&stop, Amounts::PORTABLE).with_binding(&flat)?;
    for (trig, row, column) in [
        (TRIG.replace("\"1.5\"", "\"1.505\""), 0, "value"),
        (
            TRIG.replace(
                "\"2026-06-02T00:00:00Z\"^^<http://www.w3.org/2001/XMLSchema#dateTime>",
                "\"tomorrow\"",
            ),
            1,
            "when",
        ),
    ] {
        let unit = mapped_unit(&engine_flat, &trig)?;
        let error = engine_flat
            .mapped(
                &unit,
                &Resolution::default(),
                &mapping(),
                &engine_flat.endpoint("parquet")?,
                Preset::Useful,
            )
            .expect_err("an unsupported value");
        assert!(matches!(refusal(&error),
            TypedRefusal::Value { column: c, row: r, .. } if c == column && *r == row));
    }
    Ok(())
}

/// The `PyArrow` file of `conformance/conversion.py` with a row group for
/// each row, written by `pyarrow.parquet.write_table` with `row_group_size=1`,
/// uncompressed V1 pages and no dictionary.
const ROW_GROUPS: &[u8] = include_bytes!("../tests/events-row-groups.parquet");

/// The first page header of the third row group, at `PyArrow`'s
/// `row_group(2).column(0).data_page_offset`.
const THIRD_GROUP: usize = 382;

/// A batch or a row group that fails after complete ones and an exhausted
/// ceiling of the binding each refuse the read, so no product exists.
#[test]
fn a_corrupt_late_batch_or_an_exhausted_limit_refuses_without_a_product() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let (parquet, arrow) = files(&parquet_binding, &arrow_binding)?;
    let stop = Cancellation::default();

    let schema = 8 + usize::try_from(i32::from_le_bytes(arrow[4..8].try_into()?))?;
    let end = arrow.len() - 8;
    let mut late = arrow[..end].to_vec();
    late.extend_from_slice(&arrow[schema..end - 8]);
    late.extend_from_slice(&arrow[end..]);
    let engine_arrow = engine(&stop, Amounts::PORTABLE).with_binding(&arrow_binding)?;
    assert!(useful(&engine_arrow, carrier("arrow"), &arrow).is_ok());
    let error = useful(&engine_arrow, carrier("arrow"), &late).expect_err("a truncated batch");
    let cause = codec_error(&error);
    // The sixth batch fails after five complete ones.
    assert_eq!((cause.code, cause.location.row), (Code::Type, Some(5)));

    let engine_parquet = engine(&stop, Amounts::PORTABLE).with_binding(&parquet_binding)?;
    assert!(useful(&engine_parquet, carrier("parquet"), ROW_GROUPS).is_ok());
    let mut late = ROW_GROUPS.to_vec();
    late[THIRD_GROUP] = 0;
    let error = useful(&engine_parquet, carrier("parquet"), &late).expect_err("a broken row group");
    let cause = codec_error(&error);
    // The page header of the first column fails, not the footer.
    let at = (
        cause.code,
        cause.location.field,
        cause.location.row,
        cause.reason,
    );
    assert_eq!(
        at,
        (Code::Type, Some(0), None, "malformed physical payload")
    );

    // An exhausted ceiling of the binding refuses the read.
    let mut small = Amounts::PORTABLE;
    small.set(Quantity::Rows, 2);
    for (token, bytes, from) in [
        ("parquet-1", &parquet, carrier("parquet")),
        ("arrow-ipc-1", &arrow, carrier("arrow")),
    ] {
        let limited = compile(token, EVENTS, &BINDINGS, small);
        let error = useful(
            &engine(&stop, Amounts::PORTABLE).with_binding(&limited)?,
            from,
            bytes,
        )
        .expect_err("an exhausted ceiling");
        assert_eq!(
            codec_error(&error).location.limit,
            Some(Quantity::Rows),
            "{token}"
        );
    }
    Ok(())
}

/// A declared input can exceed the file command's preset when both the
/// profile and the receiver grant that extent.
#[test]
fn physical_ceilings_are_set_by_the_receiver_and_the_profile() -> Outcome {
    let stop = Cancellation::default();
    let mut raised = Amounts::PORTABLE;
    for quantity in [Quantity::Input, Quantity::Decoded, Quantity::Product] {
        raised.set(quantity, 2 << 20);
    }
    // The writer and the reader that reopens its output both charge
    // the text of the whole table, including the other cells.
    raised.set(Quantity::Text, 2 * raised[Quantity::Input]);
    let bindings = [
        compile("parquet-1", EVENTS, &BINDINGS, raised),
        compile("arrow-ipc-1", EVENTS, &BINDINGS, raised),
    ];
    let mut rows = events();
    rows[0][3] = Cell::List(vec![Some("x".repeat(1 << 20))]);
    let pages = write(&bindings[0], &rows, false, &stop)?;
    assert!(pages.len() > Amounts::PORTABLE[Quantity::Input]);
    let converted = transcode("parquet", "arrow", &pages, &bindings, raised, &stop)?;
    assert_eq!(converted.primary, write(&bindings[1], &rows, false, &stop)?);
    let mut limited = raised;
    limited.set(Quantity::Input, pages.len() - 1);
    let error = transcode("parquet", "arrow", &pages, &bindings, limited, &stop)
        .expect_err("the receiver limits the physical extent");
    assert_eq!(
        error.downcast_ref::<isotrip_format::Code>(),
        Some(&isotrip_format::Code::Limit)
    );
    Ok(())
}

/// Two typed files of one table under bindings for `fields` and `other`.
fn disagreeing(fields: &str, other: &str, rows: &[Vec<Cell>]) -> Outcome<Error> {
    let (source, target) = (bound("parquet-1", fields), bound("arrow-ipc-1", other));
    let stop = Cancellation::default();
    let parquet = write(&source, rows, false, &stop)?;
    let engine = engine(&stop, Amounts::PORTABLE)
        .with_binding(&source)?
        .with_binding(&target)?;
    let converted = engine.convert(
        &carrier("parquet").into(),
        &parquet,
        &engine.endpoint("arrow")?,
        Preset::Useful,
    );
    let unit = engine.read(carrier("parquet"), &parquet)?;
    let exported = engine.export(&unit, &carrier("arrow").into(), Preset::Useful);
    assert_eq!(
        exported.as_ref().map_err(ToString::to_string).err(),
        converted.as_ref().map_err(ToString::to_string).err()
    );
    Ok(converted.expect_err("a target binding that changes the table"))
}

/// A target binding with another scale or another column order would change
/// the delivered values, so the typed transfer and the typed export refuse it
/// and name the column.
#[test]
fn a_typed_transfer_refuses_another_scale_or_column_order() -> Outcome {
    let scaled = |scale: &str| {
        format!(
            r#"[["id",["text"],"urn:test:id","Semantic"],
            ["v",["scaled","{scale}","-9999","9999"],"urn:test:v","Datatype"]]"#
        )
    };
    let rows = [vec![Cell::Text("A".into()), Cell::Scaled(150)]];
    let error = disagreeing(&scaled("2"), &scaled("3"), &rows)?;
    assert!(matches!(refusal(&error),
        TypedRefusal::Schema { format, field, .. } if *format == carrier("arrow") && field == "v"));

    let ordered = |first: &str, second: &str| {
        format!(
            r#"[["id",["text"],"urn:test:id","Semantic"],
            ["{first}",["text"],"urn:test:{first}","Semantic"],
            ["{second}",["text"],"urn:test:{second}","Semantic"]]"#
        )
    };
    let rows = [["A", "payer", "payee"]
        .map(|text| Cell::Text(text.into()))
        .to_vec()];
    let error = disagreeing(&ordered("from", "to"), &ordered("to", "from"), &rows)?;
    assert!(matches!(refusal(&error),
        TypedRefusal::Schema { format, field, .. } if *format == carrier("arrow") && field == "from"));
    Ok(())
}

/// A typed export to the other format records an overlay assertion of the
/// unit and refuses a record asset that its source file does not produce.
#[test]
fn a_typed_export_reports_an_overlay_and_refuses_a_forged_record_asset() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let (parquet, _) = files(&parquet_binding, &arrow_binding)?;
    let stop = Cancellation::default();
    let engine = engine(&stop, Amounts::PORTABLE)
        .with_binding(&parquet_binding)?
        .with_binding(&arrow_binding)?;
    let unit = engine.read(carrier("parquet"), &parquet)?;
    let limits = portable_limits().2.unit;
    let note = br#"<urn:x> <urn:note> "kept only in the overlay" ."#;
    let overlay = engine.read(Format::Rdf(isotrip_format::Alias::lookup("trig")?), note)?;
    let assets = unit.assets().to_vec();
    let overlaid = Unit::attach(overlay.explicit().clone(), assets, limits, &stop)?;
    let product = engine.export(&overlaid, &carrier("arrow").into(), Preset::Useful)?;
    let typed = &product.ledger.steps()[0];
    assert_eq!(typed.operation, Operation::Typed);
    assert_eq!(origins(typed, "unmapped-assertion"), [1]);

    let mut assets = unit.assets().to_vec();
    assets[1].source = b"id,value,when,names\r\nA,forged,,\r\n".to_vec();
    let forged = Unit::attach(unit.explicit().clone(), assets, limits, &stop)?;
    let error = engine
        .export(&forged, &carrier("arrow").into(), Preset::Useful)
        .expect_err("a forged record asset");
    assert!(error.to_string().contains("does not match the source file"));
    Ok(())
}

/// An archive returns its original Parquet file through `transcode`, which
/// declares no binding, because the operation needs only the read direction.
#[test]
fn an_archive_restores_its_parquet_file_without_a_binding() -> Outcome {
    let stop = Cancellation::default();
    let data = include_bytes!("../tests/list-v2.parquet");
    let archive = transcode("parquet", "itp", data, &[], Amounts::PORTABLE, &stop)?.primary;
    let restored = transcode("itp", "parquet", &archive, &[], Amounts::PORTABLE, &stop)?;
    assert_eq!(restored.primary, data);
    let last = restored.ledger.steps().last().map(|step| step.operation);
    assert_eq!(last, Some(Operation::Original));
    Ok(())
}

/// The `roots` and `store` members of a `transcode` command declare the
/// bindings, in the shapes of the profile command. Self-describing files
/// work without them. A cancelled compilation of the bindings reports the
/// code of the profile command.
#[test]
fn the_command_converts_arrow_ipc_and_parquet_under_declared_roots() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let (parquet, arrow) = files(&parquet_binding, &arrow_binding)?;
    let stop = Cancellation::default();
    let declared = [
        declaration("urn:test:parquet", "parquet-1", EVENTS),
        declaration("urn:test:arrow", "arrow-ipc-1", EVENTS),
    ];
    let pin =
        |(pin, _): &(Pin, Vec<u8>)| format!(r#"["{}","1","{}"]"#, pin.id, hex::encode(&pin.digest));
    let store: Vec<String> = declared
        .iter()
        .map(|entry| format!("[{},\"{}\"]", pin(entry), hex::encode(&entry.1)))
        .collect();
    let command = |from: &str, to: &str, bytes: &[u8], roots: &[&(Pin, Vec<u8>)]| {
        let roots: Vec<String> = roots.iter().map(|entry| pin(entry)).collect();
        let declared = format!(
            r#","roots":[{}],"store":[{}]"#,
            roots.join(","),
            store.join(",")
        );
        let declared = if roots.is_empty() {
            ""
        } else {
            declared.as_str()
        };
        let text = format!(
            r#"{{"op":"transcode","from":"{from}","to":"{to}","source":"{}"{declared}}}"#,
            hex::encode(bytes)
        );
        json::read(std::str::from_utf8(&execute(text.as_bytes(), &stop))?).map_err(Error::from)
    };
    let primary = |reply: &json::Value| -> Outcome<Vec<u8>> {
        let text = reply["primary"].as_str().ok_or("a primary")?;
        Ok(hex::decode_canonical(text).map_err(|_invalid| "hexadecimal primary")?)
    };

    let structural = command("arrow", "json", &arrow, &[])?;
    assert_eq!(structural["status"], "converted");
    let unbound = transcode("arrow", "json", &arrow, &[], Amounts::PORTABLE, &stop)?;
    assert_eq!(primary(&structural)?, unbound.primary);
    let cancelled = Cancellation::default();
    cancelled.cancel();
    let roots = json::read(&format!("[{}]", pin(&declared[1])))?;
    let entries = json::read(&format!("[{}]", store.join(",")))?;
    let refused = isotrip_exchange::bindings_in(
        roots,
        entries,
        &isotrip_format::Registry::default(),
        Amounts::PORTABLE,
        &cancelled,
    )
    .expect_err("a cancelled compilation");
    assert_eq!(refused.code, "E_CANCEL");

    let reply = command("arrow", "json", &arrow, &[&declared[1]])?;
    assert_eq!(reply["status"], "converted");
    let records = json::read(std::str::from_utf8(&primary(&reply)?)?)?;
    let ids: Vec<_> = records
        .as_array()
        .ok_or("records")?
        .iter()
        .map(|r| r["id"].as_str())
        .collect();
    assert_eq!(ids, [Some("A"), Some("B"), Some("C")]);

    let reply = command("parquet", "arrow", &parquet, &[&declared[0], &declared[1]])?;
    assert_eq!(reply["status"], "converted");
    let delivered = primary(&reply)?;
    let source = Source::from_bytes(Alias::lookup("arrow")?, &delivered);
    assert_eq!(read(&arrow_binding, source, false, &stop)?.rows(), events());
    Ok(())
}

static DECODES: AtomicUsize = AtomicUsize::new(0);

fn counting_reader(profile: &Profile, bytes: &[u8], stop: &Cancellation) -> Result<Typed, Error> {
    DECODES.fetch_add(1, Ordering::Relaxed);
    let projection = read(
        profile,
        Source::from_bytes(Alias::lookup("arrow")?, bytes),
        false,
        stop,
    )?;
    let fields = isotrip_format::Interpretation::binding(profile)
        .columns
        .to_vec();
    let (rows, dataset) = projection.into_rows_and_dataset();
    Ok(Typed {
        fields,
        rows,
        dataset: Some(dataset),
    })
}

#[test]
fn exporting_a_retained_table_requires_its_reader_even_with_cached_records() -> Outcome {
    let stop = Cancellation::default();
    let binding = bound("parquet-1", EVENTS);
    let (bytes, _) = files(&binding, &bound("arrow-ipc-1", EVENTS))?;
    let unit = engine(&stop, Amounts::PORTABLE).read(carrier("parquet"), &bytes)?;
    for receiver in [
        Engine::new(&stop),
        Engine::new(&stop).with_binding(&binding)?,
    ] {
        let error = receiver
            .export_view(
                &Carrier::unit(&unit, View::Explicit),
                &Format::matrix().into(),
                Preset::Useful,
            )
            .expect_err("missing reader");
        assert_eq!(
            refusal(&error),
            &TypedRefusal::Unsupplied {
                format: carrier("parquet"),
                direction: Direction::Read,
            }
        );
    }
    Ok(())
}

/// A host without a physical writer does not list that direction, and a
/// request for it is refused before any decoding.
#[test]
fn a_host_without_a_writer_advertises_and_serves_only_what_it_supplies() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let (_, arrow) = files(&parquet_binding, &arrow_binding)?;
    let stop = Cancellation::default();
    let host = Physical::new(Amounts::PORTABLE).reading(Alias::lookup("arrow")?, counting_reader);
    let engine = Engine::new(&stop)
        .with_physical(host)
        .with_binding(&arrow_binding)?
        .with_binding(&parquet_binding)?;
    let routes = engine.routes();
    assert_eq!(routes.len(), 1);
    assert_eq!(
        (
            routes[0].format.clone(),
            routes[0].direction,
            routes[0].binding_required
        ),
        (carrier("arrow"), Direction::Read, true)
    );
    let pins: Vec<_> = arrow_binding
        .closure()
        .iter()
        .map(|d| d.pin.clone())
        .collect();
    assert_eq!(routes[0].pins, pins);

    let before = DECODES.load(Ordering::Relaxed);
    let error = engine
        .convert(
            &carrier("arrow").into(),
            &arrow,
            &carrier("parquet").into(),
            Preset::Useful,
        )
        .expect_err("no Parquet writer");
    assert_eq!(
        refusal(&error),
        &TypedRefusal::Unsupplied {
            format: carrier("parquet"),
            direction: Direction::Write
        }
    );
    assert_eq!(DECODES.load(Ordering::Relaxed), before);
    Ok(())
}

/// The columns of the binding with a row that holds no cells, which has no
/// readable spelling.
#[expect(
    clippy::unnecessary_wraps,
    reason = "a physical function returns a result"
)]
fn cellless(profile: &Profile, _: &[u8], _: &Cancellation) -> Result<Typed, Error> {
    Ok(Typed {
        fields: isotrip_format::Interpretation::binding(profile)
            .columns
            .to_vec(),
        rows: vec![Vec::new()],
        dataset: None,
    })
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a physical function returns a result"
)]
fn rows_written(_: &Profile, rows: &[Vec<Cell>], _: &Cancellation) -> Result<Vec<u8>, Error> {
    Ok(format!("{} rows", rows.len()).into_bytes())
}

/// Two typed ends exchange rows directly. A row that no CSV or JSON document
/// can spell still reaches the writer, while a readable target refuses it.
#[test]
fn typed_ends_exchange_rows_without_a_readable_document() -> Outcome {
    let (parquet_binding, arrow_binding) =
        (bound("parquet-1", EVENTS), bound("arrow-ipc-1", EVENTS));
    let stop = Cancellation::default();
    let host = Physical::new(Amounts::PORTABLE)
        .matrices(vec![isotrip_matrix::installed().clone()])
        .reading(Alias::lookup("parquet")?, cellless)
        .writing(Alias::lookup("arrow")?, rows_written);
    let engine = Engine::new(&stop)
        .with_physical(host)
        .with_binding(&parquet_binding)?
        .with_binding(&arrow_binding)?;
    let product = engine.convert(
        &carrier("parquet").into(),
        b"PAR1",
        &engine.endpoint("arrow")?,
        Preset::Useful,
    )?;
    assert_eq!(product.primary, b"1 rows");
    let readable = engine
        .convert(
            &carrier("parquet").into(),
            b"PAR1",
            &engine.endpoint("csv")?,
            Preset::Useful,
        )
        .expect_err("a row without a readable spelling");
    assert_eq!(readable.to_string(), "columnar row width mismatch");
    Ok(())
}

/// Missing asset readers withdraw only the routes that need them.
#[test]
fn discovery_obeys_the_file_readers_of_the_context() -> Outcome {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    for missing in ["asset-01", "asset-02"] {
        let mut context = Context::portable(&stop, &store, &[], &[]);
        if missing == "asset-01" {
            context.file.unit.tree = None;
        } else {
            context.file.unit.matrix = None;
        }
        let reply = context.discover()?;
        let reply = json::read(std::str::from_utf8(&reply)?)?;
        let routes = reply["routes"].as_array().expect("routes");
        assert!(routes.iter().any(|r| r[0] == "itp-copy-1"));
        assert!(routes.iter().all(|r| r[1] != missing && r[2] != missing));
    }
    Ok(())
}

/// Discovery lists the physical directions of the build, which need a binding
/// and which can read a self-describing file without one.
#[test]
fn discovery_lists_each_direction_with_its_binding_requirement() -> Outcome {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let reply = Context::portable(&stop, &store, &[], &[]).discover()?;
    let reply = json::read(std::str::from_utf8(&reply)?)?;
    let listed: Vec<_> = reply["columnar"]
        .as_array()
        .expect("physical directions")
        .iter()
        .map(|d| {
            (
                d["format"].as_str().expect("format"),
                d["direction"].as_str().expect("direction"),
                d["binding"].as_str().expect("binding"),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("parquet", "read", "optional"),
            ("parquet", "write", "optional"),
            ("arrow", "read", "optional"),
            ("arrow", "write", "optional"),
        ]
    );
    Ok(())
}

/// The selection of the columns of `FLAT` from `TRIG`, one row per subject.
const SELECT_FLAT: &str = "SELECT ?s ?id ?value ?when WHERE { ?s <urn:test:id> ?id ; \
    <urn:test:when> ?when . OPTIONAL { ?s <urn:test:value> ?value } }";

/// One supplied binding that selects each column of `FLAT` from the variable
/// of its name.
fn flat_binding(source: &str) -> [SuppliedBinding; 1] {
    [SuppliedBinding {
        terms: crate::convert::RecordTerms::default(),
        id: "flat".into(),
        order: 1,
        source: source.into(),
        base: None,
        template: "CONSTRUCT { ?s <urn:test:id> ?id }".into(),
        selected: ["id", "value", "when"]
            .map(|field| Selected {
                field: field.into(),
                subject: "s".into(),
                value: field.into(),
            })
            .to_vec(),
        drops: vec![],
        residue: vec![],
        proofs: vec![],
        diagnostics: vec![],
    }]
}

/// The predicates of `TRIG`.
fn flat_schema() -> Schema {
    Schema::new(["id", "value", "when"].map(|name| format!("urn:test:{name}")))
}

/// Prepare the supplied `source` for Parquet under `preset` and `bytes`.
fn supplied_plan(
    engine: &Engine<'_>,
    source: &str,
    preset: Preset,
    bytes: usize,
) -> Outcome<Prepared> {
    let (bindings, schema, target) = (
        flat_binding(source),
        flat_schema(),
        engine.endpoint("parquet")?,
    );
    let mut limits = portable_limits().0;
    limits.bytes = bytes;
    engine.prepare_supplied(&Supplied {
        bindings: &bindings,
        schema: &schema,
        selection: View::Expanded,
        dependencies: &[],
        target: &target,
        preset,
        limits,
        ceilings: QueryLimits {
            fuel: 1_000_000,
            answers: 1_000,
            cells: 100_000,
        },
        flow: Flow::Forward,
    })
}

/// Run the plan of [`supplied_plan`] over `unit`.
fn run_supplied(
    engine: &Engine<'_>,
    unit: &Unit,
    source: &str,
    preset: Preset,
    bytes: usize,
) -> Outcome<Execution> {
    let plan = supplied_plan(engine, source, preset, bytes)?;
    engine.execute(&plan, &Carrier::unit(unit, View::Expanded), preset)
}

/// Prepare `columns` for `target` over the predicates of `schema`, with the
/// byte limit `bytes`.
fn direct_plan(
    engine: &Engine<'_>,
    (columns, schema): (&[Column], &Schema),
    target: &str,
    (selection, preset): (View, Preset),
    bytes: usize,
) -> Outcome<Prepared> {
    let mut limits = portable_limits().0;
    limits.bytes = bytes;
    engine.prepare(&Mapping {
        columns,
        resolution: Resolution::default(),
        schema,
        selection,
        dependencies: &[],
        target: &engine.endpoint(target)?,
        preset,
        limits,
        flow: Flow::Forward,
    })
}

/// Prepare `columns` for Parquet with the byte limit `bytes`, and run the plan
/// over `unit`.
fn run_direct(
    engine: &Engine<'_>,
    unit: &Unit,
    columns: &[Column],
    bytes: usize,
) -> Outcome<Execution> {
    let scope = (View::Expanded, Preset::Useful);
    let plan = direct_plan(engine, (columns, &flat_schema()), "parquet", scope, bytes)?;
    engine.execute(&plan, &Carrier::unit(unit, View::Expanded), Preset::Useful)
}

/// The columns of `FLAT`, each reading the property of its name.
fn flat_columns() -> Vec<Column> {
    ["id", "value", "when"]
        .map(|name| Column::forward(name, &format!("urn:test:{name}")))
        .to_vec()
}

/// A client of the facade writes a typed file from supplied bindings through
/// the shared document engine, and the file reopens to the typed rows that the
/// direct mapping writes.
#[test]
fn a_supplied_plan_writes_typed_rows_through_the_shared_engine() -> Outcome {
    let stop = Arc::new(Cancellation::default());
    let binding = bound("parquet-1", FLAT);
    let engine = shared_engine(&stop, Amounts::PORTABLE).with_binding(&binding)?;
    let unit = mapped_unit(&engine, TRIG)?;
    let execution = run_supplied(
        &engine,
        &unit,
        SELECT_FLAT,
        Preset::Useful,
        portable_limits().0.bytes,
    )?;
    let reopened = read(
        &binding,
        Source::from_bytes(Alias::lookup("parquet")?, &execution.product.primary),
        false,
        &stop,
    )?;
    assert_eq!(reopened.rows(), flat_rows());
    assert_eq!(
        execution.product.ledger.steps()[0].operation,
        Operation::Typed
    );
    Ok(())
}

/// A supplied plan whose selection has no solution still accounts for every
/// assertion of the dataset, so a strict request is refused and a sidecar
/// request attaches its witness.
#[test]
fn every_assertion_is_charged_when_no_solution_reaches_a_typed_target() -> Outcome {
    let stop = Arc::new(Cancellation::default());
    let binding = bound("parquet-1", FLAT);
    let engine = shared_engine(&stop, Amounts::PORTABLE).with_binding(&binding)?;
    let unit = mapped_unit(&engine, TRIG)?;
    let none = SELECT_FLAT.replace("<urn:test:id>", "<urn:test:absent>");
    let bytes = portable_limits().0.bytes;

    let error =
        run_supplied(&engine, &unit, &none, Preset::Strict, bytes).expect_err("a strict request");
    let refused = error
        .downcast_ref::<Refusal>()
        .expect("a refusal with evidence");
    assert_eq!(refused.code, "E_LOSS");

    let product = run_supplied(&engine, &unit, &none, Preset::Sidecar, bytes)?.product;
    assert!(product.witness.is_some());
    assert_eq!(
        origins(&product.ledger.steps()[0], "unmapped-assertion"),
        [1, 2, 3, 4, 5]
    );
    Ok(())
}

/// A plan whose byte limit is below the size of its typed file releases no
/// file, and the refusal names the limit that ran out, for a direct plan and
/// for a supplied one.
#[test]
fn a_byte_limit_below_the_file_size_refuses_the_typed_file() -> Outcome {
    let stop = Arc::new(Cancellation::default());
    let binding = bound("parquet-1", FLAT);
    let engine = shared_engine(&stop, Amounts::PORTABLE).with_binding(&binding)?;
    let unit = mapped_unit(&engine, TRIG)?;
    let columns = flat_columns();
    let bytes = portable_limits().0.bytes;
    let direct = run_direct(&engine, &unit, &columns, bytes)?
        .product
        .primary
        .len();
    let supplied = run_supplied(&engine, &unit, SELECT_FLAT, Preset::Useful, bytes)?
        .product
        .primary
        .len();
    for (size, error) in [
        (
            direct,
            run_direct(&engine, &unit, &columns, direct - 1).expect_err("a direct plan"),
        ),
        (
            supplied,
            run_supplied(&engine, &unit, SELECT_FLAT, Preset::Useful, supplied - 1)
                .expect_err("a supplied plan"),
        ),
    ] {
        assert_eq!(
            error.to_string(),
            format!(
                "byte limit exceeded: the parquet file has {size} bytes and the plan allows {}",
                size - 1
            )
        );
    }
    Ok(())
}

/// A plan prepared under one binding refuses to run in an engine that holds
/// another, and preparation refuses columns whose names differ from the
/// binding's or a fixed value that its column cannot hold.
#[test]
fn a_plan_refuses_another_binding_or_columns_the_binding_does_not_hold() -> Outcome {
    let stop = Arc::new(Cancellation::default());
    let binding = bound("parquet-1", FLAT);
    let engine = shared_engine(&stop, Amounts::PORTABLE).with_binding(&binding)?;
    let unit = mapped_unit(&engine, TRIG)?;
    let (schema, target) = (flat_schema(), engine.endpoint("parquet")?);
    let columns = flat_columns();
    let plan = engine.prepare(&Mapping {
        columns: &columns,
        resolution: Resolution::default(),
        schema: &schema,
        selection: View::Expanded,
        dependencies: &[],
        target: &target,
        preset: Preset::Useful,
        limits: portable_limits().0,
        flow: Flow::Forward,
    })?;
    let other = bound(
        "parquet-1",
        &FLAT.replace(r#""scaled","2""#, r#""scaled","3""#),
    );
    let elsewhere = shared_engine(&stop, Amounts::PORTABLE).with_binding(&other)?;
    let error = elsewhere
        .execute(&plan, &Carrier::unit(&unit, View::Expanded), Preset::Useful)
        .expect_err("another binding");
    assert_eq!(
        error.downcast_ref::<Mismatch>(),
        Some(&Mismatch::Binding {
            format: carrier("parquet")
        })
    );

    let renamed = [
        Column::forward("name", "urn:test:id"),
        Column::forward("value", "urn:test:value"),
        Column::forward("when", "urn:test:when"),
    ];
    let unheld = [
        Column::forward("id", "urn:test:id"),
        Column::fixed("value", "abc"),
        Column::forward("when", "urn:test:when"),
    ];
    for (columns, reason) in [
        (&renamed, "the names or their order differ"),
        (&unheld, "a fixed value that the column type cannot hold"),
    ] {
        let error = run_direct(&engine, &unit, columns, portable_limits().0.bytes)
            .expect_err("columns the binding does not hold");
        assert_eq!(
            refusal(&error),
            &TypedRefusal::Fields {
                format: carrier("parquet"),
                reason
            }
        );
    }
    // The writer of a typed target applies the type of the column, so a fixed
    // value may spell it another way.
    let respelled = [
        Column::forward("id", "urn:test:id"),
        Column::fixed("value", "1.5").converting(crate::convert::Kind::Scaled {
            scale: 2,
            low: -999,
            high: 999,
        }),
        Column::forward("when", "urn:test:when"),
    ];
    let written = run_direct(&engine, &unit, &respelled, portable_limits().0.bytes)?;
    let read = engine.convert(
        &carrier("parquet").into(),
        &written.product.primary,
        &Format::tree().into(),
        Preset::Useful,
    )?;
    let records = json::read(std::str::from_utf8(&read.primary)?)?;
    assert_eq!(records[0]["value"], "1.50");
    Ok(())
}

/// The mappings of this suite to a typed file, the mappings of a table unit in
/// each view and authorization, and the mappings of a list under the installed
/// table definition keep the identities that they have where no plan can state a
/// table definition. The unit tests of `isotrip-convert` hold the others.
#[test]
fn a_mapping_that_reads_no_list_from_text_keeps_its_identity() -> Outcome {
    let stop = Arc::new(Cancellation::default());
    let (parquet, arrow) = (bound("parquet-1", FLAT), bound("arrow-ipc-1", FLAT));
    let engine = shared_engine(&stop, Amounts::PORTABLE)
        .with_binding(&parquet)?
        .with_binding(&arrow)?;
    let bytes = portable_limits().0.bytes;
    let useful = (View::Expanded, Preset::Useful);
    let mut made = Vec::new();
    let mut keep = |name: String, plan: &Prepared| {
        made.push(format!("{name} {}", hex::encode(&plan.identity())));
    };

    let (columns, schema) = (flat_columns(), flat_schema());
    let mut fixed = columns.clone();
    fixed[1] = Column::fixed("value", "1.5").converting(crate::convert::Kind::Scaled {
        scale: 2,
        low: -999,
        high: 999,
    });
    let unit = mapped_unit(&engine, TRIG)?;
    let direct = run_direct(&engine, &unit, &columns, bytes)?.product.primary;
    let supplied = run_supplied(&engine, &unit, SELECT_FLAT, Preset::Useful, bytes)?
        .product
        .primary;
    for (name, columns, target, bytes) in [
        ("parquet", &columns, "parquet", bytes),
        ("parquet-bytes", &columns, "parquet", direct.len() - 1),
        ("parquet-fixed", &fixed, "parquet", bytes),
        ("arrow", &columns, "arrow", bytes),
    ] {
        let plan = direct_plan(&engine, (columns, &schema), target, useful, bytes)?;
        keep(name.into(), &plan);
    }
    let absent = SELECT_FLAT.replace("<urn:test:id>", "<urn:test:absent>");
    for (name, source, preset, bytes) in [
        ("supplied", SELECT_FLAT, Preset::Useful, bytes),
        (
            "supplied-bytes",
            SELECT_FLAT,
            Preset::Useful,
            supplied.len() - 1,
        ),
        ("supplied-strict", &absent, Preset::Strict, bytes),
        ("supplied-sidecar", &absent, Preset::Sidecar, bytes),
    ] {
        keep(name.into(), &supplied_plan(&engine, source, preset, bytes)?);
    }

    // A table unit holds a null and a list, and its mapping reads neither.
    let events = bound("parquet-1", EVENTS);
    let arrow = unit_target()?;
    let engine = shared_engine(&stop, Amounts::PORTABLE)
        .with_binding(&events)?
        .with_binding(&arrow)?;
    let source = write(&events, &self::events(), false, &stop)?;
    let unit = engine.read(carrier("parquet"), &source)?;
    for (view, data) in [
        (View::Explicit, unit.explicit()),
        (View::Expanded, unit.expanded()),
    ] {
        let schema = Schema::of(data);
        for (target, preset) in [
            ("csv", Preset::Useful),
            ("csv", Preset::Archive),
            ("arrow", Preset::Useful),
            ("arrow", Preset::Archive),
        ] {
            let scope = (view, preset);
            let plan = direct_plan(&engine, (&columns, &schema), target, scope, bytes)?;
            keep(format!("unit-{target}-{view:?}-{preset:?}"), &plan);
        }
    }

    let listed = bound("parquet-1", LISTED);
    let engine = shared_engine(&stop, Amounts::PORTABLE).with_binding(&listed)?;
    for target in ["parquet", "csv"] {
        let (columns, schema) = (listed_columns(), listed_schema());
        let plan = direct_plan(&engine, (&columns, &schema), target, useful, bytes)?;
        keep(format!("list-{target}"), &plan);
    }
    assert_eq!(made, IDENTITIES);
    Ok(())
}

/// The identities of `a_mapping_that_reads_no_list_from_text_keeps_its_identity`.
const IDENTITIES: [&str; 18] = [
    "parquet 48e6fcd030fea09f1f7a077e64cae2be56783f21c796b2e6e59f031df428df0b",
    "parquet-bytes 34d76cc5725a8d1821d6abb53c6ea7ab76ff007fa225fc1cb1f216a7c604a954",
    "parquet-fixed a7e75c6cabbf0dc83f435ece4cd8eea161aae2e87d539954f1f251986bc1e39c",
    "arrow 7526370d1aba2e9a7c4596daaaba47b9c1e69352a8cd7a79ae1ecc29de39c397",
    "supplied 219d6ca59f364bbcc0cac16cfb187bacac19adbc2868850e29809627e02d8a99",
    "supplied-bytes 4c368fb8b48c4322991f9fb9676815638652dfbe0cadc27a42fc83b1b7afc44f",
    "supplied-strict 389d5aaafb9afe3bc13aec8f1989c8afcb8778b325e8da65f62c048e8bb39fbd",
    "supplied-sidecar d6c538ce1731c900d98eb964786049ebf67eb47712c73b14f9cd571e15099a9e",
    "unit-csv-Explicit-Useful b21138d00d2a14a82c672c1ca6d249191e5eedba1be12eacfd3fe558332bcf04",
    "unit-csv-Explicit-Archive 770808622e4fa4abd690e96f9e41ad7fab595ed4504265aea9e2a4b59c7f26db",
    "unit-arrow-Explicit-Useful 8a73296b390dfa55c3f39895a6eeb33ff69c0182337282149a801581fdfdbdec",
    "unit-arrow-Explicit-Archive f038721bff85b7dd10d57346e7299af61ea84b9ec88f457f5b1c207c4356133a",
    "unit-csv-Expanded-Useful 22b7087f6dd315a6257b88b36271286e1f2b7b1b8f499e6e625f639a125dbd1f",
    "unit-csv-Expanded-Archive bec449c9811bfeae0dd721a362f4630e4f8b35d6e0906d0fde0718efdc4b4dbe",
    "unit-arrow-Expanded-Useful b6638677f49da090f74993f117edabcf32acd44f22c2f3a96db58f9c58c38294",
    "unit-arrow-Expanded-Archive 493d3c10aefe92984dc750f0f3fa699420b9c03c4e16fe942b615b78f3d2cbb7",
    "list-parquet 2aab42da1b2046b020c909d7f5964f77c6a4ffed29ffc8042d5f83a458988e97",
    "list-csv e6a5ff355be18b195db6089b673b4ea51c38b312a906e00498a289d3cf089a8a",
];

/// The declared columns of the Arrow file that a table unit maps to.
const UNIT_TARGET: &str = r#"{"language":"isotrip-profile-1","id":"urn:probe:arrow-ipc-1","revision":"1","imports":[],"base":"https://example.org/t/","key":"id","codec":"arrow-ipc-1","fields":[["id",["text"],"urn:test:id","Semantic"],
["value",["nullable",["scaled","2","-999","999"]],"urn:test:value","Datatype"],
["when",["utc"],"urn:test:when","Contextual"]]}"#;

fn unit_target() -> Outcome<Profile> {
    let bytes = UNIT_TARGET.as_bytes().to_vec();
    let pin = Pin {
        id: "urn:probe:arrow-ipc-1".into(),
        revision: "1".into(),
        digest: Sha256::digest(&bytes),
    };
    let store = Store::from([(pin.clone(), bytes)]);
    let (limits, stop) = (Amounts::PORTABLE, Cancellation::default());
    Ok(Profile::compile(
        &pin, &store, &BINDINGS, None, limits, &stop,
    )?)
}

const LISTED: &str = r#"[
    ["id",["text"],"urn:test:id","Semantic"],
    ["names",["nullable",["sequence",["nullable",["text"]]]],"urn:test:names","Structural"]
]"#;

fn listed_columns() -> [Column; 2] {
    [
        Column::forward("id", "urn:test:id"),
        Column::forward("names", "urn:test:names").converting(crate::convert::Kind::List),
    ]
}

fn listed_schema() -> Schema {
    Schema::new(["id", "names"].map(|name| format!("urn:test:{name}")))
}

/// A plan of supplied bindings states no type for its columns. The columns of
/// its typed target still read a list as the table definition states, so the
/// plan runs under that definition alone.
#[test]
fn a_supplied_plan_that_reads_a_list_runs_under_its_table_definition_alone() -> Outcome {
    let stop = Arc::new(Cancellation::default());
    let pin = include_bytes!("../../../examples/definitions/table-unit-spelled.pin");
    let pin: Pin = isotrip_format::unpack(pin, pin.len())?;
    let data = include_bytes!("../../../examples/definitions/table-unit-spelled.cbor");
    let store = Store::from([(pin.clone(), data.to_vec())]);
    let mut registry = isotrip_format::Registry::default();
    registry.select_table(&pin, &store, &mut Amounts::PORTABLE.clone(), &stop)?;
    let listed = bound("parquet-1", LISTED);
    let installed = shared_engine(&stop, Amounts::PORTABLE).with_binding(&listed)?;
    let host = Physical::new(Amounts::PORTABLE)
        .datasets(isotrip_rdf::installed().to_vec())
        .tables(registry.table())
        .writing(Alias::lookup("parquet")?, |_, rows, _| {
            Ok(format!("{rows:?}").into_bytes())
        });
    let stated = Engine::shared(&stop)
        .with_physical(host)
        .with_binding(&listed)?;
    let unit = mapped_unit(
        &installed,
        r#"<urn:r:1> <urn:test:id> "A" ; <urn:test:names> "a|-" ."#,
    )?;
    let mut bindings = flat_binding(
        "SELECT ?s ?id ?names WHERE { ?s <urn:test:id> ?id ; <urn:test:names> ?names }",
    );
    bindings[0].selected.remove(2);
    bindings[0].selected[1].field = "names".into();
    bindings[0].selected[1].value = "names".into();
    let prepare = |engine: &Engine<'_>| {
        engine.prepare_supplied(&Supplied {
            bindings: &bindings,
            schema: &listed_schema(),
            selection: View::Expanded,
            dependencies: &[],
            target: &engine.endpoint("parquet")?,
            preset: Preset::Useful,
            limits: portable_limits().0,
            ceilings: QueryLimits {
                fuel: 1_000_000,
                answers: 1_000,
                cells: 100_000,
            },
            flow: Flow::Forward,
        })
    };
    let (reads, refuses) = (prepare(&stated)?, prepare(&installed)?);
    assert_ne!(reads.identity(), refuses.identity());
    // The plan holds the pin itself, and only the text of the pin is beside it.
    assert_eq!(
        reads.retained_bytes() - refuses.retained_bytes(),
        pin.id.len() + pin.revision.len()
    );
    let input = Carrier::unit(&unit, View::Expanded);
    stated.execute(&reads, &input, Preset::Useful)?;
    for (engine, plan) in [(&installed, &reads), (&stated, &refuses)] {
        let error = engine
            .execute(plan, &input, Preset::Useful)
            .expect_err("a plan of another table definition");
        assert_eq!(
            error.downcast_ref::<Mismatch>(),
            Some(&Mismatch::Binding {
                format: carrier("parquet")
            })
        );
    }
    Ok(())
}

/// A mapping without a list has one identity and one product under a table
/// definition that reads lists and under the installed one, and each engine
/// runs the plan of the other.
#[test]
fn a_mapping_without_a_list_runs_alike_under_a_definition_that_reads_lists() -> Outcome {
    let stop = Arc::new(Cancellation::default());
    let pin = include_bytes!("../../../examples/definitions/table-unit-spelled.pin");
    let pin: Pin = isotrip_format::unpack(pin, pin.len())?;
    let data = include_bytes!("../../../examples/definitions/table-unit-spelled.cbor");
    let store = Store::from([(pin.clone(), data.to_vec())]);
    let mut registry = crate::host::operations();
    registry.select_table(&pin, &store, &mut Amounts::PORTABLE.clone(), &stop)?;
    let flat = bound("parquet-1", FLAT);
    let installed = shared_engine(&stop, Amounts::PORTABLE).with_binding(&flat)?;
    let host = crate::physical(registry, Amounts::PORTABLE)?;
    let stated = Engine::shared(&stop)
        .with_physical(host)
        .with_binding(&flat)?;
    let unit = mapped_unit(&installed, TRIG)?;
    let input = Carrier::unit(&unit, View::Expanded);
    let (columns, schema) = (flat_columns(), flat_schema());
    let (scope, bytes) = ((View::Expanded, Preset::Useful), portable_limits().0.bytes);
    for target in ["parquet", "csv"] {
        let plan = |engine| direct_plan(engine, (&columns, &schema), target, scope, bytes);
        let plans = [plan(&installed)?, plan(&stated)?];
        assert_eq!(plans[0].identity(), plans[1].identity(), "{target}");
        let expected = installed.execute(&plans[0], &input, Preset::Useful)?;
        for plan in &plans {
            for engine in [&installed, &stated] {
                let run = engine.execute(plan, &input, Preset::Useful)?;
                assert_eq!(run.product.primary, expected.product.primary, "{target}");
            }
        }
    }
    Ok(())
}

/// A declaration member that is `null` counts as absent, as every optional
/// member of a command does: two nulls declare nothing, and one member
/// beside a null is one member without the other.
#[test]
fn a_null_declaration_member_counts_as_absent() -> Outcome {
    let stop = Cancellation::default();
    let source = hex::encode(br#"[{"a":"1"}]"#);
    let reply = |members: &str| -> Outcome<json::Value> {
        let text = format!(
            r#"{{"op":"transcode","from":"json","to":"csv","source":"{source}"{members}}}"#
        );
        json::read(std::str::from_utf8(&execute(text.as_bytes(), &stop))?).map_err(Error::from)
    };
    let plain = reply("")?;
    assert_eq!(plain["status"], "converted");
    assert_eq!(reply(r#","roots":null,"store":null"#)?, plain);
    for one in [
        r#","roots":[],"store":null"#,
        r#","roots":null,"store":[]"#,
        r#","roots":[]"#,
    ] {
        assert_eq!(reply(one)?["error"]["code"], "E_BIND", "{one}");
    }
    Ok(())
}
