// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Guard resolution, conjunction and the single permitted sum rule.

use super::{
    Arc, Cell, Code, Field, Json, Kind, Meter, Quantity, Result, Row,
    compile::field_index,
    grammar::{array, text, tuple},
    resolve::Closure,
    value::scale,
};
use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Guard {
    pub(super) field: usize,
    pub(super) label: String,
}

impl Guard {
    pub(super) fn matches(&self, row: &Row) -> bool {
        matches!(&row[self.field],Cell::Text(s) if *s == self.label)
    }
}

fn overlap(a: Option<&Guard>, b: Option<&Guard>) -> bool {
    a.is_none() || b.is_none() || a == b
}

#[derive(Debug)]
pub(super) struct Constant {
    pub(super) guard: Option<Guard>,
    pub(super) predicate: Arc<str>,
    pub(super) object: Arc<str>,
}

#[derive(Debug)]
pub(super) enum Check {
    Eq(Option<Guard>, usize, Cell),
    Before(usize, usize),
}

#[derive(Debug)]
pub(super) struct Sum {
    pub(super) iri: Arc<str>,
    pub(super) target: Guard,
    pub(super) source: Guard,
    pub(super) input: usize,
    pub(super) value: usize,
    pub(super) delta: usize,
    pub(super) result: usize,
    pub(super) matched: Vec<usize>,
    pub(super) source_requires: Vec<(usize, Cell)>,
    pub(super) target_requires: Vec<(usize, Cell)>,
}

struct Schema<'a> {
    fields: &'a [Field],
    guard: Option<usize>,
    key: usize,
}

impl Schema<'_> {
    fn field(&self, value: &Json, m: &mut Meter<'_>) -> Result<usize> {
        field_index(self.fields, text(value, m)?, m)
    }

    fn guard(&mut self, value: &Json, m: &mut Meter<'_>) -> Result<Option<Guard>> {
        if value.is_null() {
            return Ok(None);
        }
        let [name, label] = tuple(value, m)?;
        let field = self.field(name, m)?;
        let label = text(label, m)?;
        let f = &self.fields[field];
        let Kind::Enum(labels) = &f.kind else {
            return Err(m.schema("expected enum guard"));
        };
        m.add(Quantity::Work, labels.len())?;
        if f.nullable || !labels.iter().any(|s| s == label) {
            return Err(m.schema("invalid enum guard"));
        }
        if self.guard.replace(field).is_some_and(|i| i != field) {
            return Err(m.schema("guards on different fields"));
        }
        Ok(Some(Guard {
            field,
            label: label.into(),
        }))
    }

    fn constant(
        &mut self,
        value: &Json,
        existing: &[Constant],
        m: &mut Meter<'_>,
    ) -> Result<Constant> {
        let [guard, p, o] = tuple(value, m)?;
        let guard = self.guard(guard, m)?;
        let predicate = text(p, m)?;
        let object = text(o, m)?;
        m.add(Quantity::Work, self.fields.len())?;
        if self.fields.iter().any(|f| f.predicate == predicate) {
            return Err(m.schema("field predicate used as fact"));
        }
        m.add(Quantity::Work, existing.len())?;
        if existing.iter().any(|c| {
            &*c.predicate == predicate
                && &*c.object != object
                && overlap(c.guard.as_ref(), guard.as_ref())
        }) {
            return Err(m.error(Code::Conflict, "incompatible facts"));
        }
        Ok(Constant {
            guard,
            predicate: predicate.into(),
            object: object.into(),
        })
    }

    fn check(&mut self, value: &Json, existing: &[Check], m: &mut Meter<'_>) -> Result<Check> {
        match array(value, m)? {
            [_, left, right] => {
                let a = self.field(left, m)?;
                let b = self.field(right, m)?;
                for i in [a, b] {
                    let f = &self.fields[i];
                    if !matches!(f.kind, Kind::Utc | Kind::Instant) || f.nullable {
                        return Err(m.schema("before needs mandatory UTC operands"));
                    }
                }
                Ok(Check::Before(a, b))
            }
            [_, guard, name, cell] => {
                let guard = self.guard(guard, m)?;
                let i = self.field(name, m)?;
                let f = &self.fields[i];
                if i == self.key || (f.kind != Kind::Text && scale(&f.kind).is_none()) {
                    return Err(m.schema("invalid equality operand"));
                }
                let cell = f.cell(&mut cell.clone(), m, Code::Schema)?;
                m.add(Quantity::Work, existing.len())?;
                if existing.iter().any(|check| {
                    matches!(check,
                    Check::Eq(other,field,constant) if i == *field && *constant != cell && overlap(other.as_ref(),guard.as_ref()))
                }) {
                    return Err(m.error(Code::Conflict, "incompatible checks"));
                }
                Ok(Check::Eq(guard, i, cell))
            }
            _ => Err(m.schema("invalid check")),
        }
    }

    fn scalar(&self, name: &Json, seen: &mut BTreeSet<usize>, m: &mut Meter<'_>) -> Result<usize> {
        let i = self.field(name, m)?;
        let composite = match &self.fields[i].kind {
            Kind::List => true,
            Kind::Tree(expression) => expression.domain().composite(),
            _ => false,
        };
        if !seen.insert(i) || composite {
            return Err(m.schema("expected distinct scalar fields"));
        }
        Ok(i)
    }

    fn requirements(&self, pairs: &Json, m: &mut Meter<'_>) -> Result<Vec<(usize, Cell)>> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for item in array(pairs, m)? {
            let [name, cell] = tuple(item, m)?;
            let i = self.scalar(name, &mut seen, m)?;
            out.push((i, self.fields[i].cell(&mut cell.clone(), m, Code::Schema)?));
        }
        Ok(out)
    }

    fn sum(&mut self, rule: &Json, m: &mut Meter<'_>) -> Result<Sum> {
        let [
            _,
            iri,
            target,
            input,
            source,
            value,
            delta,
            result,
            matched,
            left,
            right,
        ] = tuple(rule, m)?;
        let iri = text(iri, m)?;
        m.at.rule = Some(iri.into());
        let target = self
            .guard(target, m)?
            .ok_or_else(|| m.schema("required target guard"))?;
        let source = self
            .guard(source, m)?
            .ok_or_else(|| m.schema("required source guard"))?;
        let input = self.field(input, m)?;
        if source == target || self.fields[input].kind != Kind::Text {
            return Err(m.schema("expected disjoint guards and text reference"));
        }
        let value = self.field(value, m)?;
        let delta = self.field(delta, m)?;
        let result = self.field(result, m)?;
        let mut factor = None;
        for i in [value, delta, result] {
            let Some(scale) = scale(&self.fields[i].kind) else {
                return Err(m.schema("expected scaled operand"));
            };
            if factor.replace(scale).is_some_and(|f| f != scale) {
                return Err(m.schema("unequal sum scales"));
            }
        }
        let mut seen = BTreeSet::new();
        let matched = array(matched, m)?
            .iter()
            .map(|v| self.scalar(v, &mut seen, m))
            .collect::<Result<_>>()?;
        Ok(Sum {
            iri: iri.into(),
            target,
            source,
            input,
            value,
            delta,
            result,
            matched,
            source_requires: self.requirements(left, m)?,
            target_requires: self.requirements(right, m)?,
        })
    }
}

// Each new edge is checked under its own contributing declaration. A later
// equality cannot become the reported origin of a chronological cycle.
fn chronology(edges: &mut [Vec<usize>], from: usize, to: usize, m: &mut Meter<'_>) -> Result<()> {
    let mut pending = vec![to];
    let mut seen = BTreeSet::new();
    while let Some(index) = pending.pop() {
        m.poll()?;
        m.add(Quantity::Work, 1)?;
        if index == from {
            return Err(m.error(Code::Conflict, "cycle in chronological checks"));
        }
        if seen.insert(index) {
            pending.extend_from_slice(&edges[index]);
        }
    }
    edges[from].push(to);
    Ok(())
}

pub(super) fn compile(
    closure: &Closure,
    fields: &[Field],
    key: usize,
    m: &mut Meter<'_>,
) -> Result<(Vec<Constant>, Vec<Check>, Option<Sum>)> {
    let mut schema = Schema {
        fields,
        guard: None,
        key,
    };
    let mut facts = Vec::new();
    for entry in closure.entries("facts") {
        m.poll()?;
        closure.locate(entry, m);
        facts.push(schema.constant(&entry.value, &facts, m)?);
    }
    let mut checks = Vec::new();
    m.reserve(fields.len(), size_of::<Vec<usize>>() + size_of::<usize>())?;
    m.reserve(m.used[Quantity::Checks], 2 * size_of::<usize>())?;
    let mut edges = vec![Vec::new(); fields.len()];
    for entry in closure.entries("checks") {
        m.poll()?;
        closure.locate(entry, m);
        let check = schema.check(&entry.value, &checks, m)?;
        if let Check::Before(from, to) = check {
            chronology(&mut edges, from, to, m)?;
        }
        checks.push(check);
    }
    let sum = closure
        .entries("rule")
        .next()
        .map(|e| {
            closure.locate(e, m);
            schema.sum(&e.value, m)
        })
        .transpose()?;
    Ok((facts, checks, sum))
}
