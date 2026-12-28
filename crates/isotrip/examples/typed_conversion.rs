// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Convert the observer's Parquet file, Arrow IPC stream and `TriG` mapping
//! source through the document engine. The companion observer in
//! `conformance/conversion.py` supplies the inputs and grades each product
//! and ledger with `PyArrow`.

use isotrip::convert::{Cancellation, Error, Field, Format, Preset, Product, Profile, Resolution};
use isotrip_columnar::BINDINGS;
use isotrip_profile::{Amounts, Pin, Store};
use std::{env, fs, path::Path};
use thin_rust_sha2::Sha256;
use {
    isotrip_exchange as _, isotrip_model as _, isotrip_rdf as _, isotrip_wire as _,
    purrdf_core as _, purrdf_lex as _, thin_rust_alloc_probe as _, thin_rust_hex as _,
};

/// The columns of the observer's typed files.
const EVENTS: &str = r#"[
    ["id",["text"],"urn:test:id","Semantic"],
    ["value",["scaled","2","-999","999"],"urn:test:value","Datatype"],
    ["when",["utc"],"urn:test:when","Contextual"],
    ["names",["nullable",["sequence",["nullable",["text"]]]],"urn:test:names","Structural"]
]"#;

/// The columns of the files written from the observer's field mapping.
const FLAT: &str = r#"[
    ["id",["text"],"urn:test:id","Semantic"],
    ["value",["nullable",["scaled","2","-999","999"]],"urn:test:value","Datatype"],
    ["when",["utc"],"urn:test:when","Contextual"]
]"#;

fn compile(token: &str, fields: &str, stop: &Cancellation) -> Result<Profile, Error> {
    let bytes = format!(
        r#"{{"language":"isotrip-profile-1","id":"urn:test:table","revision":"1","imports":[],
        "base":"https://example.org/table/","key":"id","codec":"{token}","fields":{fields}}}"#
    )
    .into_bytes();
    let pin = Pin {
        id: "urn:test:table".into(),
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
        stop,
    )?)
}

fn save(directory: &Path, name: &str, product: &Product) -> Result<(), Error> {
    fs::write(directory.join(name), &product.primary)?;
    fs::write(
        directory.join(format!("{name}.ledger.json")),
        product.ledger.json()?,
    )?;
    if let Some(witness) = &product.witness {
        fs::write(directory.join(format!("{name}.itp")), witness)?;
    }
    Ok(())
}

fn main() -> Result<(), Error> {
    let directory = env::args_os()
        .nth(1)
        .ok_or("expected an exchange directory")?;
    let directory = Path::new(&directory);
    let stop = Cancellation::default();
    let parquet = fs::read(directory.join("events.parquet"))?;
    let arrow = fs::read(directory.join("events.arrow"))?;
    let trig = fs::read(directory.join("events.trig"))?;
    let parquet_binding = compile("parquet-1", EVENTS, &stop)?;
    let arrow_binding = compile("arrow-ipc-1", EVENTS, &stop)?;
    let engine = isotrip::engine(&stop, Amounts::PORTABLE)
        .with_binding(&parquet_binding)?
        .with_binding(&arrow_binding)?;

    let csv = engine.endpoint("csv.gz")?;
    let product = engine.convert(
        &Format::Typed(isotrip_format::Alias::lookup("parquet")?).into(),
        &parquet,
        &csv,
        Preset::Sidecar,
    )?;
    save(directory, "events.csv.gz", &product)?;
    let restored = engine.recover(&product, &csv)?;
    let original = engine.export(
        &restored,
        &Format::Typed(isotrip_format::Alias::lookup("parquet")?).into(),
        Preset::Strict,
    )?;
    save(directory, "restored.parquet", &original)?;

    let json = Format::tree().into();
    let product = engine.convert(
        &Format::Typed(isotrip_format::Alias::lookup("arrow")?).into(),
        &arrow,
        &json,
        Preset::Useful,
    )?;
    save(directory, "events.json", &product)?;

    let target = Format::Typed(isotrip_format::Alias::lookup("arrow")?).into();
    let product = engine.convert(
        &Format::Typed(isotrip_format::Alias::lookup("parquet")?).into(),
        &parquet,
        &target,
        Preset::Useful,
    )?;
    save(directory, "transfer.arrow", &product)?;

    let fields: Vec<Field> = ["id", "value", "when"]
        .map(|name| Field {
            name: name.into(),
            property: format!("urn:test:{name}"),
        })
        .to_vec();
    for (token, format) in [
        (
            "parquet-1",
            Format::Typed(isotrip_format::Alias::lookup("parquet")?),
        ),
        (
            "arrow-ipc-1",
            Format::Typed(isotrip_format::Alias::lookup("arrow")?),
        ),
    ] {
        let binding = compile(token, FLAT, &stop)?;
        let engine = isotrip::engine(&stop, Amounts::PORTABLE).with_binding(&binding)?;
        let unit = engine.read(Format::Rdf(isotrip_format::Alias::lookup("trig")?), &trig)?;
        let product = engine.mapped(
            &unit,
            &Resolution::default(),
            &fields,
            &format.clone().into(),
            Preset::Useful,
        )?;
        save(directory, &format!("mapped.{}", format.name()), &product)?;
    }
    Ok(())
}
