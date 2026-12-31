// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Deterministic composition and per-declaration specialization checks.

use super::{
    Amounts, BTreeMap, Binding, Cancellation, Code, Digest, Field, Kind, Meter, Phase, Pin,
    Profile, Quantity, Result, Store,
    grammar::{self, text, tuple},
    resolve::{self, Closure},
    rule, value,
};

impl Profile {
    /// Compile a selected root against an authorized offline store and registered
    /// logical directions. Pin additional vocabulary meaning explicitly or use
    /// opaque IRIs. Physical codecs must separately check their file variants.
    ///
    /// The `Depth` entry of `limits` bounds the JSON nesting of each
    /// declaration and may exceed 64. A type expression nests at most 64
    /// levels, the root included, whatever that entry holds; a deeper one
    /// is refused with `Code::Limit` and `Quantity::Depth`.
    ///
    /// # Errors
    /// Refuses malformed or unauthorized closures, contradictions, unsupported
    /// contracts, unavailable bindings, exhausted limits and cancellation.
    pub fn compile(
        root: &Pin,
        store: &Store,
        bindings: &[Binding],
        vocabulary: Option<Digest>,
        limits: Amounts,
        stop: &Cancellation,
    ) -> Result<Self> {
        let mut m = Meter::new(root, Phase::Resolution, limits, stop)?;
        let mut closure = resolve::resolve(root, store, &mut m)?;
        closure.merge(&mut m)?;
        let base = text(closure.one("base", &mut m)?, &m)?.to_owned();
        let mut fields = grammar::fields(closure.one("fields", &mut m)?, &mut m)?;
        vocabulary_check(&closure, &fields, &base, &mut m)?;
        let key = text(closure.one("key", &mut m)?, &m)?;
        let key = fields
            .iter()
            .position(|f| f.name == key && !f.nullable && f.kind == Kind::Text)
            .ok_or_else(|| m.schema("expected mandatory text key"))?;
        specialize(&closure, &mut fields, &mut m)?;
        let (facts, checks, rule) = rule::compile(&closure, &fields, key, &mut m)?;
        m.phase = Phase::Capability;
        let token = text(closure.one("codec", &mut m)?, &m)?;
        let codec = bindings
            .iter()
            .find(|b| b.codec.token == token)
            .ok_or_else(|| m.error(Code::Capability, "unavailable storage binding"))?
            .codec
            .clone();
        let mut directions = Vec::new();
        for binding in bindings {
            m.add(Quantity::Work, 1)?;
            if binding.codec == codec && !directions.contains(&binding.direction) {
                directions.push(binding.direction);
            }
        }
        if directions.is_empty() {
            return Err(m.error(Code::Capability, "no direction for this codec"));
        }
        m.poll()?;
        m.reserve(fields.len(), size_of::<isotrip_format::Column>())?;
        let mut columns = Vec::with_capacity(fields.len());
        for field in &fields {
            m.reserve(1, field.name.len())?;
            columns.push(isotrip_format::Column {
                name: field.name.clone(),
                nullable: field.nullable,
                kind: match field.kind {
                    Kind::Enum(_) => Kind::Text,
                    _ => field.kind.clone(),
                },
            });
        }
        Ok(Self {
            columns,
            closure: closure.nodes.into(),
            contributions: closure.entries.into(),
            vocabulary,
            limits,
            charges: m.used,
            codec,
            directions,
            base,
            fields: fields.into(),
            key,
            facts,
            checks,
            rule,
        })
    }
}

fn vocabulary_check(
    closure: &Closure,
    fields: &[Field],
    base: &str,
    m: &mut Meter<'_>,
) -> Result<()> {
    let check = |iri: &str, m: &Meter<'_>| {
        if iri.starts_with("https://isotrip.dev/profile/1/")
            || iri.strip_prefix(base).is_some_and(|tail| {
                matches!(tail, "data" | "assessment")
                    || tail.starts_with("row/")
                    || tail.starts_with("assessment/")
            })
        {
            Err(m.schema("reserved vocabulary"))
        } else {
            Ok(())
        }
    };
    for node in &closure.nodes {
        m.locate(&node.pin, "/id");
        check(&node.pin.id, m)?;
    }
    closure.one("base", m)?;
    check(base, m)?;
    closure.one("fields", m)?;
    for (i, field) in fields.iter().enumerate() {
        m.at.pointer = Some(format!("/fields/{i}/2"));
        check(&field.predicate, m)?;
    }
    let mut previous = None;
    for entry in closure.entries("definitions") {
        closure.locate(entry, m);
        let [iri, _] = tuple(&entry.value, m)?;
        let id = text(iri, m)?;
        check(id, m)?;
        if previous.replace(id) == Some(id) {
            return Err(m.error(Code::Conflict, "unequal definitions"));
        }
    }
    for entry in closure.entries("facts") {
        closure.locate(entry, m);
        let [_, p, o] = tuple(&entry.value, m)?;
        check(text(p, m)?, m)?;
        check(text(o, m)?, m)?;
    }
    if let Some(entry) = closure.entries("rule").next() {
        closure.locate(entry, m);
        let [_, iri, _, _, _, _, _, _, _, _, _] = tuple(&entry.value, m)?;
        check(text(iri, m)?, m)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Interval(i32, i32);

impl Interval {
    fn narrow(&mut self, restriction: Self, m: &Meter<'_>) -> Result<()> {
        self.0 = self.0.max(restriction.0);
        self.1 = self.1.min(restriction.1);
        if self.0 > self.1 {
            return Err(m.error(Code::Conflict, "empty interval"));
        }
        Ok(())
    }
}

type Intervals = BTreeMap<usize, Interval>;

fn specialize(closure: &Closure, fields: &mut [Field], m: &mut Meter<'_>) -> Result<()> {
    let mut restrictions: Vec<Intervals> = Vec::new();
    for (i, node) in closure.nodes.iter().enumerate() {
        m.poll()?;
        m.locate(&node.pin, "/imports");
        let mut merged = Intervals::new();
        for &index in &node.imports {
            for (&field, &parent) in &restrictions[index] {
                m.add(Quantity::Work, 1)?;
                if !merged.contains_key(&field) {
                    m.reserve(1, size_of::<(usize, Interval)>())?;
                }
                merged.entry(field).or_insert(parent).narrow(parent, m)?;
            }
        }
        let mut local = Intervals::new();
        for entry in closure.entries("bounds") {
            m.add(Quantity::Work, entry.origins.len())?;
            let Some(origin) = entry.origins.iter().find(|o| o.declaration == i) else {
                continue;
            };
            m.locate(&node.pin, &origin.pointer);
            let [name, low, high] = tuple(&entry.value, m)?;
            let name = text(name, m)?;
            let index = field_index(fields, name, m)?;
            let Kind::Scaled {
                low: lower,
                high: upper,
                ..
            } = fields[index].kind
            else {
                return Err(m.schema("bound needs scaled field"));
            };
            let Interval(a, b) = merged
                .get(&index)
                .copied()
                .unwrap_or(Interval(lower, upper));
            let constraint = Interval(
                value::coefficient(text(low, m)?, m, Code::Schema)?,
                value::coefficient(text(high, m)?, m, Code::Schema)?,
            );
            if constraint.0 < a || constraint.1 > b {
                return Err(m.error(Code::Conflict, "bound outside inherited interval"));
            }
            local
                .entry(index)
                .or_insert(constraint)
                .narrow(constraint, m)?;
        }
        merged.extend(local);
        restrictions.push(merged);
    }
    if let Some(root) = restrictions.pop() {
        for (index, Interval(a, b)) in root {
            if let Kind::Scaled { low, high, .. } = &mut fields[index].kind {
                *low = a;
                *high = b;
            }
        }
    }
    Ok(())
}

pub(super) fn field_index(fields: &[Field], name: &str, m: &mut Meter<'_>) -> Result<usize> {
    m.add(Quantity::Work, fields.len())?;
    fields
        .iter()
        .position(|f| f.name == name)
        .ok_or_else(|| m.schema("unknown field"))
}
