// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::*;
use isotrip_convert::{
    Column, Engine, Error, Field, Flow, Format, Mapping, Preset, Resolution, Schema, Semantics,
    Unit, View, correspond, portable_limits,
};

const PREFIX: &str = "@prefix r: <http://www.w3.org/2000/01/rdf-schema#> .\n";

fn token() -> Arc<Cancellation> {
    Arc::new(Cancellation::default())
}

fn read(engine: &Engine<'_>, format: &str, text: &str) -> Result<Unit, Error> {
    engine.read(engine.endpoint(format)?.format, text.as_bytes())
}

fn semantics<'a>(operation: &'a Rdfs, schema: &'a RdfDataset) -> Resolution<'a> {
    Resolution {
        bindings: &[],
        inference: Some(Semantics {
            operation,
            schema,
            limits: LIMITS,
        }),
    }
}

fn label() -> [Field; 1] {
    [Field {
        name: "label".into(),
        property: "urn:label".into(),
    }]
}

fn predicates(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}

/// A sidecar export through a transitive declaration verifies in a fresh
/// engine with its own evaluator. A schema with a literal is accepted.
#[test]
fn mapped_names_follow_transitive_property_declarations() -> Result<(), Error> {
    let stop = token();
    let engine = Engine::new(&stop);
    let rdfs = Rdfs::new(Arc::clone(&stop));
    let schema = read(
        &engine,
        "ttl",
        &format!(
            "{PREFIX}<urn:p> r:subPropertyOf <urn:q> ; r:label \"P\"@en . \
             <urn:q> r:subPropertyOf <urn:label> ."
        ),
    )?;
    let unit = read(&engine, "ttl", r#"<urn:s> <urn:p> "Title" ."#)?;
    let target = Format::matrix().into();
    let result = engine.mapped(
        &unit,
        &semantics(&rdfs, schema.explicit()),
        &label(),
        &target,
        Preset::Sidecar,
    )?;
    assert_eq!(result.primary, b"label\r\nTitle\r\n");
    // The plan reads no list, so its identity states no table definition.
    let plan = engine.prepare(&Mapping {
        columns: &label().each_ref().map(Column::from),
        resolution: semantics(&rdfs, schema.explicit()),
        schema: &Schema::of(unit.expanded()),
        selection: View::Expanded,
        dependencies: &[],
        target: &target,
        preset: Preset::Sidecar,
        limits: portable_limits().0,
        flow: Flow::Forward,
    })?;
    let identity = plan
        .identity()
        .iter()
        .fold(String::new(), |text, byte| text + &format!("{byte:02x}"));
    assert_eq!(
        identity,
        "05cb2c9615190ffd4959313e17d65867d925d9778e6159f87b8db5e2dae7c95f"
    );
    let fresh = token();
    let verifier = Rdfs::new(Arc::clone(&fresh));
    Engine::new(&fresh).recover_mapped(
        &result,
        &semantics(&verifier, schema.explicit()),
        &label(),
        &target,
    )?;
    Ok(())
}

/// An exact predicate beats inferred candidates, which are otherwise ambiguous.
/// An unrelated predicate is no match.
#[test]
fn exact_predicates_precede_ambiguous_inferred_candidates() -> Result<(), Error> {
    let stop = token();
    let engine = Engine::new(&stop);
    let rdfs = Rdfs::new(Arc::clone(&stop));
    let schema = read(
        &engine,
        "ttl",
        &format!(
            "{PREFIX}<urn:a> r:subPropertyOf <urn:label> . <urn:b> r:subPropertyOf <urn:label> ."
        ),
    )?;
    let resolution = semantics(&rdfs, schema.explicit());
    let resolve = |names: &[&str]| correspond(&resolution, &predicates(names), &label(), &stop);
    assert_eq!(resolve(&["urn:a", "urn:b", "urn:label"])?, [2]);
    let refused = resolve(&["urn:a", "urn:b"]).expect_err("two candidates");
    assert_eq!(refused.to_string(), "ambiguous correspondence for label");
    let refused = resolve(&["urn:c"]).expect_err("no candidate");
    assert_eq!(refused.to_string(), "no correspondence for label");
    Ok(())
}

/// Schema statements in a named graph neither match nor compete.
#[test]
fn named_graph_declarations_do_not_count() -> Result<(), Error> {
    let stop = token();
    let engine = Engine::new(&stop);
    let rdfs = Rdfs::new(Arc::clone(&stop));
    let schema = read(
        &engine,
        "trig",
        &format!(
            "{PREFIX}<urn:a> r:subPropertyOf <urn:label> .
             <urn:g> {{ <urn:b> r:subPropertyOf <urn:label> . }}"
        ),
    )?;
    let resolution = semantics(&rdfs, schema.explicit());
    let resolve = |names: &[&str]| correspond(&resolution, &predicates(names), &label(), &stop);
    assert_eq!(resolve(&["urn:a", "urn:b"])?, [0]);
    assert!(resolve(&["urn:b"]).is_err());
    Ok(())
}

/// The caller's limits and cancellation reach the evaluator, and each yields
/// its own failure.
#[test]
fn limits_and_cancellation_reach_the_evaluator() -> Result<(), Error> {
    let stop = token();
    let engine = Engine::new(&stop);
    let rdfs = Rdfs::new(Arc::clone(&stop));
    let schema = read(
        &engine,
        "ttl",
        &format!("{PREFIX}<urn:p> r:subPropertyOf <urn:label> ."),
    )?;
    let small = InferenceLimits {
        stored_facts: 1,
        ..LIMITS
    };
    assert!(matches!(
        rdfs.subproperties(schema.explicit(), &[], &[], small, &stop),
        Err(InferenceError::Incomplete(_))
    ));
    stop.cancel();
    assert!(matches!(
        rdfs.subproperties(schema.explicit(), &[], &[], LIMITS, &stop),
        Err(InferenceError::Cancelled)
    ));
    Ok(())
}

/// A schema answers over the documents it imports: one that it holds, or one
/// that the evaluator supplies. An import that neither holds gives no answer,
/// and neither does a supplied document that the schema does not import. The
/// same statement about a node that heads no ontology is data. An evaluator
/// serves only the engine whose token it holds.
#[test]
fn unloaded_imports_and_foreign_tokens_are_refused() -> Result<(), Error> {
    const OWL: &str = "http://www.w3.org/2002/07/owl#";
    let stop = token();
    let engine = Engine::new(&stop);
    let rdfs = Rdfs::new(Arc::clone(&stop));
    let answer = |rdfs: &Rdfs, text: &str, token: &Cancellation| {
        read(&engine, "ttl", text).map(|schema| {
            rdfs.subproperties(
                schema.explicit(),
                &predicates(&["urn:p"]),
                &["urn:label"],
                LIMITS,
                token,
            )
        })
    };
    let found = BTreeSet::from([(0, 0)]);
    let data = format!(
        "{PREFIX}<urn:o> <{OWL}imports> <urn:other> . <urn:p> r:subPropertyOf <urn:label> ."
    );
    assert!(matches!(answer(&rdfs, &data, &stop)?, Ok(pairs) if pairs == found));
    let header = format!("{data} <urn:o> a <{OWL}Ontology> .");
    let refused = answer(&rdfs, &header, &stop)?.expect_err("unloaded import");
    assert_eq!(
        refused.to_string(),
        "inference incomplete: no document for the import of <urn:other>: neither the schema nor \
         the evaluator holds it"
    );
    let merged = format!("{header} <urn:other> a <{OWL}Ontology> .");
    assert!(matches!(answer(&rdfs, &merged, &stop)?, Ok(pairs) if pairs == found));
    let importing = format!(
        "{PREFIX}<urn:o> a <{OWL}Ontology> ; <{OWL}imports> <urn:other> . \
         <urn:p> r:subPropertyOf <urn:mid> ."
    );
    let document = read(
        &engine,
        "ttl",
        &format!("{PREFIX}<urn:mid> r:subPropertyOf <urn:label> ."),
    )?;
    let supplied =
        Rdfs::new(Arc::clone(&stop)).import("urn:other", Arc::clone(document.explicit()))?;
    assert!(matches!(answer(&supplied, &importing, &stop)?, Ok(pairs) if pairs == found));
    assert!(matches!(
        answer(&supplied, &data, &stop)?,
        Err(InferenceError::Unavailable(_))
    ));
    assert!(matches!(
        answer(&rdfs, &merged, &Cancellation::default())?,
        Err(InferenceError::Unavailable(_))
    ));
    Ok(())
}
