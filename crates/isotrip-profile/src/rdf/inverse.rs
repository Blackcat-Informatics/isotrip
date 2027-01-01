// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Recover only from data graph cells. Verify all evidence by regeneration.

use super::{
    ALTERNATIVE, Cell, Code, Domain, INDEX, ITEM, Kind, LENGTH, Meter, NULL, Profile, Quantity,
    RdfDataset, Result, Row, TermId, VALUE, Value, XSD_DATE_TIME, XSD_DECIMAL, XSD_INTEGER,
    XSD_STRING, datatype, payload, segment, value,
};
use crate::{Error, Table, grammar::valid_name, limits::digit_count};
use purrdf_core::{QuadIds, TermRef};
use std::{
    collections::{BTreeMap, HashMap},
    fmt::NumBuffer,
};

/// Charge for one indexed statement.
const ENTRY: usize = size_of::<((&str, &str), TermId)>();

fn invalid(m: &Meter<'_>) -> Error {
    m.error(Code::Evidence, "invalid RDF evidence")
}

fn iri<'a>(data: &'a RdfDataset, id: TermId, m: &Meter<'_>) -> Result<&'a str> {
    match data.resolve(id) {
        TermRef::Iri(s) => Ok(s),
        _ => Err(invalid(m)),
    }
}

fn literal<'a>(data: &'a RdfDataset, id: TermId, dt: &str, m: &Meter<'_>) -> Result<&'a str> {
    match data.resolve(id) {
        TermRef::Literal {
            lexical,
            datatype,
            language: None,
            direction: None,
        } if iri(data, datatype, m)? == dt => Ok(lexical),
        _ => Err(invalid(m)),
    }
}

fn integer(data: &RdfDataset, id: TermId, m: &mut Meter<'_>) -> Result<usize> {
    let text = literal(data, id, XSD_INTEGER, m)?;
    m.add(Quantity::Text, text.len())?;
    m.digits(text)?;
    text.parse::<usize>()
        .ok()
        .filter(|_| value::canonical(text))
        .ok_or_else(|| invalid(m))
}

fn decimal(raw: &str, scale: u8, text: &mut String, m: &mut Meter<'_>) -> Result<i32> {
    m.digits(raw)?;
    let (whole, frac) = raw.split_once('.').ok_or_else(|| invalid(m))?;
    if frac.len() != usize::from(scale.max(1)) {
        return Err(invalid(m));
    }
    // Fold the digits in place: a copy would hold as much as the evidence supplies.
    let (sign, whole) = whole.strip_prefix('-').map_or((1, whole), |s| (-1, s));
    let frac = if scale > 0 { frac } else { "" };
    let n = whole
        .bytes()
        .chain(frac.bytes())
        .try_fold(0_i32, |n, b| {
            let digit = char::from(b).to_digit(10)?.cast_signed();
            n.checked_mul(10)?.checked_add(sign * digit)
        })
        .ok_or_else(|| invalid(m))?;
    text.clear();
    value::push_decimal(text, n, scale);
    if raw != text {
        return Err(invalid(m));
    }
    Ok(n)
}

struct Index<'a> {
    data: &'a RdfDataset,
    /// Objects by subject and predicate.
    fields: HashMap<(TermId, TermId), TermId>,
    rows: BTreeMap<usize, TermId>,
    null: Option<TermId>,
    length: Option<TermId>,
    value: Option<TermId>,
}

impl<'a> Index<'a> {
    fn build(profile: &Profile, data: &'a RdfDataset, m: &mut Meter<'_>) -> Result<Self> {
        let mut fields = HashMap::new();
        let mut rows = BTreeMap::new();
        m.reserve(2, profile.base.len())?;
        m.reserve(1, "data".len() + "row/".len())?;
        let graph = data.term_id_by_iri(&format!("{}data", profile.base));
        let [index, item, null, length, value] =
            [INDEX, ITEM, NULL, LENGTH, VALUE].map(|name| data.term_id_by_iri(name));
        let row = format!("{}row/", profile.base);
        m.add(Quantity::Work, data.rdf_row_count())?;
        for quad in data
            .quads()
            .chain(data.reifier_quads())
            .chain(data.annotation_quads())
        {
            m.poll()?;
            let g = quad.g.ok_or_else(|| invalid(m))?;
            iri(data, g, m)?;
            let s = iri(data, quad.s, m)?;
            iri(data, quad.p, m)?;
            if !matches!(
                data.resolve(quad.o),
                TermRef::Iri(_) | TermRef::Literal { .. }
            ) {
                return Err(invalid(m));
            }
            if Some(g) != graph || Some(quad.p) == item {
                continue;
            }
            m.reserve(1, ENTRY)?;
            if fields
                .insert((quad.s, quad.p), quad.o)
                .is_some_and(|old| old != quad.o)
            {
                return Err(invalid(m));
            }
            if Some(quad.p) == index && s.strip_prefix(&row).is_some_and(valid_name) {
                let ordinal = integer(data, quad.o, m)?;
                if rows.len() >= m.limits[Quantity::Rows] && !rows.contains_key(&ordinal) {
                    return Err(m.limit(Quantity::Rows));
                }
                m.reserve(1, size_of::<(usize, &str)>())?;
                if rows
                    .insert(ordinal, quad.s)
                    .is_some_and(|old| old != quad.s)
                {
                    return Err(invalid(m));
                }
            }
        }
        Ok(Self {
            data,
            fields,
            rows,
            null,
            length,
            value,
        })
    }

    /// A term absent from the dataset has no statements.
    fn get(&self, s: Option<TermId>, p: Option<TermId>, m: &Meter<'_>) -> Result<TermId> {
        s.zip(p)
            .and_then(|key| self.fields.get(&key).copied())
            .ok_or_else(|| invalid(m))
    }

    fn list(
        &self,
        list: TermId,
        path: &str,
        remaining: &mut usize,
        text: &mut String,
        m: &mut Meter<'_>,
    ) -> Result<Cell> {
        let length = integer(self.data, self.get(Some(list), self.length, m)?, m)?;
        *remaining = remaining
            .checked_sub(length)
            .ok_or_else(|| m.limit(Quantity::Cells))?;
        m.reserve(length, size_of::<Option<String>>())?;
        if length > 0 {
            m.reserve(1, path.len())?;
            m.reserve(1, 1 + digit_count(length as u64 - 1))?;
        }
        // Every item needs its own statement.
        let mut items = Vec::with_capacity(length.min(self.fields.len()));
        text.clear();
        text.push_str(path);
        text.push('/');
        let prefix = text.len();
        for i in 0..length {
            m.poll()?;
            text.truncate(prefix);
            text.push_str(i.format_into(&mut NumBuffer::new()));
            let value = self.get(self.data.term_id_by_iri(text), self.value, m)?;
            if Some(value) == self.null {
                items.push(None);
            } else {
                let s = literal(self.data, value, XSD_STRING, m)?;
                m.add(Quantity::Text, s.len())?;
                m.reserve(1, s.len())?;
                items.push(Some(s.to_owned()));
            }
        }
        Ok(Cell::List(items))
    }

    /// Read the value that the object `id` states. The type fixes the shape,
    /// so the walk is no deeper than the type. The comparison with the
    /// regenerated dataset checks each statement that this does not read.
    fn tree(
        &self,
        id: TermId,
        domain: &Domain,
        node: &str,
        remaining: &mut usize,
        m: &mut Meter<'_>,
    ) -> Result<Value> {
        m.poll()?;
        if Some(id) == self.null {
            return Ok(Value::Null);
        }
        let domain = payload(domain);
        if segment(domain).is_none() {
            let text = literal(self.data, id, datatype(domain), m)?;
            m.add(Quantity::Text, text.len())?;
            m.reserve(1, text.len())?;
            return value::run(m, Code::Evidence, |engine| {
                engine.read_spelling(domain, text)
            });
        }
        if iri(self.data, id, m)? != node {
            return Err(invalid(m));
        }
        match domain {
            Domain::Sequence(item) => {
                let length = integer(self.data, self.get(Some(id), self.length, m)?, m)?;
                if length > *remaining {
                    return Err(m.limit(Quantity::Cells));
                }
                // Every item needs its own statement, so no more storage is used.
                let capacity = length.min(self.fields.len());
                m.reserve(capacity, size_of::<Value>())?;
                let mut items = Vec::with_capacity(capacity);
                for i in 0..length {
                    let value = self
                        .item(node, i, item, remaining, m)?
                        .ok_or_else(|| invalid(m))?;
                    items.push(value);
                }
                Ok(Value::Sequence(items))
            }
            Domain::Record(fields) => {
                // An absent member holds a slot too.
                m.reserve(fields.len(), size_of::<Option<Value>>())?;
                let mut slots = Vec::with_capacity(fields.len());
                for (i, field) in fields.iter().enumerate() {
                    let slot = self.item(node, i, &field.domain, remaining, m)?;
                    if slot.is_none() && field.required {
                        return Err(invalid(m));
                    }
                    slots.push(slot);
                }
                Ok(Value::Record(slots))
            }
            Domain::Choice(cases) => {
                let name = self.data.term_id_by_iri(ALTERNATIVE);
                let label = literal(self.data, self.get(Some(id), name, m)?, XSD_STRING, m)?;
                m.add(Quantity::Text, label.len())?;
                m.add(Quantity::Work, cases.len())?;
                let (label, case) = cases
                    .iter()
                    .find(|(name, _)| name == label)
                    .ok_or_else(|| invalid(m))?;
                m.reserve(1, size_of::<Value>() + label.len())?;
                let value = self.get(Some(id), self.value, m)?;
                let value = self.below(value, node, case, remaining, m)?;
                Ok(Value::Choice(label.clone(), Box::new(value)))
            }
            _ => Err(invalid(m)),
        }
    }

    /// The value of item `i` below a node, or `None` where there is no such item.
    fn item(
        &self,
        node: &str,
        i: usize,
        domain: &Domain,
        remaining: &mut usize,
        m: &mut Meter<'_>,
    ) -> Result<Option<Value>> {
        m.reserve(1, node.len() + 1 + digit_count(i as u64))?;
        let item = format!("{node}/{i}");
        let value = self.data.term_id_by_iri(&item).zip(self.value);
        match value.and_then(|key| self.fields.get(&key).copied()) {
            Some(value) => self.below(value, &item, domain, remaining, m).map(Some),
            None => Ok(None),
        }
    }

    /// The value that `parent` states, which counts as one cell. The caller
    /// reserves its storage.
    fn below(
        &self,
        id: TermId,
        parent: &str,
        domain: &Domain,
        remaining: &mut usize,
        m: &mut Meter<'_>,
    ) -> Result<Value> {
        *remaining = remaining
            .checked_sub(1)
            .ok_or_else(|| m.limit(Quantity::Cells))?;
        m.reserve(1, parent.len() + "/value".len())?;
        self.tree(id, domain, &format!("{parent}/value"), remaining, m)
    }

    fn cell(
        &self,
        subject: TermId,
        value: TermId,
        field: &crate::Field,
        remaining: &mut usize,
        text: &mut String,
        m: &mut Meter<'_>,
    ) -> Result<Cell> {
        if Some(value) == self.null {
            return Ok(Cell::Null);
        }
        match &field.kind {
            Kind::Text | Kind::Enum(_) => {
                let s = literal(self.data, value, XSD_STRING, m)?;
                m.add(Quantity::Text, s.len())?;
                m.reserve(1, s.len())?;
                Ok(Cell::Text(s.into()))
            }
            Kind::Utc | Kind::Instant => {
                let s = literal(self.data, value, XSD_DATE_TIME, m)?;
                m.add(Quantity::Text, s.len())?;
                Ok(Cell::Utc(
                    value::unix_millis(&field.kind, s).ok_or_else(|| invalid(m))?,
                ))
            }
            Kind::Scaled { scale, .. } => {
                let s = literal(self.data, value, XSD_DECIMAL, m)?;
                m.add(Quantity::Text, s.len())?;
                Ok(Cell::Scaled(decimal(s, *scale, text, m)?))
            }
            Kind::Tree(expression) => {
                let domain = expression.domain();
                let row = iri(self.data, subject, m)?;
                let part = segment(domain).unwrap_or_default();
                m.reserve(1, row.len() + part.len() + field.name.len())?;
                let node = format!("{row}{part}{}", field.name);
                let value = self.tree(value, domain, &node, remaining, m)?;
                let tree = value::run(m, Code::Evidence, |engine| {
                    engine.write_text(domain, &value)
                })?;
                m.reserve(1, tree.len())?;
                Ok(Cell::Text(tree))
            }
            Kind::List => {
                let path = iri(self.data, value, m)?;
                if path
                    .strip_prefix(iri(self.data, subject, m)?)
                    .and_then(|s| s.strip_prefix("/list/"))
                    != Some(field.name.as_str())
                {
                    return Err(invalid(m));
                }
                self.list(value, path, remaining, text, m)
            }
        }
    }
}

pub(crate) fn recover(profile: &Profile, data: &RdfDataset, m: &mut Meter<'_>) -> Result<Table> {
    let index = Index::build(profile, data, m)?;
    let predicates: Vec<_> = profile
        .fields
        .iter()
        .map(|field| data.term_id_by_iri(&field.predicate))
        .collect();
    let mut text = String::new();
    let mut remaining = m.limits[Quantity::Cells];
    m.reserve(index.rows.len(), size_of::<Row>())?;
    let mut rows = Vec::with_capacity(index.rows.len());
    for (&r, &subject) in &index.rows {
        m.poll()?;
        m.at.row = Some(r);
        if r != rows.len() {
            return Err(invalid(m));
        }
        remaining = remaining
            .checked_sub(profile.fields.len())
            .ok_or_else(|| m.limit(Quantity::Cells))?;
        m.reserve(profile.fields.len(), size_of::<Cell>())?;
        let mut row = Vec::with_capacity(profile.fields.len());
        for (j, (field, &predicate)) in profile.fields.iter().zip(&predicates).enumerate() {
            m.at.field = Some(j);
            let value = index.get(Some(subject), predicate, m)?;
            row.push(index.cell(subject, value, field, &mut remaining, &mut text, m)?);
        }
        rows.push(row);
    }
    m.at = crate::Location::default();
    Ok(rows)
}

// A language 1 projection has no blank nodes or nested terms. Translate
// ground terms into a single native dictionary before comparing set members.
fn local(
    data: &RdfDataset,
    expected: &RdfDataset,
    id: TermId,
    m: &mut Meter<'_>,
) -> Result<TermId> {
    m.add(Quantity::Work, 1)?;
    let local = match data.resolve(id) {
        TermRef::Iri(s) => expected.term_id_by_iri(s),
        TermRef::Literal {
            lexical,
            datatype,
            language: None,
            direction: None,
        } => expected.term_id_by_literal(lexical, iri(data, datatype, m)?, None, None),
        _ => None,
    };
    local.ok_or_else(|| invalid(m))
}

/// Pack four 32-bit term indices in the order of a frozen dataset's quads.
fn pack(terms: [TermId; 4]) -> u128 {
    terms
        .iter()
        .fold(0, |key, term| (key << 32) | term.index() as u128)
}

/// Collect the distinct statements as sorted keys.
fn statements(
    data: &RdfDataset,
    m: &mut Meter<'_>,
    mut key: impl FnMut(QuadIds, &mut Meter<'_>) -> Result<u128>,
) -> Result<Vec<u128>> {
    let n = data.rdf_row_count();
    m.reserve(n, size_of::<QuadIds>())?;
    m.add(Quantity::Work, n)?;
    let mut rows = Vec::new();
    rows.try_reserve_exact(n)
        .map_err(|e| m.limit(Quantity::Scratch).caused(e))?;
    for q in data
        .quads()
        .chain(data.reifier_quads())
        .chain(data.annotation_quads())
    {
        m.poll()?;
        rows.push(key(q, m)?);
    }
    rows.sort_unstable();
    rows.dedup();
    Ok(rows)
}

pub(crate) fn verify(data: &RdfDataset, expected: &RdfDataset, m: &mut Meter<'_>) -> Result<()> {
    let mut count = 0;
    for name in data.named_graphs() {
        m.poll()?;
        let id = local(data, expected, name, m)?;
        if !expected.has_named_graph(id) {
            return Err(invalid(m));
        }
        count += 1;
    }
    let mismatch = "projection mismatch";
    if count != expected.named_graphs().count() {
        return Err(m.error(Code::Evidence, mismatch));
    }
    let actual = statements(data, m, |q, m| {
        Ok(pack([
            local(data, expected, q.s, m)?,
            local(data, expected, q.p, m)?,
            local(data, expected, q.o, m)?,
            local(data, expected, q.g.ok_or_else(|| invalid(m))?, m)?,
        ]))
    })?;
    // The expected terms are already local. They carry the same work charge.
    let regenerated = statements(expected, m, |q, m| {
        m.add(Quantity::Work, 4)?;
        Ok(pack([q.s, q.p, q.o, q.g.ok_or_else(|| invalid(m))?]))
    })?;
    if actual != regenerated {
        return Err(m.error(Code::Evidence, mismatch));
    }
    Ok(())
}
