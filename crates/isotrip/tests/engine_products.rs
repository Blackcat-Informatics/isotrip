// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The public Rust `Engine` as a receiver uses it: a product of a layered
//! conversion is recovered by an engine that shares no state with the one that
//! made it, a cancelled operation returns no product, and a product that
//! exceeds the document budget returns no product.

#![expect(
    clippy::expect_used,
    reason = "a helper outside a test function fails its test"
)]

use isotrip::Cancellation;
use isotrip::convert::{Preset, Product, Recovered, Restored};
use isotrip::format::{Amounts, Quantity};
use isotrip_model::Interrupt;
use {
    isotrip_columnar as _, isotrip_exchange as _, isotrip_format as _, isotrip_model as _,
    isotrip_profile as _, isotrip_rdf as _, isotrip_wire as _, purrdf_core as _, purrdf_lex as _,
    thin_rust_alloc_probe as _, thin_rust_hex as _, thin_rust_sha2 as _,
};

const CSV: &[u8] = include_bytes!("../../../reference/isotrip-0.3/examples/input.csv");

/// The product of the source CSV under two gzip layers, with its archive.
fn archived_product(stop: &Cancellation) -> Product {
    let engine = isotrip::engine(stop, Amounts::PORTABLE);
    let source = engine.endpoint("csv").expect("csv endpoint");
    let target = engine.endpoint("csv.gz.gz").expect("layered endpoint");
    engine
        .convert(&source, CSV, &target, Preset::Archive)
        .expect("layered archive conversion")
}

/// A product made by one engine recovers the source through a fresh engine
/// that shares no token or counter with the first.
#[test]
fn a_multiply_gzipped_product_recovers_in_a_fresh_engine() {
    let product = archived_product(&Cancellation::default());
    assert!(
        product.witness.is_some(),
        "the archive preset writes a witness"
    );

    let fresh_stop = Cancellation::default();
    let fresh = isotrip::engine(&fresh_stop, Amounts::PORTABLE);
    let target = fresh.endpoint("csv.gz.gz").expect("layered endpoint");
    let unit = fresh
        .recover(&product, &target)
        .expect("recovery in a fresh engine");
    let [asset] = unit.assets() else {
        panic!("the recovered unit holds one asset");
    };
    assert_eq!(
        asset.source.as_slice(),
        CSV,
        "the source bytes are restored"
    );
}

/// A cancelled operation refuses with the interruption and returns no product.
#[test]
fn a_cancelled_conversion_returns_no_product() {
    let stop = Cancellation::default();
    let engine = isotrip::engine(&stop, Amounts::PORTABLE);
    let source = engine.endpoint("csv").expect("csv endpoint");
    let target = engine.endpoint("csv.gz.gz").expect("layered endpoint");
    stop.cancel();
    let error = engine
        .convert(&source, CSV, &target, Preset::Archive)
        .expect_err("a cancelled conversion must not return a product");
    assert_eq!(
        error.downcast_ref::<Interrupt>(),
        Some(&Interrupt::Cancelled)
    );
    // A recovery stops in the same way, before it reads the witness.
    let error = engine
        .recover_delivered(&isotrip::convert::Delivered {
            source: &source,
            target: &target,
            preset: Preset::Archive,
            primary: b"",
            witness: b"",
            report: b"",
        })
        .expect_err("a cancelled recovery must not return a unit");
    assert_eq!(
        error.downcast_ref::<Interrupt>(),
        Some(&Interrupt::Cancelled)
    );
}

/// A product budget that admits the source but not the product refuses the
/// conversion with a limit and returns no product: the full sink stops the
/// output before it is returned.
#[test]
fn a_product_over_the_product_budget_returns_no_product() {
    // The source is 22 bytes and the product is 60 bytes, so a product budget
    // of 40 admits the input and refuses the output.
    let mut amounts = Amounts::PORTABLE;
    amounts.set(Quantity::Product, 40);
    let stop = Cancellation::default();
    let engine = isotrip::engine(&stop, amounts);
    let source = engine.endpoint("csv").expect("csv endpoint");
    let target = engine.endpoint("csv.gz.gz").expect("layered endpoint");
    let error = engine
        .convert(&source, CSV, &target, Preset::Archive)
        .expect_err("an output over the budget must not return a product");
    // The refusal is wrapped before it reaches the caller, so it is named by
    // its rendered form, which states the exhausted quantity.
    assert!(
        error.to_string().contains("E_LIMIT: Product"),
        "a product refusal, not {error}"
    );
}

/// Recovery from delivered evidence needs no product: a fresh engine replays
/// the conversion from the witness and every delivered output must match.
#[test]
fn delivered_evidence_recovers_the_source_and_refuses_every_altered_output() {
    let stop = Cancellation::default();
    let product = archived_product(&stop);
    let report = product.ledger.json().expect("report").into_bytes();
    let witness = product.witness.clone().expect("archive witness");
    let fresh_stop = Cancellation::default();
    let fresh = isotrip::engine(&fresh_stop, Amounts::PORTABLE);
    let source = fresh.endpoint("csv").expect("csv endpoint");
    let target = fresh.endpoint("csv.gz.gz").expect("layered endpoint");
    let evidence = |primary: &[u8], witness: &[u8], report: &[u8]| {
        fresh.recover_delivered(&isotrip::convert::Delivered {
            source: &source,
            target: &target,
            preset: Preset::Archive,
            primary,
            witness,
            report,
        })
    };

    let recovered = evidence(&product.primary, &witness, &report).expect("the delivered evidence");
    let [asset] = recovered.unit.assets() else {
        panic!("one asset");
    };
    assert_eq!(asset.source.as_slice(), CSV);
    assert!(recovered.verified());
    let exact = product.ledger.counts();
    assert!(exact.is_empty(), "an exact route lost {exact:?}");

    let mut altered = product.primary.clone();
    altered[0] ^= 1;
    let refused = evidence(&altered, &witness, &report).expect_err("altered primary");
    assert!(refused.to_string().contains("E_EVIDENCE"), "{refused}");

    // The admission comes first and the two layers last, in their order.
    let text = String::from_utf8(report.clone()).expect("a report is text");
    let [admission, .., inner, outer] = product.ledger.steps() else {
        panic!("an admission, a projection and two layers");
    };
    assert_ne!(inner.primary, outer.primary);
    let reordered = text
        .replace(&inner.primary, "inner")
        .replace(&outer.primary, &inner.primary)
        .replace("inner", &outer.primary);
    for edited in [
        format!("{text} "),
        text.replacen(&admission.primary, &outer.primary, 1),
        reordered,
    ] {
        assert_ne!(edited, text);
        let refused =
            evidence(&product.primary, &witness, edited.as_bytes()).expect_err("altered report");
        assert!(refused.to_string().contains("E_EVIDENCE"), "{refused}");
    }

    let single = fresh.endpoint("csv.gz").expect("one layer");
    let refused = fresh
        .recover_delivered(&isotrip::convert::Delivered {
            source: &source,
            target: &single,
            preset: Preset::Archive,
            primary: &product.primary,
            witness: &witness,
            report: &report,
        })
        .expect_err("another stack of layers");
    assert!(refused.to_string().contains("E_EVIDENCE"), "{refused}");

    let other = fresh
        .convert(&source, b"x,y\r\n1,2\r\n", &target, Preset::Archive)
        .expect("other conversion");
    let other_witness = other.witness.expect("other archive");
    let refused = evidence(&product.primary, &other_witness, &report).expect_err("swapped witness");
    assert!(refused.to_string().contains("E_EVIDENCE"), "{refused}");
}

/// Whether `text` is an `E_EVIDENCE` refusal.
fn evidence_refusal(refused: &(dyn std::error::Error + Send + Sync)) -> bool {
    refused.to_string().contains("E_EVIDENCE")
}

/// One source of each kind with its target and what its recovery restores.
fn kinds() -> Vec<(&'static str, Vec<u8>, &'static str, Restored)> {
    const TURTLE: &[u8] =
        b"<http://e/s> <http://e/p> [ <http://e/q> 1 ], \"v\"@en .\n_:b <http://e/p> 2.50 .\n";
    const TRIG: &[u8] = b"<http://e/g> { <http://e/s> <http://e/p> _:x }\n";
    const PARQUET: &[u8] = include_bytes!("../../isotrip-columnar/tests/files/bounds.parquet");
    let stop = Cancellation::default();
    let engine = isotrip::engine(&stop, Amounts::PORTABLE);
    let archive = |from: &str, bytes: &[u8]| {
        let source = engine.endpoint(from).expect("a source endpoint");
        let itp = engine.endpoint("itp").expect("itp endpoint");
        engine
            .convert(&source, bytes, &itp, Preset::Useful)
            .expect("an archive")
            .primary
    };
    let packed = |to: &str| {
        let source = engine.endpoint("csv").expect("csv endpoint");
        let target = engine.endpoint(to).expect("a layered endpoint");
        engine
            .convert(&source, CSV, &target, Preset::Useful)
            .expect("a packed document")
            .primary
    };
    // Raw bytes are archived only as the witness of their own copy.
    let raw = {
        let source = engine.endpoint("bytes").expect("bytes endpoint");
        engine
            .convert(&source, CSV, &source, Preset::Archive)
            .expect("copied bytes")
            .witness
            .expect("an archive of the bytes")
    };
    let zipped = |bytes: &[u8]| {
        let source = engine.endpoint("bytes").expect("bytes endpoint");
        let target = engine.endpoint("bytes.gz").expect("a layered endpoint");
        engine
            .convert(&source, bytes, &target, Preset::Useful)
            .expect("packed bytes")
            .primary
    };
    vec![
        ("csv", CSV.to_vec(), "json.gz.gz", Restored::Source),
        ("yaml", b"a: 1\n".to_vec(), "json", Restored::Source),
        ("parquet", PARQUET.to_vec(), "csv", Restored::Source),
        ("parquet", PARQUET.to_vec(), "arrow", Restored::Source),
        ("itp", archive("ttl", TURTLE), "csv", Restored::Unit),
        ("itp", archive("csv", CSV), "json", Restored::Unit),
        ("itp", archive("parquet", PARQUET), "csv", Restored::Unit),
        // An archive of raw bytes is a unit, not the raw bytes.
        ("itp", raw.clone(), "csv", Restored::Unit),
        ("itp.gz", zipped(&raw), "csv", Restored::Unit),
        ("csv.gz", packed("csv.gz"), "json", Restored::Content),
        (
            "csv.gz.gz",
            packed("csv.gz.gz"),
            "json.gz",
            Restored::Content,
        ),
        (
            "nt",
            b"<http://e/s> <http://e/p> \"v\"@en .\n".to_vec(),
            "csv",
            Restored::Unit,
        ),
        ("ttl", TURTLE.to_vec(), "json", Restored::Unit),
        ("trig", TRIG.to_vec(), "csv.gz", Restored::Unit),
    ]
}

/// Refuse or withhold the verdict on a report whose admission was changed.
/// `withheld` states that no replayed step depends on the first claim.
fn changed_admission(
    product: &Product,
    report: &str,
    withheld: bool,
    evidence: impl Fn(&str) -> Result<Recovered, isotrip::convert::Error>,
) {
    let admitted = product.ledger.steps()[0].primary.as_str();
    // A changed digest of the first admission step never gives a verified
    // report, also when it names the witness itself.
    for other in [
        "0".repeat(64),
        product
            .ledger
            .steps()
            .iter()
            .find_map(|step| step.witness.clone())
            .expect("a witness digest"),
    ] {
        let edited = report.replacen(admitted, &other, 1);
        if edited == report {
            continue;
        }
        match evidence(&edited) {
            Ok(recovered) => assert!(withheld && !recovered.verified(), "{edited}"),
            Err(refused) => assert!(!withheld && evidence_refusal(&*refused), "{refused}"),
        }
    }
    // Every pin, layer and record of the admission is replayed locally.
    let renamed = report.replacen("\"operation\":\"exact\"", "\"operation\":\"typed\"", 1);
    assert_ne!(renamed, report);
    let refused = evidence(&renamed).expect_err("a changed admission step");
    assert!(evidence_refusal(&*refused), "{refused}");
}

/// Each kind of source, delivered as files and recovered by a fresh engine:
/// what is restored, and whether the delivered files bind the whole report.
#[test]
fn each_source_kind_restores_what_its_witness_holds() {
    let stop = Cancellation::default();
    let engine = isotrip::engine(&stop, Amounts::PORTABLE);
    for (from, bytes, to, restored) in kinds() {
        let source = engine.endpoint(from).expect("a source endpoint");
        let target = engine.endpoint(to).expect("a target endpoint");
        let product = engine
            .convert(&source, &bytes, &target, Preset::Archive)
            .unwrap_or_else(|error| panic!("{from} to {to}: {error}"));
        let witness = product.witness.clone().expect("archive witness");
        let report = product.ledger.json().expect("report");

        let fresh_stop = Cancellation::default();
        let fresh = isotrip::engine(&fresh_stop, Amounts::PORTABLE);
        let evidence = |report: &str| {
            fresh.recover_delivered(&isotrip::convert::Delivered {
                source: &source,
                target: &target,
                preset: Preset::Archive,
                primary: &product.primary,
                witness: &witness,
                report: report.as_bytes(),
            })
        };
        let recovered = evidence(&report).unwrap_or_else(|error| panic!("{from} to {to}: {error}"));
        assert_eq!(recovered.restored, restored, "{from} to {to}");
        assert_eq!(recovered.original().is_some(), restored != Restored::Unit);
        let bound = restored == Restored::Source;
        assert_eq!(recovered.verified(), bound, "{from} to {to}");
        match restored {
            Restored::Source => assert_eq!(recovered.unit.assets()[0].source, bytes),
            Restored::Content => assert_eq!(recovered.unit.assets()[0].source, CSV),
            Restored::Unit => assert_eq!(from == "itp", witness == bytes, "{from} to {to}"),
        }

        // A single layer records the digest of the content, which the witness
        // or the next step binds. An outer layer records bytes that nothing
        // holds, as does the reading of a dataset source without layers.
        let withheld = match restored {
            Restored::Source => false,
            Restored::Content => source.layers.len() > 1,
            Restored::Unit => source.layers.len() != 1,
        };
        changed_admission(&product, &report, withheld, evidence);
    }
}
