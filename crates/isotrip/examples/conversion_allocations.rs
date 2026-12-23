// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure checked exports and ledger rendering separately on one warmed thread.

use isotrip::convert::{Cancellation, Error, Format, Preset};
use purrdf_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use purrdf_hash::sha2::Sha256;
use std::fmt::Write as _;
use std::io::Write as _;
use {
    isotrip_columnar as _, isotrip_exchange as _, isotrip_model as _, isotrip_profile as _,
    isotrip_wire as _, purrdf_core as _, purrdf_lex as _, serde as _, serde_json as _,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn measure<T>(operation: impl FnOnce() -> Result<T, Error>) -> Result<(T, Measurement), Error> {
    let window = CurrentThreadWindow::open();
    let output = operation()?;
    Ok((output, window.close()))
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
    Ok(())
}
