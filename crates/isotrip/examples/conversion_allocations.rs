// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure checked exports and ledger rendering separately on one warmed thread,
//! then the phases of a native export from a borrowed pack view.

use isotrip::convert::{Cancellation, Carrier, Engine, Error, Format, Preset, portable_limits};
use isotrip_model::datasets_equal;
use isotrip_rdf::{Adapter, RdfLimits, Source, Syntax};
use purrdf_core::{CanonicalizationControl, PackBuilder, PackView, SearchPolicy};
use purrdf_hash::sha2::Sha256;
use std::fmt::Write as _;
use std::io::Write as _;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use {
    isotrip_columnar as _, isotrip_exchange as _, isotrip_profile as _, isotrip_wire as _,
    purrdf_lex as _,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn measure<T>(operation: impl FnOnce() -> Result<T, Error>) -> Result<(T, Measurement), Error> {
    let window = CurrentThreadWindow::open();
    let output = operation()?;
    Ok((output, window.close()))
}

fn digest(bytes: &[u8]) -> String {
    purrdf_hash::hex::encode(&Sha256::digest(bytes))
}

/// A native `TriG` export from a pack view of 1,024 rows, each with a distinct
/// 1,024-byte literal, against a freeze of the same view. The reopen and the
/// comparison repeat the last two phases of the export on their own.
fn view(
    engine: &Engine<'_>,
    stop: &Cancellation,
    out: &mut impl std::io::Write,
) -> Result<(), Error> {
    let mut rows = String::new();
    for index in 0..1024 {
        writeln!(rows, r#"<urn:s:{index}> <urn:p> "{index:01024}" ."#)?;
    }
    let data = engine.read(Format::Rdf(Syntax::NTriples), rows.as_bytes())?;
    let mut control = CanonicalizationControl::new(SearchPolicy::Finite(10_000), None);
    let packed = PackBuilder::build_bytes(data.explicit(), &mut control)?;
    drop((rows, data));
    let pack = PackView::from_bytes(&packed)?;
    let target = Format::Rdf(Syntax::TriG).into();
    let export = || engine.export_view(&Carrier::view(&pack), &target, Preset::Useful);
    let warm = export()?;
    let (product, exported) = measure(export)?;
    assert_eq!(warm.primary, product.primary);
    let limits = portable_limits().1;
    let adapter = Adapter { limits, stop };
    let (frozen, freezing) = measure(|| Ok(adapter.freeze(&pack)?))?;
    drop(frozen);
    let verifier = Adapter {
        limits: RdfLimits {
            input: limits.output,
            ..limits
        },
        stop,
    };
    let source = Source {
        syntax: Syntax::TriG,
        bytes: &product.primary,
        base: None,
    };
    let (reopened, reading) = measure(|| Ok(verifier.read(source)?))?;
    let compare = || {
        Ok(datasets_equal(
            &pack,
            reopened.as_ref(),
            limits.comparison,
            stop,
        )?)
    };
    let (equal, comparing) = measure(compare)?;
    assert!(equal);
    let primary = digest(&product.primary);
    for (phase, stats, hash) in [
        ("export", exported, &primary),
        ("freeze", freezing, &digest(&packed)),
        ("reopen", reading, &primary),
        ("compare", comparing, &primary),
    ] {
        writeln!(out, "view-trig {phase} {stats:?} {hash}")?;
    }
    Ok(())
}

fn main() -> Result<(), Error> {
    let stop = Cancellation::default();
    let engine = isotrip::engine(&stop);
    let mut triples = String::new();
    let mut csv = String::from("id,city,comment\r\n");
    for index in 0..1024 {
        writeln!(triples, r#"<urn:s:{index}> <urn:p> "a, b"@en ."#)?;
        writeln!(csv, "{index},서울,\"say \"\"hi\"\"\"\r")?;
    }
    let rdf = engine.read(Format::Rdf(isotrip_rdf::Syntax::TriG), triples.as_bytes())?;
    let records = engine.read(Format::Csv, csv.as_bytes())?;
    let parquet = engine.read(Format::Parquet, include_bytes!("../tests/list-v2.parquet"))?;
    let path = std::env::args_os()
        .nth(1)
        .ok_or("expected a new output path")?;
    let mut out = std::fs::File::create_new(path)?;
    for (name, source, format) in [
        ("rdf-csv", &rdf, Format::Csv),
        ("rdf-json", &rdf, Format::Json),
        ("csv-json", &records, Format::Json),
        ("parquet-csv", &parquet, Format::Csv),
    ] {
        let target = format.into();
        let export = || engine.export(source, &target, Preset::Useful);
        let warm = export()?;
        let expected = warm.ledger.json()?;
        let (product, conversion) = measure(export)?;
        let (ledger, reporting) = measure(|| product.ledger.json())?;
        assert_eq!(warm.primary, product.primary);
        assert_eq!(expected, ledger);
        for (phase, stats, bytes) in [
            ("export", conversion, product.primary.as_slice()),
            ("ledger", reporting, ledger.as_bytes()),
        ] {
            writeln!(out, "{name} {phase} {stats:?} {}", digest(bytes))?;
        }
    }
    view(&engine, &stop, &mut out)
}
