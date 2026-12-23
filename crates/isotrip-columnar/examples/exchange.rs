// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Cross the native file boundary using fixtures from the climate profile.
//! The companion observer supplies its files and grades the Rust outputs.

use isotrip_columnar::{BINDINGS, Error, read, write};
use isotrip_core::Cancellation;
use isotrip_profile::{Amounts, Cell, Codec, Pin, Profile, Source, Store};
use purrdf_hash::sha2::Sha256;
use std::{env, fs, path::Path};

fn source(codec: Codec, bytes: &[u8]) -> Source<'_> {
    Source {
        codec,
        bytes,
        digest: Sha256::digest(bytes),
    }
}

fn exchange(directory: &Path, name: &str, codec: Codec) -> Result<(), Box<dyn std::error::Error>> {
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
        .open(source(codec, rows), &stop)?
        .project_json(true)?;
    let mut flagged = expected.rows().to_vec();
    flagged[1][14] = Cell::List(vec![None, Some("fog".into()), Some("fog".into())]);
    for (stem, rows) in [("native", expected.rows()), ("flagged", flagged.as_slice())] {
        let input = fs::read(directory.join(format!("{stem}.{name}")))?;
        let data = read(&profile, source(codec, &input), true, &stop)?;
        if data.rows() != rows {
            return Err("climate values changed".into());
        }
        let output = write(&profile, rows, true, &stop)?;
        fs::write(directory.join(format!("rust-{stem}.{name}")), output)?;
    }
    let malformed = fs::read(directory.join(format!("wrong.{name}")))?;
    match read(&profile, source(codec, &malformed), true, &stop) {
        Err(Error::Profile(e))
            if e.code == isotrip_profile::Code::Type && e.location.field == Some(4) => {}
        Err(e) => return Err(e.into()),
        Ok(_) => return Err("accepted incompatible schema".into()),
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = env::args_os()
        .nth(1)
        .ok_or("expected an exchange directory")?;
    exchange(Path::new(&directory), "arrow", Codec::ArrowIpc)?;
    exchange(Path::new(&directory), "parquet", Codec::Parquet)
}
