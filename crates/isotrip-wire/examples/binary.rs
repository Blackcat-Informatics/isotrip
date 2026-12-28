// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Explicit qualification against the independent wire kit.
use isotrip_wire::{
    BodyLimits, Cancellation, FileLimits, FrameLimits, Limits, Mode, PriorStore, Reader,
    assets::AssetLimits, write_unit,
};
use purrdf_core::TermRef;
use std::collections::BTreeSet;
use {isotrip_core as _, purrdf_lex as _, purrdf_rdf as _, purrdf_zstd as _};
use {thin_rust_hex as _, thin_rust_sha2 as _};

type Check<T> = Result<T, Box<dyn std::error::Error>>;

use isotrip_format::{Alias, Amounts, Direction, definition};
use isotrip_model::{ComparisonLimits, Line, LineOperation, LinesError, UnitOptions};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const WORK: Limits = Limits {
    items: 8_000_000,
    bytes: 128 << 20,
};
const FRAME: FrameLimits = FrameLimits {
    wire: Limits {
        items: 150_000,
        bytes: 32 << 20,
    },
    raw_record: 16 << 20,
    raw_total: 64 << 20,
    scratch: 128 << 20,
    directory: 8 << 20,
    window: 16 << 20,
};
const COMPARE: ComparisonLimits = ComparisonLimits {
    input: WORK,
    label_bytes: 128 << 20,
    credit: 100_000_000,
};
const OBSERVER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance/binary.mjs");

/// The operation of lines of the shipped definition, as a receiver binds it.
#[derive(Debug)]
struct Framing;

impl LineOperation for Framing {
    fn split<'t>(&self, text: &'t str) -> std::result::Result<Vec<Line<'t>>, LinesError> {
        let failed = |error: Box<dyn std::error::Error + Send + Sync>| LinesError::Type(error);
        let codec = Alias::lookup("lines").map_err(|code| failed(code.to_string().into()))?;
        let spec = definition(&codec).ok_or_else(|| failed("no definition".into()))?;
        let plan = isotrip_octets::registry()
            .compile(std::sync::Arc::new(spec), Direction::Read)
            .map_err(|code| failed(code.to_string().into()))?;
        let stop = Cancellation::default();
        let lines = isotrip_octets::read_lines(&plan, text.as_bytes(), Amounts::PORTABLE, &stop)
            .map_err(|error| failed(error.into()))?;
        Ok(lines
            .into_iter()
            .enumerate()
            .map(|(index, line)| Line {
                index,
                start: line.range.start,
                end: line.range.end,
                value: line.value,
            })
            .collect())
    }
}

fn reader(mode: Mode, store: &PriorStore) -> Reader<'_> {
    Reader {
        mode,
        expected: None,
        store,
        predicate: false,
        limits: FileLimits {
            workspace: 6 << 30,
            frame: FRAME,
            comparison: COMPARE,
            rdf: BodyLimits {
                fields: WORK,
                expanded: WORK,
                terms: 300_000,
                depth: 64,
                vector: 200_000,
                rows: 200_000,
                graphs: 50_000,
                memory: 256 << 20,
            },
            assets: AssetLimits {
                bodies: WORK,
                assets: WORK,
                parts: 100_000,
                cells: 250_000,
                scratch: 64 << 20,
            },
            unit: UnitOptions {
                lines: Some(&Framing),
                tree: Some(isotrip_tree::installed()),
                matrix: Some(isotrip_matrix::installed()),
                ..WORK.into()
            },
        },
    }
}

fn fixture(file: &str) -> Check<Vec<u8>> {
    Ok(std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/isotrip-0.3/wire-00-02")
            .join(file),
    )?)
}

fn observer(key: &str) -> Check<String> {
    let result = Command::new("node").args([OBSERVER, key]).output()?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned().into());
    }
    Ok(String::from_utf8(result.stdout)?)
}

fn mode(bytes: &[u8]) -> Mode {
    match bytes.get(6) {
        Some(1) => Mode::Stream,
        Some(2) => Mode::Compact,
        _ => Mode::Archive,
    }
}

fn check_reader() -> Check<()> {
    let mut counts = (0, 0);
    let store = PriorStore::new();
    for group in ["manifest", "refusals"] {
        for line in observer(group)?.lines() {
            let mut fields = line.split('\t');
            let name = fields.next().ok_or("missing name")?;
            let expected = fields.next().ok_or("missing outcome")?;
            let pin = fields.next().unwrap_or_default();
            let pins = [(1, pin)];
            let bytes = fixture(name)?;
            let mut options = reader(mode(&bytes), &store);
            if !pin.is_empty() {
                options.limits.unit.expected = &pins;
            }
            let actual = match options.open(&bytes, &Cancellation::default()) {
                Ok(file) => {
                    let data = file.unit.explicit();
                    counts.0 += 1;
                    format!(
                        "{},{},{}",
                        data.rdf_row_count(),
                        data.named_graphs().count(),
                        file.unit.assets().len()
                    )
                }
                Err(e) => {
                    counts.1 += 1;
                    e.code.to_string()
                }
            };
            if actual != expected {
                return Err(format!("{name} produced {actual}, expected {expected}").into());
            }
        }
    }
    if counts != (46, 91) {
        return Err(format!("unexpected coverage {counts:?}").into());
    }
    Ok(())
}

fn check_writer() -> Check<()> {
    let stop = Cancellation::default();
    for file in [
        "vectors/a-empty.itp",
        "vectors/a-one.itp",
        "vectors/a-lexical.itp",
        "vectors/s-assets.itp",
        "vectors/a-overlay.itp",
    ] {
        let original = fixture(file)?;
        let store = PriorStore::new();
        let options = reader(mode(&original), &store);
        let input = options.open(&original, &stop)?;
        for target in [Mode::Archive, Mode::Stream, Mode::Compact] {
            if target == Mode::Compact && !input.unit.assets().is_empty() {
                continue;
            }
            let bytes = write_unit(&input.unit, target, options.limits, &stop)?;
            let mut node = Command::new("node")
                .args([OBSERVER, file])
                .stdin(Stdio::piped())
                .spawn()?;
            node.stdin
                .take()
                .ok_or("observer missing stdin")?
                .write_all(&bytes)?;
            if !node.wait()?.success() {
                return Err(format!("failed to read {file} in {target:?}").into());
            }
        }
    }
    Ok(())
}

fn archive_cases() -> Check<()> {
    let store = PriorStore::new();
    let options = reader(Mode::Archive, &store);
    let stop = Cancellation::default();
    for (path, rows) in [
        ("neighbourhood/field.itp", 51153),
        ("../ontology/page-zstd.itp", 19541),
    ] {
        let opened = options.open(&fixture(path)?, &stop)?;
        if opened.unit.explicit().rdf_row_count() != rows {
            return Err("wrong page union".into());
        }
        write_unit(&opened.unit, Mode::Archive, options.limits, &stop)?;
    }
    let mapped = options.open(&fixture("chunks/cells.itp")?, &stop)?;
    if mapped.maps.len() != 1 || mapped.maps[0].cell(0, 0).is_none() {
        return Err("cell index".into());
    }
    write_unit(&mapped.unit, Mode::Stream, options.limits, &stop)?;
    Ok(())
}

fn ontology() -> Check<()> {
    let store = PriorStore::new();
    let options = Reader {
        predicate: true,
        ..reader(Mode::Archive, &store)
    };
    let opened = options.open(
        &fixture("../ontology/engine.itp")?,
        &Cancellation::default(),
    )?;
    let view = opened
        .index
        .as_ref()
        .ok_or("index")?
        .at_root(opened.commitment)?;
    if opened.unit.explicit().rdf_row_count() != 25171 || view.ranges().0 != 3331 {
        return Err("ontology coverage".into());
    }
    let logic = |name| {
        view.iri(&format!("https://blackcatinformatics.ca/logic/{name}"))
            .ok_or("logic term")
    };
    let rdf = |name| {
        view.iri(&format!(
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#{name}"
        ))
        .ok_or("rdf term")
    };
    let pairs = |p| {
        view.relation(0, p)
            .map(|column| column.pairs.iter().copied())
            .ok_or("missing predicate")
    };
    let matched = |p, o| -> Check<BTreeSet<u64>> {
        Ok(pairs(p)?
            .filter_map(|(s, v)| (o == v && s <= 3331).then_some(s))
            .collect())
    };
    let failures = matched(logic("subClassOf")?, logic("LogicConformanceFailure")?)?;
    let categories = matched(rdf("type")?, logic("Category")?)?;
    let joined = &failures & &categories;
    let entry = logic("entryLabel")?;
    let labels = pairs(rdf("reifies")?)?
        .filter_map(|(s, o)| view.triple(o).is_some_and(|t| t[1] == entry).then_some(s))
        .collect::<BTreeSet<_>>();
    let body = pairs(logic("body")?)?
        .map(|(s, _)| s)
        .collect::<BTreeSet<_>>();
    let rules = pairs(logic("head")?)?
        .filter_map(|(s, o)| (s <= 3331 && body.contains(&s) && labels.contains(&o)).then_some(s))
        .collect::<BTreeSet<_>>();
    let expected = observer("joins")?;
    if expected.lines().count() != 2 || (failures.len(), joined.len(), rules.len()) != (24, 5, 16) {
        return Err("join counts".into());
    }
    for (ids, line) in [joined, rules].iter().zip(expected.lines()) {
        let iris = ids
            .iter()
            .map(|&id| match view.term(id) {
                Some(TermRef::Iri(iri)) => Ok(iri),
                _ => Err("expected IRI"),
            })
            .collect::<Result<BTreeSet<_>, _>>()?;
        if iris != line.split('\t').collect() {
            return Err("join values".into());
        }
    }
    Ok(())
}

fn main() -> Check<()> {
    check_reader()?;
    check_writer()?;
    ontology()?;
    archive_cases()
}
