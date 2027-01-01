// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Independent closure, logical row and `TriG` evidence for language 1.

use super::*;
use isotrip_model::{ComparisonLimits, Limits, datasets_equal};
use purrdf_lex::json;
use thin_rust_hex as hex;
use thin_rust_sha2::Sha256;

const ROWS: &str = include_str!("../../../profiles/climate/rows.json");
const EXPECTED: &str = include_str!("../../../profiles/climate/expected.trig");
const COMPARE: ComparisonLimits = ComparisonLimits {
    input: Limits {
        items: 100_000,
        bytes: 1 << 20,
    },
    label_bytes: 1 << 20,
    credit: 1 << 20,
};

fn catalog() -> Store {
    let catalog =
        json::read(include_str!("../../../profiles/climate/catalog.json")).expect("catalog");
    let mut store = Store::new();
    for item in catalog.as_array().expect("entries") {
        let pair = item.as_array().expect("filename and pin");
        let file = pair[0].as_str().expect("filename");
        let pin = pair[1].as_array().expect("pin");
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../profiles/climate")
                .join(file),
        )
        .expect("authorized fixture");
        let pin = Pin {
            id: pin[0].as_str().expect("id").into(),
            revision: pin[1].as_str().expect("revision").into(),
            digest: hex::decode_32_canonical(pin[2].as_str().expect("digest"))
                .expect("lowercase hex"),
        };
        store.insert(pin, bytes);
    }
    store
}

fn root(store: &Store, name: &str) -> Pin {
    store
        .keys()
        .find(|p| p.id == format!("https://example.org/climate/{name}"))
        .expect("root")
        .clone()
}

fn bindings(name: &str) -> [Binding; 2] {
    let codec = Alias::lookup(name).expect("installed carrier");
    [Direction::Read, Direction::Write].map(|direction| Binding {
        codec: codec.clone(),
        direction,
    })
}

fn compile(name: &str, limits: Amounts, stop: &Cancellation) -> Result<Profile> {
    let store = catalog();
    let codec = if name == "arrow" { "arrow" } else { "parquet" };
    Profile::compile(
        &root(&store, name),
        &store,
        &bindings(codec),
        None,
        limits,
        stop,
    )
}

fn source(text: &str, codec: Alias) -> Source<'_> {
    Source {
        bytes: text.as_bytes(),
        digest: Sha256::digest(text.as_bytes()),
        codec,
    }
}

fn project(
    profile: &Profile,
    text: &str,
    require: bool,
    stop: &Cancellation,
) -> Result<Projection> {
    profile
        .open(source(text, profile.codec()), stop)?
        .project_json(require)
}

fn trig(text: &str) -> Arc<purrdf_core::RdfDataset> {
    purrdf_rdf::parse_dataset(text.as_bytes(), "application/trig", None).expect("independent TriG")
}

#[test]
fn carriers_preserve_the_semantic_view_but_have_separate_authority() {
    let stop = Cancellation::default();
    let parquet = compile("parquet", Amounts::PORTABLE, &stop).expect("Parquet");
    let arrow = compile("arrow", Amounts::PORTABLE, &stop).expect("Arrow");
    assert_eq!(
        arrow.closure()[0].pin.id,
        "https://example.org/climate/arrow-carrier"
    );
    assert_eq!(arrow.closure()[2].imports, [0, 1]);
    let left = project(&parquet, ROWS, true, &stop).expect("all premises");
    let right = project(&arrow, ROWS, true, &stop).expect("same domain");
    assert!(!left.same_authority(&right));
    assert!(left.view_equal(&right, COMPARE, &stop).expect("comparison"));
    assert_eq!(left.charges()[Quantity::Quads], 49);
    assert_eq!(left.charges()[Quantity::Cells], 30);
    assert_eq!(left.facts().len(), 10);
    assert_eq!(left.assessments()[0].state, State::Supported);
    assert_eq!(left.assessments()[0].premise, Some(0));
    assert_eq!(left.rows()[0][2], Cell::Utc(1_780_315_200_000));
    assert_eq!(left.rows()[0][14], Cell::Null);
    assert_eq!(left.rows()[1][14], Cell::List(vec![]));
    let expected = trig(EXPECTED);
    assert!(
        datasets_equal(left.dataset().as_ref(), expected.as_ref(), COMPARE, &stop)
            .expect("expected view")
    );
    let returned = arrow.recover(&expected, true, &stop).expect("regenerate");
    assert_eq!(returned.rows(), left.rows());
    assert!(returned.same_authority(&right));
}

#[test]
fn inverse_requires_exact_evidence_in_both_graphs() {
    let stop = Cancellation::default();
    let profile = compile("parquet", Amounts::PORTABLE, &stop).expect("profile");
    for change in [
        EXPECTED.replace("gmeow:assessedOver c:data ;", ""),
        EXPECTED.replace("289.300", "289.30"),
        EXPECTED.replace("289.300", "4294967585.300"),
        EXPECTED.replace("p:index 1", "p:index 3"),
        EXPECTED.replace("logic:InfoSupported", "logic:InfoNeither"),
        format!("{EXPECTED}\n<urn:extra> {{ }}"),
        format!("{EXPECTED}\nc:data {{ c:x c:y c:z . }}"),
    ] {
        assert_eq!(
            profile
                .recover(&trig(&change), false, &stop)
                .expect_err("damaged RDF")
                .code,
            Code::Evidence
        );
    }
}

#[test]
fn missing_premises_do_not_contradict_claims() {
    let stop = Cancellation::default();
    let profile = compile("parquet", Amounts::PORTABLE, &stop).expect("profile");
    for (sample, state, link) in [
        (ROWS.replace("\"C\"", "null"), State::Neither, Some(0)),
        (
            ROWS.replace("\"M\",\"C-applies\"", "\"missing\",\"C-applies\""),
            State::Neither,
            None,
        ),
        (ROWS.replace("289300", "289500"), State::Opposed, Some(0)),
    ] {
        let projected = project(&profile, &sample, false, &stop).expect("assessment");
        let assessment = &projected.assessments()[0];
        assert_eq!((assessment.state, assessment.premise), (state, link));
        assert_eq!(projected.charges()[Quantity::Lookups], 1);
        let e = project(&profile, &sample, true, &stop).expect_err("support required");
        assert_eq!(
            (e.code, e.phase, e.location.row),
            (Code::Constraint, Phase::Inference, Some(1))
        );
    }
}

#[test]
fn all_cells_and_constraints_are_checked_before_inference() {
    let stop = Cancellation::default();
    let profile = compile("arrow", Amounts::PORTABLE, &stop).expect("profile");
    for (sample, code) in [
        (ROWS.replace("289125", "270999"), Code::Type),
        (ROWS.replace("289300", "0289300"), Code::Type),
        (ROWS.replace("retrieval", "missing"), Code::Type),
        (ROWS.replace("12:05", "12:00"), Code::Constraint),
        (ROWS.replace("\"E\"", "\"M\""), Code::Constraint),
        (ROWS.replace("\"A\"", "\"B\""), Code::Constraint),
    ] {
        assert_eq!(
            project(&profile, &sample, false, &stop)
                .expect_err("violation")
                .code,
            code
        );
    }
    let mut rows = project(&profile, ROWS, true, &stop)
        .expect("logical table")
        .rows()
        .to_vec();
    rows[0][2] = Cell::Utc(1_780_315_200_001);
    let e = profile
        .validate_output(rows, 0, false, &stop)
        .expect_err("fractional second");
    assert_eq!(
        (e.code, e.location.row, e.location.field),
        (Code::Type, Some(0), Some(2))
    );
}

#[test]
fn pin_authority_and_direction_precede_source_interpretation() {
    let stop = Cancellation::default();
    let mut store = catalog();
    let pin = root(&store, "parquet");
    let write = [Binding {
        codec: Alias::lookup("parquet").expect("installed carrier"),
        direction: Direction::Write,
    }];
    let profile =
        Profile::compile(&pin, &store, &write, None, Amounts::PORTABLE, &stop).expect("write only");
    let mut input = source(
        "invalid",
        Alias::lookup("parquet").expect("installed carrier"),
    );
    input.digest = [0; 32];
    assert_eq!(
        profile
            .open(input.clone(), &stop)
            .expect_err("unavailable read")
            .code,
        Code::Capability
    );
    let profile = compile("parquet", Amounts::PORTABLE, &stop).expect("read");
    assert_eq!(
        profile
            .open(input, &stop)
            .expect_err("substituted source")
            .code,
        Code::Bind
    );
    let domain = root(&store, "domain");
    store.get_mut(&domain).expect("domain").push(b' ');
    let e = Profile::compile(&pin, &store, &write, None, Amounts::PORTABLE, &stop)
        .expect_err("substituted parent");
    assert_eq!((e.code, &*e.pin), (Code::Bind, &domain));
    store.remove(&domain);
    assert_eq!(
        Profile::compile(&pin, &store, &write, None, Amounts::PORTABLE, &stop)
            .expect_err("missing")
            .code,
        Code::Bind
    );
    for name in ["conflict", "disjoint"] {
        assert_eq!(
            compile(name, Amounts::PORTABLE, &stop)
                .expect_err("incompatible parents")
                .code,
            Code::Conflict
        );
    }
}

const OTHER: &str = r#"{
    "language":"isotrip-profile-1","revision":"1","id":"urn:stock","imports":[],
    "base":"https://example.org/stock/","codec":"arrow-ipc-1","key":"sku",
    "fields":[["sku",["text"],"urn:sku","Semantic"],
              ["change",["scaled","0","-50","60"],"urn:change","Datatype"],
              ["tags",["nullable",["sequence",["nullable",["text"]]]],"urn:tags","Structural"],
              ["when",["utc"],"urn:when","Contextual"]]
}"#;

fn insert(store: &mut Store, id: &str, body: &str) -> Pin {
    let pin = Pin {
        id: id.into(),
        revision: "1".into(),
        digest: Sha256::digest(body.as_bytes()),
    };
    store.insert(pin.clone(), body.as_bytes().to_vec());
    pin
}

fn other(text: &str, stop: &Cancellation) -> Result<Profile> {
    let mut store = Store::new();
    let root = insert(&mut store, "urn:stock", text);
    Profile::compile(
        &root,
        &store,
        &bindings("arrow"),
        None,
        Amounts::PORTABLE,
        stop,
    )
}

#[test]
fn unrelated_profile_preserves_negative_seconds_ordered_lists_and_empty_graphs() {
    let stop = Cancellation::default();
    let profile = other(OTHER, &stop).expect("different declaration");
    let text = r#"[["x","-4",["é",null,"é"],"1969-12-31T23:59:59Z"]]"#;
    let view = project(&profile, text, false, &stop).expect("stock change");
    assert_eq!(view.charges()[Quantity::Cells], 7);
    assert_eq!(view.rows()[0][3], Cell::Utc(-1000));
    let inverse = profile
        .recover(view.dataset(), false, &stop)
        .expect("invert");
    assert_eq!(inverse.rows(), view.rows());
    let empty = project(&profile, "[]", false, &stop).expect("empty");
    assert_eq!(empty.dataset().named_graphs().count(), 2);
    assert_eq!(empty.dataset().rdf_row_count(), 0);
    profile
        .recover(empty.dataset(), false, &stop)
        .expect("two empty graphs");
    assert_eq!(
        profile
            .recover(&trig("<https://example.org/stock/data> {}"), false, &stop)
            .expect_err("missing graph")
            .code,
        Code::Evidence
    );
}

/// The compact cell ends at the signed 32-bit coefficient and at nine
/// fractional digits, and a wider type has the general kind.
#[test]
fn scaled_types_end_at_the_signed_32_bit_cell() {
    let stop = Cancellation::default();
    let declared = |ty: &str| other(&OTHER.replace(r#"["scaled","0","-50","60"]"#, ty), &stop);
    let profile = declared(r#"["scaled","9","-2147483648","2147483647"]"#).expect("whole cell");
    let text = r#"[["a","-2147483648",null,"2020-01-01T00:00:00Z"],
                   ["b","2147483647",null,"2020-01-01T00:00:00Z"]]"#;
    let view = project(&profile, text, false, &stop).expect("both ends");
    assert_eq!(view.rows()[0][1], Cell::Scaled(i32::MIN));
    let inverse = profile
        .recover(view.dataset(), false, &stop)
        .expect("exact inverse");
    assert_eq!(inverse.rows(), view.rows());
    for ty in [
        r#"["scaled","10","0","1"]"#,
        r#"["scaled","0","-2147483649","0"]"#,
        r#"["scaled","0","0","2147483648"]"#,
    ] {
        let kind = declared(ty).expect(ty).fields()[1].kind.clone();
        assert!(matches!(kind, Kind::Tree(_)), "{ty}");
    }
}

/// The admitted range of both kinds is years 0001 through 9999, and a whole
/// second is the resolution of one kind alone.
#[test]
fn utc_and_instant_cells_end_at_the_registered_years() {
    let stop = Cancellation::default();
    let seconds = other(OTHER, &stop).expect("profile");
    let instants = other(&OTHER.replace("utc", "instant"), &stop).expect("profile");
    let first = value::unix_millis(&Kind::Utc, "0001-01-01T00:00:00Z").expect("first instant");
    let last = value::unix_millis(&Kind::Utc, "9999-12-31T23:59:59Z").expect("last second");
    for (profile, ms, valid) in [
        (&seconds, first - 1000, false),
        (&seconds, first, true),
        (&seconds, last, true),
        (&seconds, last + 1000, false),
        (&seconds, first + 1, false),
        (&instants, first - 1, false),
        (&instants, first, true),
        (&instants, last + 999, true),
        (&instants, last + 1000, false),
    ] {
        let row = vec![
            Cell::Text("x".into()),
            Cell::Scaled(0),
            Cell::Null,
            Cell::Utc(ms),
        ];
        let result = profile.validate_output(vec![row], 0, false, &stop);
        assert_eq!(result.is_ok(), valid, "{ms}");
    }
}

/// INVARIANT: an instant keeps its milliseconds through the graph and back in
/// the one spelling of its kind, also before the epoch.
#[test]
fn an_instant_keeps_its_milliseconds_and_has_one_spelling() {
    let stop = Cancellation::default();
    let profile = other(&OTHER.replace("utc", "instant"), &stop).expect("profile");
    let rows = |when: &str| format!(r#"[["x","0",null,"{when}"]]"#);
    for (text, ms) in [
        ("1969-12-31T23:59:59.999Z", -1),
        ("1970-01-01T00:00:00.000Z", 0),
        ("1970-01-01T00:00:01.250Z", 1250),
    ] {
        let view = project(&profile, &rows(text), false, &stop).expect(text);
        assert_eq!(view.rows()[0][3], Cell::Utc(ms));
        assert_eq!(
            profile.fields()[3]
                .display_cell(&Cell::Utc(ms), 64, &Cancellation::default())
                .as_deref(),
            Ok(text)
        );
        let inverse = profile
            .recover(view.dataset(), false, &stop)
            .expect("invert");
        assert_eq!(inverse.rows(), view.rows());
    }
    for text in [
        "1970-01-01T00:00:01Z",
        "1970-01-01T00:00:01.2Z",
        "1970-01-01T00:00:01.2500Z",
        "1970-01-01T00:00:01.250+00:00",
        "0000-12-31T23:59:59.999Z",
    ] {
        let error = project(&profile, &rows(text), false, &stop).expect_err(text);
        assert_eq!(error.code, Code::Type, "{text}");
    }
}

#[test]
fn closed_grammar_and_static_contradictions_fail_at_compilation() {
    let stop = Cancellation::default();
    let cycle = OTHER.replace(
        "\"imports\":[]",
        r#""imports":[],"checks":[["before","when","when"],["eq",null,"change","3"]]"#,
    );
    let error = other(&cycle, &stop).expect_err("chronological cycle");
    assert_eq!(
        (error.code, error.location.pointer.as_deref()),
        (Code::Conflict, Some("/checks/0"))
    );
    for (text, code) in [
        (
            OTHER.replace("\"imports\":[]", r#""imports":[],"\u0069mports":[]"#),
            Code::Schema,
        ),
        (
            OTHER.replace("urn:sku", "https://isotrip.dev/profile/1/index"),
            Code::Schema,
        ),
        (
            OTHER.replace("urn:tags", "https://example.org/stock/row/x"),
            Code::Schema,
        ),
        (OTHER.replace("urn:when", "relative"), Code::Schema),
        (
            OTHER.replace("arrow-ipc-1", "unsupported"),
            Code::Capability,
        ),
        (
            OTHER.replace(
                "\"imports\":[]",
                r#""imports":[],"checks":[["eq",null,"change","3"],["eq",null,"change","4"]]"#,
            ),
            Code::Conflict,
        ),
        (
            OTHER.replace(
                "\"imports\":[]",
                r#""imports":[],"checks":[["eq",null,"change","3","extra"]]"#,
            ),
            Code::Schema,
        ),
    ] {
        assert_eq!(other(&text, &stop).expect_err("invalid root").code, code);
    }
}

#[test]
fn duplicate_imports_count_edges_and_preserve_single_ancestor_contributions() {
    let stop = Cancellation::default();
    let mut store = Store::new();
    let base = insert(&mut store, "urn:stock", OTHER);
    let edge = format!(r#"["urn:stock","1","{}"]"#, hex::encode(&base.digest));
    let child = format!(
        r#"{{"language":"isotrip-profile-1","revision":"1","id":"urn:child","imports":[{edge},{edge}],"bounds":[["change","0","9"]]}}"#
    );
    let parent = insert(&mut store, "urn:child", &child);
    let edge2 = format!(r#"["urn:child","1","{}"]"#, hex::encode(&parent.digest));
    let body = format!(
        r#"{{"language":"isotrip-profile-1","revision":"1","id":"urn:root","imports":[{edge},{edge2}],"bounds":[["change","0","9"]]}}"#
    );
    let pin = insert(&mut store, "urn:root", &body);
    let run = |pin: &Pin, store: &Store, limits| {
        Profile::compile(pin, store, &bindings("arrow"), None, limits, &stop)
    };
    let compiled = run(&pin, &store, Amounts::PORTABLE).expect("shared ancestor");
    let duplicate =
        r#"[["A","1",null,"1970-01-01T00:00:00Z"],["A","2",[],"1970-01-01T00:00:00Z"]]"#;
    let err = project(&compiled, duplicate, false, &stop).expect_err("duplicate inherited key");
    assert_eq!(
        (&*err.pin, err.location.pointer.as_deref()),
        (&base, Some("/key"))
    );
    assert_eq!(compiled.charges()[Quantity::Fields], 4);
    assert_eq!(compiled.charges()[Quantity::Edges], 4);
    assert_eq!(compiled.charges()[Quantity::Path], 2);
    assert_eq!(
        compiled
            .contributions()
            .iter()
            .find(|e| e.member == "bounds")
            .expect("bound")
            .origins
            .len(),
        2
    );
    let bad = insert(&mut store, "urn:root", &body.replace("\"9\"", "\"10\""));
    assert_eq!(
        run(&bad, &store, Amounts::PORTABLE)
            .expect_err("wider child")
            .code,
        Code::Conflict
    );
    let mut limits = Amounts::PORTABLE;
    limits.set(Quantity::Edges, 3);
    assert_eq!(
        run(&pin, &store, limits)
            .expect_err("edge budget")
            .location
            .limit,
        Some(Quantity::Edges)
    );
}

#[test]
fn projection_limits_and_cancellation_withhold_even_empty_products() {
    let stop = Cancellation::default();
    let mut limits = Amounts::PORTABLE;
    limits.set(Quantity::Digits, 8);
    let narrow = compile("parquet", limits, &stop).expect("all declaration integers fit");
    let e = project(&narrow, ROWS, false, &stop).expect_err("UTC millisecond count");
    assert_eq!(
        (e.location.limit, e.location.field),
        (Some(Quantity::Digits), Some(2))
    );
    limits = Amounts::PORTABLE;
    limits.set(Quantity::Quads, 48);
    let profile = compile("parquet", limits, &stop).expect("root");
    let error = project(&profile, ROWS, false, &stop).expect_err("last assertion");
    assert_eq!(
        (error.code, error.location.limit),
        (Code::Limit, Some(Quantity::Quads))
    );
    let input = profile
        .open(
            source("[]", Alias::lookup("parquet").expect("installed carrier")),
            &stop,
        )
        .expect("verified");
    stop.cancel();
    assert_eq!(
        input.project_json(false).expect_err("cancelled").code,
        Code::Cancel
    );
}

#[test]
fn inverse_charges_include_both_ground_statement_sets() {
    let stop = Cancellation::default();
    let mut store = Store::new();
    let root = insert(&mut store, "urn:stock", OTHER);
    let compile = |limits| Profile::compile(&root, &store, &bindings("arrow"), None, limits, &stop);
    let profile = compile(Amounts::PORTABLE).expect("stock profile");
    let view = project(
        &profile,
        r#"[["red","-2",["x",null],"2020-01-01T00:00:00Z"]]"#,
        false,
        &stop,
    )
    .expect("input");
    let recovered = profile
        .recover(view.dataset(), false, &stop)
        .expect("verified");
    let mut exact = Amounts::PORTABLE;
    for key in [Quantity::Work, Quantity::Scratch] {
        exact.set(key, recovered.charges()[key].max(profile.charges()[key]));
    }
    compile(exact)
        .expect("same declaration")
        .recover(view.dataset(), false, &stop)
        .expect("same budget");
    exact.spend(Quantity::Work, 1).expect("nonzero work");
    let e = compile(exact)
        .expect("declaration still fits")
        .recover(view.dataset(), false, &stop)
        .expect_err("comparison credit");
    assert_eq!(
        (e.phase, e.location.limit),
        (Phase::Inverse, Some(Quantity::Work))
    );
}

/// INVARIANT: a spelling becomes a cell only when the field's type holds its
/// exact value, so no digit is rounded and no label is invented.
#[test]
fn parse_cell_keeps_decimals_exact_and_refuses_inexact_spellings() {
    let field = |kind| Field {
        name: "v".into(),
        predicate: "urn:test:v".into(),
        distinction: "Datatype".into(),
        nullable: false,
        kind,
    };
    let scaled = field(Kind::Scaled {
        scale: 2,
        low: -999,
        high: 999,
    });
    for (text, cell) in [
        ("1.5", 150),
        ("-1.50", -150),
        ("7", 700),
        ("0.05", 5),
        ("007", 700),
    ] {
        assert_eq!(
            scaled.parse_cell(text, 64, &Cancellation::default()),
            Ok(Cell::Scaled(cell))
        );
    }
    // The last spelling exceeds 64 bits before the declared interval is read.
    let beyond = "9".repeat(20);
    for text in [
        "1.505", "1e2", "+1", "", ".5", "1.", "10", "-10.00", &beyond,
    ] {
        assert!(
            scaled
                .parse_cell(text, 64, &Cancellation::default())
                .is_err(),
            "{text:?} is not exact"
        );
    }
    // A whole number reads its own canonical spelling, which keeps one zero.
    let whole = field(Kind::Scaled {
        scale: 0,
        low: -9,
        high: 9,
    });
    for (text, cell) in [("0.0", 0), ("7", 7), ("7.0", 7), ("-7.0", -7)] {
        assert_eq!(
            whole.parse_cell(text, 64, &Cancellation::default()),
            Ok(Cell::Scaled(cell))
        );
    }
    assert_eq!(
        whole
            .display_cell(&Cell::Scaled(7), 64, &Cancellation::default())
            .as_deref(),
        Ok("7.0")
    );
    for text in ["7.5", "7.00", "7.", "10.0"] {
        assert!(
            whole
                .parse_cell(text, 64, &Cancellation::default())
                .is_err(),
            "{text:?} is not exact"
        );
    }
    let label = field(Kind::Enum(vec!["A".into()]));
    assert!(
        label.parse_cell("A", 64, &Cancellation::default()).is_ok()
            && label.parse_cell("B", 64, &Cancellation::default()).is_err()
    );
    let when = field(Kind::Utc);
    assert_eq!(
        when.parse_cell("1970-01-01T00:00:01Z", 64, &Cancellation::default()),
        Ok(Cell::Utc(1000))
    );
    assert!(
        when.parse_cell("1970-01-01T00:00:01.5Z", 64, &Cancellation::default())
            .is_err()
    );
    assert!(
        field(Kind::List)
            .parse_cell("x", 64, &Cancellation::default())
            .is_err()
    );
}

/// INVARIANT: the depth that the caller sets bounds the walk of a declaration,
/// and no depth that a caller can set makes the walk spend the thread's stack.
#[test]
fn the_callers_depth_bounds_the_walk_of_a_declaration() {
    let stop = Cancellation::default();
    let compile = |body: &str, depth: usize| {
        let mut store = Store::new();
        let root = insert(&mut store, "urn:stock", body);
        let mut limits = Amounts::PORTABLE;
        limits.set(Quantity::Depth, depth);
        Profile::compile(&root, &store, &bindings("arrow"), None, limits, &stop)
    };
    // The object, the fields, one field and four levels of its type.
    compile(OTHER, 7).expect("within the depth");
    let refused = compile(OTHER, 6).expect_err("past the depth");
    assert_eq!(
        (refused.code, refused.location.limit),
        (Code::Limit, Some(Quantity::Depth))
    );

    // A declaration nested past 64 levels is bounded by the caller alone.
    let nested = format!("{}{}", "[".repeat(80), "]".repeat(80));
    let unknown = OTHER.replace(
        "\"imports\":[]",
        &format!("\"imports\":[],\"more\":{nested}"),
    );
    let refused = compile(&unknown, 100).expect_err("an unknown member");
    assert_ne!(refused.location.limit, Some(Quantity::Depth));

    let levels = 50_000;
    let nest = format!(
        "{}[\"text\"]{}",
        "[\"sequence\",".repeat(levels),
        "]".repeat(levels)
    );
    for deep in [
        OTHER.replace("[\"utc\"]", &nest),
        OTHER.replace("\"imports\":[]", &format!("\"imports\":[],\"more\":{nest}")),
    ] {
        assert_eq!(
            compile(&deep, 100)
                .expect_err("past the depth")
                .location
                .limit,
            Some(Quantity::Depth)
        );
        // A refusal returns here only where no walk has overflowed the stack.
        assert!(compile(&deep, usize::MAX).is_err());
    }
}

/// INVARIANT: a type expression nests at most 64 levels, whatever depth the
/// caller sets for the declaration. The refusal names `Depth` with the `Limit`
/// code, and no walk overflows the stack.
#[test]
fn a_type_nested_past_64_levels_is_refused_with_depth() {
    let stop = Cancellation::default();
    let compile = |levels: usize| {
        let mut store = Store::new();
        let nest = format!(
            "{}[\"text\"]{}",
            "[\"sequence\",".repeat(levels),
            "]".repeat(levels)
        );
        let root = insert(&mut store, "urn:stock", &OTHER.replace("[\"utc\"]", &nest));
        let mut limits = Amounts::PORTABLE;
        limits.set(Quantity::Depth, 1_000);
        Profile::compile(&root, &store, &bindings("arrow"), None, limits, &stop)
    };
    // The root type counts as depth 1, so the innermost `["text"]` of 64 nested
    // sequences is at depth 65 and is refused.
    let refused = compile(64).expect_err("a type past the 64 levels");
    assert_eq!(
        (refused.code, refused.location.limit),
        (Code::Limit, Some(Quantity::Depth))
    );
    // The deepest admitted type also carries a value through the graph.
    let profile = compile(63).expect("64 levels");
    let tree = format!("{}\"x\"{}", "[".repeat(63), "]".repeat(63));
    round_trip(&profile, &format!(r#"[["a","0",null,{tree}]]"#));
}

/// Project logical rows, recover them from the graph alone and return the view.
fn round_trip(profile: &Profile, rows: &str) -> Projection {
    let stop = Cancellation::default();
    let view = project(profile, rows, false, &stop).expect(rows);
    let inverse = profile
        .recover(view.dataset(), false, &stop)
        .expect("inverse");
    assert_eq!(inverse.rows(), view.rows());
    view
}

fn typed(ty: &str) -> Profile {
    let text = OTHER.replace(r#"["utc"]"#, ty);
    other(&text, &Cancellation::default()).expect(ty)
}

/// A type, a tree of it, its cell, its spelling, its literal with the datatype, and a
/// tree that it refuses.
const ATOMS: [[&str; 7]; 7] = [
    [
        r#"["boolean"]"#,
        "true",
        "true",
        "true",
        "true",
        "http://www.w3.org/2001/XMLSchema#boolean",
        r#""true""#,
    ],
    [
        r#"["integer"]"#,
        r#""-123456789012345678901234567890""#,
        "-123456789012345678901234567890",
        "-123456789012345678901234567890",
        "-123456789012345678901234567890",
        "http://www.w3.org/2001/XMLSchema#integer",
        r#""+1""#,
    ],
    [
        r#"["range","-5","5"]"#,
        r#""-5""#,
        "-5",
        "-5",
        "-5",
        "http://www.w3.org/2001/XMLSchema#integer",
        r#""6""#,
    ],
    [
        r#"["scaled","12","-9000000000000","9000000000000"]"#,
        r#""-1500000000000""#,
        "-1500000000000",
        "-1.500000000000",
        "-1.500000000000",
        "http://www.w3.org/2001/XMLSchema#decimal",
        r#""9000000000001""#,
    ],
    [
        r#"["scaled","0","0","2147483648"]"#,
        r#""2147483648""#,
        "2147483648",
        "2147483648",
        "2147483648.0",
        "http://www.w3.org/2001/XMLSchema#decimal",
        r#""-1""#,
    ],
    [
        r#"["rational"]"#,
        r#""-1/3""#,
        "-1/3",
        "-1/3",
        "-1/3",
        "http://www.w3.org/2002/07/owl#rational",
        r#""2/4""#,
    ],
    [
        r#"["octets"]"#,
        r#""AAE=""#,
        "AAE=",
        "AAE=",
        "AAE=",
        "http://www.w3.org/2001/XMLSchema#base64Binary",
        r#""AAF=""#,
    ],
];

/// INVARIANT: each type without a kind of its own has one cell text for each
/// value, one literal in the graph and one spelling for a person, and it
/// refuses every other tree.
#[test]
fn every_atom_round_trips_and_has_one_tree() {
    let stop = Cancellation::default();
    for [ty, tree, cell, spelling, lexical, datatype, refused] in ATOMS {
        for (outer, null) in [
            (ty.to_owned(), false),
            (format!(r#"["nullable",{ty}]"#), true),
        ] {
            let profile = typed(&outer);
            let row = |value: &str| format!(r#"[["a","0",null,{value}]]"#);
            let view = round_trip(&profile, &row(tree));
            assert_eq!(view.rows()[0][3], Cell::Text(cell.into()), "{ty}");
            assert!(
                view.dataset()
                    .term_id_by_literal(lexical, datatype, None, None)
                    .is_some(),
                "{ty}"
            );
            let field = &profile.fields()[3];
            assert_eq!(
                field
                    .display_cell(&view.rows()[0][3], 64, &Cancellation::default())
                    .as_deref(),
                Ok(spelling)
            );
            assert_eq!(
                field
                    .parse_cell(spelling, 64, &Cancellation::default())
                    .as_ref(),
                Ok(&view.rows()[0][3])
            );
            let error = project(&profile, &row(refused), false, &stop).expect_err(refused);
            assert_eq!(error.code, Code::Type, "{ty}");
            let empty = project(&profile, &row("null"), false, &stop);
            assert_eq!(empty.is_ok(), null, "{outer}");
        }
    }
}

const NESTED: &str = r#"["sequence",["record",
    ["at","!",["instant"]],["note","?",["nullable",["text"]]],
    ["path","!",["sequence",["sequence",["range","0","9"]]]],
    ["state","!",["choice",["left",["boolean"]],["right",["nullable",["enum","a","b"]]]]]]]"#;

/// INVARIANT: an absent member, a present null and an empty text stay apart
/// through the graph, as do an empty sequence and a sequence that holds one.
#[test]
fn nested_values_round_trip_and_charge_each_value() {
    let stop = Cancellation::default();
    let profile = typed(NESTED);
    let member = |note: &str, path: &str, state: &str| {
        format!(r#"[["1970-01-01T00:00:00.001Z"],{note},[{path}],[{state}]]"#)
    };
    let rows = format!(
        r#"[["a","0",null,[{},{},{}]],["b","0",null,[]]]"#,
        member("[]", "[]", r#"["left",true]"#),
        member("[null]", "[[]]", r#"["right",null]"#),
        member(r#"[""]"#, r#"[["1","1"],[]]"#, r#"["right","b"]"#),
    );
    let view = round_trip(&profile, &rows);
    // Eight cells, three records, and the values in each record in turn.
    assert_eq!(view.charges()[Quantity::Cells], 8 + 3 + 4 + 6 + 9);
    for query in ["alternative", "name", "length", "item"] {
        let iri = format!("https://isotrip.dev/profile/1/{query}");
        assert!(view.dataset().term_id_by_iri(&iri).is_some(), "{iri}");
    }
    for refused in [
        r#"[[["1970-01-01T00:00:00Z"],[],[[]],[["left",true]]]]"#,
        r#"[[["1970-01-01T00:00:00.001Z"],[],[[]],[["up",true]]]]"#,
        r#"[[[],[],[[]],[["left",true]]]]"#,
        "[{}]",
    ] {
        let rows = format!(r#"[["a","0",null,{refused}]]"#);
        let error = project(&profile, &rows, false, &stop).expect_err(refused);
        assert_eq!(error.code, Code::Type, "{refused}");
    }
    // A ceiling on cells also holds for the values that a graph claims.
    let mut limits = Amounts::PORTABLE;
    limits.set(Quantity::Cells, 29);
    let mut store = Store::new();
    let root = insert(
        &mut store,
        "urn:stock",
        &OTHER.replace(r#"["utc"]"#, NESTED),
    );
    let bounded = Profile::compile(&root, &store, &bindings("arrow"), None, limits, &stop)
        .expect("bounded profile");
    let error = bounded
        .recover(view.dataset(), false, &stop)
        .expect_err("a value past the ceiling");
    assert_eq!(
        (error.code, error.location.limit),
        (Code::Limit, Some(Quantity::Cells))
    );
}

/// INVARIANT: the inverse reads a composite value only from the graph that its
/// projection writes. A changed, missing or added statement is refused.
#[test]
fn the_inverse_of_a_record_requires_its_exact_statements() {
    let stop = Cancellation::default();
    let profile = typed(r#"["record",["n","!",["integer"]],["m","?",["text"]]]"#);
    let graph = r#"@prefix p: <https://isotrip.dev/profile/1/> .
        @prefix s: <https://example.org/stock/> .
        <https://example.org/stock/assessment> {}
        s:data {
          <https://example.org/stock/row/a> p:index 0 ; <urn:sku> "a" ; <urn:change> 4.0 ;
            <urn:tags> p:null ; <urn:when> <https://example.org/stock/row/a/record/when> .
          <https://example.org/stock/row/a/record/when> p:length 2 ;
            p:item <https://example.org/stock/row/a/record/when/0> .
          <https://example.org/stock/row/a/record/when/0> p:index 0 ; p:name "n" ; p:value 7 .
        }"#;
    let view = profile
        .recover(&trig(graph), false, &stop)
        .expect("the documented statements");
    assert_eq!(view.rows()[0][3], Cell::Text(r#"[["7"],[]]"#.into()));
    for (from, to) in [
        ("p:name \"n\" ;", ""),
        ("p:name \"n\"", "p:name \"m\""),
        ("p:value 7", "p:value 07"),
        ("p:value 7", "p:value \"7\""),
        ("p:value 7", "p:value 7 ; <urn:extra> 1"),
        ("p:length 2", "p:length 1"),
        ("record/when/0> p:index", "record/when/1> p:index"),
    ] {
        let changed = graph.replacen(from, to, 1);
        assert_ne!(changed, graph, "{from}");
        let error = profile
            .recover(&trig(&changed), false, &stop)
            .expect_err(to);
        assert_eq!(error.code, Code::Evidence, "{from} -> {to}");
    }
}

/// INVARIANT: bounds, equality checks and the sum rule treat a wide scaled type
/// as the compact one, and the effective interval alone selects the kind.
#[test]
fn a_wide_scaled_type_takes_bounds_checks_and_the_sum_rule() {
    let stop = Cancellation::default();
    let wide = r#"["scaled","10","-90000000000","90000000000"]"#;
    let declared = |members: &str, delta: &str| {
        format!(
            r#"{{"language":"isotrip-profile-1","revision":"1","id":"urn:stock","imports":[],
            "base":"https://example.org/stock/","codec":"arrow-ipc-1","key":"k",{members}
            "fields":[["k",["text"],"urn:k","Semantic"],["role",["enum","s","t"],"urn:r","Semantic"],
              ["of",["nullable",["text"]],"urn:o","Semantic"],["ok",["boolean"],"urn:b","Semantic"],
              ["v",{wide},"urn:v","Datatype"],["d",["nullable",{delta}],"urn:d","Datatype"]]}}"#
        )
    };
    let rule = r#""rule":["sum","urn:rule",["role","t"],"of",["role","s"],"v","d","v",["ok"],[["ok",true]],[]],"#;
    let profile = other(&declared(rule, wide), &stop).expect("wide operands");
    for (result, state) in [
        ("60000000001", State::Supported),
        ("60000000002", State::Opposed),
    ] {
        let rows = format!(
            r#"[["a","s",null,true,"59999999999",null],["b","t","a",true,"{result}","2"]]"#
        );
        let view = round_trip(&profile, &rows);
        assert_eq!(view.assessments()[0].state, state, "{result}");
    }
    let rows = r#"[["a","s",null,true,"5",null],["b","t","a",true,"5",null]]"#;
    assert_eq!(
        round_trip(&profile, rows).assessments()[0].state,
        State::Neither
    );
    let unequal = declared(rule, r#"["scaled","9","-9","9"]"#);
    assert_eq!(
        other(&unequal, &stop).expect_err("two scales").code,
        Code::Schema
    );
    let bounded = |low: &str, high: &str| {
        let bounds = format!(r#""bounds":[["v","{low}","{high}"]],"#);
        other(&declared(&bounds, wide), &stop)
    };
    let kind = |profile: &Profile| profile.fields()[4].kind.clone();
    let narrowed = kind(&bounded("1", "80000000000").expect("within the type"));
    assert!(
        matches!(&narrowed, Kind::Tree(e) if e.text() == r#"["scaled","10","1","80000000000"]"#),
        "{narrowed:?}"
    );
    assert_eq!(
        bounded("1", "90000000001").expect_err("past the type").code,
        Code::Conflict
    );
    let checked = declared(r#""checks":[["eq",null,"v","70000000000"]],"#, wide);
    let checked = other(&checked, &stop).expect("a wide constant");
    for (value, valid) in [("70000000000", true), ("7", false)] {
        let rows = format!(r#"[["a","s",null,false,"{value}",null]]"#);
        assert_eq!(project(&checked, &rows, false, &stop).is_ok(), valid);
    }
    // A scale within the compact range, so that the interval alone decides.
    let compact = declared(r#""bounds":[["v","1","5"]],"#, wide).replace("\"10\"", "\"2\"");
    let compact = other(&compact, &stop).expect("a compact interval");
    assert_eq!(
        kind(&compact),
        Kind::Scaled {
            scale: 2,
            low: 1,
            high: 5
        }
    );
}

/// A profile whose fourth field has the type `ty`, under changed ceilings.
fn within(ty: &str, ceilings: &[(Quantity, usize)]) -> Result<Profile> {
    let mut limits = Amounts::PORTABLE;
    for &(key, ceiling) in ceilings {
        limits.set(key, ceiling);
    }
    let mut store = Store::new();
    let body = OTHER.replace(r#"["utc"]"#, ty);
    let root = insert(&mut store, "urn:stock", &body);
    let stop = Cancellation::default();
    Profile::compile(&root, &store, &bindings("arrow"), None, limits, &stop)
}

/// Admit one row whose fourth cell holds `tree`, as a physical reader supplies it.
fn admit(profile: &Profile, tree: &str) -> Result<Projection> {
    let stop = Cancellation::default();
    let row = vec![
        Cell::Text("a".into()),
        Cell::Scaled(0),
        Cell::Null,
        Cell::Text(tree.into()),
    ];
    profile
        .open(source("", profile.codec()), &stop)?
        .project(vec![row], 0, false)
}

fn refusal<T>(result: Result<T>) -> (Code, Option<Quantity>) {
    let error = result.err().expect("a refusal");
    (error.code, error.location.limit)
}

/// INVARIANT: each ceiling is the largest admitted amount. The reported cost of
/// a projection and of its inverse is enough to repeat them, and one less is not,
/// so the graphs, the trees and the recovered values share one account.
#[test]
fn a_ceiling_equal_to_the_reported_cost_is_admitted() {
    let stop = Cancellation::default();
    let choice = r#"["choice",["l",["boolean"]],["r",["text"]]]"#;
    let rows = r#"[["a","0",null,["l",true]]]"#;
    let optional = r#"["record",["a","?",["integer"]],["b","?",["text"]],["c","!",["sequence",["rational"]]]]"#;
    let labels: Vec<String> = (0..400).map(|n| format!("\"l{n}\"")).collect();
    let labels = &*format!(r#"["enum",{}]"#, labels.join(","));
    for (ty, rows) in [
        (choice, rows),
        (optional, r#"[["a","0",null,[[],["x"],[["1/2","1/3"]]]]]"#),
        (
            r#"["scaled","0","0","2147483648"]"#,
            r#"[["a","0",null,"7"]]"#,
        ),
        // The value reduces to a number of one digit, and its literal has eleven.
        (
            r#"["scaled","10","0","99999999999"]"#,
            r#"[["a","0",null,"50000000000"]]"#,
        ),
        // The bound of a nested type is wider than each value.
        (
            r#"["sequence",["range","0","999999999999999999999999999999"]]"#,
            r#"[["a","0",null,["7"]]]"#,
        ),
        // The storage of the labels is the widest part of the declaration.
        (labels, r#"[["a","0",null,"l7"]]"#),
    ] {
        let view = project(&typed(ty), rows, false, &stop).expect(ty);
        let inverse = typed(ty)
            .recover(view.dataset(), false, &stop)
            .expect("inverse");
        for key in [
            Quantity::Cells,
            Quantity::Digits,
            Quantity::Scratch,
            Quantity::Work,
        ] {
            let forward = |n| project(&within(ty, &[(key, n)])?, rows, false, &stop);
            let cost = view.charges()[key].max(typed(ty).charges()[key]);
            assert!(forward(cost).is_ok(), "{ty} {key:?}");
            assert_eq!(refusal(forward(cost - 1)), (Code::Limit, Some(key)), "{ty}");
            let backward = |n| within(ty, &[(key, n)])?.recover(view.dataset(), false, &stop);
            let cost = inverse.charges()[key].max(typed(ty).charges()[key]);
            assert!(backward(cost).is_ok(), "inverse {ty} {key:?}");
            assert_eq!(
                refusal(backward(cost - 1)),
                (Code::Limit, Some(key)),
                "{ty}"
            );
        }
    }
}

/// INVARIANT: a tree that no type allows is a type error, and each exhausted
/// ceiling is the one that the refusal names.
#[test]
fn a_tree_is_refused_by_its_type_or_by_the_exhausted_ceiling() {
    let flags = r#"["sequence",["boolean"]]"#;
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    assert_eq!(refusal(admit(&typed(flags), &deep)), (Code::Type, None));
    let limited = |ty, key, ceiling, tree: &str| {
        let profile = within(ty, &[(key, ceiling)]).expect(ty);
        refusal(admit(&profile, tree))
    };
    let many = format!("[{}]", vec!["true"; 2_001].join(","));
    assert_eq!(
        limited(flags, Quantity::Work, 1_000, &many),
        (Code::Limit, Some(Quantity::Work))
    );
    // Two octets of text stand for a value that takes many octets of heap.
    let hollow = format!("[{}]", vec!["[]"; 100_000].join(","));
    assert_eq!(
        limited(
            r#"["sequence",["sequence",["text"]]]"#,
            Quantity::Scratch,
            4 << 20,
            &hollow
        ),
        (Code::Limit, Some(Quantity::Scratch))
    );
    // Each element searches every label.
    let labels: Vec<_> = (0..1_000).map(|i| format!(r#""s{i}""#)).collect();
    let states = format!(r#"["sequence",["enum",{}]]"#, labels.join(","));
    let last = format!("[{}]", vec![r#""s999""#; 1_000].join(","));
    assert_eq!(
        limited(&states, Quantity::Work, 1_000_000, &last),
        (Code::Limit, Some(Quantity::Work))
    );
}

/// INVARIANT: the digits of the literal count, with the zero that a scale of
/// zero adds, so a projection never writes what its inverse refuses.
#[test]
fn the_added_zero_of_a_whole_decimal_counts_as_a_digit() {
    let ty = r#"["scaled","0","0","2147483648"]"#;
    let at = |digits| admit(&within(ty, &[(Quantity::Digits, digits)])?, "2147483648");
    assert!(at(11).is_ok());
    assert_eq!(refusal(at(10)), (Code::Limit, Some(Quantity::Digits)));
}

/// REGRESSION: reading or spelling one cell obeys the digit ceiling and stops on
/// request, so a long number costs nothing past the refusal.
#[test]
fn a_single_spelling_obeys_the_digit_ceiling_and_the_stop_request() {
    let (run, stopped) = (Cancellation::default(), Cancellation::default());
    stopped.cancel();
    let long = "7".repeat(65);
    for (ty, text) in [
        (r#"["integer"]"#, long.clone()),
        (r#"["rational"]"#, format!("1/{long}")),
        (r#"["sequence",["integer"]]"#, format!(r#"["{long}"]"#)),
    ] {
        let profile = typed(ty);
        let field = &profile.fields()[3];
        let cell = field.parse_cell(&text, 65, &run).expect(ty);
        assert_eq!(field.display_cell(&cell, 65, &run).as_deref(), Ok(&*text));
        let past = Err("a number of more digits than the ceiling");
        assert_eq!(field.parse_cell(&text, 64, &run), past);
        assert_eq!(
            field.display_cell(&cell, 64, &run),
            past.map(|_: Cell| String::new())
        );
        assert_eq!(field.parse_cell(&text, 65, &stopped), Err("cancelled"));
    }
}

/// INVARIANT: compilation charges the digits of an interval once, however many
/// modules inherit it, and refuses a ceiling below the reported cost.
#[test]
fn inherited_intervals_share_their_digits_in_the_scratch_account() {
    let stop = Cancellation::default();
    let compile = |digits: usize, scratch: usize| {
        let mut store = Store::new();
        let end = format!("1{}", "0".repeat(digits - 1));
        let wide = format!(r#"["scaled","0","-{end}","{end}"]"#);
        let body = OTHER.replace(r#"["scaled","0","-50","60"]"#, &wide);
        let mut root = insert(&mut store, "urn:stock", &body);
        let mut bounds = format!(r#","bounds":[["change","-{end}","{end}"]]"#);
        for i in 0..20 {
            let digest = hex::encode(&root.digest);
            let import = format!(r#"["{}","1","{digest}"]"#, root.id);
            let id = format!("urn:m{i}");
            let module = format!(
                r#"{{"language":"isotrip-profile-1","revision":"1","id":"{id}","imports":[{import}]{bounds}}}"#
            );
            root = insert(&mut store, &id, &module);
            bounds.clear();
        }
        let mut limits = Amounts::PORTABLE;
        limits.set(Quantity::Digits, 20_000);
        limits.set(Quantity::Scratch, scratch);
        Profile::compile(&root, &store, &bindings("arrow"), None, limits, &stop)
    };
    let cost = |digits| compile(digits, 64 << 20).expect("modules").charges()[Quantity::Scratch];
    let (small, large) = (cost(1_000), cost(10_000));
    // Nine thousand more digits in each end, held by far fewer copies than modules.
    assert!(large - small > 2 * 9_000, "{small} {large}");
    assert!(large - small < 2 * 9_000 * 20, "{small} {large}");
    assert!(compile(10_000, large).is_ok());
    assert_eq!(
        refusal(compile(10_000, large - 1)),
        (Code::Limit, Some(Quantity::Scratch))
    );
}

/// INVARIANT: a declared type counts toward the scratch bytes of its profile by
/// the storage that it keeps, and a ceiling below that storage refuses it.
#[test]
fn a_declared_type_is_charged_for_the_storage_that_it_keeps() {
    let stop = Cancellation::default();
    let pin = insert(&mut Store::new(), "urn:type", "");
    let members: Vec<String> = (0..200)
        .map(|n| format!(r#"["m{n:03}","!",["text"]]"#))
        .collect();
    let record = format!(r#"["record",{}]"#, members.join(","));
    let labels: Vec<String> = (0..200).map(|n| format!("\"l{n}\"")).collect();
    let labels = format!(r#"["enum",{}]"#, labels.join(","));
    for (ty, part) in [
        (record, size_of::<isotrip_gpd::Field>()),
        (labels, size_of::<String>()),
    ] {
        let value = json::read(&ty).expect("type");
        let charge = |ceiling| {
            let mut limits = Amounts::PORTABLE;
            limits.set(Quantity::Scratch, ceiling);
            let mut meter = limits::Meter::new(&pin, Phase::Resolution, limits, &stop)?;
            meter.add(Quantity::Values, 10_000)?;
            value::kind(&value, &mut meter)?;
            Ok(meter.charges()[Quantity::Scratch])
        };
        let cost = charge(1 << 20).expect("charged");
        assert!(cost >= 200 * part, "{cost}");
        assert!(charge(cost).is_ok());
        assert_eq!(
            refusal(charge(cost - 1)),
            (Code::Limit, Some(Quantity::Scratch))
        );
    }
}
