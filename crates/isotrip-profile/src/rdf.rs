// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Generate both named graphs, including their empty declarations.

mod inverse;

use super::{
    Arc, Assessment, Cell, Code, Fact, Kind, Meter, Profile, Quantity, Result, Row, State, value,
};
use crate::{limits::Scratch, value::run_beside};
pub(super) use inverse::{recover, verify};
use isotrip_format::{Domain, Value};
use purrdf_core::{
    RdfDataset, RdfDatasetBuilder, TermId,
    datatype::{
        OWL_RATIONAL, XSD_BASE64_BINARY, XSD_BOOLEAN, XSD_DATE_TIME, XSD_DECIMAL, XSD_INTEGER,
        XSD_STRING,
    },
    ir::NativeBuildError,
};
use purrdf_iri::vocab::rdf;
use purrdf_lex::allocation::{Memory, StorageError};
use std::fmt::NumBuffer;

const INDEX: &str = "https://isotrip.dev/profile/1/index";
const LENGTH: &str = "https://isotrip.dev/profile/1/length";
const NULL: &str = "https://isotrip.dev/profile/1/null";
const ITEM: &str = "https://isotrip.dev/profile/1/item";
const VALUE: &str = "https://isotrip.dev/profile/1/value";
const RULE: &str = "https://isotrip.dev/profile/1/rule";
const NAME: &str = "https://isotrip.dev/profile/1/name";
const ALTERNATIVE: &str = "https://isotrip.dev/profile/1/alternative";
const ASSESSMENT: &str = "https://blackcatinformatics.ca/gmeow/ConclusionAssessment";
const CONCLUSION: &str = "https://blackcatinformatics.ca/gmeow/assessedConclusion";
const OVER: &str = "https://blackcatinformatics.ca/gmeow/assessedOver";
const INFO: &str = "https://blackcatinformatics.ca/gmeow/assessedInformation";
const PREMISE: &str = "https://blackcatinformatics.ca/gmeow/requiresPremise";

impl State {
    /// GMEOW logic IRI of this information state.
    #[must_use]
    pub const fn iri(self) -> &'static str {
        match self {
            Self::Supported => "https://blackcatinformatics.ca/logic/InfoSupported",
            Self::Opposed => "https://blackcatinformatics.ca/logic/InfoOpposed",
            Self::Neither => "https://blackcatinformatics.ca/logic/InfoNeither",
        }
    }
}

/// One recurring term: its position in [`Graphs::terms`] and its IRI.
type Known<'a> = (usize, &'a str);

/// Terms of the projection language, in table order. The profile's fields
/// follow [`Term::Applied`], then the object and predicate of each constant.
#[derive(Clone, Copy)]
enum Term {
    Index,
    Length,
    Null,
    Item,
    Value,
    Type,
    Assessment,
    Information,
    Rule,
    Conclusion,
    Over,
    Premise,
    Supported,
    Opposed,
    Neither,
    Name,
    Alternative,
    /// The rule under assessment. A profile declares at most one.
    Applied,
}

const FIELDS: usize = Term::Applied as usize + 1;

impl From<State> for Term {
    fn from(state: State) -> Self {
        match state {
            State::Supported => Self::Supported,
            State::Opposed => Self::Opposed,
            State::Neither => Self::Neither,
        }
    }
}

impl Term {
    const fn with(self, iri: &str) -> Known<'_> {
        (self as usize, iri)
    }
}

struct Graphs<'a, 's> {
    m: &'a mut Meter<'s>,
    data: TermId,
    assessment: TermId,
    builder: RdfDatasetBuilder,
    mem: Memory<'a, Scratch>,
    /// Recurring terms, interned where they first occur.
    terms: Vec<Option<TermId>>,
    /// Spelling of the current decimal.
    text: String,
}

/// The segment that names the node of a composite value below its row, and
/// `None` for an atom.
fn segment(domain: &Domain) -> Option<&'static str> {
    match domain {
        Domain::Sequence(_) => Some("/list/"),
        Domain::Record(_) => Some("/record/"),
        Domain::Choice(_) => Some("/choice/"),
        _ => None,
    }
}

/// The type of a value that is not null.
fn payload(domain: &Domain) -> &Domain {
    match domain {
        Domain::Nullable(inner) => inner,
        other => other,
    }
}

/// The datatype of the literal that states an atom.
const fn datatype(domain: &Domain) -> &'static str {
    match domain {
        Domain::Boolean => XSD_BOOLEAN,
        Domain::Integer | Domain::Range(..) => XSD_INTEGER,
        Domain::Scaled(..) => XSD_DECIMAL,
        Domain::Rational => OWL_RATIONAL,
        Domain::Octets => XSD_BASE64_BINARY,
        Domain::Utc | Domain::Instant => XSD_DATE_TIME,
        _ => XSD_STRING,
    }
}

fn storage<'m>(m: &'m Meter<'_>) -> impl FnOnce(StorageError) -> super::Error + 'm {
    |e| m.limit(Quantity::Scratch).caused(e)
}

fn path(parts: &[&str], mem: &mut Memory<'_, Scratch>, m: &Meter<'_>) -> Result<String> {
    let mut text = String::new();
    for part in parts {
        mem.push_str(&mut text, part).map_err(storage(m))?;
    }
    Ok(text)
}

impl Graphs<'_, '_> {
    fn iri(&mut self, iri: &str) -> Result<TermId> {
        self.builder
            .intern_iri_with_memory(iri, &mut self.mem)
            .map_err(storage(self.m))
    }

    fn known(&mut self, (slot, iri): Known<'_>) -> Result<TermId> {
        if let Some(id) = self.terms[slot] {
            return Ok(id);
        }
        let id = self.iri(iri)?;
        self.terms[slot] = Some(id);
        Ok(id)
    }

    fn literal(&mut self, s: &str, dt: &str) -> Result<TermId> {
        self.builder
            .intern_literal_parts_with_memory(s, Some(dt), None, None, &mut self.mem)
            .map_err(storage(self.m))
    }

    fn emit(&mut self, g: TermId, s: TermId, p: Known<'_>, o: TermId) -> Result<()> {
        self.m.add(Quantity::Quads, 1)?;
        let predicate = self.known(p)?;
        self.builder
            .push_quad_with_memory(s, predicate, o, Some(g), &mut self.mem)
            .map_err(storage(self.m))
    }

    fn index(&mut self, s: TermId, p: Known<'_>, n: usize) -> Result<()> {
        let o = self.literal(n.format_into(&mut NumBuffer::new()), XSD_INTEGER)?;
        self.emit(self.data, s, p, o)
    }

    fn list(&mut self, base: &str, field: &str, items: &[Option<String>]) -> Result<TermId> {
        let list = path(&[base, "/list/", field], &mut self.mem, self.m)?;
        let id = self.iri(&list)?;
        self.index(id, Term::Length.with(LENGTH), items.len())?;
        for (i, item) in items.iter().enumerate() {
            self.m.poll()?;
            let mut buffer = NumBuffer::new();
            let ordinal = i.format_into(&mut buffer);
            let item_path = path(&[&list, "/", ordinal], &mut self.mem, self.m)?;
            let node = self.iri(&item_path)?;
            self.mem
                .release_string(item_path)
                .map_err(storage(self.m))?;
            self.emit(self.data, id, Term::Item.with(ITEM), node)?;
            self.index(node, Term::Index.with(INDEX), i)?;
            let value = match item {
                Some(s) => self.literal(s, XSD_STRING)?,
                None => self.known(Term::Null.with(NULL))?,
            };
            self.emit(self.data, node, Term::Value.with(VALUE), value)?;
        }
        self.mem.release_string(list).map_err(storage(self.m))?;
        Ok(id)
    }

    /// The object that states `value`. A composite value is the node that
    /// `parts` names, and its content hangs from it.
    fn object(&mut self, domain: &Domain, value: &Value, parts: &[&str]) -> Result<TermId> {
        self.m.poll()?;
        if *value == Value::Null {
            return self.known(Term::Null.with(NULL));
        }
        let domain = payload(domain);
        if segment(domain).is_none() {
            let live = self.mem.admitted_bytes();
            let (mut text, _) = run_beside(self.m, live, Code::Type, |engine| {
                engine.write_spelling(domain, value)
            })?;
            if matches!(domain, Domain::Scaled(0, ..)) {
                // The literal has one digit more than the spelling.
                text.push_str(".0");
                self.m.digits(&text)?;
            }
            return self.literal(&text, datatype(domain));
        }
        let node = path(parts, &mut self.mem, self.m)?;
        let id = self.iri(&node)?;
        match (domain, value) {
            (Domain::Sequence(item), Value::Sequence(items)) => {
                self.index(id, Term::Length.with(LENGTH), items.len())?;
                for (i, value) in items.iter().enumerate() {
                    self.item(id, &node, i, None, item, value)?;
                }
            }
            (Domain::Record(fields), Value::Record(slots)) => {
                self.index(id, Term::Length.with(LENGTH), fields.len())?;
                for (i, (field, slot)) in fields.iter().zip(slots).enumerate() {
                    if let Some(value) = slot {
                        self.item(id, &node, i, Some(&field.name), &field.domain, value)?;
                    }
                }
            }
            (Domain::Choice(cases), Value::Choice(label, value)) => {
                self.m.add(Quantity::Work, cases.len())?;
                let (_, case) = cases
                    .iter()
                    .find(|(name, _)| name == label)
                    .ok_or_else(|| self.m.error(Code::Type, "unknown alternative"))?;
                let name = self.literal(label, XSD_STRING)?;
                self.emit(self.data, id, Term::Alternative.with(ALTERNATIVE), name)?;
                let value = self.object(case, value, &[&node, "/value"])?;
                self.emit(self.data, id, Term::Value.with(VALUE), value)?;
            }
            _ => return Err(self.m.error(Code::Type, "wrong value constructor")),
        }
        self.mem.release_string(node).map_err(storage(self.m))?;
        Ok(id)
    }

    /// One element of a sequence, or one present member of a record.
    fn item(
        &mut self,
        parent: TermId,
        path_of_parent: &str,
        i: usize,
        name: Option<&str>,
        domain: &Domain,
        value: &Value,
    ) -> Result<()> {
        let mut buffer = NumBuffer::new();
        let ordinal = i.format_into(&mut buffer);
        let item = path(&[path_of_parent, "/", ordinal], &mut self.mem, self.m)?;
        let node = self.iri(&item)?;
        self.emit(self.data, parent, Term::Item.with(ITEM), node)?;
        self.index(node, Term::Index.with(INDEX), i)?;
        if let Some(name) = name {
            let name = self.literal(name, XSD_STRING)?;
            self.emit(self.data, node, Term::Name.with(NAME), name)?;
        }
        let value = self.object(domain, value, &[&item, "/value"])?;
        self.emit(self.data, node, Term::Value.with(VALUE), value)?;
        self.mem.release_string(item).map_err(storage(self.m))
    }

    fn row(&mut self, profile: &Profile, row: &Row, r: usize) -> Result<TermId> {
        self.m.poll()?;
        self.m.at.row = Some(r);
        let Cell::Text(key) = &row[profile.key] else {
            return Err(self.m.error(Code::Type, "invalid key"));
        };
        let subject = path(&[&profile.base, "row/", key], &mut self.mem, self.m)?;
        let id = self.iri(&subject)?;
        self.index(id, Term::Index.with(INDEX), r)?;
        for (i, (field, cell)) in profile.fields.iter().zip(row).enumerate() {
            self.m.at.field = Some(i);
            let value = match (cell, &field.kind) {
                (Cell::Null, _) => self.known(Term::Null.with(NULL))?,
                (Cell::Text(text), Kind::Tree(expression)) => {
                    let domain = expression.domain();
                    // The value stays beside both graphs until its statements exist.
                    let live = self.mem.admitted_bytes();
                    let (value, held) = run_beside(self.m, live, Code::Type, |engine| {
                        engine.read_text(domain, text)
                    })?;
                    self.mem.add_bytes(held).map_err(storage(self.m))?;
                    let segment = segment(domain).unwrap_or_default();
                    let id = self.object(domain, &value, &[&subject, segment, &field.name])?;
                    drop(value);
                    self.mem.release_bytes(held).map_err(storage(self.m))?;
                    id
                }
                (Cell::Text(text), _) => self.literal(text, XSD_STRING)?,
                (Cell::Utc(ms), kind) => {
                    let s = value::timestamp(kind, *ms)
                        .ok_or_else(|| self.m.error(Code::Type, "invalid timestamp"))?;
                    self.literal(&s, XSD_DATE_TIME)?
                }
                (Cell::Scaled(n), Kind::Scaled { scale, .. }) => {
                    let mut text = std::mem::take(&mut self.text);
                    text.clear();
                    value::push_decimal(&mut text, *n, *scale);
                    let id = self.literal(&text, XSD_DECIMAL)?;
                    self.text = text;
                    id
                }
                (Cell::List(items), _) => self.list(&subject, &field.name, items)?,
                _ => return Err(self.m.error(Code::Type, "wrong cell constructor")),
            };
            self.emit(self.data, id, (FIELDS + i, &field.predicate), value)?;
        }
        self.mem.release_string(subject).map_err(storage(self.m))?;
        self.m.at.field = None;
        Ok(id)
    }

    /// Facts list each row's constants in declaration order and share their text.
    fn facts(&mut self, profile: &Profile, facts: &[Fact], subjects: &[TermId]) -> Result<()> {
        let mut constants = profile.facts.iter().enumerate().cycle();
        for fact in facts {
            self.m.poll()?;
            self.m.at.row = Some(fact.row);
            let (i, _) = constants
                .by_ref()
                .take(profile.facts.len())
                .find(|(_, c)| Arc::ptr_eq(&c.predicate, &fact.predicate))
                .ok_or_else(|| self.m.error(Code::Evidence, "undeclared fact"))?;
            let slot = FIELDS + profile.fields.len() + 2 * i;
            let object = self.known((slot, &fact.object))?;
            self.emit(
                self.data,
                subjects[fact.row],
                (slot + 1, &fact.predicate),
                object,
            )?;
        }
        Ok(())
    }

    fn assess(&mut self, assessment: &Assessment, path: &str, subjects: &[TermId]) -> Result<()> {
        self.m.poll()?;
        self.m.at.row = Some(assessment.target);
        if self.m.at.rule.as_deref() != Some(&*assessment.rule) {
            self.m.at.rule = Some(assessment.rule.to_string());
        }
        let id = self.iri(path)?;
        let target = subjects[assessment.target];
        for (p, v) in [
            (
                Term::Type.with(rdf::TYPE),
                Term::Assessment.with(ASSESSMENT),
            ),
            (
                Term::Information.with(INFO),
                Term::from(assessment.state).with(assessment.state.iri()),
            ),
            (Term::Rule.with(RULE), Term::Applied.with(&assessment.rule)),
        ] {
            let o = self.known(v)?;
            self.emit(self.assessment, id, p, o)?;
        }
        self.emit(
            self.assessment,
            id,
            Term::Conclusion.with(CONCLUSION),
            target,
        )?;
        self.emit(self.assessment, id, Term::Over.with(OVER), self.data)?;
        if let Some(i) = assessment.premise {
            self.emit(
                self.assessment,
                target,
                Term::Premise.with(PREMISE),
                subjects[i],
            )?;
        }
        Ok(())
    }
}

pub(super) fn project(
    profile: &Profile,
    rows: &[Row],
    facts: &[Fact],
    assessments: &[Assessment],
    m: &mut Meter<'_>,
) -> Result<Arc<RdfDataset>> {
    m.reserve(rows.len(), size_of::<TermId>())?;
    let mut ceiling = m.scratch();
    let mut mem = Memory::resume(&mut ceiling, m.used[Quantity::Scratch]);
    let mut builder = RdfDatasetBuilder::new();
    let mut graph = |name: &str| -> Result<TermId> {
        let iri = path(&[&profile.base, name], &mut mem, m)?;
        let id = builder
            .intern_iri_with_memory(&iri, &mut mem)
            .map_err(storage(m))?;
        mem.release_string(iri).map_err(storage(m))?;
        builder
            .declare_named_graph_with_memory(id, &mut mem)
            .map_err(storage(m))?;
        Ok(id)
    };
    let data = graph("data")?;
    let assessment = graph("assessment")?;
    let mut graphs = Graphs {
        m,
        data,
        assessment,
        builder,
        mem,
        terms: vec![None; FIELDS + profile.fields.len() + 2 * profile.facts.len()],
        text: String::new(),
    };
    let mut subjects = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        subjects.push(graphs.row(profile, row, i)?);
    }
    graphs.facts(profile, facts, &subjects)?;
    for assessment in assessments {
        let Cell::Text(key) = &rows[assessment.target][profile.key] else {
            return Err(graphs.m.error(Code::Type, "invalid target key"));
        };
        let target = path(
            &[&profile.base, "assessment/", key],
            &mut graphs.mem,
            graphs.m,
        )?;
        graphs.assess(assessment, &target, &subjects)?;
        graphs
            .mem
            .release_string(target)
            .map_err(storage(graphs.m))?;
    }
    let dataset = graphs
        .builder
        .freeze_with_memory(&mut graphs.mem)
        .map_err(|e| match e {
            NativeBuildError::Storage(_) => graphs.m.limit(Quantity::Scratch).caused(e),
            NativeBuildError::Diagnostic(_) => graphs
                .m
                .error(Code::Evidence, "invalid projection")
                .caused(e),
        })?;
    m.peak(Quantity::Scratch, ceiling.peak)?;
    m.at = super::Location::default();
    Ok(Arc::new(dataset))
}
