// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Prepared mappings: one plan over several inputs, the checks of each input,
//! and the outcomes of reversal, absence, repetition and overlap.

use super::*;
use crate::execute::exact;
use isotrip_format::{Amounts, Domain, Quantity};
use isotrip_ledger::LossSubject;
use isotrip_model::Interrupt;

const FIRST: &str = r#"<urn:a> <urn:title> "Alpha" ; <urn:author> "Ann" .
    <urn:b> <urn:title> "Beta" ; <urn:other> "x" ."#;
const SECOND: &str = r#"<urn:c> <urn:title> "Gamma"@en ; <urn:author> "Cy" ; <urn:other> "y" .
    <urn:d> <urn:author> "Di" ; <urn:title> "Delta" ."#;

pub(super) fn turtle(engine: &Engine<'_>, text: &str) -> Result<Unit> {
    engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("ttl")?),
        text.as_bytes(),
    )
}

fn mapping<'a>(
    columns: &'a [Column],
    schema: &'a Schema,
    target: &'a Endpoint,
    preset: Preset,
) -> Mapping<'a> {
    Mapping {
        columns,
        resolution: Resolution::default(),
        schema,
        selection: View::Expanded,
        dependencies: &[],
        target,
        preset,
        limits: portable_limits().0,
        flow: Flow::Forward,
    }
}

fn prepare(
    engine: &Engine<'_>,
    columns: &[Column],
    unit: &Unit,
    preset: Preset,
) -> Result<Prepared> {
    let schema = Schema::of(unit.expanded());
    engine.prepare(&mapping(columns, &schema, &Format::matrix().into(), preset))
}

fn run(engine: &Engine<'_>, plan: &Prepared, unit: &Unit, preset: Preset) -> Result<Execution> {
    engine.execute(plan, &Carrier::unit(unit, View::Expanded), preset)
}

/// The numbers that a step names for a loss code.
pub(super) fn numbers(step: &Step, code: &str) -> Result<Vec<usize>> {
    let mut found = Vec::new();
    for entry in step.realized.as_deref().ok_or("not observed")?.entries() {
        if let (true, LossSubject::Resource { identifier, .. }) =
            (entry.code == code, &entry.subject)
        {
            found.push(identifier.parse()?);
        }
    }
    found.sort_unstable();
    Ok(found)
}

pub(super) fn refusal<T: std::error::Error + 'static>(error: &Error) -> Result<&T> {
    Ok(error.downcast_ref::<T>().ok_or("another refusal")?)
}

/// One plan over two inputs of one schema gives the bytes, the ledger and the
/// selected source locations that a fresh plan gives for each input, prepares
/// once, and retains the same bytes after every run. The one-shot export is
/// the same path.
#[test]
fn one_plan_over_two_inputs_equals_a_fresh_plan_for_each() -> Result<()> {
    let stop = Cancellation::default();
    let (engine, fresh) = (Engine::new(&stop), Engine::new(&stop));
    let (first, second) = (turtle(&engine, FIRST)?, turtle(&engine, SECOND)?);
    let columns = [
        Column::forward("title", "urn:title"),
        Column::forward("author", "urn:author"),
    ];
    let fields = [field("title", "urn:title"), field("author", "urn:author")];
    let plan = prepare(&engine, &columns, &first, Preset::Sidecar)?;
    let retained = plan.retained_bytes();
    assert!(retained > size_of::<Prepared>());
    for unit in [&first, &second] {
        let reused = run(&engine, &plan, unit, Preset::Sidecar)?;
        let own = prepare(&fresh, &columns, unit, Preset::Sidecar)?;
        let new = run(&fresh, &own, unit, Preset::Sidecar)?;
        assert_eq!(reused.product.primary, new.product.primary);
        assert_eq!(reused.product.ledger.steps, new.product.ledger.steps);
        assert_eq!(reused.records, new.records);
        assert_eq!(reused.plan, new.plan);
        let one_shot = fresh.mapped(
            unit,
            &Resolution::default(),
            &fields,
            &Format::matrix().into(),
            Preset::Sidecar,
        )?;
        assert_eq!(one_shot.primary, reused.product.primary);
        assert_eq!(one_shot.ledger.steps, reused.product.ledger.steps);
    }
    assert_eq!(
        run(&engine, &plan, &first, Preset::Sidecar)?
            .product
            .primary,
        b"title,author\r\nAlpha,Ann\r\nBeta,\"\"\r\n"
    );
    // The plan prepared once for every run. Each fresh path prepared again.
    assert_eq!((engine.preparations(), plan.preparations()), (1, 1));
    assert_eq!(fresh.preparations(), 4);
    assert_eq!(plan.retained_bytes(), retained);
    // The product recovers from its witness under the plan that made it.
    let product = run(&engine, &plan, &second, Preset::Sidecar)?.product;
    engine.recover_prepared(&product, &plan)?;
    Ok(())
}

/// The locations that a run states and the numbers that its ledger states
/// partition the assertions of the input: each assertion is carried by a cell
/// or charged as unmapped.
#[test]
fn selected_locations_and_unmapped_losses_cover_each_assertion() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, FIRST)?;
    let columns = [Column::forward("title", "urn:title")];
    let plan = prepare(&engine, &columns, &unit, Preset::Useful)?;
    let execution = run(&engine, &plan, &unit, Preset::Useful)?;
    let mut selected: Vec<usize> = execution
        .records
        .iter()
        .flat_map(|record| &record.cells)
        .filter_map(|cell| match cell {
            Some(Origin::Assertion(number)) => Some(*number),
            _ => None,
        })
        .collect();
    selected.extend(numbers(
        &execution.product.ledger.steps()[0],
        report::code(report::Loss::Unmapped),
    )?);
    selected.sort_unstable();
    let total = unit.explicit().rdf_row_count();
    assert_eq!(selected, (1..=total).collect::<Vec<_>>());
    assert_eq!(execution.records[0].subject, "urn:a");
    assert_eq!(execution.records[0].graph, None);
    Ok(())
}

/// An input that differs from the plan in schema, scope, dependencies or
/// authorization is refused with a diagnostic that names the difference, and
/// the plan runs the matching input afterwards.
#[test]
fn a_changed_schema_scope_dependency_or_authorization_is_refused() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, FIRST)?;
    let columns = [Column::forward("title", "urn:title")];
    let plan = prepare(&engine, &columns, &unit, Preset::Useful)?;
    let expanded = |unit| Carrier::unit(unit, View::Expanded);

    let extra = turtle(&engine, &format!("{FIRST} <urn:a> <urn:extra> \"z\" ."))?;
    let error = engine
        .execute(&plan, &expanded(&extra), Preset::Useful)
        .expect_err("added");
    assert_eq!(
        refusal::<Mismatch>(&error)?,
        &Mismatch::Schema {
            added: vec!["urn:extra".into()],
            removed: vec![]
        }
    );
    assert!(error.to_string().contains("urn:extra"));
    let narrow = turtle(&engine, r#"<urn:a> <urn:title> "A" ; <urn:author> "x" ."#)?;
    let error = engine
        .execute(&plan, &expanded(&narrow), Preset::Useful)
        .expect_err("removed");
    assert_eq!(
        refusal::<Mismatch>(&error)?,
        &Mismatch::Schema {
            added: vec![],
            removed: vec!["urn:other".into()]
        }
    );

    let explicit = Carrier::unit(&unit, View::Explicit);
    let error = engine
        .execute(&plan, &explicit, Preset::Useful)
        .expect_err("scope");
    assert_eq!(
        refusal::<Mismatch>(&error)?,
        &Mismatch::Scope {
            bound: View::Expanded,
            presented: View::Explicit
        }
    );

    let needs = [[7; 32]];
    let dependent = expanded(&unit).with_dependencies(&needs);
    let error = engine
        .execute(&plan, &dependent, Preset::Useful)
        .expect_err("dependencies");
    assert_eq!(
        refusal::<Mismatch>(&error)?,
        &Mismatch::Dependencies {
            missing: vec![],
            unexpected: needs.to_vec()
        }
    );

    let error = engine
        .execute(&plan, &expanded(&unit), Preset::Strict)
        .expect_err("authorization");
    assert_eq!(
        refusal::<Mismatch>(&error)?,
        &Mismatch::Authorization {
            bound: Preset::Useful,
            presented: Preset::Strict
        }
    );
    assert!(error.to_string().contains("useful"));

    run(&engine, &plan, &unit, Preset::Useful)?;
    Ok(())
}

/// A reversed column reads the subjects of its predicate for the record that
/// each object names, a fixed column repeats its text, and an absent value is
/// an empty cell with a ledger entry and no location.
#[test]
fn a_reversed_column_names_the_object_record_and_a_missing_value_is_reported() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(
        &engine,
        r#"<urn:a> <urn:child> <urn:c> . <urn:b> <urn:child> <urn:d> . <urn:c> <urn:label> "C" ."#,
    )?;
    let columns = [
        Column::forward("label", "urn:label"),
        Column::reverse("parent", "urn:child"),
        Column::fixed("kind", "person"),
    ];
    let plan = prepare(&engine, &columns, &unit, Preset::Useful)?;
    let execution = run(&engine, &plan, &unit, Preset::Useful)?;
    assert_eq!(
        execution.product.primary,
        b"label,parent,kind\r\nC,urn:a,person\r\n\"\",urn:b,person\r\n"
    );
    let subjects: Vec<_> = execution
        .records
        .iter()
        .map(|r| r.subject.as_str())
        .collect();
    assert_eq!(subjects, ["urn:c", "urn:d"]);
    // Both cells of the first record name their assertion, the fixed one none;
    // the second record lacks its label.
    let cells = |index: usize| execution.records[index].cells.clone();
    assert!(matches!(cells(0)[..], [Some(_), Some(_), None]));
    assert!(matches!(cells(1)[..], [None, Some(_), None]));
    let projection = &execution.product.ledger.steps()[0];
    assert_eq!(
        numbers(projection, report::code(report::Loss::Missing))?,
        [4]
    );
    Ok(())
}

/// A reversed column over a literal object is refused, naming the field and
/// the assertion, because a literal cannot name a record.
#[test]
fn reversing_a_literal_object_is_refused() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, r#"<urn:a> <urn:child> "x" ."#)?;
    let columns = [Column::reverse("parent", "urn:child")];
    let plan = prepare(&engine, &columns, &unit, Preset::Useful)?;
    let error = run(&engine, &plan, &unit, Preset::Useful).expect_err("literal object");
    assert!(matches!(
        refusal::<MapRefusal>(&error)?,
        MapRefusal::Reversed { field, assertion: 1 } if field == "parent"
    ));
    Ok(())
}

/// A field without a source predicate is refused when the plan is prepared,
/// and so is a declaration that reads nothing from the source.
#[test]
fn a_missing_field_is_refused_at_preparation() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, FIRST)?;
    let columns = [
        Column::forward("title", "urn:title"),
        Column::forward("gone", "urn:gone"),
    ];
    let error = prepare(&engine, &columns, &unit, Preset::Useful).expect_err("missing");
    assert_eq!(error.to_string(), "no correspondence for gone");
    let fixed = [Column::fixed("kind", "person")];
    let error = prepare(&engine, &fixed, &unit, Preset::Useful).expect_err("nothing read");
    assert_eq!(refusal::<MapRefusal>(&error)?, &MapRefusal::NoSource);
    assert_eq!(engine.preparations(), 0);
    Ok(())
}

/// A record with two values for one field is refused with the field, the
/// record and both assertions, and the existing message.
#[test]
fn a_repeated_value_names_the_field_the_record_and_both_assertions() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, r#"<urn:s> <urn:title> "A", "B" ."#)?;
    let columns = [Column::forward("title", "urn:title")];
    let plan = prepare(&engine, &columns, &unit, Preset::Useful)?;
    let error = run(&engine, &plan, &unit, Preset::Useful).expect_err("repeated");
    assert_eq!(error.to_string(), "multiple values for one mapped field");
    let MapRefusal::Multiple {
        field,
        graph,
        subject,
        first,
        second,
    } = refusal::<MapRefusal>(&error)?
    else {
        return Err("another refusal".into());
    };
    assert_eq!(
        (field.as_str(), graph, subject.as_str()),
        ("title", &None, "urn:s")
    );
    assert_eq!(
        std::collections::BTreeSet::from([*first, *second]),
        std::collections::BTreeSet::from([1, 2])
    );
    Ok(())
}

/// Two columns that read one predicate both fill, state the overlap, and name
/// the one assertion that fanned out to both cells.
#[test]
fn overlapping_columns_both_fill_and_are_reported() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, r#"<urn:s> <urn:title> "A" ."#)?;
    let columns = [
        Column::forward("name", "urn:title"),
        Column::forward("label", "urn:title"),
    ];
    let plan = prepare(&engine, &columns, &unit, Preset::Useful)?;
    let expected = Overlap {
        selection: "urn:title".into(),
        holders: vec!["name".into(), "label".into()],
    };
    assert_eq!(plan.overlaps(), std::slice::from_ref(&expected));
    let execution = run(&engine, &plan, &unit, Preset::Useful)?;
    assert_eq!(execution.product.primary, b"name,label\r\nA,A\r\n");
    assert_eq!(execution.overlaps, [expected]);
    assert_eq!(
        execution.records[0].cells,
        [Some(Origin::Assertion(1)), Some(Origin::Assertion(1))]
    );
    Ok(())
}

/// A literal keeps its spelling in the cell, and its datatype, language and
/// direction are reported, never silently dropped. A strict authorization
/// refuses the loss.
#[test]
fn literal_spelling_is_kept_and_its_other_parts_are_reported() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(
        &engine,
        r#"<urn:a> <urn:price> "1.50"^^<http://www.w3.org/2001/XMLSchema#decimal> .
           <urn:b> <urn:price> "שלום"@he--rtl ."#,
    )?;
    let columns = [Column::forward("price", "urn:price")];
    let plan = prepare(&engine, &columns, &unit, Preset::Useful)?;
    let execution = run(&engine, &plan, &unit, Preset::Useful)?;
    assert_eq!(
        execution.product.primary,
        "price\r\n1.50\r\nשלום\r\n".as_bytes()
    );
    let projection = &execution.product.ledger.steps()[0];
    assert_eq!(
        numbers(projection, report::code(report::Loss::Datatype))?.len(),
        1
    );
    assert_eq!(
        numbers(projection, report::code(report::Loss::Direction))?.len(),
        1
    );
    assert_eq!(
        numbers(projection, report::code(report::Loss::Language))?.len(),
        1
    );
    let strict = prepare(&engine, &columns, &unit, Preset::Strict)?;
    assert!(run(&engine, &strict, &unit, Preset::Strict).is_err());
    Ok(())
}

/// A declared conversion keeps a value only when its type holds the value and
/// its spelling exactly. A value that the type would round, and one whose
/// spelling it would normalize, are refused.
#[test]
fn a_declared_conversion_refuses_a_change_of_precision_or_spelling() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let cents = Kind::Scaled {
        scale: 2,
        low: -100_000,
        high: 100_000,
    };
    for (text, outcome) in [
        ("1.25", Ok(())),
        ("1.255", Err("inexact or malformed decimal")),
        (
            "1.5",
            Err("the type would change the spelling of the value"),
        ),
    ] {
        let unit = turtle(&engine, &format!(r#"<urn:a> <urn:price> "{text}" ."#))?;
        let columns = [Column::forward("price", "urn:price").converting(cents.clone())];
        let plan = prepare(&engine, &columns, &unit, Preset::Useful)?;
        match (run(&engine, &plan, &unit, Preset::Useful), outcome) {
            (Ok(execution), Ok(())) => {
                assert_eq!(
                    execution.product.primary,
                    format!("price\r\n{text}\r\n").as_bytes()
                );
            }
            (Err(error), Err(reason)) => assert!(matches!(
                refusal::<MapRefusal>(&error)?,
                MapRefusal::Conversion { reason: found, .. } if *found == reason
            )),
            (other, expected) => {
                return Err(format!("{text}: {other:?} against {expected:?}").into());
            }
        }
    }
    Ok(())
}

/// REGRESSION: an engine without physical operations converts to a type without
/// a compact cell under the portable digit ceiling. A stop request during a
/// conversion is an interrupt, and not a verdict on the value.
#[test]
fn a_standalone_engine_converts_general_numbers_and_reports_a_stop() -> Result<()> {
    let integer = || Domain::Integer;
    let most = Amounts::PORTABLE[Quantity::Digits];
    let (admitted, refused) = ("9".repeat(most), "9".repeat(most + 1));
    for (domain, text, held) in [
        (integer(), "7", true),
        (integer(), admitted.as_str(), true),
        (integer(), refused.as_str(), false),
        (Domain::Rational, "1/3", true),
        (Domain::Sequence(Box::new(integer())), r#"["1"]"#, true),
    ] {
        let kind = Kind::of(domain).0;
        let stop = Cancellation::default();
        let engine = Engine::new(&stop);
        let field = isotrip_profile::Field {
            name: "v".to_owned(),
            predicate: "urn:v".to_owned(),
            distinction: String::new(),
            nullable: false,
            kind: kind.clone(),
        };
        assert_eq!(exact(&engine, &field, text)?.is_ok(), held, "{text}");

        let literal = text.replace('"', "\\\"");
        let unit = turtle(&engine, &format!(r#"<urn:a> <urn:v> "{literal}" ."#))?;
        let columns = [Column::forward("v", "urn:v").converting(kind)];
        let plan = prepare(&engine, &columns, &unit, Preset::Useful)?;
        assert_eq!(
            run(&engine, &plan, &unit, Preset::Useful).is_ok(),
            held,
            "{text}"
        );

        stop.cancel();
        let error = exact(&engine, &field, text).expect_err("stopped");
        assert_eq!(*refusal::<Interrupt>(&error)?, Interrupt::Cancelled);
    }
    Ok(())
}

/// The plan has no reverse operation: a reverse flow is refused with the
/// statement that an edit is a separate admitted operation.
#[test]
fn a_reverse_flow_is_refused() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let columns = [Column::forward("title", "urn:title")];
    let target = Format::matrix().into();
    let reverse = Mapping {
        flow: Flow::Reverse,
        ..mapping(&columns, &schema, &target, Preset::Useful)
    };
    let error = engine.prepare(&reverse).expect_err("reverse");
    assert_eq!(refusal::<MapRefusal>(&error)?, &MapRefusal::Reverse);
    assert!(error.to_string().contains("separate admitted operation"));
    assert!(error.to_string().contains("grants no permission to edit"));
    Ok(())
}

/// An inference runs once, when the plan is prepared, and no run repeats it.
#[test]
fn inference_runs_once_at_preparation() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, FIRST)?;
    let fake = Fake::new(|_| Ok([(2, 0)].into()));
    let schema = RdfDatasetBuilder::new().freeze()?;
    let predicates = Schema::of(unit.expanded());
    let columns = [Column::forward("heading", "urn:heading")];
    let target = Format::matrix().into();
    let plan = engine.prepare(&Mapping {
        resolution: Resolution {
            bindings: &[],
            inference: Some(semantics(&fake, &schema)),
        },
        ..mapping(&columns, &predicates, &target, Preset::Useful)
    })?;
    for _ in 0..2 {
        let execution = run(&engine, &plan, &unit, Preset::Useful)?;
        assert_eq!(execution.product.primary, b"heading\r\nAlpha\r\nBeta\r\n");
    }
    assert_eq!(fake.calls.get(), 1);
    Ok(())
}

/// The identity separates a column that reads its property exactly from one
/// whose different property is bound to the same predicate.
#[test]
fn the_identity_holds_the_declared_property_beside_its_resolution() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let target = Format::matrix().into();
    let exact = [Column::forward("title", "urn:title")];
    let bound = [Column::forward("title", "urn:heading")];
    let bindings = [Binding {
        source: "urn:title".into(),
        field: "title".into(),
    }];
    let one = engine.prepare(&mapping(&exact, &schema, &target, Preset::Useful))?;
    let other = engine.prepare(&Mapping {
        resolution: Resolution {
            bindings: &bindings,
            inference: None,
        },
        ..mapping(&bound, &schema, &target, Preset::Useful)
    })?;
    let (first, second) = (
        run(&engine, &one, &unit, Preset::Useful)?,
        run(&engine, &other, &unit, Preset::Useful)?,
    );
    assert_eq!(first.product.primary, second.product.primary);
    assert_ne!(one.identity(), other.identity());
    Ok(())
}

/// The retained bytes grow with the text that a plan holds.
#[test]
fn retained_bytes_grow_with_fixed_values_and_registered_layer_names() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let unit = turtle(&engine, FIRST)?;
    let schema = Schema::of(unit.expanded());
    let long = "x".repeat(10_000);
    let retained = |value: &str, name: &str| -> Result<usize> {
        let columns = [
            Column::forward("title", "urn:title"),
            Column::fixed("source", value),
        ];
        let target = engine.endpoint(name)?;
        Ok(engine
            .prepare(&mapping(&columns, &schema, &target, Preset::Useful))?
            .retained_bytes())
    };
    let short = retained("x", "csv.gz")?;
    assert!(retained(&long, "csv.gz")? >= short + long.len() - 1);
    // The layer names in a plan are `gzip` and `bytes`, whatever spelling selected them.
    assert_eq!(retained("x", "csv.bytes")?, short + 1);
    Ok(())
}

/// A fixed value of a converted column is judged when a plan is prepared for a
/// readable target: a spelling that the type would change refuses the
/// preparation, and the spelling of the type is written.
#[test]
fn a_fixed_value_is_judged_by_its_conversion_at_preparation() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = turtle(&engine, r#"<urn:a> <urn:title> "Alpha" ."#)?;
    let columns = |price: &str| {
        [
            Column::forward("title", "urn:title"),
            Column::fixed("price", price).converting(Kind::Scaled {
                scale: 2,
                low: -100_000,
                high: 100_000,
            }),
        ]
    };
    let error = prepare(&engine, &columns("1.5"), &unit, Preset::Useful).expect_err("respelled");
    assert!(matches!(
        refusal::<MapRefusal>(&error)?,
        MapRefusal::Declaration(reason) if reason.contains("field price")
            && reason.contains("the type would change the spelling of the value")
    ));
    let plan = prepare(&engine, &columns("1.50"), &unit, Preset::Useful)?;
    assert_eq!(
        run(&engine, &plan, &unit, Preset::Useful)?.product.primary,
        b"title,price\r\nAlpha,1.50\r\n"
    );
    Ok(())
}

/// The tests whose mappings [`identities`] holds to their identities.
pub(super) const MAPPED: &[fn() -> Result<()>] = &[
    a_changed_schema_scope_dependency_or_authorization_is_refused,
    a_declared_conversion_refuses_a_change_of_precision_or_spelling,
    a_fixed_value_is_judged_by_its_conversion_at_preparation,
    a_repeated_value_names_the_field_the_record_and_both_assertions,
    a_reversed_column_names_the_object_record_and_a_missing_value_is_reported,
    inference_runs_once_at_preparation,
    literal_spelling_is_kept_and_its_other_parts_are_reported,
    one_plan_over_two_inputs_equals_a_fresh_plan_for_each,
    overlapping_columns_both_fill_and_are_reported,
    retained_bytes_grow_with_fixed_values_and_registered_layer_names,
    reversing_a_literal_object_is_refused,
    selected_locations_and_unmapped_losses_cover_each_assertion,
    the_identity_holds_the_declared_property_beside_its_resolution,
];
