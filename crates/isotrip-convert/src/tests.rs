// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::*;
use isotrip_ledger::LossLedger;
use isotrip_value::Model;
use purrdf_core::{RdfDataset, RdfDatasetBuilder};

/// An engine with the shipped definitions of opaque octets and of the
/// compression layer, compiled as a host compiles them.
pub(super) fn octets_engine(stop: &Cancellation) -> Result<Engine<'_>> {
    octets_engine_under(stop, None)
}

/// [`octets_engine`] with the compression layer under another identity when
/// `layer` states one.
fn octets_engine_under<'a>(stop: &'a Cancellation, layer: Option<&str>) -> Result<Engine<'a>> {
    let registry = isotrip_octets::registry();
    let mut physical = Physical::new(isotrip_format::Amounts::PORTABLE)
        .datasets(isotrip_rdf::installed().to_vec())
        .trees(vec![isotrip_tree::installed().clone()])
        .document_trees(isotrip_tree::documents::portable().to_vec())
        .outlines(isotrip_outline::portable().to_vec())
        .parts(vec![isotrip_parts::installed().clone()])
        .matrices(vec![isotrip_matrix::installed().clone()]);
    for name in ["bytes", "gzip"] {
        let codec = Alias::lookup(name)?;
        let mut spec = isotrip_format::definition(&codec).ok_or("missing definition")?;
        if let Some(id) = layer.filter(|_| name == "gzip") {
            spec.id = id.into();
        }
        let spec = Arc::new(spec);
        let read = registry.compile(Arc::clone(&spec), Direction::Read)?;
        let write = registry.compile(spec, Direction::Write)?;
        physical = physical.octets(codec, Some(read), Some(write));
    }
    physical = physical.whole_extent(Ok(Alias::lookup("bytes")?));
    Ok(Engine::new(stop).with_physical(physical))
}

#[test]
fn explicit_matrix_registration_cannot_raise_receiver_limits() {
    let stop = Cancellation::default();
    let host = Physical::new(isotrip_format::Amounts::ZERO)
        .matrices(vec![isotrip_matrix::installed().clone()]);
    let engine = Engine::new(&stop).with_physical(host);
    let error = engine
        .read(Format::matrix(), b"a")
        .expect_err("zero input ceiling");
    assert!(
        matches!(
            error.downcast_ref::<isotrip_model::UnitError>(),
            Some(isotrip_model::UnitError::Interrupted(
                isotrip_model::Interrupt::Bytes
            ))
        ),
        "{error}"
    );
}

/// The name and the alternate name of a layer select one definition, so the
/// ledger words and the plan hash do not depend on the spelling.
#[test]
fn both_spellings_of_a_layer_give_one_ledger_and_one_plan() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let unit = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("ttl")?),
        br#"<urn:a> <urn:title> "Alpha" ."#,
    )?;
    let columns = [Column::forward("title", "urn:title")];
    let schema = Schema::of(unit.expanded());
    let mut outcomes = Vec::new();
    for name in ["csv.gz", "csv.gzip"] {
        let target = engine.endpoint(name)?;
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
        let carrier = Carrier::unit(&unit, View::Expanded);
        let run = engine.execute(&plan, &carrier, Preset::Useful)?;
        let words: Vec<_> = run
            .product
            .ledger
            .steps
            .iter()
            .map(|step| (step.from.clone(), step.to.clone()))
            .collect();
        assert_eq!(
            words.last().map(|(from, to)| (from.as_str(), to.as_str())),
            Some(("bytes", "gzip"))
        );
        outcomes.push((words, run.plan));
    }
    assert_eq!(outcomes[0], outcomes[1]);
    Ok(())
}

#[test]
fn losses_survive_stack_and_recovery() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let from = Format::Rdf(isotrip_format::Alias::lookup("trig")?).into();
    let to = engine.endpoint("csv.gz.gz")?;
    let bytes = br#"<urn:empty> {} <urn:g> { _:a <urn:p> "one, two"@en . _:a <urn:q> 1 . }"#;
    let mut result = engine.convert(&from, bytes, &to, Preset::Sidecar)?;
    let projection = &result.ledger.steps[1];
    assert!(
        projection
            .returned
            .as_deref()
            .is_some_and(LossLedger::is_empty)
    );
    for loss in [
        report::Loss::Language,
        report::Loss::Datatype,
        report::Loss::EmptyGraph,
    ] {
        assert!(
            projection
                .realized
                .as_deref()
                .ok_or("not observed")?
                .entries()
                .iter()
                .any(|e| e.code == report::code(loss))
        );
    }
    assert_eq!(result.ledger.steps.len(), 4);
    assert!(result.ledger.json()?.contains(r#""intentional":true"#));
    assert!(engine.convert(&from, bytes, &to, Preset::Strict).is_err());
    let restored = engine.recover(&result, &to)?;
    assert_eq!(restored.explicit().named_graphs().count(), 2);
    let json = engine.export(&restored, &Format::tree().into(), Preset::Useful)?;
    assert!(std::str::from_utf8(&json.primary)?.contains("one, two"));
    assert!(json.witness.is_none());
    let original = result.ledger.clone();
    result.ledger.steps[0].primary.clear();
    assert!(engine.recover(&result, &to).is_err());
    result.ledger = original;
    result.primary.push(0);
    assert!(engine.recover(&result, &to).is_err());
    Ok(())
}

#[derive(Model, Debug)]
struct Item {
    title: String,
}

#[test]
fn csv_overlay_preserves_reifier_evidence_and_replays_the_assertion_union() -> Result<()> {
    use purrdf_core::vocab::rdf;
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let csv = engine.read(Format::matrix(), b"a,b\r\n1,2\r\n")?;
    let target = Format::tree().into();
    for duplicate in [false, true] {
        let mut builder = RdfDatasetBuilder::new();
        let subject = builder.intern_iri("urn:row")?;
        let predicate = builder.intern_iri("urn:predicate")?;
        let triple = builder.intern_triple(subject, predicate, subject)?;
        let reifier = builder.intern_iri("urn:reifier")?;
        builder.push_reifier_in_graph(reifier, triple, None)?;
        if duplicate {
            let role = builder.intern_iri(rdf::REIFIES)?;
            builder.push_quad(reifier, role, triple, None)?;
        }
        let unit = Unit::attach(
            builder.freeze()?,
            csv.assets().to_vec(),
            portable_limits().2.unit,
            &stop,
        )?;
        let product = engine.export(&unit, &target, Preset::Sidecar)?;
        assert_eq!(
            product.ledger.steps()[0]
                .realized
                .as_deref()
                .ok_or("not observed")?
                .entries()
                .iter()
                .filter(|e| e.code == report::code(report::Loss::TripleTerm))
                .count(),
            1
        );
        let recovered = engine.recover(&product, &target)?;
        assert_eq!(recovered.explicit().rdf_row_count(), 1);
    }
    Ok(())
}

#[test]
fn non_table_units_export_without_a_physical_table_plan() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let host = Physical::portable_documents().tables(Err(isotrip_format::Code::Capability));
    let limited = Engine::new(&stop).with_physical(host);
    let target = Format::matrix().into();
    for unit in [
        engine.read(
            Format::Rdf(Alias::lookup("ttl")?),
            b"<urn:s> <urn:p> <urn:o> .",
        )?,
        engine.read(Format::matrix(), b"a,b\r\n1,2\r\n")?,
    ] {
        let expected = engine.export(&unit, &target, Preset::Useful)?;
        let actual = limited.export(&unit, &target, Preset::Useful)?;
        assert_eq!(actual.primary, expected.primary);
    }
    Ok(())
}

/// The physical reader of a Parquet file with one row, which no real file backs.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature is that of a `TypedInferer`"
)]
fn one_row(
    _: Alias,
    _: &[u8],
    _: isotrip_format::Amounts,
    _: &Cancellation,
) -> std::result::Result<Typed, Error> {
    let column = |name: &str| isotrip_format::Column {
        name: name.into(),
        nullable: false,
        kind: isotrip_profile::Kind::Text,
    };
    let cell = |text: &str| isotrip_profile::Cell::Text(text.into());
    Ok(Typed {
        fields: vec![column("a"), column("b")],
        rows: vec![vec![cell("1"), cell("2")]],
        dataset: None,
    })
}

/// The reading direction that a host of [`one_row`] supplies. A file without a
/// binding goes to the inferer, so no request reaches this function.
fn bound_read(_: &Profile, _: &[u8], _: &Cancellation) -> std::result::Result<Typed, Error> {
    Err("no binding is declared".into())
}

/// A Parquet unit charges each row of its overlay as unmapped, numbered and
/// named by graph in the order of an Archive. The overlay holds a reifier row
/// in a named graph whose subject was numbered before the subject of an
/// ordinary row of the default graph, so the unit read from its Archive
/// recovers the ledger only when both number the rows in that one order.
#[test]
fn a_parquet_overlay_numbers_its_losses_in_the_order_of_an_archive() -> Result<()> {
    let stop = Cancellation::default();
    let carrier = Alias::lookup("parquet")?;
    let host = Physical::new(isotrip_format::Amounts::PORTABLE)
        .matrices(vec![isotrip_matrix::installed().clone()])
        .reading(carrier.clone(), bound_read)
        .inferring(carrier.clone(), one_row);
    let engine = Engine::new(&stop).with_physical(host);
    let mut builder = RdfDatasetBuilder::new();
    let reifier = builder.intern_iri("urn:reifier")?;
    let subject = builder.intern_iri("urn:subject")?;
    let predicate = builder.intern_iri("urn:predicate")?;
    let triple = builder.intern_triple(subject, predicate, subject)?;
    let graph = builder.intern_iri("urn:graph")?;
    let later = builder.intern_iri("urn:later")?;
    builder.push_quad(later, predicate, subject, None)?;
    builder.push_reifier_in_graph(reifier, triple, Some(graph))?;
    let assets = vec![
        Asset {
            profile: 0,
            media: carrier.media.clone(),
            source: b"PAR1".to_vec(),
        },
        Asset {
            profile: 2,
            media: Format::matrix().media().into(),
            source: b"a,b\r\n1,2\r\n".to_vec(),
        },
    ];
    let limits = portable_limits().2.unit;
    let unit = Unit::attach(builder.freeze()?, assets, limits, &stop)?;
    let target = Format::matrix().into();
    for preset in [Preset::Archive, Preset::Sidecar] {
        let product = engine.export(&unit, &target, preset)?;
        assert!(product.witness.is_some());
        engine
            .recover(&product, &target)
            .map_err(|error| format!("{preset:?}: {error}"))?;
    }
    Ok(())
}

/// The rules that admitted a unit read it in every conversion. A file that
/// reads one of its assets in another way does not take it.
#[test]
fn a_unit_keeps_the_rules_that_admitted_its_assets() -> Result<()> {
    use isotrip_format::{AssetContent, AssetRule};
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let mut rules = AssetRule::installed().to_vec();
    for rule in &mut rules {
        if rule.content == AssetContent::Lines {
            rule.content = AssetContent::Opaque;
        }
    }
    let rules = rules.into();
    let mut limits = portable_limits().2.unit;
    limits.profiles = &rules;
    // The installed rules read these octets as text and refuse them.
    let asset = |source: &[u8]| Asset {
        profile: 3,
        media: "text/plain".into(),
        source: source.to_vec(),
    };
    let empty = RdfDatasetBuilder::new().freeze()?;
    let unit = Unit::attach(empty, vec![asset(b"\xff")], limits, &stop)?;
    let text = Format::Rdf(Alias::lookup("nquads12")?).into();
    engine.export(&unit, &text, Preset::Useful)?;
    let archive = Format::unit().into();
    let error = engine
        .export(&unit, &archive, Preset::Useful)
        .expect_err("another reading of the asset");
    let wire = error.downcast_ref::<isotrip_wire::Error>();
    assert_eq!(wire.map(|e| e.code), Some(isotrip_wire::Code::Profile));
    Ok(())
}

#[test]
fn cover_admission_checks_the_selected_reader_and_reconstruction_budget() -> Result<()> {
    use isotrip_format::{Amounts, Quantity};
    use isotrip_tree::documents::Binding;
    macro_rules! check_cover {
        ($codec:ident, $decode:ident, $name:literal, $source:literal) => {{
            let alias = Alias::lookup($name)?;
            let spec = Arc::new(isotrip_format::definition(&alias).ok_or("definition")?);
            let limited = |quantity| -> Result<_> {
                let mut limits = Amounts::PORTABLE;
                limits.set(quantity, 0);
                let binding = Binding::compile(
                    &isotrip_tree::registry(),
                    alias.clone(),
                    Arc::clone(&spec),
                    limits,
                )?;
                Ok($codec::Profile::selected(&binding)?)
            };
            let full = $codec::Profile::standard()?;
            let document = $codec::analyze(
                $codec::SourceDocument {
                    id: "urn:source",
                    bytes: $source,
                },
                &full,
                &Cancellation::default(),
            )?;
            let graph = $codec::project(&document, &full)?;
            let restricted = limited(Quantity::Input)?;
            assert_eq!(restricted.identity(), full.identity());
            assert!($codec::project(&document, &restricted).is_err());
            let stop = Cancellation::default();
            assert!(
                $codec::$decode(&graph, document.id(), &limited(Quantity::Product)?, &stop)
                    .is_err()
            );
            stop.cancel();
            assert!($codec::$decode(&graph, document.id(), &full, &stop).is_err());
        }};
    }
    check_cover!(isotrip_toml, decode_document, "toml", b"date = 1979-05-27");
    check_cover!(isotrip_yaml, decode_stream, "yaml", b"a: &one 1\nb: *one");
    Ok(())
}

#[test]
fn a_dataset_witness_requires_the_same_writer_even_for_identical_bytes() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let target = engine.endpoint("trig")?;
    let unit = engine.read(engine.endpoint("nt")?.format, b"<urn:s> <urn:p> <urn:o> .")?;
    let product = engine.export(&unit, &target, Preset::Archive)?;
    engine.recover(&product, &target)?;
    let next = engine.endpoint("nq")?;
    let chained = engine.convert_after(
        &product.ledger,
        &target,
        &product.primary,
        &next,
        Preset::Archive,
    )?;
    engine.recover(&chained, &next)?;
    let registry = isotrip_rdf::registry();
    let alias = Alias::lookup("trig")?;
    let mut spec = isotrip_format::definition(&alias).ok_or("grammar")?;
    spec.id = "urn:example:other".into();
    let plan = registry.compile(Arc::new(spec), Direction::Read)?;
    let limits = isotrip_format::Amounts::PORTABLE;
    let bindings = isotrip_rdf::bindings(&registry, &[(alias, plan)], limits)?;
    let changed = Engine::new(&stop).with_physical(Physical::new(limits).datasets(bindings));
    assert_eq!(
        changed.export(&unit, &target, Preset::Archive)?.primary,
        product.primary
    );
    assert!(changed.recover(&product, &target).is_err());
    assert!(changed.recover(&chained, &next).is_err());
    Ok(())
}

#[test]
fn a_continued_product_recovers_across_an_encoding_step() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let csv = engine.endpoint("csv")?;
    let packed = engine.endpoint("csv.gz")?;
    let json = engine.endpoint("json")?;
    let first = engine.convert(&csv, b"x,y\r\n1,2\r\n", &packed, Preset::Archive)?;
    let next = engine.convert_after(
        &first.ledger,
        &packed,
        &first.primary,
        &json,
        Preset::Archive,
    )?;
    engine.recover(&next, &json)?;

    // The earlier encoding step is still checked against its definitions.
    let other_stop = Cancellation::default();
    let changed = octets_engine_under(&other_stop, Some("urn:example:other"))?;
    assert!(changed.recover(&next, &json).is_err());

    // A continued ledger names the reader of its own product only.
    let yaml = engine.endpoint("yaml")?;
    let bytes = engine.endpoint("bytes")?;
    let read = engine.convert(&yaml, b"a: 1\n", &json, Preset::Archive)?;
    let copied =
        engine.convert_after(&read.ledger, &bytes, &read.primary, &bytes, Preset::Strict)?;
    assert!(read.ledger.reader.is_some());
    assert!(copied.ledger.reader.is_none());
    Ok(())
}

#[test]
fn host_dataset_ceilings_control_documents_and_both_archive_directions() -> Result<()> {
    let stop = Cancellation::default();
    let mut engine = Engine::new(&stop);
    let grammar = engine.endpoint("nt")?.format;
    let text = b"<urn:s> <urn:p> <urn:o> .";
    let unit = engine.read(grammar.clone(), text)?;
    let archive = engine.archive(&unit)?;
    engine.rdf.parser_work = 0;
    assert!(engine.read(grammar, text).is_err());
    engine.file.rdf.rows = 0;
    assert!(engine.archive(&unit).is_err());
    assert!(engine.read(Format::unit(), &archive).is_err());
    Ok(())
}

#[test]
fn documents_reopen_after_wire_transfer() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    for (format, source) in [
        (Format::tree(), "{\"x\":2,\"x\":1}"),
        (engine.endpoint("toml")?.format, "key = 1\n"),
        (engine.endpoint("yml")?.format, "x: 2\n"),
        (engine.endpoint("md")?.format, "# Title\n\nSome text.\n"),
        (engine.endpoint("org")?.format, "* Title\nText\n"),
        (
            Format::Parts(isotrip_parts::installed().alias().clone()),
            "Subject: test\r\n\r\nHello\r\n",
        ),
        (Format::matrix(), "a,b\r\n1,2\r\n"),
    ] {
        let bytes = engine.archive(&engine.read(format.clone(), source.as_bytes())?)?;
        let output = engine.convert(
            &Format::unit().into(),
            &bytes,
            &format.into(),
            Preset::Strict,
        )?;
        assert_eq!(output.primary, source.as_bytes());
        assert_eq!(output.ledger.count(), 0);
        // The document returns from its verified cover.
        let delivered = output.ledger.steps.last().map(|step| step.operation);
        assert_eq!(delivered, Some(Operation::Original));
    }
    let raw = engine.endpoint("bytes")?;
    let output = engine.convert(&raw, b"raw", &raw, Preset::Strict)?;
    assert_eq!(output.ledger.steps[0].operation, Operation::Exact);
    for format in [
        Format::tree(),
        engine.endpoint("toml")?.format,
        engine.endpoint("yml")?.format,
    ] {
        let unit = engine.value(
            &format,
            &Item {
                title: "Title".to_owned(),
            },
        )?;
        let output = engine.export(&unit, &format.into(), Preset::Strict)?;
        assert!(std::str::from_utf8(&output.primary)?.contains("Title"));
    }
    Ok(())
}

type Pairs = std::collections::BTreeSet<(usize, usize)>;
type Outcome = fn(&Cancellation) -> std::result::Result<Pairs, InferenceError>;

/// An inference that counts its calls and then gives a fixed outcome.
#[derive(Debug)]
struct Fake {
    calls: std::cell::Cell<usize>,
    outcome: Outcome,
}

impl Fake {
    fn new(outcome: Outcome) -> Self {
        Self {
            calls: std::cell::Cell::new(0),
            outcome,
        }
    }
}

impl Inference for Fake {
    fn subproperties(
        &self,
        _: &RdfDataset,
        _: &[String],
        _: &[&str],
        _: InferenceLimits,
        stop: &Cancellation,
    ) -> std::result::Result<Pairs, InferenceError> {
        self.calls.set(self.calls.get() + 1);
        (self.outcome)(stop)
    }
}

fn semantics<'a>(operation: &'a Fake, schema: &'a RdfDataset) -> Semantics<'a> {
    Semantics {
        operation,
        schema,
        limits: InferenceLimits {
            stored_facts: 1,
            join_steps: 1,
            term_bytes: 1,
        },
    }
}

fn field(name: &str, property: &str) -> Field {
    Field {
        name: name.into(),
        property: property.into(),
    }
}

/// Exact and bound fields never reach a selected inference, and a sidecar
/// export verifies in a fresh engine only under the same declarations.
#[test]
fn declared_mappings_run_without_inference_and_replay() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("ttl")?),
        br#"<urn:s> <urn:title> "Title" ; <urn:p> "Ann" ."#,
    )?;
    let fields = [field("author", "urn:author"), field("title", "urn:title")];
    let bindings = [Binding {
        source: "urn:p".into(),
        field: "author".into(),
    }];
    let fake = Fake::new(|_| Ok(Pairs::new()));
    let schema = RdfDatasetBuilder::new().freeze()?;
    let resolution = Resolution {
        bindings: &bindings,
        inference: Some(semantics(&fake, &schema)),
    };
    let target = Format::matrix().into();
    let result = engine.mapped(&unit, &resolution, &fields, &target, Preset::Sidecar)?;
    assert_eq!(result.primary, b"author,title\r\nAnn,Title\r\n");

    let fresh = Cancellation::default();
    let verifier = Engine::new(&fresh);
    verifier.recover_mapped(&result, &resolution, &fields, &target)?;
    let other = [field("writer", "urn:p"), field("title", "urn:title")];
    assert!(
        verifier
            .recover_mapped(&result, &Resolution::default(), &other, &target)
            .is_err()
    );
    assert_eq!(fake.calls.get(), 0);
    Ok(())
}

/// A requested inference without a complete answer gives a diagnostic and no
/// product. This includes a cancellation that the evaluator does not report
/// and an answer that names a predicate the unit does not hold.
#[test]
fn failed_inference_yields_no_product() -> Result<()> {
    let stop = Cancellation::default();
    let unit = Engine::new(&stop).read(
        Format::Rdf(isotrip_format::Alias::lookup("ttl")?),
        br#"<urn:s> <urn:p> "v" ."#,
    )?;
    let schema = RdfDatasetBuilder::new().freeze()?;
    let fields = [field("label", "urn:label")];
    let outcomes: [(Outcome, &str); 5] = [
        (
            |_| Err(InferenceError::Unavailable("absent".into())),
            "inference unavailable: absent",
        ),
        (|_| Err(InferenceError::Cancelled), "inference cancelled"),
        (
            |_| Err(InferenceError::Incomplete("limit".into())),
            "inference incomplete: limit",
        ),
        (
            |stop| {
                stop.cancel();
                Ok([(0, 0)].into())
            },
            "inference cancelled",
        ),
        (
            |_| Ok([(1, 0)].into()),
            "inference unavailable: the answer names an unknown position",
        ),
    ];
    for (outcome, diagnostic) in outcomes {
        let stop = Cancellation::default();
        let fake = Fake::new(outcome);
        let resolution = Resolution {
            bindings: &[],
            inference: Some(semantics(&fake, &schema)),
        };
        let target = Format::matrix().into();
        let refused = Engine::new(&stop)
            .mapped(&unit, &resolution, &fields, &target, Preset::Useful)
            .expect_err("no product");
        assert!(refused.is::<InferenceError>());
        assert_eq!(refused.to_string(), diagnostic);
        assert_eq!(fake.calls.get(), 1);
    }
    Ok(())
}

/// A mapped export writes one row for each subject and graph, and refuses a
/// repeated cell.
#[test]
fn mapped_rows_follow_subject_and_graph() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let fields = [field("title", "urn:title")];
    let target = Format::matrix().into();
    let unit = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        br#"<urn:s> <urn:title> "A" . <urn:g> { <urn:s> <urn:title> "B" . <urn:t> <urn:title> "C" . }"#,
    )?;
    let exact = Resolution::default();
    let result = engine.mapped(&unit, &exact, &fields, &target, Preset::Useful)?;
    assert_eq!(result.primary, b"title\r\nA\r\nB\r\nC\r\n");
    let repeated = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("ttl")?),
        br#"<urn:s> <urn:title> "A", "B" ."#,
    )?;
    let refused = engine
        .mapped(&repeated, &exact, &fields, &target, Preset::Useful)
        .expect_err("repeated cell");
    assert_eq!(refused.to_string(), "multiple values for one mapped field");
    Ok(())
}

/// The complete declaration is validated before any field resolves.
#[test]
fn malformed_declarations_are_refused() {
    let stop = Cancellation::default();
    let source = ["urn:p".to_owned()];
    let good = field("a", "urn:p");
    let bind = |source: &str, field: &str| Binding {
        source: source.into(),
        field: field.into(),
    };
    let many: Vec<_> = (0..=1024)
        .map(|index| field(&index.to_string(), "urn:p"))
        .collect();
    let refuses = |bindings: &[Binding], fields: &[Field]| {
        let resolution = Resolution {
            bindings,
            inference: None,
        };
        correspond(&resolution, &source, fields, &stop).is_err()
    };
    let one = std::slice::from_ref(&good);
    assert!(!refuses(&[], one));
    assert!(refuses(&[], &[]));
    assert!(refuses(&[], &[field("", "urn:p")]));
    assert!(refuses(&[], &[good.clone(), good.clone()]));
    assert!(refuses(&[], &[good.clone(), field("b", "not an IRI")]));
    assert!(refuses(&[], &many));
    assert!(refuses(&[bind("urn:p", "missing")], one));
    assert!(refuses(&[bind("urn:p", "a"), bind("urn:p", "a")], one));
    assert!(refuses(&[bind("not an IRI", "a")], one));
    // A bound field never falls back to its exact predicate.
    assert!(refuses(&[bind("urn:absent", "a")], one));
}

#[test]
fn rust_values_retain_fields_through_json_and_itp() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = engine.value(
        &Format::tree(),
        &vec![Item {
            title: "a,b".to_owned(),
        }],
    )?;
    let archived = engine.archive(&unit)?;
    let output = engine.convert(
        &Format::unit().into(),
        &archived,
        &Format::matrix().into(),
        Preset::Useful,
    )?;
    let direct = engine.convert_value(
        &vec![Item {
            title: "a,b".to_owned(),
        }],
        &Format::matrix().into(),
        Preset::Useful,
    )?;
    assert_eq!(direct.primary, output.primary);
    assert_eq!(output.primary, b"title\r\n\"a,b\"\r\n");
    assert!(output.ledger.count() > 0);
    Ok(())
}

mod blanks;
pub(crate) mod identities;
mod losses;
mod prepared;
mod supplied;
mod views;

/// Export a unit that holds an original of the given media type beside records.
fn export_beside_records(engine: &Engine<'_>, media: &str, stop: &Cancellation) -> Result<()> {
    let records = Asset {
        profile: 2,
        media: Format::matrix().media().into(),
        source: b"a,b\r\n1,2\r\n".to_vec(),
    };
    export_beside(engine, media, records, stop)
}

fn export_beside(
    engine: &Engine<'_>,
    media: &str,
    second: Asset,
    stop: &Cancellation,
) -> Result<()> {
    let mut builder = RdfDatasetBuilder::new();
    let subject = builder.intern_iri("urn:subject")?;
    let predicate = builder.intern_iri("urn:predicate")?;
    builder.push_quad(subject, predicate, subject, None)?;
    let assets = vec![
        Asset {
            profile: 0,
            media: media.into(),
            source: b"a b\n".to_vec(),
        },
        second,
    ];
    let unit = Unit::attach(builder.freeze()?, assets, portable_limits().2.unit, stop)?;
    engine.export(&unit, &Format::matrix().into(), Preset::Sidecar)?;
    Ok(())
}

#[test]
fn an_original_of_another_model_beside_records_is_no_typed_source() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    for carrier in ["bytes", "gzip", "lines"] {
        let media = Alias::lookup(carrier)?.media.clone();
        export_beside_records(&engine, &media, &stop)
            .map_err(|error| format!("{carrier}: {error}"))?;
    }
    // A registration of rows stays a typed source, and without its reader the
    // records are not exported as assertions.
    let pages = Alias::lookup("parquet")?;
    let refusal = export_beside_records(&engine, &pages.media, &stop).err();
    match refusal
        .as_ref()
        .and_then(|error| error.downcast_ref::<TypedRefusal>())
    {
        Some(TypedRefusal::Unsupplied { format, .. }) => assert_eq!(format.name(), pages.name),
        other => return Err(format!("a typed source without its reader: {other:?}").into()),
    }
    // Text of an unknown registration can be the rows of the typed source. An
    // image or a registered document beside it is another asset.
    let [document, lines, items, batches] = ["json", "lines", "cbor", "arrow"]
        .map(|name| Alias::lookup(name).map(|alias| alias.media.clone()));
    let (document, lines, items, batches) = (document?, lines?, items?, batches?);
    let host = Physical::portable_documents().tables(Err(isotrip_format::Code::Capability));
    let limited = Engine::new(&stop).with_physical(host);
    let error = export_beside_records(&limited, &pages.media, &stop).expect_err("table plan");
    assert_eq!(
        error.downcast_ref(),
        Some(&isotrip_format::Code::Capability)
    );
    for (media, source, refused) in [
        (
            "text/tab-separated-values",
            b"a\tb\n1\t2\n".as_slice(),
            true,
        ),
        ("image/png", b"\x89PNG\r\n".as_slice(), false),
        (document.as_str(), b"{}".as_slice(), false),
        (lines.as_str(), b"Read me first.\n".as_slice(), false),
        (items.as_str(), b"\x01".as_slice(), false),
        (batches.as_str(), b"text".as_slice(), false),
    ] {
        let second = Asset {
            profile: 0,
            media: media.into(),
            source: source.to_vec(),
        };
        let limited_result = export_beside(&limited, &pages.media, second.clone(), &stop);
        if refused {
            let error = limited_result.expect_err("possible rows");
            assert_eq!(
                error.downcast_ref(),
                Some(&isotrip_format::Code::Capability)
            );
        } else {
            limited_result.map_err(|error| format!("{media}: {error}"))?;
        }
        let result = export_beside(&engine, &pages.media, second, &stop);
        let excluded = result.as_ref().is_err_and(|error| {
            matches!(
                error.downcast_ref::<TypedRefusal>(),
                Some(TypedRefusal::Excluded { .. })
            )
        });
        assert_eq!((excluded, result.is_ok()), (refused, !refused), "{media}");
    }
    Ok(())
}

/// The tests whose mappings [`identities`] holds to their identities.
const MAPPED: &[fn() -> Result<()>] = &[
    both_spellings_of_a_layer_give_one_ledger_and_one_plan,
    declared_mappings_run_without_inference_and_replay,
    mapped_rows_follow_subject_and_graph,
];
