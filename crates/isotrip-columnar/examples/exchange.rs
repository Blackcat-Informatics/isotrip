// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Cross the native file boundary using fixtures from the climate profile
//! and two string matrices. The companion observer supplies its files and
//! grades the Rust outputs.

use isotrip_columnar::{BINDINGS, Error, Matrices, read, write};
use isotrip_core::Cancellation;
use isotrip_format::Alias;
use isotrip_profile::{Amounts, Cell, Pin, Profile, Source, Store};
use purrdf_xsd as _;
use std::{env, fs, path::Path};
use thin_rust_sha2::Sha256;

fn exchange(directory: &Path, name: &str, codec: Alias) -> Result<(), Box<dyn std::error::Error>> {
    let stop = Cancellation::default();
    let mut store = Store::new();
    for part in [
        "domain".to_owned(),
        format!("{name}-carrier"),
        name.to_owned(),
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../profiles/climate")
            .join(format!("{part}.json"));
        let bytes = fs::read(path)?;
        let pin = Pin {
            id: format!("https://example.org/climate/{part}"),
            revision: "1".into(),
            digest: Sha256::digest(&bytes),
        };
        store.insert(pin, bytes);
    }
    let id = format!("https://example.org/climate/{name}");
    let root = store.keys().find(|p| p.id == id).ok_or("missing root")?;
    let profile = Profile::compile(root, &store, &BINDINGS, None, Amounts::default(), &stop)?;
    let rows = include_bytes!("../../../profiles/climate/rows.json");
    let expected = profile
        .open(Source::from_bytes(codec.clone(), rows), &stop)?
        .project_json(true)?;
    let mut flagged = expected.rows().to_vec();
    flagged[1][14] = Cell::List(vec![None, Some("fog".into()), Some("fog".into())]);
    for (stem, rows) in [("native", expected.rows()), ("flagged", flagged.as_slice())] {
        let input = fs::read(directory.join(format!("{stem}.{name}")))?;
        let data = read(
            &profile,
            Source::from_bytes(codec.clone(), &input),
            true,
            &stop,
        )?;
        if data.rows() != rows {
            return Err("climate values changed".into());
        }
        let output = write(&profile, rows, true, &stop)?;
        fs::write(directory.join(format!("rust-{stem}.{name}")), output)?;
    }
    let wider = fs::read(directory.join(format!("wrong.{name}")))?;
    match read(&profile, Source::from_bytes(codec, &wider), true, &stop) {
        Err(Error::Profile(e))
            if e.code == isotrip_profile::Code::Excluded && e.location.field == Some(4) => {}
        Err(e) => return Err(e.into()),
        Ok(_) => return Err("accepted incompatible schema".into()),
    }
    Ok(())
}

fn matrices(directory: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let stop = Cancellation::default();
    let cells: [&[[&str; 2]]; 2] = [&[], &[["01", ""], ["\u{1f600}", "1.20"]]];
    for (stem, cells) in ["empty-matrix", "matrix"].into_iter().zip(cells) {
        let rows: Vec<Vec<String>> = cells.iter().map(|r| r.map(String::from).into()).collect();
        let input = fs::read(directory.join(format!("{stem}.arrow")))?;
        if Matrices::installed().read(&input, Amounts::default(), &stop)? != rows {
            return Err("matrix values changed".into());
        }
        let output = Matrices::installed().write(&rows, Amounts::default(), &stop)?;
        fs::write(directory.join(format!("rust-{stem}.arrow")), output)?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = env::args_os()
        .nth(1)
        .ok_or("expected an exchange directory")?;
    matrices(Path::new(&directory))?;
    exchange(Path::new(&directory), "arrow", Alias::lookup("arrow")?)?;
    exchange(Path::new(&directory), "parquet", Alias::lookup("parquet")?)
}
