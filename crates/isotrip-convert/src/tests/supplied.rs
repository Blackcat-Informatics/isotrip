// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Supplied bindings: the typed adapter, the prepared query that it selects,
//! and the refusals that leave no product.

use super::prepared::turtle;
use super::*;
use isotrip_model::{Interrupt, Limits};

const FIRST: &str = r#"<urn:a> <urn:title> "Alpha" ; <urn:author> "Ann" .
    <urn:b> <urn:title> "Beta" ; <urn:other> "x" ."#;
const SECOND: &str = r#"<urn:c> <urn:title> "Gamma"@en ; <urn:author> "Cy" ; <urn:other> "y" ."#;
const SELECTION: &str =
    "SELECT ?s ?t ?a WHERE { ?s <urn:title> ?t . OPTIONAL { ?s <urn:author> ?a } }";

fn binding(id: &str, order: usize, source: &str) -> SuppliedBinding {
    SuppliedBinding {
        id: id.into(),
        order,
        source: source.into(),
        base: None,
        template: "CONSTRUCT { ?s <urn:title> ?t }".into(),
        terms: RecordTerms::default(),
        selected: vec![
            Selected {
                field: format!("{id}-title"),
                subject: "s".into(),
                value: "t".into(),
            },
            Selected {
                field: format!("{id}-author"),
                subject: "s".into(),
                value: "a".into(),
            },
        ],
        drops: vec!["drop".into()],
        residue: vec![],
        proofs: vec![format!("proof:{id}")],
        diagnostics: vec![format!("diagnostic:{id}")],
    }
}

fn supplied<'a>(
    bindings: &'a [SuppliedBinding],
    schema: &'a Schema,
    target: &'a Endpoint,
) -> Supplied<'a> {
    Supplied {
        bindings,
        schema,
        selection: View::Expanded,
        dependencies: &[],
        target,
        preset: Preset::Useful,
        limits: portable_limits().0,
        ceilings: QueryLimits {
            fuel: 10_000_000,
            answers: 10_000,
            cells: 1_000_000,
        },
        flow: Flow::Forward,
    }
}

fn run(engine: &Engine<'_>, plan: &Prepared, unit: &Unit) -> Result<Execution> {
    engine.execute(plan, &Carrier::unit(unit, View::Expanded), Preset::Useful)
}

fn refusal(error: &Error) -> Result<&MapRefusal> {
    super::prepared::refusal(error)
}

/// A supplied forward mapping runs through the prepared query of its binding,
/// over two inputs of one schema, with the bytes, ledger and locations of a
/// fresh plan. The proof references, diagnostics and drops that the binding
/// carries come back unchanged, in order, and the counts and retained bytes
/// are reported.
#[test]
fn a_supplied_mapping_runs_over_two_inputs_and_carries_its_notes_through() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let (first, second) = (turtle(&engine, FIRST)?, turtle(&engine, SECOND)?);
    let schema = Schema::of(first.expanded());
    let target = Format::matrix().into();
    let bindings = [binding("b", 1, SELECTION)];
    let plan = engine.prepare_supplied(&supplied(&bindings, &schema, &target))?;
    assert_eq!((plan.preparations(), engine.preparations()), (2, 1));
    assert!(plan.retained_bytes() > size_of::<Prepared>());
    let retained = plan.retained_bytes();
    let reused = run(&engine, &plan, &first)?;
    assert_eq!(
        reused.product.primary,
        b"b-title,b-author\r\nAlpha,Ann\r\nBeta,\"\"\r\n"
    );
    assert_eq!(
        reused.notes,
        [Notes {
            binding: "b".into(),
            proofs: vec!["proof:b".into()],
            diagnostics: vec!["diagnostic:b".into()],
            drops: vec!["drop".into()],
        }]
    );
    assert_eq!(reused.records[1].cells[1], None);
    assert!(matches!(
        &reused.records[0].cells[0],
        Some(Origin::Solution { binding, .. }) if &**binding == "b"
    ));
    for unit in [&first, &second] {
        let own = Engine::shared(&stop);
        let fresh = own.prepare_supplied(&supplied(&bindings, &schema, &target))?;
        let (one, two) = (run(&engine, &plan, unit)?, run(&own, &fresh, unit)?);
        assert_eq!(one.product.primary, two.product.primary);
        assert_eq!(one.product.ledger.steps, two.product.ledger.steps);
        assert_eq!(one.records, two.records);
        assert_eq!(one.plan, two.plan);
    }
    assert_eq!(plan.retained_bytes(), retained);
    assert_eq!(engine.preparations(), 1);
    Ok(())
}

/// A binding with a lowering residue is refused when the plan is prepared, and
/// so are a source selection that is not a SELECT query, bindings that share
/// an order, a reverse request and an engine that cannot carry its
/// cancellation to the evaluator.
#[test]
fn unsafe_programs_are_refused_before_any_run() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let mut residue = binding("b", 1, SELECTION);
    residue.residue = vec!["FILTER (?t != \"x\")".into()];
    let error = engine
        .prepare_supplied(&supplied(&[residue], &schema, &target))
        .expect_err("residue");
    assert!(matches!(
        refusal(&error)?,
        MapRefusal::Residue { binding, expressions } if binding == "b" && expressions.len() == 1
    ));
    assert!(error.to_string().contains("could not preserve"));

    let construct = [binding(
        "k",
        1,
        "CONSTRUCT { ?s <urn:p> ?t } WHERE { ?s <urn:title> ?t }",
    )];
    let error = engine
        .prepare_supplied(&supplied(&construct, &schema, &target))
        .expect_err("not a SELECT");
    assert!(matches!(refusal(&error)?, MapRefusal::Declaration(_)));

    let tied = [binding("b", 1, SELECTION), binding("c", 1, SELECTION)];
    let error = engine
        .prepare_supplied(&supplied(&tied, &schema, &target))
        .expect_err("order");
    assert!(
        matches!(refusal(&error)?, MapRefusal::Order { order: 1, bindings } if bindings.len() == 2)
    );

    let bindings = [binding("b", 1, SELECTION)];
    let reverse = Supplied {
        flow: Flow::Reverse,
        ..supplied(&bindings, &schema, &target)
    };
    let error = engine.prepare_supplied(&reverse).expect_err("reverse");
    assert_eq!(refusal(&error)?, &MapRefusal::Reverse);

    let plain = Cancellation::default();
    let error = Engine::new(&plain)
        .prepare_supplied(&supplied(&bindings, &schema, &target))
        .expect_err("token");
    assert_eq!(refusal(&error)?, &MapRefusal::Unshared);
    assert_eq!(engine.preparations(), 0);
    Ok(())
}

/// A selection that calls a function whose value differs between two runs
/// over one input is refused at preparation, in a projection, in a filter
/// and in a nested pattern. Recovery replays a plan and compares the bytes.
#[test]
fn a_selection_whose_value_differs_between_two_runs_is_refused() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    for (name, source) in [
        (
            "NOW",
            "SELECT ?s ?t ?a WHERE { ?s <urn:title> ?x . BIND(STR(NOW()) AS ?t) }",
        ),
        (
            "UUID",
            "SELECT ?s ?t ?a WHERE { ?s <urn:title> ?x . BIND(UUID() AS ?t) }",
        ),
        (
            "STRUUID",
            "SELECT ?s ?t ?a WHERE { ?s <urn:title> ?x . BIND(STRUUID() AS ?t) }",
        ),
        (
            "RAND",
            "SELECT ?s ?t ?a WHERE { ?s <urn:title> ?t . FILTER(RAND() < 2) }",
        ),
        (
            "RAND",
            "SELECT ?s ?t ?a WHERE { ?s <urn:title> ?t . FILTER EXISTS { ?s ?p ?o . FILTER(RAND() < 2) } }",
        ),
    ] {
        let error = engine
            .prepare_supplied(&supplied(&[binding("v", 1, source)], &schema, &target))
            .expect_err(name);
        assert!(
            matches!(refusal(&error)?, MapRefusal::Declaration(reason) if reason.contains(&format!("calls {name},"))),
            "{name}: {error}"
        );
    }
    let stable = "SELECT ?s ?t ?a WHERE { ?s <urn:title> ?x . BIND(UCASE(STR(?x)) AS ?t) }";
    Engine::shared(&stop).prepare_supplied(&supplied(
        &[binding("v", 1, stable)],
        &schema,
        &target,
    ))?;
    Ok(())
}

/// One malformed value of the final match refuses the whole execution: the
/// answer holds a well-formed record, and no product exists.
#[test]
fn a_malformed_final_match_releases_no_output() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(
        &engine,
        r#"<urn:a> <urn:title> "ok" . _:x <urn:title> "bad" ."#,
    )?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let bindings = [binding("b", 1, SELECTION)];
    let plan = engine.prepare_supplied(&supplied(&bindings, &schema, &target))?;
    let error = run(&engine, &plan, &unit).expect_err("blank subject");
    assert!(matches!(
        refusal(&error)?,
        MapRefusal::Malformed { binding, variable, row: 2, .. } if binding == "b" && variable == "s"
    ));

    // A blank value has no stable spelling in a record.
    let unit = turtle(&engine, r"<urn:a> <urn:title> _:x .")?;
    let schema = Schema::of(unit.expanded());
    let plan = engine.prepare_supplied(&supplied(&bindings, &schema, &target))?;
    let error = run(&engine, &plan, &unit).expect_err("blank value");
    assert!(matches!(
        refusal(&error)?,
        MapRefusal::Malformed { variable, row: 1, .. } if variable == "t"
    ));
    Ok(())
}

/// Record admission is bound to the plan independently of the structural target.
#[test]
fn selected_terms_restrict_names_and_values() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let mut bindings = [binding("titles", 1, SELECTION)];
    let prepare = |b: &[SuppliedBinding]| engine.prepare_supplied(&supplied(b, &schema, &target));
    let wide = prepare(&bindings)?;
    run(&engine, &wide, &unit)?;
    bindings[0].terms.values = RecordValues::Iri;
    let iri = prepare(&bindings)?;
    assert_ne!(wide.identity(), iri.identity());
    let error = run(&engine, &iri, &unit).expect_err("literal title");
    assert!(matches!(refusal(&error)?, MapRefusal::Malformed { variable, .. } if variable == "t"));
    bindings[0].terms.values = RecordValues::Text;
    bindings[0].terms.subject_prefix = "urn:a".into();
    let narrow = prepare(&bindings)?;
    assert_ne!(wide.identity(), narrow.identity());
    let error = run(&engine, &narrow, &unit).expect_err("second subject outside prefix");
    assert!(matches!(refusal(&error)?, MapRefusal::Malformed { variable, .. } if variable == "s"));
    Ok(())
}

/// An exhausted ceiling, a cancellation and an evaluation failure each return
/// an error and no product.
#[test]
fn a_ceiling_a_cancellation_and_a_failed_evaluation_return_no_product() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let bindings = [binding("b", 1, SELECTION)];

    let starved = Supplied {
        ceilings: QueryLimits {
            fuel: 1,
            answers: 10_000,
            cells: 1_000_000,
        },
        ..supplied(&bindings, &schema, &target)
    };
    let plan = engine.prepare_supplied(&starved)?;
    let error = run(&engine, &plan, &unit).expect_err("fuel");
    assert!(matches!(refusal(&error)?, MapRefusal::Budget { binding, .. } if binding == "b"));

    let service = "SELECT ?s ?t ?a WHERE { SERVICE <urn:remote> { ?s <urn:title> ?t } }";
    let plan = engine.prepare_supplied(&supplied(&[binding("r", 1, service)], &schema, &target))?;
    let error = run(&engine, &plan, &unit).expect_err("no remote evaluation");
    assert!(matches!(refusal(&error)?, MapRefusal::Evaluation { binding, .. } if binding == "r"));

    let plan = engine.prepare_supplied(&supplied(&bindings, &schema, &target))?;
    stop.cancel();
    let error = run(&engine, &plan, &unit).expect_err("cancelled");
    assert_eq!(
        error.downcast_ref::<Interrupt>(),
        Some(&Interrupt::Cancelled)
    );
    Ok(())
}

/// Two bindings that select one source overlap: both run, and the plan states
/// the overlap.
#[test]
fn bindings_that_select_one_source_are_reported_as_overlapping() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let bindings = [binding("b", 1, SELECTION), binding("c", 2, SELECTION)];
    let plan = engine.prepare_supplied(&supplied(&bindings, &schema, &target))?;
    assert_eq!(
        plan.overlaps(),
        [Overlap {
            selection: SELECTION.into(),
            holders: vec!["b".into(), "c".into()]
        }]
    );
    let execution = run(&engine, &plan, &unit)?;
    assert_eq!(
        execution.product.primary,
        b"b-title,b-author,c-title,c-author\r\nAlpha,Ann,Alpha,Ann\r\nBeta,\"\",Beta,\"\"\r\n"
    );
    let proofs: Vec<_> = execution
        .notes
        .iter()
        .map(|note| (note.binding.as_str(), note.proofs.as_slice()))
        .collect();
    assert_eq!(
        proofs,
        [
            ("b", ["proof:b".to_owned()].as_slice()),
            ("c", ["proof:c".to_owned()].as_slice())
        ]
    );
    Ok(())
}

/// A binding that reads one value per record, as `field` from `value`.
fn single(id: &str, source: &str, field: &str, value: &str) -> SuppliedBinding {
    SuppliedBinding {
        selected: vec![Selected {
            field: field.into(),
            subject: "s".into(),
            value: value.into(),
        }],
        ..binding(id, 1, source)
    }
}

fn csv(engine: &Engine<'_>, bindings: &[SuppliedBinding], unit: &Unit) -> Result<Execution> {
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let plan = engine.prepare_supplied(&supplied(bindings, &schema, &target))?;
    run(engine, &plan, unit)
}

/// An answer keeps only the variables that a selected template of its binding
/// reads, and each template still reads its own variable, also where a
/// released variable stands before it.
#[test]
fn an_answer_keeps_only_the_variables_that_a_template_reads() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let wide = [binding(
        "b",
        1,
        "SELECT ?o ?s ?p ?t ?a WHERE { ?s <urn:title> ?t . ?s ?p ?t .
            OPTIONAL { ?s <urn:other> ?o } OPTIONAL { ?s <urn:author> ?a } }",
    )];
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let plan = engine.prepare_supplied(&supplied(&wide, &schema, &target))?;
    let crate::prepared::Body::Select(select) = &plan.body else {
        return Err("a supplied plan selects".into());
    };
    let mut answers = [None];
    let matched = engine.final_match(select, unit.expanded(), 16, &mut answers)?;
    assert_eq!(matched.len(), 4);
    drop(matched);
    let Some(purrdf_core::SparqlResult::Solutions {
        variables, rows, ..
    }) = &answers[0]
    else {
        return Err("the answer is a solution sequence".into());
    };
    assert_eq!(variables, &["s", "t", "a"]);
    assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [3, 3]);

    let narrow = [binding("b", 1, SELECTION)];
    let (wide, narrow) = (csv(&engine, &wide, &unit)?, csv(&engine, &narrow, &unit)?);
    assert_eq!(
        wide.product.primary,
        b"b-title,b-author\r\nAlpha,Ann\r\nBeta,\"\"\r\n"
    );
    assert_eq!(wide.product.primary, narrow.product.primary);
    assert_eq!(wide.records, narrow.records);
    Ok(())
}

/// Two values that differ in datatype, language, direction or kind of term
/// are two values for one field, and a repeated solution of one term is one.
#[test]
fn a_different_term_for_one_field_is_refused() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let titles = [single(
        "b",
        "SELECT ?s ?t WHERE { ?s <urn:title> ?t }",
        "title",
        "t",
    )];
    for pair in [
        r#""chat"@en, "chat"@fr"#,
        r#""1"^^<http://www.w3.org/2001/XMLSchema#integer>,
           "1"^^<http://www.w3.org/2001/XMLSchema#decimal>"#,
        r#""x"@en--ltr, "x"@en--rtl"#,
        r#"<urn:x>, "urn:x""#,
    ] {
        let unit = turtle(&engine, &format!("<urn:a> <urn:title> {pair} ."))?;
        let error = csv(&engine, &titles, &unit).expect_err(pair);
        assert!(
            matches!(refusal(&error)?, MapRefusal::Multiple { field, .. } if field == "title"),
            "{pair}"
        );
    }
    let twice = [single(
        "b",
        "SELECT ?s ?t WHERE { { ?s <urn:title> ?t } UNION { ?s <urn:title> ?t } }",
        "title",
        "t",
    )];
    let unit = turtle(&engine, r#"<urn:a> <urn:title> "chat"@en ."#)?;
    assert_eq!(
        csv(&engine, &twice, &unit)?.product.primary,
        b"title\r\nchat\r\n"
    );
    Ok(())
}

/// A record whose selected value is unbound keeps its row, with an empty cell
/// that the ledger reports.
#[test]
fn a_record_without_a_bound_value_keeps_its_row() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(
        &engine,
        r#"<urn:a> <urn:title> "Alpha" . <urn:b> <urn:other> "x" ."#,
    )?;
    let titles = [single(
        "b",
        "SELECT ?s ?t WHERE { ?s ?p ?o . OPTIONAL { ?s <urn:title> ?t } }",
        "title",
        "t",
    )];
    let execution = csv(&engine, &titles, &unit)?;
    assert_eq!(execution.product.primary, b"title\r\nAlpha\r\n\"\"\r\n");
    assert_eq!(execution.records[1].subject, "urn:b");
    assert_eq!(execution.records[1].cells, [None]);
    let projection = &execution.product.ledger.steps()[0];
    assert_eq!(
        super::prepared::numbers(projection, report::code(report::Loss::Missing))?,
        [2]
    );
    Ok(())
}

/// A solution does not say which assertions it covers, so every assertion of
/// the selected dataset is charged, also when the query matches nothing.
#[test]
fn every_assertion_is_charged_when_no_solution_shows_what_it_covers() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let total = unit.explicit().rdf_row_count();
    for source in [
        "SELECT ?s ?t WHERE { ?s <urn:title> ?t }",
        "SELECT ?s ?t WHERE { ?s <urn:absent> ?t }",
    ] {
        let execution = csv(&engine, &[single("b", source, "title", "t")], &unit)?;
        let projection = &execution.product.ledger.steps()[0];
        assert_eq!(
            super::prepared::numbers(projection, report::code(report::Loss::Unmapped))?,
            (1..=total).collect::<Vec<_>>(),
            "{source}"
        );
    }
    Ok(())
}

/// The identity of a plan holds the notes of each binding under that binding,
/// and a run returns them by binding.
#[test]
fn notes_belong_to_their_binding() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let with_proof = |on: &str| {
        ["b", "c"].map(|id| SuppliedBinding {
            proofs: if id == on { vec!["p".into()] } else { vec![] },
            ..binding(id, if id == "b" { 1 } else { 2 }, SELECTION)
        })
    };
    let (on_b, on_c) = (with_proof("b"), with_proof("c"));
    let plan_b = engine.prepare_supplied(&supplied(&on_b, &schema, &target))?;
    let plan_c = engine.prepare_supplied(&supplied(&on_c, &schema, &target))?;
    assert_ne!(plan_b.identity(), plan_c.identity());
    let notes = run(&engine, &plan_c, &unit)?.notes;
    assert_eq!(
        (
            notes[0].proofs.len(),
            notes[1].binding.as_str(),
            notes[1].proofs.as_slice()
        ),
        (0, "c", ["p".to_owned()].as_slice())
    );
    Ok(())
}

/// A template that reads a variable that the selection does not project is
/// refused at preparation, naming the variable and the binding.
#[test]
fn an_unprojected_variable_is_refused_at_preparation() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let modified = "SELECT DISTINCT ?s ?t WHERE { ?s <urn:title> ?t } ORDER BY ?s LIMIT 5";
    let projected = [single("b", modified, "title", "t")];
    engine.prepare_supplied(&supplied(&projected, &schema, &target))?;
    let typo = [single("b", modified, "title", "typo")];
    let error = engine
        .prepare_supplied(&supplied(&typo, &schema, &target))
        .expect_err("unprojected");
    assert_eq!(
        refusal(&error)?,
        &MapRefusal::Unprojected {
            binding: "b".into(),
            field: "title".into(),
            variable: "typo".into(),
        }
    );
    assert!(error.to_string().contains("?typo"));
    Ok(())
}

/// The item limit bounds the matches, one for each solution that a selected
/// template reads, also where they all fill one cell: eight solutions of one
/// record read by two templates run at sixteen items and are refused at
/// fifteen.
#[test]
fn the_item_limit_bounds_the_matches_of_a_supplied_plan() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(&engine, r#"<urn:a> <urn:title> "Alpha" ."#)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let bindings = [binding(
        "b",
        1,
        "SELECT ?s ?t ?a WHERE { ?s <urn:title> ?t . VALUES ?a { 1 1 1 1 1 1 1 1 } }",
    )];
    let at = |items| -> Result<Execution> {
        let limited = Supplied {
            limits: Limits {
                items,
                ..portable_limits().0
            },
            ..supplied(&bindings, &schema, &target)
        };
        run(&engine, &engine.prepare_supplied(&limited)?, &unit)
    };
    assert_eq!(at(16)?.product.primary, b"b-title,b-author\r\nAlpha,1\r\n");
    let error = at(15).expect_err("sixteen matches");
    assert_eq!(error.to_string(), "mapped cell limit");
    Ok(())
}

/// A supplied plan runs only while the engine polls the token that the
/// evaluator polls.
#[test]
fn a_replaced_stop_token_refuses_a_supplied_run() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let other = Cancellation::default();
    let mut engine = Engine::shared(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let bindings = [binding("b", 1, SELECTION)];
    let plan = engine.prepare_supplied(&supplied(&bindings, &schema, &target))?;
    run(&engine, &plan, &unit)?;
    engine.stop = &other;
    let error = run(&engine, &plan, &unit).expect_err("two tokens");
    assert_eq!(refusal(&error)?, &MapRefusal::Unshared);
    Ok(())
}

/// A product of a supplied plan recovers from its witness under the plan
/// that made it. The witness holds each blank node under the label of its
/// key, so a selection whose answer depends on a label of the source gives
/// another answer in the replay, and recovery refuses the product.
#[test]
fn a_supplied_product_recovers_unless_its_answer_depends_on_a_blank_label() -> Result<()> {
    let stop = Arc::new(Cancellation::default());
    let engine = Engine::shared(&stop);
    let unit = turtle(
        &engine,
        r#"<urn:a> <urn:title> "Alpha" ; <urn:by> _:z .
            <urn:b> <urn:title> "Beta" ; <urn:by> _:y ."#,
    )?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let sidecar = |order: &str| -> Result<(Prepared, Product)> {
        let source = format!(
            "SELECT ?s ?t WHERE {{ ?s <urn:title> ?t ; <urn:by> ?b }} ORDER BY {order} LIMIT 1"
        );
        let bindings = [single("b", &source, "title", "t")];
        let plan = engine.prepare_supplied(&Supplied {
            preset: Preset::Sidecar,
            ..supplied(&bindings, &schema, &target)
        })?;
        let carrier = Carrier::unit(&unit, View::Expanded);
        let product = engine.execute(&plan, &carrier, Preset::Sidecar)?.product;
        Ok((plan, product))
    };
    let (plan, product) = sidecar("?t")?;
    assert_eq!(product.primary, b"title\r\nAlpha\r\n");
    engine.recover_prepared(&product, &plan)?;
    let (plan, product) = sidecar("?b")?;
    assert_eq!(product.primary, b"title\r\nBeta\r\n");
    let refused = engine
        .recover_prepared(&product, &plan)
        .expect_err("another answer over the witness");
    assert!(refused.to_string().contains("mismatch"), "{refused}");
    Ok(())
}

/// The tests whose mappings [`identities`] holds to their identities.
pub(super) const MAPPED: &[fn() -> Result<()>] = &[
    a_ceiling_a_cancellation_and_a_failed_evaluation_return_no_product,
    a_different_term_for_one_field_is_refused,
    a_malformed_final_match_releases_no_output,
    a_record_without_a_bound_value_keeps_its_row,
    a_replaced_stop_token_refuses_a_supplied_run,
    a_selection_whose_value_differs_between_two_runs_is_refused,
    a_supplied_mapping_runs_over_two_inputs_and_carries_its_notes_through,
    a_supplied_product_recovers_unless_its_answer_depends_on_a_blank_label,
    an_answer_keeps_only_the_variables_that_a_template_reads,
    an_unprojected_variable_is_refused_at_preparation,
    bindings_that_select_one_source_are_reported_as_overlapping,
    every_assertion_is_charged_when_no_solution_shows_what_it_covers,
    notes_belong_to_their_binding,
    selected_terms_restrict_names_and_values,
    the_item_limit_bounds_the_matches_of_a_supplied_plan,
];
