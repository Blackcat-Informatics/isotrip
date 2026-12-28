// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure what the columnar reads and writes cost on one warmed thread.
//!
//! The argument names a new output file. Each line reads
//! `<case> <carrier> <operation> in=N out=N allocations=N requested=N peak=N
//! median_ns=N`. The case is a stored file of `isotrip-columnar`, or
//! `table-4096` or `matrix-4096x4`, which the program builds in memory.
//! `in` and `out` are octets: those of the file, and those of the values
//! (text octets, four for a coefficient and eight for a timestamp).
//! The allocation figures are those of one operation. `median_ns` is the
//! median of 101 further operations, without the release of the result.
//!
//! `read` and `write` go through the profile, so they include the source
//! digest, the profile checks and the projection; `write` also reopens its
//! output. `physical` is `describe`, and the matrix lines are
//! `Matrices::read` and `Matrices::write`, which decode and encode without a profile.

use isotrip_columnar::{BINDINGS, Matrices, describe, read, write};
use isotrip_profile::{Alias, Amounts, Cell, Pin, Profile, Source, Store, Table};
use std::hint::black_box;
use std::io::Write as _;
use std::time::Instant;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_sha2::Sha256;
use {
    isotrip_convert as _, isotrip_exchange as _, isotrip_model as _, isotrip_rdf as _,
    isotrip_wire as _, purrdf_core as _, purrdf_lex as _, thin_rust_hex as _,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const REPEATS: usize = 101;
const ROWS: i32 = 4096;

type Failure = Box<dyn std::error::Error>;
type Stop = isotrip::convert::Cancellation;

const NULLABLE: &str = r#"
    ["id",["text"],"urn:test:id","Semantic"],
    ["label",["nullable",["text"]],"urn:test:label","Semantic"],
    ["amount",["nullable",["scaled","2","-99999999","99999999"]],"urn:test:amount","Datatype"],
    ["when",["nullable",["utc"]],"urn:test:when","Contextual"],
    ["tags",["nullable",["sequence",["nullable",["text"]]]],"urn:test:tags","Structural"]"#;

const REQUIRED: &str = r#"
    ["id",["text"],"urn:test:id","Semantic"],
    ["amount",["scaled","0","-99999999","99999999"],"urn:test:amount","Datatype"],
    ["when",["utc"],"urn:test:when","Contextual"],
    ["tags",["sequence",["nullable",["text"]]],"urn:test:tags","Structural"]"#;

const BOUNDS: &str = r#"
    ["id",["text"],"urn:test:id","Semantic"],
    ["fine",["nullable",["scaled","8","-99999999","99999999"]],"urn:test:fine","Datatype"],
    ["whole",["nullable",["scaled","0","-99999999","99999999"]],"urn:test:whole","Datatype"],
    ["when",["nullable",["utc"]],"urn:test:when","Contextual"],
    ["label",["nullable",["text"]],"urn:test:label","Semantic"]"#;

macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!("../../isotrip-columnar/tests/files/", $name)).as_slice()
    };
}

fn profile(fields: &str, codec: &Alias) -> Result<Profile, Failure> {
    let token = &codec.token;
    let bytes = format!(
        r#"{{"language":"isotrip-profile-1","id":"urn:test:cost","revision":"1",
        "imports":[],"base":"https://example.org/cost/","key":"id","codec":"{token}",
        "fields":[{fields}]}}"#
    )
    .into_bytes();
    let pin = Pin {
        id: "urn:test:cost".into(),
        revision: "1".into(),
        digest: Sha256::digest(&bytes),
    };
    let store = Store::from([(pin.clone(), bytes)]);
    Ok(Profile::compile(
        &pin,
        &store,
        &BINDINGS,
        None,
        Amounts::default(),
        &Stop::default(),
    )?)
}

/// Rows of every type, with nulls, empty lists and null list elements.
fn generated() -> Table {
    (0..ROWS)
        .map(|i| {
            let nullable = |cell| if i % 7 == 0 { Cell::Null } else { cell };
            let tags = (0..i % 4)
                .map(|k| (k != 2).then(|| format!("tag-{k}")))
                .collect();
            vec![
                Cell::Text(format!("row-{i:05}")),
                nullable(Cell::Text(format!("label {i} é"))),
                nullable(Cell::Scaled(i - 2048)),
                nullable(Cell::Utc(i64::from(i) * 1000)),
                nullable(Cell::List(tags)),
            ]
        })
        .collect()
}

fn value_octets(table: &Table) -> usize {
    table
        .iter()
        .flatten()
        .map(|cell| match cell {
            Cell::Null => 0,
            Cell::Text(s) => s.len(),
            Cell::Scaled(_) => 4,
            Cell::Utc(_) => 8,
            Cell::List(items) => items.iter().flatten().map(String::len).sum(),
        })
        .sum()
}

/// Warm, count one operation, then time the repeats. `size` gives the octets
/// of the result.
fn measure<T>(
    out: &mut std::fs::File,
    name: &str,
    octets_in: usize,
    size: impl Fn(&T) -> usize,
    operation: impl Fn() -> Result<T, Failure>,
) -> Result<(), Failure> {
    drop(operation()?);
    let window = CurrentThreadWindow::open();
    let result = operation()?;
    let cost = window.close();
    let octets_out = size(&result);
    drop(result);
    let mut times = Vec::with_capacity(REPEATS);
    for _ in 0..REPEATS {
        let start = Instant::now();
        let result = black_box(operation()?);
        times.push(start.elapsed().as_nanos());
        drop(result);
    }
    times.sort_unstable();
    writeln!(
        out,
        "{name} in={octets_in} out={octets_out} allocations={} requested={} peak={} median_ns={}",
        cost.allocations,
        cost.requested_bytes,
        cost.peak_working_bytes,
        times[REPEATS / 2]
    )?;
    Ok(())
}

/// The read and write lines of one table in one carrier.
fn table(
    out: &mut std::fs::File,
    case: &str,
    fields: &str,
    codec: &Alias,
    bytes: &[u8],
) -> Result<(), Failure> {
    let stop = Stop::default();
    let profile = profile(fields, codec)?;
    let carrier = &codec.name;
    let open = || {
        read(
            &profile,
            Source::from_bytes(codec.clone(), bytes),
            false,
            &stop,
        )
    };
    let rows = open()?.rows().to_vec();
    measure(
        out,
        &format!("{case} {carrier} read"),
        bytes.len(),
        |_| value_octets(&rows),
        || Ok(open()?),
    )?;
    measure(
        out,
        &format!("{case} {carrier} write"),
        value_octets(&rows),
        Vec::len,
        || Ok(write(&profile, &rows, false, &stop)?),
    )?;
    if *codec == Alias::lookup("parquet")? {
        measure(
            out,
            &format!("{case} {carrier} physical"),
            bytes.len(),
            |_| value_octets(&rows),
            || {
                Ok(describe(
                    isotrip_columnar::shipped(
                        &isotrip_format::Alias::lookup("parquet")?,
                        isotrip_format::Direction::Read,
                    )?,
                    bytes,
                    Amounts::default(),
                    &stop,
                )?)
            },
        )?;
    }
    Ok(())
}

/// The read and write lines of one matrix.
fn matrix(out: &mut std::fs::File, case: &str, bytes: &[u8]) -> Result<(), Failure> {
    let stop = Stop::default();
    let limits = Amounts::default();
    let strings = Matrices::installed().read(bytes, limits, &stop)?;
    let octets = strings.iter().flatten().map(String::len).sum();
    measure(
        out,
        &format!("{case} arrow read"),
        bytes.len(),
        |_| octets,
        || Ok(Matrices::installed().read(bytes, limits, &stop)?),
    )?;
    measure(
        out,
        &format!("{case} arrow write"),
        octets,
        Vec::len,
        || Ok(Matrices::installed().write(&strings, limits, &stop)?),
    )
}

fn main() -> Result<(), Failure> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("expected a new output path")?;
    let mut out = std::fs::File::create_new(path)?;
    for (case, fields, arrow, parquet) in [
        (
            "nulls",
            NULLABLE,
            file!("nulls.arrow"),
            file!("nulls.parquet"),
        ),
        (
            "required",
            REQUIRED,
            file!("required.arrow"),
            file!("required.parquet"),
        ),
        (
            "bounds",
            BOUNDS,
            file!("bounds.arrow"),
            file!("bounds.parquet"),
        ),
    ] {
        table(&mut out, case, fields, &Alias::lookup("arrow")?, arrow)?;
        table(&mut out, case, fields, &Alias::lookup("parquet")?, parquet)?;
    }
    matrix(&mut out, "matrix", file!("matrix.arrow"))?;
    let rows = generated();
    for codec in [Alias::lookup("arrow")?, Alias::lookup("parquet")?] {
        let bytes = write(&profile(NULLABLE, &codec)?, &rows, false, &Stop::default())?;
        table(&mut out, "table-4096", NULLABLE, &codec, &bytes)?;
    }
    let strings = (0..ROWS)
        .map(|i| (0..4).map(|k| format!("cell {i}.{k} é")).collect())
        .collect::<Vec<Vec<String>>>();
    let bytes = Matrices::installed().write(&strings, Amounts::default(), &Stop::default())?;
    matrix(&mut out, "matrix-4096x4", &bytes)
}
