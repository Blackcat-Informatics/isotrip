// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure checked exports and ledger rendering separately on one warmed thread,
//! then two outputs from one admitted Parquet file with their physical decodes
//! checked, then the phases of a native export from a borrowed pack view. Each
//! line is one window: its name, its phase, its measurement and one digest.

use isotrip::convert::{
    Alias, Cancellation, Carrier, Engine, Error, Format, Physical, Preset, Typed, portable_limits,
};
use isotrip_model::datasets_equal;
use isotrip_profile::{Amounts, Profile, Quantity, Source as Physics};
use isotrip_rdf::{Adapter, RdfLimits, Source};
use purrdf_core::{CanonicalizationControl, PackBuilder, PackView, SearchPolicy};
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_sha2::Sha256;
use {isotrip_exchange as _, isotrip_wire as _, purrdf_lex as _};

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
        Physics::from_bytes(Alias::lookup("parquet")?, bytes),
        false,
        stop,
    )?;
    let fields = isotrip_format::Interpretation::binding(profile)
        .columns
        .to_vec();
    let (rows, dataset) = projection.into_rows_and_dataset();
    Ok(Typed {
        fields,
        rows,
        dataset: Some(dataset),
    })
}

fn infer(
    codec: &Alias,
    bytes: &[u8],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Typed, Error> {
    DECODES.fetch_add(1, Ordering::Relaxed);
    let (fields, rows) = isotrip_columnar::describe(
        isotrip_columnar::shipped(codec, isotrip_format::Direction::Read)?,
        bytes,
        limits,
        stop,
    )?;
    Ok(Typed {
        fields,
        rows,
        dataset: None,
    })
}

/// Admit one Parquet file, then export it as CSV and as JSON, in one window
/// with the digest of both outputs.
///
/// # Panics
/// Panics unless the admission decodes the file once and each export once.
fn two_outputs(out: &mut std::fs::File, stop: &Cancellation) -> Result<(), Error> {
    let host = Physical::new(Amounts::PORTABLE)
        .trees(vec![isotrip_tree::installed().clone()])
        .matrices(vec![isotrip_matrix::installed().clone()])
        .reading(Alias::lookup("parquet")?, read)
        .inferring(Alias::lookup("parquet")?, |codec, data, limits, stop| {
            infer(&codec, data, limits, stop)
        });
    let engine = Engine::new(stop).with_physical(host);
    let data = include_bytes!("../tests/list-v2.parquet");
    let run = || {
        let unit = engine.read(
            Format::Typed(isotrip_format::Alias::lookup("parquet")?),
            data,
        )?;
        let admitted = DECODES.load(Ordering::Relaxed);
        let csv = engine.export(&unit, &Format::matrix().into(), Preset::Useful)?;
        let json = engine.export(&unit, &Format::tree().into(), Preset::Useful)?;
        Ok::<_, Error>((admitted, csv.primary, json.primary))
    };
    run()?;
    DECODES.store(0, Ordering::Relaxed);
    let ((admitted, csv, json), stats) = measure(run)?;
    let exported = DECODES.load(Ordering::Relaxed) - admitted;
    assert_eq!(
        (admitted, exported),
        (1, 2),
        "one decode admits the file and each export decodes it once"
    );
    writeln!(
        out,
        "parquet-two-outputs export {stats:?} {}",
        digest(&[csv, json].concat())
    )?;
    Ok(())
}

fn digest(bytes: &[u8]) -> String {
    thin_rust_hex::encode(&Sha256::digest(bytes))
}

/// A native `TriG` export from a pack view of 1,024 rows, each with a distinct
/// 1,024-byte literal, against a freeze of the same view. The reopen and the
/// comparison repeat the last two phases of the export on their own. The rows
/// need more input, product and work than [`Amounts::PORTABLE`] admits, so this
/// engine takes those three ceilings from [`portable_limits`].
fn view(stop: &Cancellation, out: &mut impl std::io::Write) -> Result<(), Error> {
    let limits = portable_limits().1;
    let mut amounts = Amounts::PORTABLE;
    amounts.set(Quantity::Input, limits.input);
    amounts.set(Quantity::Product, limits.output);
    amounts.set(Quantity::Work, usize::try_from(limits.parser_work)?);
    let engine = isotrip::engine(stop, amounts);
    let mut rows = String::new();
    for index in 0..1024 {
        writeln!(rows, r#"<urn:s:{index}> <urn:p> "{index:01024}" ."#)?;
    }
    let data = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("nt")?),
        rows.as_bytes(),
    )?;
    let mut control = CanonicalizationControl::new(SearchPolicy::Finite(10_000), None);
    let packed = PackBuilder::build_bytes(data.explicit(), &mut control)?;
    drop((rows, data));
    let pack = PackView::from_bytes(&packed)?;
    let target = Format::Rdf(isotrip_format::Alias::lookup("trig")?).into();
    let export = || engine.export_view(&Carrier::view(&pack), &target, Preset::Useful);
    let warm = export()?;
    let (product, exported) = measure(export)?;
    assert_eq!(warm.primary, product.primary);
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
        syntax: isotrip_rdf::internal(isotrip_format::DatasetUse::Exchange),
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
    let engine = isotrip::engine(&stop, Amounts::PORTABLE);
    let mut triples = String::new();
    let mut csv = String::from("id,city,comment\r\n");
    for index in 0..1024 {
        writeln!(triples, r#"<urn:s:{index}> <urn:p> "a, b"@en ."#)?;
        writeln!(csv, "{index},서울,\"say \"\"hi\"\"\"\r")?;
    }
    let rdf = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        triples.as_bytes(),
    )?;
    let records = engine.read(Format::matrix(), csv.as_bytes())?;
    let parquet = engine.read(
        Format::Typed(isotrip_format::Alias::lookup("parquet")?),
        include_bytes!("../tests/list-v2.parquet"),
    )?;
    let path = std::env::args_os()
        .nth(1)
        .ok_or("expected a new output path")?;
    let mut out = std::fs::File::create_new(path)?;
    for (name, source, format) in [
        ("rdf-csv", &rdf, Format::matrix()),
        ("rdf-json", &rdf, Format::tree()),
        ("csv-json", &records, Format::tree()),
        ("parquet-csv", &parquet, Format::matrix()),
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
    two_outputs(&mut out, &stop)?;
    view(&stop, &mut out)
}
