// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Observed losses compared with the contract and the prediction, their
//! partition by cause, their origin across later steps and the two report
//! forms.

use super::octets_engine;
use super::*;
use crate::report::{E_EVIDENCE, E_LOSS, Loss, Occurrence, code};
use isotrip_format::LossTarget;
use isotrip_ledger::{LossGraphName, LossValue};
use purrdf_core::TermRef;
use std::collections::{BTreeMap, BTreeSet};

const GMEOW: &str = "https://blackcatinformatics.ca/gmeow/";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// An annotated assertion in a named graph that no field selects, a separate
/// reifier in the default graph whose triple term holds a tagged literal, a
/// directional literal, an empty string, a missing field and an empty graph.
const PARTITION: &str = r#"
<urn:excluded> { <urn:a> <urn:note> "n" ~ <urn:r1> {| <urn:src> "s" |} . }
<urn:r2> <http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies> <<( <urn:a> <urn:label> "kept"@en )>> .
<urn:a> <urn:label> "salaam"@ar--rtl .
<urn:b> <urn:label> "" ;
    <urn:code> "c" .
<urn:empty> {}
"#;

fn trig_source() -> Endpoint {
    Format::Rdf(isotrip_format::Alias::lookup("trig").expect("published grammar")).into()
}

fn refusal(error: Error) -> Result<Refusal> {
    Ok(*error
        .downcast::<Refusal>()
        .map_err(|error| format!("expected a refusal, got {error}"))?)
}

/// The count view for one target, by code.
fn counts(ledger: &Ledger, to: &str) -> BTreeMap<String, Option<u64>> {
    ledger
        .counts()
        .into_iter()
        .filter(|row| row.to == to)
        .map(|row| (row.code, row.count))
        .collect()
}

fn known(pairs: &[(Loss, u64)]) -> BTreeMap<String, Option<u64>> {
    pairs
        .iter()
        .map(|&(loss, count)| (code(loss).to_owned(), Some(count)))
        .collect()
}

/// A step that states the installed losses for a target of this kind.
fn permitting(to: &str, target: LossTarget) -> Step {
    let mut step = Step::new("unit", to, Preset::Useful);
    step.state_installed(target);
    step
}

fn observed(step: &Step) -> Result<&LossLedger> {
    Ok(step.realized.as_deref().ok_or("not observed")?)
}

/// Every scalar of a JSON report by its pointer. Strings keep their escapes.
fn scalars(text: &str) -> Result<BTreeMap<String, String>> {
    use isotrip_json::{Profile, SourceDocument, analyze};
    let doc = analyze(
        SourceDocument {
            id: "urn:isotrip:report",
            bytes: text.as_bytes(),
        },
        &Profile::standard()?,
    )?;
    let mut out = BTreeMap::new();
    for value in doc.values() {
        if value.kind().is_scalar() {
            let raw = doc.text().get(value.span()).ok_or("invalid JSON span")?;
            out.insert(value.path().to_owned(), raw.to_owned());
        }
    }
    Ok(out)
}

type Statements = BTreeSet<(String, String, String)>;

/// The statements of an RDF report, with each IRI and literal by its text.
fn statements(engine: &Engine<'_>, text: &str) -> Result<Statements> {
    let unit = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        text.as_bytes(),
    )?;
    let data = unit.explicit();
    let name = |id| match data.resolve(id) {
        TermRef::Iri(iri) => iri.to_owned(),
        TermRef::Literal { lexical, .. } => lexical.to_owned(),
        _ => String::new(),
    };
    Ok(data
        .quads()
        .map(|q| (name(q.s), name(q.p), name(q.o)))
        .collect())
}

/// The node of the one report that the statements describe.
fn report_node(rdf: &Statements) -> Result<&str> {
    let class = format!("{GMEOW}ExchangeReport");
    let mut reports = rdf
        .iter()
        .filter(|(_, p, o)| p == RDF_TYPE && *o == class)
        .map(|(s, _, _)| s.as_str());
    match (reports.next(), reports.next()) {
        (Some(report), None) => Ok(report),
        _ => Err("expected one report".into()),
    }
}

/// Require that the JSON and RDF reports of a committed ledger state the same
/// digests, observed counts, recovery, carried losses and delivered
/// witnesses.
fn agree(engine: &Engine<'_>, ledger: &Ledger) -> Result<()> {
    let json = scalars(&ledger.json()?)?;
    let rdf = statements(engine, &ledger.trig()?)?;
    let report = report_node(&rdf)?;
    let has = |s: &str, p: &str, o: &str| {
        rdf.contains(&(s.to_owned(), format!("{GMEOW}{p}"), o.to_owned()))
    };
    assert_eq!(json["/status"], "committed");
    assert!(has(
        report,
        "reportStatus",
        &format!("{GMEOW}reportCommitted")
    ));
    let last = ledger.steps().last().ok_or("empty ledger")?;
    assert!(has(
        &format!("{report}:product"),
        "contentDigest",
        &last.primary
    ));
    let delivered: BTreeSet<String> = rdf
        .iter()
        .filter(|(_, p, _)| *p == format!("{GMEOW}deliveredWitness"))
        .map(|(_, _, o)| o.clone())
        .collect();
    let expected: BTreeSet<String> = ledger
        .steps()
        .iter()
        .enumerate()
        .skip(ledger.operation())
        .filter(|(_, step)| step.witness.is_some())
        .map(|(i, _)| format!("{report}:step:{i}:witness"))
        .collect();
    assert_eq!(delivered, expected);
    for (i, step) in ledger.steps().iter().enumerate() {
        assert_eq!(json[&format!("/steps/{i}/primary")], step.primary);
        let mut realized: BTreeMap<String, u64> = step
            .contract
            .entries()
            .iter()
            .map(|entry| (entry.code.to_string(), 0))
            .collect();
        let mut returned = BTreeSet::new();
        // A `returned` record with the entries of `realized` names it.
        let shared = json
            .get(&format!("/steps/{i}/returned"))
            .is_some_and(|record| record == "realized");
        for (path, value) in &json {
            if path.starts_with(&format!("/steps/{i}/realized/")) && path.ends_with("/code") {
                *realized.entry(value.clone()).or_default() += 1;
            }
            if path.starts_with(&format!("/steps/{i}/returned/")) && path.ends_with("/code") {
                returned.insert(value.clone());
            }
        }
        for (code, count) in &realized {
            let entry = format!("{report}:step:{i}:realized:{code}");
            assert!(has(&entry, "lossCount", &count.to_string()), "{entry}");
            let recovery = match (*count, shared || returned.contains(code)) {
                (0, _) => None,
                (_, true) => Some("recoveryIrreversible"),
                (_, false) => Some("recoveryArchival"),
            };
            for method in ["recoveryIrreversible", "recoveryArchival"] {
                let stated = has(&entry, "recoveryMethod", &format!("{GMEOW}{method}"));
                assert_eq!(stated, recovery == Some(method), "{entry} {method}");
            }
        }
        carried_agree(&json, &rdf, report, i);
    }
    Ok(())
}

/// Require that the RDF report states each group that the JSON report
/// carries at step `i` with its origin, count, recovery and archive.
fn carried_agree(json: &BTreeMap<String, String>, rdf: &Statements, report: &str, i: usize) {
    let has = |s: &str, p: &str, o: &str| {
        rdf.contains(&(s.to_owned(), format!("{GMEOW}{p}"), o.to_owned()))
    };
    for k in 0.. {
        let Some(origin) = json.get(&format!("/steps/{i}/carried/{k}/origin")) else {
            break;
        };
        let code = &json[&format!("/steps/{i}/carried/{k}/code")];
        let entry = format!("{report}:step:{i}:carried:{origin}:{code}");
        let source = format!("{report}:step:{origin}");
        assert!(has(&entry, "originatingStep", &source));
        assert!(has(
            &entry,
            "lossCount",
            &json[&format!("/steps/{i}/carried/{k}/count")]
        ));
        // An archive of an earlier operation is named as the evidence that
        // recovers the entry; any other carried loss is final.
        let archive = json.get(&format!("/steps/{i}/carried/{k}/archive"));
        let witness = format!("{source}:witness");
        assert_eq!(has(&entry, "lossEvidence", &witness), archive.is_some());
        let method = if let Some(digest) = archive {
            assert!(has(&witness, "witnessDigest", digest));
            "recoveryArchival"
        } else {
            "recoveryIrreversible"
        };
        assert!(has(&entry, "recoveryMethod", &format!("{GMEOW}{method}")));
    }
}

#[test]
fn observation_is_compared_with_the_contract_and_the_prediction() {
    let checked = |contract: &[Loss], predicted: usize, observed: &[Loss]| {
        let mut step = permitting("json", LossTarget::Records);
        if contract.is_empty() {
            step.exact();
        } else {
            step.permit(contract);
            step.predict(Loss::Term, predicted);
        }
        step.observe(
            observed
                .iter()
                .enumerate()
                .map(|(i, &definition)| Occurrence::at(definition, "assertion", i + 1, None)),
        );
        Ledger::default()
            .check(&step)
            .map_err(|refused| (refused.code, refused.reason, refused.loss))
    };
    let refused = |kind, reason: &str, loss: Loss| {
        Err::<(), _>((kind, reason.to_owned(), code(loss).to_owned()))
    };
    let term = Loss::Term;
    let allowed = [term, Loss::Language];
    assert_eq!(checked(&allowed, 2, &[term, term]), Ok(()));
    assert_eq!(
        checked(&allowed, 1, &[term, term]),
        refused(E_LOSS, "loss exceeds the prediction", term)
    );
    assert_eq!(checked(&[term], 1, &[term]), Ok(()));
    assert_eq!(
        checked(&[term], 1, &[term, Loss::Language]),
        refused(E_LOSS, "undeclared loss", Loss::Language)
    );
    assert_eq!(checked(&[], 0, &[]), Ok(()));
    assert_eq!(
        checked(&[], 0, &[term]),
        refused(E_EVIDENCE, "false claim of exactness", term)
    );
    let mut ledger = Ledger::default();
    assert!(ledger.exact("bytes", "gzip", b"x", true).is_ok());
    let refused = ledger
        .exact("bytes", "gzip", b"x", false)
        .expect_err("an unverified exact step");
    assert_eq!((refused.code, refused.step), (E_EVIDENCE, 1));
}

#[test]
fn a_permitted_loss_that_does_not_occur_counts_zero_and_an_unobserved_one_counts_nothing()
-> Result<()> {
    let cancel = Cancellation::default();
    let engine = Engine::new(&cancel);
    let trig = Format::Rdf(isotrip_format::Alias::lookup("trig")?).into();
    let unit = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        PARTITION.as_bytes(),
    )?;
    let exact = engine.export(&unit, &trig, Preset::Strict)?;
    let [step] = exact.ledger.steps() else {
        return Err("expected one step".into());
    };
    assert_eq!(step.contract.entries().len(), 1);
    assert!(step.projected.as_deref().is_some_and(LossLedger::is_empty));
    assert!(observed(step)?.is_empty());
    assert_eq!(counts(&exact.ledger, "trig12"), known(&[(Loss::Asset, 0)]));
    assert_eq!(scalars(&exact.ledger.json()?)?["/counts/0/count"], "0");
    let covered = engine.read(Format::matrix(), b"a\r\n1\r\n")?;
    let lossy = engine.export(&covered, &trig, Preset::Useful)?;
    assert_eq!(counts(&lossy.ledger, "trig12"), known(&[(Loss::Asset, 1)]));
    let strict = refusal(
        engine
            .export(&covered, &trig, Preset::Strict)
            .expect_err("a strict asset drop"),
    )?;
    assert_eq!(strict.code, E_LOSS);
    let mut unexamined = permitting("json", LossTarget::Records);
    unexamined.permit(&[Loss::Term]);
    let refused = Ledger::default()
        .check(&unexamined)
        .expect_err("an unexamined target");
    assert_eq!(refused.code, E_EVIDENCE);
    assert_eq!(counts(&refused.evidence, "json")[code(Loss::Term)], None);
    let json = scalars(&refused.json()?)?;
    assert_eq!(json["/counts/0/code"], code(Loss::Term));
    assert!(!json.contains_key("/counts/0/count"));
    Ok(())
}

#[test]
fn losses_are_partitioned_by_cause_once_per_occurrence() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        PARTITION.as_bytes(),
    )?;
    // A full projection carries every row as display text. A tagged literal
    // loses its tag but not a separate datatype, and the literal nested in a
    // triple term is part of the triple's display.
    let all = engine.export(&unit, &Format::tree().into(), Preset::Useful)?;
    assert_eq!(
        counts(&all.ledger, "json"),
        known(&[
            (Loss::Asset, 0),
            (Loss::Term, 7),
            (Loss::Datatype, 0),
            (Loss::Language, 1),
            (Loss::Direction, 1),
            (Loss::TripleTerm, 2),
            (Loss::EmptyGraph, 1),
        ])
    );
    let fields = [field("label", "urn:label"), field("code", "urn:code")];
    let mapped = engine.mapped(
        &unit,
        &Resolution::default(),
        &fields,
        &Format::matrix().into(),
        Preset::Useful,
    )?;
    // The empty string is a value; the absent code is a missing cell.
    assert_eq!(mapped.primary, b"label,code\r\nsalaam,\"\"\r\n\"\",c\r\n");
    assert_eq!(
        counts(&mapped.ledger, "csv"),
        known(&[
            (Loss::Asset, 0),
            (Loss::Term, 3),
            (Loss::Datatype, 0),
            (Loss::Language, 1),
            (Loss::Direction, 1),
            (Loss::TripleTerm, 0),
            (Loss::EmptyGraph, 1),
            (Loss::Schema, 1),
            (Loss::Unmapped, 4),
            (Loss::Missing, 1),
            (Loss::Identity, 2),
        ])
    );
    // Each assertion is charged once: as carried text or as unmapped.
    let realized = observed(&mapped.ledger.steps()[0])?;
    let mut rows = BTreeMap::new();
    for entry in realized.entries() {
        if entry.code == code(Loss::Term) || entry.code == code(Loss::Unmapped) {
            *rows.entry(entry.subject.text()).or_insert(0) += 1;
        }
    }
    assert_eq!(rows.len(), 7);
    assert!(rows.values().all(|&charged| charged == 1));
    let in_graph = |code: &str, graph: &LossGraphName| {
        realized
            .entries()
            .iter()
            .filter(|entry| entry.code == code)
            .filter(|entry| {
                entry.detail.iter().any(|detail| {
                    detail.value
                        == LossValue::Graph {
                            graph: graph.clone(),
                        }
                })
            })
            .count()
    };
    let excluded = LossGraphName::Iri {
        value: "urn:excluded".to_owned(),
    };
    assert_eq!(in_graph(code(Loss::Unmapped), &excluded), 3);
    assert_eq!(in_graph(code(Loss::Unmapped), &LossGraphName::Default), 1);
    assert_eq!(in_graph(code(Loss::Direction), &LossGraphName::Default), 1);
    Ok(())
}

#[test]
fn irreversible_losses_survive_gzip_and_a_later_repack() -> Result<()> {
    fn pairs(ledger: &Ledger) -> Vec<(&str, &str)> {
        ledger
            .steps()
            .iter()
            .map(|step| (step.from.as_str(), step.to.as_str()))
            .collect()
    }
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let packed: Endpoint = engine.endpoint("json.gz")?;
    let first = engine.convert(
        &trig_source(),
        PARTITION.as_bytes(),
        &packed,
        Preset::Useful,
    )?;
    assert_eq!(
        pairs(&first.ledger),
        [("trig12", "unit"), ("unit", "json"), ("bytes", "gzip")]
    );
    let gzip = &first.ledger.steps()[2];
    assert!(gzip.contract.is_empty() && observed(gzip)?.is_empty());
    let lost = observed(&first.ledger.steps()[1])?.entries().len();
    assert!(lost > 0);
    let standing = first.ledger.standing(2);
    assert_eq!(standing.len(), lost);
    assert!(standing.iter().all(|carried| carried.origin == 1));
    agree(&engine, &first.ledger)?;

    // Repacking the gzip product into an archive keeps the earlier losses
    // standing at their origin and charges them once.
    let repacked = engine.convert_after(
        &first.ledger,
        &packed,
        &first.primary,
        &Format::unit().into(),
        Preset::Useful,
    )?;
    assert_eq!(
        pairs(&repacked.ledger)[3..],
        [("gzip", "bytes"), ("json", "unit"), ("unit", "itp")]
    );
    // The read of a layer is not compared with its input and claims nothing.
    let unpacked = &repacked.ledger.steps()[3];
    assert!(unpacked.realized.is_none() && unpacked.returned.is_none());
    let standing = repacked.ledger.standing(5);
    assert_eq!(standing.len(), lost);
    assert!(standing.iter().all(|carried| carried.origin == 1));
    assert_eq!(repacked.ledger.count(), lost);
    assert_eq!(counts(&repacked.ledger, "json")[code(Loss::Term)], Some(7));
    agree(&engine, &repacked.ledger)?;
    let substituted = refusal(
        engine
            .convert_after(
                &first.ledger,
                &packed,
                &repacked.primary,
                &Format::unit().into(),
                Preset::Useful,
            )
            .expect_err("a product of another ledger"),
    )?;
    assert_eq!((substituted.code, substituted.step), (E_EVIDENCE, 2));

    // A verified archive returns every occurrence: the primary losses stay
    // visible and none stands after the step.
    let sidecar = engine.convert(
        &trig_source(),
        PARTITION.as_bytes(),
        &packed,
        Preset::Sidecar,
    )?;
    assert!(sidecar.witness.is_some());
    let projection = &sidecar.ledger.steps()[1];
    assert_eq!(observed(projection)?.entries().len(), lost);
    assert!(
        projection
            .returned
            .as_deref()
            .is_some_and(LossLedger::is_empty)
    );
    assert_eq!(sidecar.ledger.standing(2), []);
    agree(&engine, &sidecar.ledger)?;
    check_witness_identity(&engine, &sidecar.ledger)
}

fn check_witness_identity(engine: &Engine<'_>, ledger: &Ledger) -> Result<()> {
    let mut renamed = ledger.clone();
    let (name, _) = renamed
        .steps
        .iter_mut()
        .find_map(|step| step.witness_file.as_mut())
        .ok_or("missing witness registration")?;
    name.push_str("-other");
    let original = statements(engine, &ledger.trig()?)?;
    let changed = statements(engine, &renamed.trig()?)?;
    assert_ne!(report_node(&original)?, report_node(&changed)?);
    Ok(())
}

#[test]
fn a_repack_names_the_archive_of_the_earlier_operation() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let packed: Endpoint = engine.endpoint("json.gz")?;
    let sidecar = engine.convert(
        &trig_source(),
        PARTITION.as_bytes(),
        &packed,
        Preset::Sidecar,
    )?;
    let projection = &sidecar.ledger.steps()[1];
    let lost = observed(projection)?.entries().len();
    assert!(lost > 0);
    // A later operation does not deliver that archive again. Its product
    // cannot be recovered alone, so each occurrence stands with the digest of
    // the archive that recovers it, and the report claims no witness.
    let again = engine.convert_after(
        &sidecar.ledger,
        &packed,
        &sidecar.primary,
        &Format::unit().into(),
        Preset::Useful,
    )?;
    assert!(again.witness.is_none());
    let archive = projection.witness.as_deref();
    assert!(archive.is_some());
    let standing = again.ledger.standing(5);
    assert_eq!(standing.len(), lost);
    assert!(
        standing
            .iter()
            .all(|carried| carried.origin == 1 && carried.archive == archive)
    );
    assert_eq!(again.ledger.standing(2), []);
    let rdf = statements(&engine, &again.ledger.trig()?)?;
    assert!(
        !rdf.iter()
            .any(|(_, p, _)| p.ends_with("deliveredWitness")
                || p.ends_with("committedWitnessDigest"))
    );
    agree(&engine, &again.ledger)?;
    let missing = engine
        .recover(&again, &Format::unit().into())
        .expect_err("a product without the archive of its own operation");
    assert!(missing.to_string().contains("missing recovery archive"));
    engine.recover(&sidecar, &packed)?;
    Ok(())
}

#[test]
fn every_later_operation_states_the_losses_of_the_first() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let packed: Endpoint = engine.endpoint("json.gz")?;
    let sidecar = engine.convert(
        &trig_source(),
        PARTITION.as_bytes(),
        &packed,
        Preset::Sidecar,
    )?;
    let projection = &sidecar.ledger.steps()[1];
    let lost = observed(projection)?.entries().len();
    assert!(lost > 0);
    let archive = projection.witness.as_deref().ok_or("no archive")?;
    // Each further operation leaves the archive behind. The holder of the
    // last ledger sees the losses at the steps of every operation after the
    // first, with the archive that recovers them.
    let second = engine.convert_after(
        &sidecar.ledger,
        &packed,
        &sidecar.primary,
        &packed,
        Preset::Useful,
    )?;
    let third = engine.convert_after(
        &second.ledger,
        &packed,
        &second.primary,
        &packed,
        Preset::Useful,
    )?;
    let first_operation = sidecar.ledger.steps().len();
    assert!(second.ledger.steps().len() > first_operation);
    assert!(third.ledger.steps().len() > second.ledger.steps().len());
    for ledger in [&second.ledger, &third.ledger] {
        assert_eq!(ledger.standing(first_operation - 1), []);
        for step in first_operation..ledger.steps().len() {
            let standing = ledger.standing(step);
            assert_eq!(standing.len(), lost, "step {step}");
            assert!(
                standing
                    .iter()
                    .all(|carried| carried.origin == 1 && carried.archive == Some(archive)),
                "step {step}"
            );
        }
        assert!(
            ledger
                .json()?
                .contains(&format!(r#""archive":"{archive}""#))
        );
    }
    agree(&engine, &third.ledger)?;
    Ok(())
}

#[test]
fn a_target_that_carries_less_than_predicted_is_refused_with_its_evidence() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let csv: Endpoint = Format::matrix().into();
    let json: Endpoint = Format::tree().into();
    // Two columns share a name, and a JSON record holds one member for it.
    // The reopened record lacks the first cell, which no prediction covers.
    let refused = refusal(
        engine
            .convert(&csv, b"a,a\r\n1,2\r\n", &json, Preset::Useful)
            .expect_err("a record that lacks a source cell"),
    )?;
    assert_eq!(
        (refused.code, refused.step, refused.loss.as_str()),
        (E_LOSS, 1, "cell")
    );
    assert_eq!(refused.reason, "the target lost more than predicted");
    assert_eq!(refused.occurrence, "record 1, column 1 (a)");
    let [admitted, written] = refused.evidence.steps() else {
        return Err("expected the admission and the refused step".into());
    };
    assert_eq!(
        (admitted.from.as_str(), admitted.to.as_str()),
        ("csv", "unit")
    );
    assert!(observed(admitted)?.is_empty());
    assert_eq!(written.contract.entries().len(), 1);
    let predicted = written.projected.as_deref().ok_or("no prediction")?;
    assert_eq!(report::occurrences(predicted, code(Loss::Asset)), Some(1));
    assert!(written.realized.is_none() && written.returned.is_none());
    assert_eq!(written.primary, "");
    assert_eq!(counts(&refused.evidence, "json")[code(Loss::Asset)], None);
    // The loss does not depend on the values. Equal cells lose a column
    // too, and the first record of a larger table is the one refused.
    for table in [&b"a,a\r\n1,1\r\n"[..], b"a,a\r\n1,1\r\n1,2\r\n"] {
        let refused = refusal(
            engine
                .convert(&csv, table, &json, Preset::Useful)
                .expect_err("a column without a member of its own"),
        )?;
        assert_eq!(
            (refused.code, refused.occurrence.as_str()),
            (E_LOSS, "record 1, column 1 (a)")
        );
    }
    // The occurrence keeps the exact column name. The message shows it on
    // one line with its control characters escaped, and shows at most 160
    // characters of it.
    let message = |header: &str| -> Result<(String, String)> {
        let table = format!("{header},{header}\r\n1,2\r\n");
        let refused = refusal(
            engine
                .convert(&csv, table.as_bytes(), &json, Preset::Useful)
                .expect_err("a repeated column name"),
        )?;
        Ok((refused.occurrence.clone(), refused.to_string()))
    };
    let (occurrence, text) = message("\"x\ny\"")?;
    assert_eq!(occurrence, "record 1, column 1 (x\ny)");
    assert_eq!(
        text,
        r"E_LOSS: the target lost more than predicted: cell at step 1 (unit to json), record 1, column 1 (x\ny)"
    );
    let (occurrence, text) = message("\"\u{1b}[2J\"")?;
    assert_eq!(occurrence, "record 1, column 1 (\u{1b}[2J)");
    assert!(text.ends_with(r"(\u{1b}[2J)"), "{text:?}");
    let long = "n".repeat(100_000);
    let (occurrence, text) = message(&long)?;
    assert_eq!(occurrence, format!("record 1, column 1 ({long})"));
    let kept = 160 - "record 1, column 1 (".len();
    assert!(text.ends_with(&format!("({}\u{2026}", "n".repeat(kept))));
    assert!(text.chars().count() < 300, "{}", text.len());
    // The neighbouring table with distinct names is carried in full.
    let carried = engine.convert(&csv, b"a,b\r\n1,1\r\n", &json, Preset::Useful)?;
    assert_eq!(carried.primary, br#"[{"a":"1","b":"1"}]"#);
    let carried = engine.convert(&csv, b"a,b\r\n1,2\r\n", &json, Preset::Useful)?;
    assert_eq!(carried.primary, br#"[{"a":"1","b":"2"}]"#);
    assert_eq!(counts(&carried.ledger, "json"), known(&[(Loss::Asset, 1)]));
    Ok(())
}

#[test]
fn a_writer_refusal_keeps_the_admission_the_contract_and_the_prediction() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    // N-Triples holds no named graph and N-Quads no empty one. No registered
    // code names either drop, so the refused step states no observation.
    for (syntax, feature) in [
        (Alias::lookup("nt")?, "named-graph"),
        (Alias::lookup("ttl")?, "named-graph"),
        (Alias::lookup("nq")?, "empty-named-graph"),
    ] {
        let target: Endpoint = Format::Rdf(syntax.clone()).into();
        let refused = refusal(
            engine
                .convert(
                    &trig_source(),
                    PARTITION.as_bytes(),
                    &target,
                    Preset::Useful,
                )
                .expect_err("a graph that the target cannot hold"),
        )?;
        assert_eq!(
            (refused.code, refused.step, refused.loss.as_str()),
            (E_LOSS, 1, feature)
        );
        assert_eq!(
            refused.reason,
            "the target cannot represent a part of the selection"
        );
        assert!(refused.occurrence.contains(feature));
        let [admitted, written] = refused.evidence.steps() else {
            return Err("expected the admission and the refused step".into());
        };
        assert_eq!(
            (admitted.from.as_str(), written.to.as_str()),
            ("trig12", syntax.name.as_str())
        );
        assert_eq!(admitted.primary.len(), 64);
        assert_eq!(written.contract.entries().len(), 1);
        assert!(
            written
                .projected
                .as_deref()
                .is_some_and(LossLedger::is_empty)
        );
        assert!(written.realized.is_none() && written.returned.is_none());
        let json = scalars(&refused.json()?)?;
        assert_eq!(json["/refusal/code"], E_LOSS);
        assert_eq!(json["/steps/1/realized"], "null");
    }
    // A selection that the target can hold is written and loses nothing.
    let plain = engine.convert(
        &trig_source(),
        b"<urn:a> <urn:b> <urn:c> .",
        &Format::Rdf(isotrip_format::Alias::lookup("nt")?).into(),
        Preset::Strict,
    )?;
    assert_eq!(plain.ledger.count(), 0);
    Ok(())
}

#[test]
fn exact_routes_keep_the_full_report_and_refusals_deliver_nothing() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    // A document is admitted exactly, because the unit carries its bytes.
    let archived = engine.convert(
        &Format::tree().into(),
        br#"{"a":"1"}"#,
        &Format::unit().into(),
        Preset::Strict,
    )?;
    assert_eq!(archived.ledger.steps().len(), 2);
    for step in archived.ledger.steps() {
        assert!(step.projected.is_some() && observed(step)?.is_empty());
        assert!(step.returned.as_deref().is_some_and(LossLedger::is_empty));
        assert_eq!(step.primary.len(), 64);
    }
    agree(&engine, &archived.ledger)?;
    // RDF text is read without a comparison with its bytes, so its
    // admission states no prediction, observation or recovery.
    let parsed = engine.convert(
        &trig_source(),
        PARTITION.as_bytes(),
        &Format::unit().into(),
        Preset::Strict,
    )?;
    let [admitted, written] = parsed.ledger.steps() else {
        return Err("expected the admission and the archive step".into());
    };
    assert!(admitted.projected.is_none() && admitted.realized.is_none());
    assert!(admitted.returned.is_none() && admitted.primary.len() == 64);
    assert!(observed(written)?.is_empty());
    agree(&engine, &parsed.ledger)?;

    let refused = refusal(
        engine
            .convert(
                &trig_source(),
                PARTITION.as_bytes(),
                &engine.endpoint("json.gz")?,
                Preset::Strict,
            )
            .expect_err("a strict lossy projection"),
    )?;
    assert_eq!(
        (refused.code, refused.step, refused.reason.as_str()),
        (E_LOSS, 1, "strict conversion would lose information")
    );
    assert!(refused.to_string().starts_with("E_LOSS: "));
    let [admitted, projection] = refused.evidence.steps() else {
        return Err("expected the admission and the refused step".into());
    };
    assert_eq!(
        (admitted.from.as_str(), projection.to.as_str()),
        ("trig12", "json")
    );
    assert!(!observed(projection)?.is_empty());
    assert!(projection.returned.is_none() && projection.primary.is_empty());
    let json = scalars(&refused.json()?)?;
    assert_eq!(
        (
            &*json["/status"],
            &*json["/refusal/code"],
            &*json["/refusal/step"]
        ),
        ("refused", E_LOSS, "1")
    );
    let rdf = statements(&engine, &refused.trig()?)?;
    let report = report_node(&rdf)?;
    for (property, object) in [
        ("refusalCode", format!("{GMEOW}refusalLoss")),
        ("reportSubject", format!("{report}:step:1")),
    ] {
        let stated = (report.to_owned(), format!("{GMEOW}{property}"), object);
        assert!(rdf.contains(&stated), "{property}");
    }
    assert!(!rdf.iter().any(|(_, p, _)| p.ends_with("deliveredProduct")));
    // Each report has its own nodes, so two reports share none in one store.
    let other = statements(&engine, &archived.ledger.trig()?)?;
    assert_ne!(report_node(&other)?, report);
    Ok(())
}

#[test]
fn a_changed_dataset_is_an_evidence_refusal_and_other_errors_pass_through() -> Result<()> {
    let mut step = permitting("nquads12", LossTarget::Dataset);
    step.permit(&[Loss::Asset]);
    step.observe(report::omitted(1));
    let refused = refusal(report::refused_by_writer(
        isotrip_rdf::Error::Mismatch.into(),
        &step,
    ))?;
    assert_eq!(
        (refused.code, refused.step, refused.loss.as_str()),
        (E_EVIDENCE, 0, "dataset")
    );
    let [written] = refused.evidence.steps() else {
        return Err("expected the refused step".into());
    };
    assert!(written.realized.is_none() && written.returned.is_none());
    assert!(written.projected.is_some());
    let other = report::refused_by_writer("a failed view".into(), &step);
    assert_eq!(other.to_string(), "a failed view");
    Ok(())
}

#[test]
fn rdf_entries_follow_declared_distinctions_and_omit_unregistered_losses() -> Result<()> {
    use isotrip_format::{Amounts, Distinction, Registry, Store, artifact};
    let stop = Cancellation::default();
    let mut rules = Registry::default().losses().rules().clone();
    let mut names = BTreeSet::new();
    for kind in [
        Some(Distinction::Physical),
        Some(Distinction::Contextual),
        None,
    ] {
        if let Some(kind) = kind {
            rules
                .losses
                .iter_mut()
                .find(|r| r.loss == Loss::Asset)
                .ok_or("asset rule")?
                .distinction = kind;
        } else {
            rules.losses.retain(|r| r.loss != Loss::Asset);
        }
        let (pin, bytes) = artifact("urn:example:losses", "1", &rules)?;
        let files = Store::from([(pin.clone(), bytes)]);
        let mut registry = Registry::default();
        registry.select_losses(&pin, &files, &mut Amounts::PORTABLE.clone(), &stop)?;
        let engine = Engine::new(&stop)
            .with_physical(Physical::portable_documents().losses(registry.losses()));
        let result = engine.convert(
            &Format::matrix().into(),
            b"a,b\r\n1,2\r\n",
            &trig_source(),
            Preset::Useful,
        );
        if kind.is_some() {
            let rdf = statements(&engine, &result?.ledger.trig()?)?;
            assert!(names.insert(report_node(&rdf)?.to_owned()));
        } else {
            let refused = refusal(result.expect_err("missing asset rule"))?;
            assert_eq!(refused.loss, "Asset");
            assert_eq!(scalars(&refused.json()?)?["/refusal/loss"], "Asset");
            let rdf = statements(&engine, &refused.trig()?)?;
            assert!(rdf.iter().any(|(_, p, _)| p.ends_with("reportSubject")));
            assert!(rdf.iter().any(|(_, _, o)| o.ends_with("refusalLoss")));
            assert!(!rdf.iter().any(|(_, _, o)| o == "Asset"));
        }
    }
    Ok(())
}

/// The RDF report names the distinction that the selected definition gives a
/// loss, beside the code of that definition.
#[test]
fn an_rdf_report_names_the_distinction_of_the_selected_definition() -> Result<()> {
    use isotrip_format::{Amounts, Pin, Registry, Store};
    let stop = Cancellation::default();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/definitions/");
    let read = |name: &str| std::fs::read(format!("{folder}{name}"));
    let held = read("losses-renamed.pin")?;
    let pin: Pin = isotrip_format::unpack(&held, held.len())?;
    let files = Store::from([(pin.clone(), read("losses-renamed.cbor")?)]);
    let mut registry = Registry::default();
    registry.select_losses(&pin, &files, &mut Amounts::PORTABLE.clone(), &stop)?;
    let supplied =
        Engine::new(&stop).with_physical(Physical::portable_documents().losses(registry.losses()));
    for (engine, code, kind) in [
        (Engine::new(&stop), "source-cover-omitted", "Physical"),
        (supplied, "example-source-cover-omitted", "Contextual"),
    ] {
        let target = Format::Rdf(isotrip_format::Alias::lookup("nquads12")?).into();
        let product = engine.convert(
            &Format::matrix().into(),
            b"a,b\r\n1,2\r\n",
            &target,
            Preset::Useful,
        )?;
        let rdf = statements(&engine, &product.ledger.trig()?)?;
        let named: BTreeSet<_> = rdf
            .iter()
            .filter(|(node, property, _)| {
                node.ends_with(&format!(":{code}"))
                    && *property == format!("{GMEOW}affectedFeature")
            })
            .map(|(_, _, kind)| kind.as_str())
            .collect();
        assert_eq!(named, [format!("{GMEOW}distinction{kind}").as_str()].into());
    }
    Ok(())
}

/// The tests whose mappings [`identities`] holds to their identities.
pub(super) const MAPPED: &[fn() -> Result<()>] =
    &[losses_are_partitioned_by_cause_once_per_occurrence];
