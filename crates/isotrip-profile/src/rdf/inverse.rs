// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Recover only from data graph cells. Verify all evidence by regeneration.

use super::{
    Cell, Code, INDEX, ITEM, Kind, LENGTH, Meter, NULL, Profile, Quantity, RdfDataset, Result, Row,
    TermId, VALUE, XSD_DATE_TIME, XSD_DECIMAL, XSD_INTEGER, XSD_STRING, value,
};
use crate::{Error, Table, grammar::valid_name};
use purrdf_core::{QuadIds, TermRef};
use std::collections::BTreeMap;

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
        .filter(|n| n.to_string() == text)
        .ok_or_else(|| invalid(m))
}

fn decimal(raw: &str, scale: u8, m: &mut Meter<'_>) -> Result<i32> {
    m.digits(raw)?;
    let (whole, frac) = raw.split_once('.').ok_or_else(|| invalid(m))?;
    if whole.len() > 9 || frac.len() != usize::from(scale.max(1)) {
        return Err(invalid(m));
    }
    let digits = if scale == 0 {
        whole.into()
    } else {
        format!("{whole}{frac}")
    };
    let n = digits.parse::<i32>().map_err(|e| invalid(m).caused(e))?;
    if raw != value::decimal(n, scale) {
        return Err(invalid(m));
    }
    Ok(n)
}

struct Index<'a> {
    data: &'a RdfDataset,
    fields: BTreeMap<(&'a str, &'a str), TermId>,
    rows: BTreeMap<usize, &'a str>,
}

impl<'a> Index<'a> {
    fn build(profile: &Profile, data: &'a RdfDataset, m: &mut Meter<'_>) -> Result<Self> {
        let mut fields = BTreeMap::new();
        let mut rows = BTreeMap::new();
        m.reserve(2, profile.base.len())?;
        m.reserve(1, "data".len() + "row/".len())?;
        let graph = format!("{}data", profile.base);
        let row = format!("{}row/", profile.base);
        m.add(Quantity::Work, data.rdf_row_count())?;
        for quad in data
            .quads()
            .chain(data.reifier_quads())
            .chain(data.annotation_quads())
        {
            m.poll()?;
            let g = iri(data, quad.g.ok_or_else(|| invalid(m))?, m)?;
            let s = iri(data, quad.s, m)?;
            let p = iri(data, quad.p, m)?;
            if !matches!(
                data.resolve(quad.o),
                TermRef::Iri(_) | TermRef::Literal { .. }
            ) {
                return Err(invalid(m));
            }
            if g != graph || p == ITEM {
                continue;
            }
            m.reserve(1, size_of::<((&str, &str), TermId)>())?;
            if fields
                .insert((s, p), quad.o)
                .is_some_and(|old| old != quad.o)
            {
                return Err(invalid(m));
            }
            if p == INDEX && s.strip_prefix(&row).is_some_and(valid_name) {
                let ordinal = integer(data, quad.o, m)?;
                if rows.len() >= m.limits[Quantity::Rows] && !rows.contains_key(&ordinal) {
                    return Err(m.limit(Quantity::Rows));
                }
                m.reserve(1, size_of::<(usize, &str)>())?;
                if rows.insert(ordinal, s).is_some_and(|old| old != s) {
                    return Err(invalid(m));
                }
            }
        }
        Ok(Self { data, fields, rows })
    }

    fn get(&self, s: &str, p: &str, m: &Meter<'_>) -> Result<TermId> {
        self.fields.get(&(s, p)).copied().ok_or_else(|| invalid(m))
    }

    fn list(&self, path: &str, remaining: &mut usize, m: &mut Meter<'_>) -> Result<Cell> {
        let length = integer(self.data, self.get(path, LENGTH, m)?, m)?;
        *remaining = remaining
            .checked_sub(length)
            .ok_or_else(|| m.limit(Quantity::Cells))?;
        m.reserve(length, size_of::<Option<String>>())?;
        if length > 0 {
            m.reserve(1, path.len())?;
            m.reserve(1, 1 + (length - 1).to_string().len())?;
        }
        let mut items = Vec::new();
        for i in 0..length {
            m.poll()?;
            let subject = format!("{path}/{i}");
            let value = self.get(&subject, VALUE, m)?;
            if self.data.resolve(value) == TermRef::Iri(NULL) {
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

    fn cell(
        &self,
        subject: &str,
        value: TermId,
        field: &crate::Field,
        remaining: &mut usize,
        m: &mut Meter<'_>,
    ) -> Result<Cell> {
        if self.data.resolve(value) == TermRef::Iri(NULL) {
            return Ok(Cell::Null);
        }
        match &field.kind {
            Kind::Text | Kind::Enum(_) => {
                let s = literal(self.data, value, XSD_STRING, m)?;
                m.add(Quantity::Text, s.len())?;
                m.reserve(1, s.len())?;
                Ok(Cell::Text(s.into()))
            }
            Kind::Utc => {
                let text = literal(self.data, value, XSD_DATE_TIME, m)?;
                m.add(Quantity::Text, text.len())?;
                Ok(Cell::Utc(value::utc(text).ok_or_else(|| invalid(m))?))
            }
            Kind::Scaled { scale, .. } => {
                let text = literal(self.data, value, XSD_DECIMAL, m)?;
                m.add(Quantity::Text, text.len())?;
                Ok(Cell::Scaled(decimal(text, *scale, m)?))
            }
            Kind::List => {
                let path = iri(self.data, value, m)?;
                if path
                    .strip_prefix(subject)
                    .and_then(|s| s.strip_prefix("/list/"))
                    != Some(field.name.as_str())
                {
                    return Err(invalid(m));
                }
                self.list(path, remaining, m)
            }
        }
    }
}

pub(crate) fn recover(profile: &Profile, data: &RdfDataset, m: &mut Meter<'_>) -> Result<Table> {
    let index = Index::build(profile, data, m)?;
    let mut rows = Vec::new();
    let mut remaining = m.limits[Quantity::Cells];
    m.reserve(index.rows.len(), size_of::<Row>())?;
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
        let mut row = Vec::new();
        for (j, field) in profile.fields.iter().enumerate() {
            m.at.field = Some(j);
            let value = index.get(subject, &field.predicate, m)?;
            row.push(index.cell(subject, value, field, &mut remaining, m)?);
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

fn statements(data: &RdfDataset, expected: &RdfDataset, m: &mut Meter<'_>) -> Result<Vec<QuadIds>> {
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
        rows.push(QuadIds {
            s: local(data, expected, q.s, m)?,
            p: local(data, expected, q.p, m)?,
            o: local(data, expected, q.o, m)?,
            g: Some(local(data, expected, q.g.ok_or_else(|| invalid(m))?, m)?),
        });
    }
    rows.sort_unstable_by_key(|q| {
        (
            q.g.map(TermId::index),
            q.s.index(),
            q.p.index(),
            q.o.index(),
        )
    });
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
    if count != expected.named_graphs().count()
        || statements(data, expected, m)? != statements(expected, expected, m)?
    {
        return Err(m.error(Code::Evidence, "projection mismatch"));
    }
    Ok(())
}
