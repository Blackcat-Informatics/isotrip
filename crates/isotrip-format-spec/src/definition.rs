// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Generate references from the same authorized plans that admit the examples.
use super::{Book, Page, Pin, Result, artifact, digest, fs};
use isotrip_format::{
    Algorithm, Amounts, Cancellation, Catalog, Direction, Library, Quantity, Registration,
    Registry, Storage, Store, TimeDisplay, unpack,
};
use isotrip_tree::image::Binding;
use isotrip_value::layout::{Epoch, FieldInfo, InstanceId, Kind, Value};
use std::{collections::BTreeMap, sync::Arc};

fn asset(book: &Book<'_>, path: &str) -> Result<Vec<u8>> {
    let (key, _) = book
        .files
        .get(path)
        .ok_or_else(|| format!("select source {path}"))?;
    let bytes = fs::read(book.out.join("objects").join(key))?;
    if bytes.len() > book.limit || digest(&bytes) != *key {
        return Err(format!("damaged input {path}").into());
    }
    Ok(bytes)
}

struct Declarations {
    store: Store,
    names: BTreeMap<Pin, String>,
    registry: Registry,
    limits: Amounts,
    stop: Cancellation,
}

pub(super) fn generate(book: &mut Book<'_>, rows: &[Vec<&str>]) -> Result<()> {
    let mut limits = Amounts::ZERO;
    for q in Quantity::ALL {
        limits.set(q, book.limit);
    }
    let mut declarations = Declarations {
        store: Store::new(),
        names: BTreeMap::new(),
        limits,
        stop: Cancellation::default(),
        registry: isotrip_tree::registry()
            .join(isotrip_columnar::registry())?
            .join(Registry::new([Algorithm::FieldTerms]))?,
    };
    for row in rows {
        if let [kind @ ("definition" | "mapping"), key, path, data] = row.as_slice() {
            let raw = asset(book, path)?;
            let pin: Pin = unpack(&raw, book.limit)?;
            if super::canonical(&pin)? != raw
                || declarations
                    .store
                    .insert(pin.clone(), asset(book, data)?)
                    .is_some()
            {
                return Err(format!("invalid or duplicate pin {path}").into());
            }
            let page = if *kind == "definition" {
                let page = declarations.reference(key, &pin, data)?;
                declarations.names.insert(pin, (*key).into());
                page
            } else {
                declarations.mapping(key, &pin, data)?
            };
            book.pages.push(page);
        }
    }
    for row in rows {
        if let ["walk", key, name, path] = row.as_slice() {
            let bytes = asset(book, path)?;
            let pin = declarations
                .names
                .iter()
                .find_map(|(p, k)| (k == name).then_some(p.clone()))
                .ok_or("unknown layout")?;
            let binding = declarations.binding(&pin)?;
            book.pages
                .push(walk(&binding, key, name, path, &bytes, book.limit)?);
        }
    }
    Ok(())
}

impl Declarations {
    fn binding(&mut self, pin: &Pin) -> Result<Binding> {
        let catalog = Catalog {
            language: 1,
            imports: vec![],
            carriers: vec![Registration {
                time: TimeDisplay::Rfc3339,
                name: "selected".into(),
                alternate: None,
                media: "application/octet-stream".into(),
                token: "selected-v1".into(),
                pin: pin.clone(),
            }],
        };
        let (root, bytes) = artifact("urn:isotrip:publication:catalog", "1", &catalog)?;
        self.store.insert(root.clone(), bytes);
        let library = Library::open(&root, &self.store, &mut self.limits.clone(), &self.stop)?;
        self.store.remove(&root);
        let (alias, spec) = library.carriers().next().ok_or("missing selected layout")?;
        Ok(Binding::compile(
            &self.registry,
            alias.clone(),
            Arc::clone(spec),
            self.limits,
        )?)
    }

    fn reference(&mut self, key: &str, pin: &Pin, path: &str) -> Result<Page> {
        let (plan, _) =
            self.registry
                .open(pin, &self.store, Direction::Read, self.limits, &self.stop)?;
        let spec = plan.definition();
        let mut page = Page::new(key, "Map", &spec.id);
        let body = format!(
            "{} · revision {} · {}\nRead {:?}\nWrite {:?}\nExclusions {:?}\nSHA-256 {}",
            spec.edition,
            spec.revision,
            spec.model,
            spec.storage.read(),
            spec.storage.write(),
            spec.storage.exclusions(),
            super::encode(&pin.digest)
        );
        let intro = page.push("definition", "definition", &spec.id, &body);
        intro.link("source", &format!("assets#{path}"));
        for (index, column) in spec.columns.iter().enumerate() {
            let node = page.push(
                &format!("column-{index}"),
                "column",
                &column.name,
                &format!("{:?} · nullable {}", column.kind, column.nullable),
            );
            node.link("within", &format!("{key}#definition"));
        }
        if let Storage::Image(decl) = &spec.storage {
            self.binding(pin)?;
            let positions: BTreeMap<_, _> = decl
                .layout
                .physical
                .placements
                .iter()
                .map(|p| (p.field, p))
                .collect();
            for field in &decl.layout.schema.fields {
                let location = positions.get(&field.id).ok_or("missing field placement")?;
                let order = if location.big_endian { "big" } else { "little" };
                let node = page.push(
                    &format!("field-{}", field.id),
                    "field",
                    &field.name,
                    &format!(
                        "{:?} · count {} · offset {} bits · stride {} · {order} endian",
                        field.kind,
                        field.count.unwrap_or(1),
                        location.bit_offset,
                        location.stride_bits
                    ),
                );
                node.link("within", &format!("{key}#definition"));
            }
        }
        Ok(page)
    }

    fn mapping(&self, key: &str, pin: &Pin, path: &str) -> Result<Page> {
        let plan = self
            .registry
            .resolve(pin, &self.store, self.limits, &self.stop)?;
        let (map, _, _) = plan.mapping();
        let mut page = Page::new(key, "Map", &map.id);
        let intro = page.push(
            "mapping",
            "mapping",
            &map.id,
            &format!(
                "Revision {} · loss {:?} · inverse {:?} · SHA-256 {}",
                map.revision,
                map.loss,
                map.inverse,
                super::encode(&pin.digest)
            ),
        );
        intro.link("source", &format!("assets#{path}"));
        for (rel, p) in [("input", &map.source), ("output", &map.target)] {
            intro.link(
                rel,
                &format!(
                    "{}#definition",
                    self.names
                        .get(p)
                        .ok_or("mapping requires both definitions")?
                ),
            );
        }
        for (index, field) in map.fields.iter().enumerate() {
            page.push(
                &format!("column-{index}"),
                "correspondence",
                &field.source,
                &field.target,
            )
            .link("within", &format!("{key}#mapping"));
        }
        if let Some(selection) = plan.forecast() {
            page.push(
                "forecast",
                "forecast",
                "Column projection",
                &format!(
                    "Selected {:?} · omitted {:?}",
                    selection.selected, selection.omitted
                ),
            )
            .link("within", &format!("{key}#mapping"));
        }
        Ok(page)
    }
}

fn describe(info: &FieldInfo<'_>, value: Option<Value<'_>>) -> String {
    match (info.kind, value) {
        (_, None) => "Absent".into(),
        (_, Some(Value::Enum(code))) => info
            .entries
            .iter()
            .find(|e| e.code == code)
            .map_or_else(|| code.to_string(), |e| format!("{code} · {}", e.name)),
        (Kind::Scaled { exponent, .. }, Some(Value::Scaled(n))) => {
            let mut digits = n.unsigned_abs().to_string();
            if exponent < 0 {
                let places = usize::from(exponent.unsigned_abs());
                digits = format!("{digits:0>width$}", width = places + 1);
                digits.insert(digits.len() - places, '.');
            } else {
                digits.push_str(&"0".repeat(usize::from(exponent.unsigned_abs())));
            }
            format!(
                "{}{} {} ({n} × 10^{exponent})",
                if n < 0 { "-" } else { "" },
                digits,
                info.unit.unwrap_or("")
            )
        }
        (_, Some(v)) => format!("{v:?}"),
    }
}

fn walk(
    binding: &Binding,
    key: &str,
    name: &str,
    path: &str,
    bytes: &[u8],
    limit: usize,
) -> Result<Page> {
    let stop = Cancellation::default();
    let epoch = Epoch {
        instance: InstanceId([0; 16]),
        sequence: 0,
    };
    let image = binding.draft(bytes, epoch, &stop)?;
    let result = match binding.present(&image, &stop) {
        Ok(()) => "Accepted",
        Err(isotrip_tree::Error::Excluded(_, isotrip_format::Feature::OptionalValue)) => {
            "E_EXCLUDED · absent elements are forbidden"
        }
        Err(e) => return Err(e.into()),
    };
    let title = format!("{path} · {name}");
    let mut page = Page::new(key, "Walkthrough", &title);
    let intro = page.push("example", "example", &title, result);
    intro.anchor(path, 0..bytes.len());
    intro.link("source", &format!("assets#{path}"));
    intro.link("definition", &format!("{name}#definition"));
    let mut remaining = limit;
    let mut earliest = None;
    for field in &binding.declaration()?.layout.schema.fields {
        let handle = binding.field(&field.name)?;
        let info = image.layout().describe(handle)?;
        for index in 0..info.count {
            let span = image.layout().span(handle, index)?;
            let range = span.byte_range();
            let decoded = image.read(handle, index)?;
            let mask = span.mask(range.start);
            let value = describe(&info, decoded);
            let refused = decoded.is_none() && result != "Accepted";
            let mut body = format!(
                "{value} · bits [{}, {}) · first byte mask 0x{mask:02x} · {:?} · {} endian",
                span.bit_offset,
                span.bit_offset + span.bits,
                info.kind,
                if info.big_endian { "big" } else { "little" }
            );
            if refused {
                body.push_str(" · E_EXCLUDED");
            }
            remaining = remaining
                .checked_sub(body.len() + info.name.len())
                .ok_or("walk exceeds part limit")?;
            let label = if info.array {
                format!("{}[{index}]", info.name)
            } else {
                info.name.into()
            };
            let node = page.push(
                &format!("field-{}-{index}", info.id),
                "field",
                &label,
                &body,
            );
            node.anchor(
                path,
                usize::try_from(range.start)?..usize::try_from(range.end)?,
            );
            node.link(
                &format!("bits-{}-{}", span.bit_offset, span.bits),
                &format!("{name}#field-{}", info.id),
            );
            if refused && earliest.is_none() {
                earliest = Some(node.id.clone());
            }
            if let Some(presence) = info.presence {
                node.link("presence", &format!("{key}#field-{presence}-{index}"));
            }
        }
    }
    if let Some(id) = earliest {
        page.nodes[0].link("first-refusal", &id);
    }
    Ok(page)
}
