// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Profile U §U.4 ground statements, emitted only after source admission.

use isotrip_gpd::{Engine, Error as GpdError, MAPPING, Typed};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

use isotrip_core::{Budget, Interrupt};
use purrdf_core::{
    ContentDigest, RdfDatasetBuilder, RdfLiteral, TermId,
    csv::{Dialect, Reader},
    datatype::XSD_INTEGER,
};
use purrdf_lex::json::{self, Event};

use crate::{Asset, UnitError, UnitOptions};

pub(super) struct Generated {
    pub(super) names: Vec<String>,
    pub(super) typed: BTreeMap<usize, Typed>,
}

fn media_part(value: &str) -> bool {
    let alnum = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    value.bytes().next().is_some_and(alnum)
        && value.bytes().all(|b| alnum(b) || b".+_-".contains(&b))
}

impl Asset {
    /// Check the profile octet and exact media spelling in isolation.
    /// Unit admission still checks the source and any associated binding.
    #[must_use]
    pub fn accepts_media(profile: u8, media: &str) -> bool {
        match (profile, media) {
            (0, name) => name
                .split_once('/')
                .is_some_and(|(a, b)| media_part(a) && media_part(b)),
            (1 | 4, "application/json") | (2, "text/csv") | (3, "text/plain" | "text/markdown") => {
                true
            }
            _ => false,
        }
    }
}

pub(super) fn generate(
    assets: &[Asset],
    builder: &mut RdfDatasetBuilder,
    budget: &mut Budget<'_>,
    options: UnitOptions<'_>,
) -> Result<Generated, UnitError> {
    let mut typed = BTreeMap::new();
    let mut names = Vec::new();
    for (key, asset) in (1..).zip(assets) {
        asset.charge(budget)?;
        let profile_error = |reason| UnitError::Profile { key, reason };
        if !Asset::accepts_media(asset.profile, &asset.media) {
            return Err(profile_error("unknown profile or incompatible media"));
        }
        let digest = ContentDigest::of(&asset.source).to_hex();
        let iri = format!("https://isotrip.dev/0.2/a/{key}/{digest}");
        let name = format!("{iri}/view");
        let root = builder.intern_iri(&iri)?;
        let graph = builder.intern_iri(&name)?;
        let mut out = Emitter {
            builder,
            budget,
            graph,
            iri: &iri,
            root,
            key,
        };
        out.integer(root, "profile", usize::from(asset.profile))?;
        out.string(root, "media", &asset.media)?;
        out.string(root, "sha256", &digest)?;
        out.integer(root, "bytes", asset.source.len())?;
        if asset.profile != 0 {
            let text =
                str::from_utf8(&asset.source).map_err(|source| UnitError::Utf8 { key, source })?;
            if asset.profile != 3 && text.starts_with('\u{feff}') {
                return Err(profile_error("initial byte order mark"));
            }
            match asset.profile {
                1 => out.json(text)?,
                2 => out.csv(text)?,
                3 => out.lines(text)?,
                4 => out.bind(asset, assets, &mut typed, options)?,

                _ => return Err(profile_error("unknown profile")),
            }
        }
        names.try_reserve(1)?;
        names.push(name);
    }
    let mut seen = BTreeSet::new();
    for &(target, pin) in options.expected {
        budget.charge(1, pin.len())?;
        if !seen.insert(target)
            || typed
                .get(&target)
                .is_none_or(|value| value.declaration().pin() != pin)
        {
            return Err(GpdError::Bind("missing, repeated or mismatched pin").into());
        }
    }
    Ok(Generated { names, typed })
}

struct Emitter<'a, 'stop> {
    builder: &'a mut RdfDatasetBuilder,
    budget: &'a mut Budget<'stop>,
    graph: TermId,
    iri: &'a str,
    root: TermId,
    key: usize,
}

impl Emitter<'_, '_> {
    fn bind(
        &mut self,
        asset: &Asset,
        assets: &[Asset],
        typed: &mut BTreeMap<usize, Typed>,
        options: UnitOptions<'_>,
    ) -> Result<(), UnitError> {
        let binding =
            Engine::new(self.budget, options.bounds).read_binding(&asset.source, self.key)?;
        let target = &assets[binding.key - 1];
        if target.profile != binding.profile || typed.contains_key(&binding.key) {
            return Err(GpdError::Bind("duplicate binding or wrong source profile").into());
        }
        self.budget.charge(1, target.source.len())?;
        if ContentDigest::of(&target.source).to_hex() != binding.source_hash {
            return Err(GpdError::Bind("source digest mismatch").into());
        }
        let value = if binding.profile == 1 {
            Engine::new(self.budget, options.bounds).from_json(&binding.schema, &target.source)?
        } else {
            // The earlier asset has already passed the strict CSV grammar.
            let mut rows = Vec::new();
            let mut reader = Reader::new(Dialect::RFC4180, &target.source);
            for record in reader.records() {
                let record = record.map_err(|source| UnitError::Csv {
                    key: binding.key,
                    source,
                })?;
                self.budget.charge(record.len(), 0)?;
                rows.push(record.iter().map(str::to_owned).collect());
            }
            Engine::new(self.budget, options.bounds).from_cells(&binding.schema, &rows)?
        };
        let iri = format!(
            "https://isotrip.dev/0.2/a/{}/{}",
            binding.key, binding.source_hash
        );
        let source = self.builder.intern_iri(&iri)?;
        let mapping = self.builder.intern_iri(MAPPING)?;
        self.emit(self.root, "binds", source)?;
        self.emit(self.root, "mapping", mapping)?;
        self.integer(self.root, "sourceProfile", usize::from(binding.profile))?;
        self.string(self.root, "schemaHash", &binding.schema_hash)?;
        self.string(self.root, "schema", &binding.schema)?;
        typed.insert(binding.key, value);
        Ok(())
    }

    fn emit(&mut self, subject: TermId, predicate: &str, object: TermId) -> Result<(), UnitError> {
        self.budget.charge(1, 0)?;
        let p = self
            .builder
            .intern_iri(&format!("https://isotrip.dev/0.2/v#{predicate}"))?;
        self.builder
            .push_quad(subject, p, object, Some(self.graph))?;
        Ok(())
    }

    fn integer(&mut self, subject: TermId, predicate: &str, value: usize) -> Result<(), UnitError> {
        let id = self
            .builder
            .intern_literal(RdfLiteral::typed(value.to_string(), XSD_INTEGER))?;
        self.emit(subject, predicate, id)
    }

    fn string(&mut self, subject: TermId, predicate: &str, value: &str) -> Result<(), UnitError> {
        let id = self.builder.intern_literal(RdfLiteral::simple(value))?;
        self.emit(subject, predicate, id)
    }

    fn lines(&mut self, text: &str) -> Result<(), UnitError> {
        let mut start = 0usize;
        let mut count = 0;
        for (index, line) in text.split_inclusive('\n').enumerate() {
            let end = start.checked_add(line.len()).ok_or(Interrupt::Bytes)?;
            let id = self
                .builder
                .intern_iri(&format!("{}/l/{index}", self.iri))?;
            self.integer(id, "index", index)?;
            self.integer(id, "start", start)?;
            self.integer(id, "end", end)?;
            self.string(id, "value", line)?;
            start = end;
            count = index.checked_add(1).ok_or(Interrupt::Items)?;
        }
        self.integer(self.root, "lines", count)
    }

    fn csv(&mut self, text: &str) -> Result<(), UnitError> {
        let mut reader = csv_reader(text, self.key)?;
        let mut rows = 0;
        let mut columns = 0;
        for (i, record) in reader.records().enumerate() {
            let record = record.map_err(|source| UnitError::Csv {
                key: self.key,
                source,
            })?;
            rows = i.checked_add(1).ok_or(Interrupt::Items)?;
            columns = record.len();
            let row = format!("{}/r/{i}", self.iri);
            let parent = self.builder.intern_iri(&row)?;
            self.integer(parent, "index", i)?;
            for (j, value) in record.iter().enumerate() {
                let cell = self.builder.intern_iri(&format!("{row}/c/{j}"))?;
                self.emit(cell, "parent", parent)?;
                self.integer(cell, "index", j)?;
                self.string(cell, "value", value)?;
            }
        }
        self.integer(self.root, "rows", rows)?;
        self.integer(self.root, "columns", columns)
    }

    fn json(&mut self, text: &str) -> Result<(), UnitError> {
        let mut reader = json::Reader::new(text, json::Limits::with_depth(text.len()));
        let mut stack: Vec<(TermId, usize)> = Vec::new();
        let mut key = None;
        let slot = self.key;
        let invalid = |source: json::Error| match source.kind() {
            json::ErrorKind::Storage(error)
            | json::ErrorKind::Escape(purrdf_lex::json_escape::JsonEscapeErrorKind::Storage(
                error,
            )) => UnitError::Storage(error),
            _ => UnitError::Json { key: slot, source },
        };
        let mut next = 0usize;
        loop {
            self.budget.charge(0, 0)?;
            let event = reader.next_event().map_err(invalid)?;
            let (kind, value) = match event {
                Event::End => return Ok(()),
                Event::EndArray { .. } | Event::EndObject { .. } => {
                    stack.pop();
                    continue;
                }
                Event::Key(k) => {
                    key = Some(k.decode().map_err(invalid)?);
                    continue;
                }
                Event::BeginObject { .. } => ("object", None),
                Event::BeginArray { .. } => ("array", None),
                Event::String(s) => ("string", Some(s.decode().map_err(invalid)?)),
                Event::Number { lexeme, .. } => ("number", Some(Cow::Borrowed(lexeme))),
                Event::Bool { value, .. } => (
                    "boolean",
                    Some(Cow::Borrowed(if value { "true" } else { "false" })),
                ),
                Event::Null { .. } => ("null", None),
            };
            let node = self.builder.intern_iri(&format!("{}/j/{next}", self.iri))?;
            next = next.checked_add(1).ok_or(Interrupt::Items)?;
            if let Some((parent, index)) = stack.last_mut() {
                self.emit(node, "parent", *parent)?;
                self.integer(node, "index", *index)?;
                *index = index.checked_add(1).ok_or(Interrupt::Items)?;
                if let Some(label) = key.take() {
                    self.string(node, "key", &label)?;
                }
            } else {
                self.emit(self.root, "root", node)?;
            }
            self.string(node, "kind", kind)?;
            if let Some(value) = value {
                self.string(node, "value", &value)?;
            }
            if matches!(event, Event::BeginArray { .. } | Event::BeginObject { .. }) {
                stack.try_reserve(1)?;
                stack.push((node, 0));
            }
        }
    }
}

// The CSVW reader accepts bare CR and doubled quotes in raw fields.
// Check these two stricter §U.4.4 rules before decoding the records.
/// Open a complete Profile 02 source at its one-based asset key.
/// Consume every record to validate the quoted fields and row widths.
///
/// # Errors
/// Rejects an initial BOM, bare CR outside quotes or a quote in a raw field.
/// The returned reader reports remaining CSV errors during iteration.
pub fn csv_reader(text: &str, key: usize) -> Result<Reader<'_>, UnitError> {
    if text.starts_with('\u{feff}') {
        return Err(UnitError::Profile {
            key,
            reason: "initial byte order mark",
        });
    }
    let mut quoted = false;
    let mut start = true;
    let mut bytes = text.bytes().peekable();
    while let Some(byte) = bytes.next() {
        match byte {
            b'"' if quoted && bytes.peek() == Some(&b'"') => {
                bytes.next();
            }
            b'"' if quoted || start => quoted = !quoted,
            b'"' => {
                return Err(UnitError::Profile {
                    key,
                    reason: "quote in raw field",
                });
            }
            b'\r' if !quoted && bytes.peek() != Some(&b'\n') => {
                return Err(UnitError::Profile {
                    key,
                    reason: "bare CR outside quoted field",
                });
            }
            _ => {}
        }
        start = !quoted && matches!(byte, b',' | b'\n');
    }
    Ok(Reader::new(Dialect::RFC4180, text.as_bytes()))
}
