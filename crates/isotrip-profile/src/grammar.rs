// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The declaration grammar is closed before any combining step.

use super::{Code, Field, Json, Meter, Pin, Quantity, Result, value};
use isotrip_format::Integer;
use std::collections::BTreeSet;

pub(super) struct Declaration {
    pub(super) imports: Vec<Pin>,
    pub(super) members: Vec<(&'static str, Json, String)>,
}

pub(super) const MEMBERS: [&str; 9] = [
    "codec",
    "base",
    "key",
    "fields",
    "rule",
    "definitions",
    "bounds",
    "facts",
    "checks",
];

pub(super) fn array<'a>(value: &'a Json, m: &Meter<'_>) -> Result<&'a [Json]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| m.schema("expected array"))
}

pub(super) fn tuple<'a, const N: usize>(value: &'a Json, m: &Meter<'_>) -> Result<&'a [Json; N]> {
    array(value, m)?
        .try_into()
        .map_err(|e| m.schema("wrong tuple length").caused(e))
}

pub(super) fn text<'a>(value: &'a Json, m: &Meter<'_>) -> Result<&'a str> {
    value.as_str().ok_or_else(|| m.schema("expected text"))
}

pub(super) fn iri<'a>(value: &'a Json, m: &Meter<'_>) -> Result<&'a str> {
    let s = text(value, m)?;
    if purrdf_iri::is_absolute(s).map_err(|e| m.schema("invalid IRI").caused(e))? {
        Ok(s)
    } else {
        Err(m.schema("relative IRI"))
    }
}

pub(super) fn valid_name(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn name<'a>(value: &'a Json, m: &Meter<'_>) -> Result<&'a str> {
    let s = text(value, m)?;
    if valid_name(s) {
        Ok(s)
    } else {
        Err(m.schema("invalid field name"))
    }
}

fn revision<'a>(value: &'a Json, m: &mut Meter<'_>) -> Result<&'a str> {
    let s = text(value, m)?;
    m.digits(s)?;
    if s.is_empty() || s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(m.schema("invalid revision"));
    }
    Ok(s)
}

fn imports(value: &Json, m: &mut Meter<'_>) -> Result<Vec<Pin>> {
    m.at.pointer = Some("/imports".into());
    let pins = array(value, m)?;
    m.add(Quantity::Edges, pins.len())?;
    m.reserve(pins.len(), size_of::<Pin>())?;
    let mut imports = Vec::new();
    for (i, item) in pins.iter().enumerate() {
        m.at.pointer = Some(format!("/imports/{i}"));
        let [id, rev, hash] = tuple(item, m)?;
        let digest = thin_rust_hex::decode_32_canonical(text(hash, m)?)
            .ok_or_else(|| m.error(Code::Bind, "invalid digest"))?;
        imports.push(Pin {
            id: iri(id, m)?.into(),
            revision: revision(rev, m)?.into(),
            digest,
        });
    }
    imports.sort_unstable();
    Ok(imports)
}

pub(super) fn fields(value: &Json, m: &mut Meter<'_>) -> Result<Vec<Field>> {
    let mut result = Vec::new();
    let mut names = BTreeSet::new();
    let mut predicates = BTreeSet::new();
    for (i, item) in array(value, m)?.iter().enumerate() {
        m.at.pointer = Some(format!("/fields/{i}"));
        let [id, domain, property, category] = tuple(item, m)?;
        let label = name(id, m)?;
        let predicate = iri(property, m)?;
        if !names.insert(label) || !predicates.insert(predicate) {
            return Err(m.schema("duplicate field name or predicate"));
        }
        let distinction = text(category, m)?;
        if !matches!(
            distinction,
            "Physical"
                | "Lexical"
                | "Structural"
                | "Datatype"
                | "Semantic"
                | "Dimensional"
                | "Contextual"
                | "Observational"
                | "Epistemic"
                | "Provenance"
                | "Inferential"
                | "Logical"
        ) {
            return Err(m.schema("unknown distinction"));
        }
        let (kind, nullable) = value::kind(domain, m)?;
        result.push(Field {
            name: label.into(),
            predicate: predicate.into(),
            distinction: distinction.into(),
            nullable,
            kind,
        });
    }
    if result.is_empty() {
        return Err(m.schema("empty fields"));
    }
    Ok(result)
}

fn guard(value: &Json, m: &Meter<'_>) -> Result<()> {
    if !value.is_null() {
        let [field, label] = tuple(value, m)?;
        name(field, m)?;
        text(label, m)?;
    }
    Ok(())
}

fn rule(value: &Json, m: &Meter<'_>) -> Result<()> {
    let [
        op,
        id,
        target,
        input,
        source,
        n,
        delta,
        sum,
        matched,
        left,
        right,
    ] = tuple(value, m)?;
    if text(op, m)? != "sum" {
        return Err(m.schema("unknown rule"));
    }
    iri(id, m)?;
    guard(target, m)?;
    guard(source, m)?;
    for field in [input, n, delta, sum].into_iter().chain(array(matched, m)?) {
        name(field, m)?;
    }
    for conditions in [left, right] {
        for pair in array(conditions, m)? {
            let [field, cell] = tuple(pair, m)?;
            name(field, m)?;
            if cell.as_bool().is_none() {
                text(cell, m)?;
            }
        }
    }
    Ok(())
}

fn grammar(member: &str, value: &Json, m: &mut Meter<'_>) -> Result<()> {
    match member {
        "codec" => {
            text(value, m)?;
        }
        "base" => {
            let s = iri(value, m)?;
            if s.strip_prefix("https://")
                .and_then(|tail| tail.split_once('/'))
                .is_none_or(|(host, _)| host.is_empty())
                || !s.ends_with('/')
                || s.contains(['?', '#'])
            {
                return Err(m.schema("invalid HTTPS base"));
            }
        }
        "key" => {
            name(value, m)?;
        }
        "fields" => {
            let n = array(value, m)?.len();
            m.add(Quantity::Fields, n)?;
            m.reserve(n, size_of::<Field>())?;
            fields(value, m)?;
        }
        "rule" => rule(value, m)?,
        "definitions" => {
            let [id, gloss] = tuple(value, m)?;
            iri(id, m)?;
            if text(gloss, m)?.is_empty() {
                return Err(m.schema("empty gloss"));
            }
        }
        "bounds" => {
            let [field, low, high] = tuple(value, m)?;
            name(field, m)?;
            for bound in [low, high] {
                value::coefficient::<Integer>(text(bound, m)?, m, Code::Schema)?;
            }
        }
        "facts" => {
            m.add(Quantity::Facts, 1)?;
            let [condition, p, o] = tuple(value, m)?;
            guard(condition, m)?;
            iri(p, m)?;
            iri(o, m)?;
        }
        "checks" => {
            m.add(Quantity::Checks, 1)?;
            match array(value, m)? {
                [op, a, b] if op == "before" => {
                    name(a, m)?;
                    name(b, m)?;
                }
                [op, g, field, cell] if op == "eq" => {
                    guard(g, m)?;
                    name(field, m)?;
                    if !cell.is_null() {
                        text(cell, m)?;
                    }
                }
                _ => return Err(m.schema("invalid check")),
            }
        }
        _ => return Err(m.schema("unknown member")),
    }
    Ok(())
}

pub(super) fn parse(bytes: &[u8], m: &mut Meter<'_>) -> Result<Declaration> {
    m.poll()?;
    m.add(Quantity::DeclarationBytes, bytes.len())?;
    m.verify(bytes, &m.pin.digest)?;
    let Json::Object(ref mut object) = m.json(bytes, Code::Schema)? else {
        return Err(m.schema("expected declaration object"));
    };
    let mut required = |key: &str, m: &mut Meter<'_>| {
        m.at.pointer = Some(format!("/{key}"));
        object
            .remove(key)
            .ok_or_else(|| m.schema("missing declaration member"))
    };
    if required("language", m)? != "isotrip-profile-1" {
        return Err(m.schema("unknown language"));
    }
    if iri(&required("id", m)?, m)? != m.pin.id {
        return Err(m.error(Code::Bind, "wrong identity"));
    }
    if revision(&required("revision", m)?, m)? != m.pin.revision {
        return Err(m.error(Code::Bind, "wrong revision"));
    }
    let imports = imports(&required("imports", m)?, m)?;
    let mut members = Vec::new();
    for (i, key) in MEMBERS.iter().copied().enumerate() {
        let Some(mut value) = object.remove(key) else {
            continue;
        };
        let pointer = format!("/{key}");
        m.at.pointer = Some(pointer.clone());
        if i < 5 {
            grammar(key, &value, m)?;
            members.push((key, value, pointer));
        } else {
            let Json::Array(ref mut items) = value else {
                return Err(m.schema("expected array"));
            };
            for (j, item) in items.drain(..).enumerate() {
                let pointer = format!("/{key}/{j}");
                m.at.pointer = Some(pointer.clone());
                grammar(key, &item, m)?;
                members.push((key, item, pointer));
            }
        }
    }
    if let Some(key) = object.keys().next() {
        m.at.pointer = Some(format!("/{}", key.replace('~', "~0").replace('/', "~1")));
        return Err(m.schema("unknown declaration member"));
    }
    Ok(Declaration { imports, members })
}
