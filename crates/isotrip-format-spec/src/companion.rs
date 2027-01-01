// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::Result;
use isotrip_format::{bounded, unpack};
use purrdf_core::{RdfDatasetBuilder, RdfLiteral};
use purrdf_rdf::{SerializeGraph, serialize_dataset};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use thin_rust_sha2::Sha256;

pub(super) type Row = [String; 10];

pub(super) fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let meta = path
        .symlink_metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() || meta.len() > u64::try_from(limit)? {
        return Err(format!("file required within byte limit: {}", path.display()).into());
    }
    Ok(fs::read(path)?)
}

pub(super) fn hash(bytes: &[u8]) -> String {
    thin_rust_hex::encode(&Sha256::digest(bytes))
}

fn load(path: &Path, pin: &str, limit: usize) -> Result<Vec<Row>> {
    let bytes = read(path, limit)?;
    if hash(&bytes) != pin {
        return Err(format!("changed part {}", path.display()).into());
    }
    Ok(unpack(&bytes, limit)?)
}

pub(super) fn visit(
    dir: &Path,
    limit: usize,
    accept: impl FnMut(Row) -> Result<()>,
) -> Result<(String, Row)> {
    visit_parts(dir, limit, None, accept)
}

pub(super) fn visit_parts(
    dir: &Path,
    limit: usize,
    review_of: Option<&str>,
    mut accept: impl FnMut(Row) -> Result<()>,
) -> Result<(String, Row)> {
    let pin = String::from_utf8(read(&dir.join("root.sha256"), 64)?)?;
    let root = load(&dir.join("directory"), &pin, limit)?;
    let (header, pages) = root.split_first().ok_or("empty directory")?;
    if let Some(edition) = review_of {
        if header[1] != "isotrip-review-1"
            || header[4] != edition
            || pages.len() > 1
            || pages
                .first()
                .is_some_and(|p| p[0] != "findings" || p[1] != "page")
            || (!header[3].is_empty()
                && (header[3].len() != 64
                    || !header[3]
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())))
        {
            return Err("invalid or stale base review".into());
        }
    } else if header[1] != "isotrip-format-spec-1" {
        return Err("unsupported edition".into());
    }
    for page in pages {
        let key = &page[4];
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid page pin".into());
        }
        let rows = load(&dir.join("objects").join(key), key, limit)?;
        if rows.len().to_string() != page[if review_of.is_some() { 2 } else { 3 }] {
            return Err("page count mismatch".into());
        }
        for row in rows {
            if row[0].split_once('#').map(|p| p.0) != Some(&page[0]) {
                return Err("wrong page".into());
            }
            accept(row)?;
        }
    }
    Ok((pin, header.clone()))
}

fn store(dir: &Path, data: &[u8], limit: usize) -> Result<String> {
    if data.len() > limit {
        return Err("supplement exceeds part limit".into());
    }
    let pin = hash(data);
    fs::write(dir.join("objects").join(&pin), data)?;
    Ok(pin)
}

fn graph(rows: &[Row], header: &Row, edition: &Row, limit: usize) -> Result<Vec<u8>> {
    let mut result = Vec::new();
    for row in rows {
        let part = statement(row, header, edition)?;
        if part.len() > limit - result.len() {
            return Err("claim graph exceeds part limit".into());
        }
        result.extend(part);
    }
    Ok(result)
}

fn statement(row: &Row, header: &Row, edition: &Row) -> Result<Vec<u8>> {
    let mut b = RdfDatasetBuilder::new();
    let subject = |base: &Row, id: &str| {
        format!(
            "{}?revision={}#{}",
            base[0],
            base[6],
            thin_rust_hex::encode(id.as_bytes())
        )
    };
    {
        let s = b.intern_iri(&subject(header, &row[0]))?;
        for (name, value) in [
            (
                "http://www.w3.org/ns/oa#hasTarget",
                subject(edition, &row[4]),
            ),
            (
                "http://www.w3.org/ns/prov#wasAttributedTo",
                header[2].clone(),
            ),
            ("http://www.w3.org/ns/prov#wasDerivedFrom", row[8].clone()),
        ] {
            let p = b.intern_iri(name)?;
            let o = b.intern_iri(&value)?;
            b.push_quad(s, p, o, None)?;
        }
        for (name, value) in [
            ("module", &row[1]),
            ("authority", &row[2]),
            ("text", &row[3]),
            ("scope", &header[3]),
            ("editionPin", &header[4]),
            ("license", &header[8]),
        ] {
            let p = b.intern_iri(&format!("https://isotrip.dev/specification/{name}"))?;
            let o = b.intern_literal(RdfLiteral::simple(value))?;
            b.push_quad(s, p, o, None)?;
        }
    }
    Ok(serialize_dataset(
        b.freeze()?.as_ref(),
        &header[7],
        SerializeGraph::Dataset,
    )?)
}

#[derive(isotrip_value::Model)]
struct ReadingNotes {
    collection: String,
    revision: String,
    author: String,
    pin: String,
    license: String,
    scope: String,
    notes: Vec<ReadingNote>,
}

#[derive(isotrip_value::Model)]
struct ReadingNote {
    id: String,
    module: String,
    status: String,
    target: String,
    evidence: String,
    body: String,
}

fn notes(
    path: &Path,
    pin: &str,
    targets: &BTreeSet<String>,
    limit: usize,
) -> Result<(Row, Vec<Row>)> {
    let raw = String::from_utf8(read(path, limit)?)?;
    let batch: ReadingNotes;
    let (metadata, records): (Vec<&str>, Vec<Vec<&str>>) = if raw.trim_start().starts_with('{') {
        batch = isotrip_tree::installed()
            .decode(raw.as_bytes(), &isotrip_format::Cancellation::default())?;
        (
            vec![
                "collection",
                &batch.collection,
                &batch.revision,
                &batch.author,
                &batch.pin,
                &batch.license,
                &batch.scope,
            ],
            batch
                .notes
                .iter()
                .map(|n| {
                    vec![
                        n.id.as_str(),
                        &n.module,
                        &n.status,
                        &n.target,
                        &n.evidence,
                        &n.body,
                    ]
                })
                .collect(),
        )
    } else {
        let mut lines = raw
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|line| line.split('\t').collect());
        (lines.next().ok_or("missing collection")?, lines.collect())
    };
    claims(&metadata, records, pin, targets)
}

fn claims(
    metadata: &[&str],
    records: Vec<Vec<&str>>,
    pin: &str,
    targets: &BTreeSet<String>,
) -> Result<(Row, Vec<Row>)> {
    let ["collection", iri, revision, author, base, license, scope] = metadata else {
        return Err(
            "expected collection, IRI, revision, author IRI, base pin, license and scope".into(),
        );
    };
    let n = revision.parse::<u64>()?;
    if *base != pin
        || n == 0
        || n.to_string() != *revision
        || !iri.contains(':')
        || iri.contains(['?', '#'])
        || metadata.iter().any(|s| s.trim().is_empty())
    {
        return Err("stale edition or invalid collection metadata".into());
    }
    let header = [
        *iri,
        "isotrip-claims-1",
        *author,
        *scope,
        pin,
        "0",
        *revision,
        super::author::setting("dataset")?,
        *license,
        "",
    ]
    .map(String::from);
    let mut ids = BTreeSet::new();
    let mut claims = vec![];
    for fields in records {
        let [id, module, status, target, source, body] = fields.as_slice() else {
            return Err("expected claim ID, module, status, target, source IRI and text".into());
        };
        if fields.iter().any(|s| s.trim().is_empty())
            || !targets.contains(*target)
            || id.contains(['\n', '\r', '\t'])
            || !ids.insert(*id)
            || !matches!(
                *status,
                "normative"
                    | "interpretation"
                    | "suggestion"
                    | "observation"
                    | "hypothesis"
                    | "translation"
                    | "dispute"
            )
        {
            return Err(format!("duplicate, invalid or unbound claim {id}").into());
        }
        claims.push([
            format!("claims#{id}"),
            (*module).into(),
            (*status).into(),
            (*body).into(),
            (*target).into(),
            "0".into(),
            "0".into(),
            String::new(),
            (*source).into(),
            String::new(),
        ]);
    }
    if claims.is_empty() {
        return Err("empty collection".into());
    }
    Ok((header, claims))
}

pub(super) fn compile(
    dir: &Path,
    annotation: Option<&Path>,
    out: &Path,
    limit: usize,
) -> Result<()> {
    let mut groups: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let (pin, edition) = visit(dir, limit, |row| {
        if annotation.is_some() {
            ids.insert(row[0].clone());
        } else {
            let local = row[0].split_once('#').ok_or("bad ID")?.1;
            let bucket = format!("id-{}", local.bytes().fold(0u8, u8::wrapping_add));
            let entry = [
                format!("{bucket}#{}", row[0]),
                "identifier".into(),
                local.into(),
                row[0].clone(),
                String::new(),
                "0".into(),
                "0".into(),
                String::new(),
                row[1].clone(),
                String::new(),
            ];
            groups.entry(bucket).or_default().push(entry);
        }
        Ok(())
    })?;
    let header = if let Some(path) = annotation {
        let (h, rows) = notes(path, &pin, &ids, limit)?;
        groups.insert("claims".into(), rows);
        h
    } else {
        [
            &edition[0],
            "isotrip-identifiers-1",
            "Identifiers",
            "Local names",
            &pin,
            "0",
            "1",
            "",
            "",
            "",
        ]
        .map(String::from)
    };
    save(groups, header, &edition, out, limit)
}

pub(super) fn save(
    groups: BTreeMap<String, Vec<Row>>,
    header: Row,
    edition: &Row,
    out: &Path,
    limit: usize,
) -> Result<()> {
    let annotation = header[1] == "isotrip-claims-1";
    let mut root = vec![header];
    fs::create_dir(out.join("objects"))?;
    for (key, rows) in groups {
        let bytes = bounded(&rows, limit)?;
        let rdf = if annotation {
            store(out, &graph(&rows, &root[0], edition, limit)?, limit)?
        } else {
            String::new()
        };
        root.push([
            key,
            "page".into(),
            rows.len().to_string(),
            rdf,
            store(out, &bytes, limit)?,
            "0".into(),
            bytes.len().to_string(),
            String::new(),
            String::new(),
            String::new(),
        ]);
    }
    let bytes = bounded(&root, limit)?;
    fs::write(out.join("directory"), &bytes)?;
    fs::write(out.join("root.sha256"), hash(&bytes))?;
    Ok(())
}
// One approximate membership filter per page. Positive hits always go to the
// ordinary authenticated query, including when a hash collision occurs.
pub(super) fn search(
    site: &Path,
    edition: &Row,
    pin: &str,
    rows: &[Row],
    limit: usize,
) -> Result<String> {
    let mut pages: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for r in rows {
        let (key, _) = r[0].split_once('#').ok_or("missing local ID")?;
        pages
            .entry(key)
            .or_default()
            .extend([r[0].as_str(), &r[2], &r[3]]);
    }
    let mut filters = vec![];
    for (key, parts) in pages {
        let length = parts
            .iter()
            .map(|p| p.len())
            .sum::<usize>()
            .div_ceil(8)
            .max(1);
        let mut bits = vec![0u8; length];
        for part in parts {
            for triple in part.as_bytes().windows(3) {
                // Three base-263 digits fit exactly on every supported host.
                let code = triple
                    .iter()
                    .fold(0usize, |n, c| n * 263 + usize::from(c.to_ascii_lowercase()));
                let at = code % (8 * length);
                bits[at / 8] |= 1 << (at % 8);
            }
        }
        filters.push([
            format!("filters#{key}"),
            "trigrams".into(),
            key.into(),
            thin_rust_hex::encode(&bits),
            String::new(),
            "0".into(),
            "0".into(),
            String::new(),
            String::new(),
            String::new(),
        ]);
    }
    let out = site.join("search");
    fs::create_dir(&out)?;
    let root = [
        &edition[0],
        "isotrip-search-1",
        "Page index",
        "",
        pin,
        "0",
        "1",
        "",
        "",
        "",
    ]
    .map(String::from);
    save(
        BTreeMap::from([("filters".into(), filters)]),
        root,
        edition,
        &out,
        limit,
    )?;
    Ok(fs::read_to_string(out.join("root.sha256"))?)
}
