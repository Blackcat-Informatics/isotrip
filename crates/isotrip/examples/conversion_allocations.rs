// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure checked exports and ledger rendering separately on one warmed thread,
//! then the physical decodes and peak working bytes of two outputs from one
//! admitted Parquet file.

use isotrip::convert::{Cancellation, Codec, Engine, Error, Format, Physical, Preset, Typed};
use isotrip_profile::{Amounts, Profile, Source};
use purrdf_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use purrdf_hash::sha2::Sha256;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use {
    isotrip_exchange as _, isotrip_model as _, isotrip_wire as _, purrdf_core as _, purrdf_lex as _,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn measure<T>(operation: impl FnOnce() -> Result<T, Error>) -> Result<(T, Measurement), Error> {
    let window = CurrentThreadWindow::open();
    let output = operation()?;
    Ok((output, window.close()))
}

static DECODES: AtomicUsize = AtomicUsize::new(0);

fn read(profile: &Profile, bytes: &[u8], stop: &Cancellation) -> Result<Typed, Error> {
    DECODES.fetch_add(1, Ordering::Relaxed);
    let projection = isotrip_columnar::read(
        profile,
        Source::from_bytes(Codec::Parquet, bytes),
        false,
        stop,
    )?;
    let fields = projection.fields().to_vec();
    let (rows, dataset) = projection.into_rows_and_dataset();
    Ok(Typed {
        fields,
        rows,
        dataset: Some(dataset),
    })
}

fn infer(bytes: &[u8], stop: &Cancellation) -> Result<Typed, Error> {
    DECODES.fetch_add(1, Ordering::Relaxed);
    let (fields, rows) = isotrip_columnar::read_parquet(bytes, Amounts::default(), stop)?;
    Ok(Typed {
        fields,
        rows,
        dataset: None,
    })
}

/// Admit one Parquet file, then export it as CSV and as JSON. Report the
/// physical decodes of each phase and the peak working bytes of the whole.
fn two_outputs(out: &mut std::fs::File, stop: &Cancellation) -> Result<(), Error> {
    let host = Physical::new()
        .reading(Codec::Parquet, read)
        .inferring(Codec::Parquet, infer);
    let engine = Engine::new(stop).with_physical(host);
    let data = include_bytes!("../tests/list-v2.parquet");
    let run = || {
        let unit = engine.read(Format::Parquet, data)?;
        let admitted = DECODES.load(Ordering::Relaxed);
        let csv = engine.export(&unit, &Format::Csv.into(), Preset::Useful)?;
        let json = engine.export(&unit, &Format::Json.into(), Preset::Useful)?;
        Ok::<_, Error>((admitted, csv.primary, json.primary))
    };
    run()?;
    DECODES.store(0, Ordering::Relaxed);
    let ((admitted, csv, json), stats) = measure(run)?;
    let decodes = DECODES.load(Ordering::Relaxed);
    writeln!(
        out,
        "parquet-two-outputs admit-decodes {admitted} export-decodes {} peak-working-bytes {} {stats:?} {} {}",
        decodes - admitted,
        stats.peak_working_bytes,
        purrdf_hash::hex::encode(&Sha256::digest(&csv)),
        purrdf_hash::hex::encode(&Sha256::digest(&json))
    )?;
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
            writeln!(
                out,
                "{name} {phase} {stats:?} {}",
                purrdf_hash::hex::encode(&Sha256::digest(bytes))
            )?;
        }
    }
    two_outputs(&mut out, &stop)
}
