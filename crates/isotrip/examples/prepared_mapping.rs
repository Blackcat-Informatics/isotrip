// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Prepare a mapping of a list under each of several table definitions and run
//! each plan on an engine of every one. `tools/behaviour.py` supplies the
//! definitions and grades each outcome.
//!
//! The arguments are a `TriG` source, an output file, then a pin and a
//! definition for each engine. The engine `installed` holds no supplied one.
//! Each line of the output states the target, the engine that prepared the plan, the engine that
//! ran it and the outcome.

use isotrip::convert::{
    Cancellation, Carrier, Column, Engine, Error, Flow, Format, Kind, Mapping, Mismatch, Preset,
    Profile, Resolution, Schema, View, portable_limits,
};
use isotrip_columnar::BINDINGS;
use isotrip_format::{Alias, Registry};
use isotrip_profile::{Amounts, Pin, Source, Store};
use std::{env, fs, io::Write as _};
use thin_rust_sha2::Sha256;

const LISTED: &str = r#"{"language":"isotrip-profile-1","id":"urn:test:table","revision":"1",
    "imports":[],"base":"https://example.org/table/","key":"id","codec":"parquet-1","fields":[
    ["id",["text"],"urn:test:id","Semantic"],
    ["names",["nullable",["sequence",["nullable",["text"]]]],"urn:test:names","Structural"]]}"#;

/// The installed operations and definitions of the command.
fn registry() -> Result<Registry, Error> {
    Ok(isotrip_columnar::registry()
        .join(isotrip_exchange::registry())?
        .join(isotrip_octets::registry())?
        .join(isotrip_rdf::registry())?
        .join(isotrip_tree::registry())?
        .join(isotrip_matrix::registry())?
        .join(isotrip_parts::registry())?
        .join(isotrip_outline::registry())?
        .join(isotrip_wire::registry())?)
}

fn binding(stop: &Cancellation) -> Result<Profile, Error> {
    let bytes = LISTED.as_bytes().to_vec();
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

/// The list of the only row for a typed file, and the text of another product.
fn shown(target: &str, binding: &Profile, primary: &[u8]) -> Result<String, Error> {
    if target != "parquet" {
        return Ok(format!("{:?}", String::from_utf8_lossy(primary)));
    }
    let source = Source::from_bytes(Alias::lookup(target)?, primary);
    let table = isotrip_columnar::read(binding, source, false, &Cancellation::default())?;
    Ok(format!("{:?}", table.rows()[0][1]))
}

fn main() -> Result<(), Error> {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let ([source, output], definitions) = arguments
        .split_first_chunk()
        .ok_or("expected a source and an output file")?;
    let (definitions, []) = definitions.as_chunks() else {
        return Err("expected a definition for each pin".into());
    };
    let source = fs::read(source)?;
    let stop = Cancellation::default();
    let binding = binding(&stop)?;
    let engine = |registry: Registry| -> Result<Engine<'_>, Error> {
        let host = isotrip::physical(registry, Amounts::PORTABLE)?;
        Engine::new(&stop)
            .with_physical(host)
            .with_binding(&binding)
    };
    let mut engines = vec![("installed".to_owned(), engine(registry()?)?)];
    for [pin, definition] in definitions {
        let pin = fs::read(pin)?;
        let pin: Pin = isotrip_format::unpack(&pin, pin.len())?;
        let store = Store::from([(pin.clone(), fs::read(definition)?)]);
        let mut registry = registry()?;
        registry.select_table(&pin, &store, &mut Amounts::PORTABLE.clone(), &stop)?;
        engines.push((pin.id.clone(), engine(registry)?));
    }
    let (_, reader) = &engines[0];
    let unit = reader.read(Format::Rdf(Alias::lookup("trig")?), &source)?;
    let schema = Schema::of(unit.expanded());
    let columns = [
        Column::forward("id", "urn:test:id"),
        Column::forward("names", "urn:test:names").converting(Kind::List),
    ];
    let mut output = fs::File::create(output)?;
    for target in ["parquet", "csv"] {
        for (prepared, author) in &engines {
            let plan = author.prepare(&Mapping {
                columns: &columns,
                resolution: Resolution::default(),
                schema: &schema,
                selection: View::Expanded,
                dependencies: &[],
                target: &author.endpoint(target)?,
                preset: Preset::Useful,
                limits: portable_limits().0,
                flow: Flow::Forward,
            })?;
            for (ran, engine) in &engines {
                let carrier = Carrier::unit(&unit, View::Expanded);
                let outcome = match engine.execute(&plan, &carrier, Preset::Useful) {
                    Ok(run) => format!("mapped {}", shown(target, &binding, &run.product.primary)?),
                    Err(error) => match error.downcast_ref::<Mismatch>() {
                        Some(Mismatch::Binding { format }) => {
                            format!("another binding of {}", format.name())
                        }
                        _ => format!("refused: {error}"),
                    },
                };
                writeln!(output, "{target}\t{prepared}\t{ran}\t{outcome}")?;
            }
        }
    }
    Ok(())
}
