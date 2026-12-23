// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Generate both named graphs, including their empty declarations.

mod inverse;

use super::{
    Arc, Assessment, Cell, Code, Fact, Kind, Meter, Profile, Quantity, Result, Row, State, value,
};
use crate::limits::Scratch;
pub(super) use inverse::{recover, verify};
use purrdf_core::{
    RdfDataset, RdfDatasetBuilder, TermId,
    datatype::{XSD_DATE_TIME, XSD_DECIMAL, XSD_INTEGER, XSD_STRING},
    ir::NativeBuildError,
};
use purrdf_iri::vocab::rdf;
use purrdf_lex::allocation::{Memory, StorageError};

const INDEX: &str = "https://isotrip.dev/profile/1/index";
const LENGTH: &str = "https://isotrip.dev/profile/1/length";
const NULL: &str = "https://isotrip.dev/profile/1/null";
const ITEM: &str = "https://isotrip.dev/profile/1/item";
const VALUE: &str = "https://isotrip.dev/profile/1/value";
const RULE: &str = "https://isotrip.dev/profile/1/rule";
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

struct Graphs<'a, 's> {
    m: &'a mut Meter<'s>,
    data: TermId,
    assessment: TermId,
    builder: RdfDatasetBuilder,
    mem: Memory<'a, Scratch>,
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

    fn literal(&mut self, s: &str, dt: &str) -> Result<TermId> {
        self.builder
            .intern_literal_parts_with_memory(s, Some(dt), None, None, &mut self.mem)
            .map_err(storage(self.m))
    }

    fn emit(&mut self, g: TermId, s: TermId, p: &str, o: TermId) -> Result<()> {
        self.m.add(Quantity::Quads, 1)?;
        let predicate = self.iri(p)?;
        self.builder
            .push_quad_with_memory(s, predicate, o, Some(g), &mut self.mem)
            .map_err(storage(self.m))
    }

    fn index(&mut self, s: TermId, p: &str, n: usize) -> Result<()> {
        let o = self.literal(&n.to_string(), XSD_INTEGER)?;
        self.emit(self.data, s, p, o)
    }

    fn list(&mut self, base: &str, field: &str, items: &[Option<String>]) -> Result<TermId> {
        let list = path(&[base, "/list/", field], &mut self.mem, self.m)?;
        let id = self.iri(&list)?;
        self.index(id, LENGTH, items.len())?;
        for (i, item) in items.iter().enumerate() {
            self.m.poll()?;
            let item_path = path(&[&list, "/", &i.to_string()], &mut self.mem, self.m)?;
            let node = self.iri(&item_path)?;
            self.mem
                .release_string(item_path)
                .map_err(storage(self.m))?;
            self.emit(self.data, id, ITEM, node)?;
            self.index(node, INDEX, i)?;
            let value = match item {
                Some(s) => self.literal(s, XSD_STRING)?,
                None => self.iri(NULL)?,
            };
            self.emit(self.data, node, VALUE, value)?;
        }
        self.mem.release_string(list).map_err(storage(self.m))?;
        Ok(id)
    }

    fn row(&mut self, profile: &Profile, row: &Row, r: usize) -> Result<TermId> {
        self.m.poll()?;
        self.m.at.row = Some(r);
        let Cell::Text(key) = &row[profile.key] else {
            return Err(self.m.error(Code::Type, "invalid key"));
        };
        let subject = path(&[&profile.base, "row/", key], &mut self.mem, self.m)?;
        let id = self.iri(&subject)?;
        self.index(id, INDEX, r)?;
        for (i, (field, cell)) in profile.fields.iter().zip(row).enumerate() {
            self.m.at.field = Some(i);
            let value = match (cell, &field.kind) {
                (Cell::Null, _) => self.iri(NULL)?,
                (Cell::Text(text), _) => self.literal(text, XSD_STRING)?,
                (Cell::Utc(ms), _) => {
                    let s = value::timestamp(*ms)
                        .ok_or_else(|| self.m.error(Code::Type, "invalid timestamp"))?;
                    self.literal(&s, XSD_DATE_TIME)?
                }
                (Cell::Scaled(n), Kind::Scaled { scale, .. }) => {
                    self.literal(&value::decimal(*n, *scale), XSD_DECIMAL)?
                }
                (Cell::List(items), _) => self.list(&subject, &field.name, items)?,
                _ => return Err(self.m.error(Code::Type, "wrong cell constructor")),
            };
            self.emit(self.data, id, &field.predicate, value)?;
        }
        self.mem.release_string(subject).map_err(storage(self.m))?;
        self.m.at.field = None;
        Ok(id)
    }

    fn assess(&mut self, assessment: &Assessment, path: &str, subjects: &[TermId]) -> Result<()> {
        self.m.poll()?;
        self.m.at.row = Some(assessment.target);
        self.m.at.rule = Some(assessment.rule.to_string());
        let id = self.iri(path)?;
        let target = subjects[assessment.target];
        for (p, v) in [
            (rdf::TYPE, ASSESSMENT),
            (INFO, assessment.state.iri()),
            (RULE, &*assessment.rule),
        ] {
            let o = self.iri(v)?;
            self.emit(self.assessment, id, p, o)?;
        }
        self.emit(self.assessment, id, CONCLUSION, target)?;
        self.emit(self.assessment, id, OVER, self.data)?;
        if let Some(i) = assessment.premise {
            self.emit(self.assessment, target, PREMISE, subjects[i])?;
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
    };
    let mut subjects = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        subjects.push(graphs.row(profile, row, i)?);
    }
    for fact in facts {
        graphs.m.poll()?;
        graphs.m.at.row = Some(fact.row);
        let object = graphs.iri(&fact.object)?;
        graphs.emit(data, subjects[fact.row], &fact.predicate, object)?;
    }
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
