// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Publish portable definitions for the public command into a new directory.
//! Each artifact comes with its exact, canonical CBOR pin.
use isotrip_core as _;
use isotrip_format::{
    Algorithm, Alias, Code, Column, Dialect, Epoch, FieldBinding, FormatSpec, Inverse, Kind, Loss,
    MappingSpec, Pin, Scalar, Width, artifact, canonical, definition, records,
};
use isotrip_value::Encode;
use purrdf_lex as _;
use std::{env, fs, path::Path};
use thin_rust_sha2 as _;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn publish(path: &Path, name: &str, id: &str, revision: &str, value: &impl Encode) -> Result<Pin> {
    let (key, bytes) = artifact(id, revision, value)?;
    fs::write(path.join(format!("{name}.cbor")), bytes)?;
    fs::write(path.join(format!("{name}.pin")), canonical(&key)?)?;
    Ok(key)
}

fn store(path: &Path, name: &str, spec: &FormatSpec) -> Result<Pin> {
    publish(path, name, &spec.id, &spec.revision, spec)
}

fn mapping(
    path: &Path,
    name: &str,
    source: &Pin,
    target: Pin,
    selection: &[&str],
    loss: Loss,
    inverse: Inverse,
) -> Result<()> {
    let fields = selection
        .iter()
        .map(|&field| FieldBinding {
            source: field.into(),
            target: field.into(),
        })
        .collect();
    let spec = MappingSpec {
        language: 1,
        id: format!("urn:example:mapping:{name}"),
        revision: "1".into(),
        source: source.clone(),
        target,
        fields,
        loss,
        inverse,
    };
    publish(path, name, &spec.id, &spec.revision, &spec)?;
    Ok(())
}

fn timeseries(path: &Path, mut stream: FormatSpec, mut pages: FormatSpec) -> Result<()> {
    let mut samples = records(
        "urn:example:samples".into(),
        Dialect {
            delimiter: b',',
            quote: b'"',
            crlf: false,
            utc_seconds: false,
            null: None,
            decimal: isotrip_format::DecimalSpelling::Fixed,
            allow_plus: false,
        },
    );
    samples.columns = vec![
        Column {
            name: "instant".into(),
            nullable: false,
            kind: Kind::Utc,
        },
        Column {
            name: "amount".into(),
            nullable: true,
            kind: Kind::Scaled {
                scale: 3,
                low: -99_999_999,
                high: 99_999_999,
            },
        },
    ];
    let text = store(path, "samples", &samples)?;
    stream.id = "urn:example:timed".into();
    stream.storage.array_decimal = Width::I64;
    stream.storage.epoch = Epoch::Microseconds;
    stream.storage.zone = isotrip_format::Zone::EtcUtc;
    stream.storage.types = [Scalar::Milliseconds, Scalar::Decimal].into();
    pages.storage.types.clone_from(&stream.storage.types);
    let arrays = store(path, "timed", &stream)?;
    pages.id = "urn:example:long".into();
    pages.storage.pages.as_mut().ok_or(Code::Schema)?.decimal = isotrip_format::Leaf::I64;
    pages.storage.epoch = Epoch::Microseconds;
    let integers = store(path, "long", &pages)?;
    for (id, src, dst) in [
        ("encode", &text, &arrays),
        ("repack", &arrays, &integers),
        ("render", &integers, &text),
    ] {
        mapping(
            path,
            id,
            src,
            dst.clone(),
            &[],
            Loss::Refuse,
            Inverse::Intrinsic,
        )?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let folder = env::args_os()
        .nth(1)
        .ok_or("expected a new output directory")?;
    let path = Path::new(&folder);
    fs::create_dir(path)?;
    let mut pages = definition(&Alias::lookup("parquet")?).ok_or(Code::Capability)?;
    pages.id = "urn:example:pages".into();
    pages.storage.group_rows = Some(2);
    let wide = store(path, "wide", &pages)?;
    pages.revision = "2".into();
    pages.storage.read.retain(|op| *op != Algorithm::LevelsV2);
    let narrow = store(path, "narrow", &pages)?;
    let mut stream = definition(&Alias::lookup("arrow")?).ok_or(Code::Capability)?;
    stream.id = "urn:example:batches".into();
    stream.storage.group_rows = Some(1);
    let batches = store(path, "stream", &stream)?;
    timeseries(path, stream, pages)?;
    mapping(
        path,
        "forward",
        &wide,
        batches.clone(),
        &[],
        Loss::Refuse,
        Inverse::Intrinsic,
    )?;
    mapping(
        path,
        "restricted",
        &narrow,
        batches.clone(),
        &[],
        Loss::Refuse,
        Inverse::Intrinsic,
    )?;
    mapping(
        path,
        "reverse",
        &batches,
        wide.clone(),
        &[],
        Loss::Refuse,
        Inverse::Intrinsic,
    )?;
    let projected = records(
        "urn:example:regions".into(),
        Dialect {
            delimiter: b'|',
            quote: b'~',
            crlf: false,
            utc_seconds: false,
            null: None,
            decimal: isotrip_format::DecimalSpelling::Fixed,
            allow_plus: false,
        },
    );
    let regions = store(path, "regions", &projected)?;
    for (name, source) in [("project", &wide), ("limited", &narrow)] {
        mapping(
            path,
            name,
            source,
            regions.clone(),
            &["region"],
            Loss::Witness,
            Inverse::Ordinal,
        )?;
    }
    observations(path, &regions)
}

fn observations(path: &Path, regions: &Pin) -> Result<()> {
    let mut source = records(
        "urn:example:observations".into(),
        Dialect {
            delimiter: b';',
            quote: b'\'',
            crlf: true,
            utc_seconds: false,
            null: None,
            decimal: isotrip_format::DecimalSpelling::Fixed,
            allow_plus: false,
        },
    );
    source.columns = vec![
        Column {
            name: "station".into(),
            nullable: true,
            kind: Kind::Text,
        },
        Column {
            name: "unit".into(),
            nullable: false,
            kind: Kind::Text,
        },
        Column {
            name: "reading".into(),
            nullable: false,
            kind: Kind::Scaled {
                scale: 2,
                low: -9999,
                high: 9999,
            },
        },
    ];
    let observations = store(path, "observations", &source)?;
    for (id, first, loss, inverse) in [
        ("stations", "station", Loss::Witness, Inverse::Ordinal),
        ("units", "unit", Loss::Witness, Inverse::Ordinal),
        ("strict", "station", Loss::Refuse, Inverse::Intrinsic),
        ("conflict", "station", Loss::Witness, Inverse::Intrinsic),
    ] {
        mapping(
            path,
            id,
            &observations,
            regions.clone(),
            &[first, "reading"],
            loss,
            inverse,
        )?;
    }
    Ok(())
}
