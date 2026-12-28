// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::report::{Definition, Occurrence};
use super::{
    Cancellation, Engine, Error, Format, Result, Step, Unit, View, portable_limits, report,
};
use isotrip_ledger::LossGraphName;
use isotrip_model::{ArchiveRows, Limits};
use purrdf_core::csv::{Dialect, FieldWriter, StringRecord};
use purrdf_core::sink::TextOut;
use purrdf_core::{RdfDataset, TermId, TermRef, datatype::XSD_STRING};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

type Rows = Vec<Vec<String>>;

/// A table that was written and reopened. `lost` lists each source cell
/// that the reopened table does not carry, by record and column; the header
/// is record zero. A column of `None` stands for a whole record that is
/// missing or that the source does not have.
#[derive(Debug)]
pub(super) struct Written {
    pub(super) bytes: Vec<u8>,
    pub(super) lost: Vec<(usize, Option<usize>)>,
}

impl Written {
    /// The bytes of a table that carries every source cell.
    /// # Errors
    /// Refuse a table that lost a cell.
    pub(super) fn exact(self) -> Result<Vec<u8>> {
        if self.lost.is_empty() {
            Ok(self.bytes)
        } else {
            Err("the reopened table does not reproduce its rows".into())
        }
    }
}

fn visit_csv(text: &str, mut visit: impl FnMut(&StringRecord) -> Result<()>) -> Result<()> {
    let mut reader = isotrip_model::csv_reader(text, 1)?;
    let mut width = None;
    let mut remaining = portable_limits().0.items;
    for record in reader.records() {
        let record = record?;
        remaining = remaining.checked_sub(record.len()).ok_or("cell limit")?;
        if record.is_empty() || *width.get_or_insert(record.len()) != record.len() {
            return Err("expected rectangular CSV".into());
        }
        visit(&record)?;
    }
    Ok(())
}

fn parse_csv(bytes: &[u8]) -> Result<Rows> {
    let mut rows = Vec::new();
    visit_csv(std::str::from_utf8(bytes)?, |record| {
        rows.push(record.iter().map(str::to_owned).collect());
        Ok(())
    })?;
    Ok(rows)
}

pub(super) fn csv(rows: &[Vec<impl AsRef<str>>]) -> Result<Written> {
    csv_within(rows, portable_limits().0.bytes)
}

/// Write rows as CSV and reopen them, within `limit` output bytes.
fn csv_within(rows: &[Vec<impl AsRef<str>>], limit: usize) -> Result<Written> {
    const FIELDS: FieldWriter = FieldWriter::new(Dialect::RFC4180);
    let mut out = super::limits::Output::new(limit);
    'rows: for row in rows {
        for (index, cell) in row.iter().enumerate() {
            let cell = cell.as_ref();
            if index > 0 {
                FIELDS.write_delimiter(&mut out);
            }
            if cell.is_empty() {
                out.push_str("\"\"");
            } else {
                FIELDS.write_field(cell, &mut out);
            }
            if out.failed() {
                break 'rows;
            }
        }
        out.push_str("\r\n");
    }
    let out = out.result?;
    let mut lost = Vec::new();
    let mut reopened = 0_usize;
    visit_csv(std::str::from_utf8(&out)?, |record| {
        match rows.get(reopened) {
            Some(row) => {
                for (column, cell) in row.iter().enumerate() {
                    if record.get(column) != Some(cell.as_ref()) {
                        lost.push((reopened, Some(column)));
                    }
                }
                if record.len() > row.len() {
                    lost.push((reopened, None));
                }
            }
            None => lost.push((reopened, None)),
        }
        reopened += 1;
        Ok(())
    })?;
    lost.extend((reopened..rows.len()).map(|record| (record, None)));
    Ok(Written { bytes: out, lost })
}

struct DisplayTerms<'a> {
    data: &'a RdfDataset,
    blanks: HashMap<TermId, usize>,
    remaining: usize,
    depth: usize,
}

impl<'a> DisplayTerms<'a> {
    fn cell(&mut self, id: TermId, depth: usize) -> Result<Cow<'a, str>> {
        if depth > self.depth {
            return Err("nested triple term limit".into());
        }
        let text = match self.data.resolve(id) {
            TermRef::Iri(iri) => Cow::Borrowed(iri),
            TermRef::Blank { .. } => {
                let next = self.blanks.len();
                Cow::Owned(format!("_:b{}", self.blanks.entry(id).or_insert(next)))
            }
            TermRef::Literal { lexical, .. } => Cow::Borrowed(lexical),
            TermRef::Triple { s, p, o } => Cow::Owned(format!(
                "<<( {} {} {} )>>",
                self.cell(s, depth + 1)?,
                self.cell(p, depth + 1)?,
                self.cell(o, depth + 1)?
            )),
        };
        self.remaining = self
            .remaining
            .checked_sub(text.len())
            .ok_or("display byte limit")?;
        Ok(text)
    }
}

/// The name of a graph as a ledger records it. A blank graph name is left
/// out, because its label is not stable across reads.
fn graph_name(data: &RdfDataset, graph: Option<TermId>) -> Option<LossGraphName> {
    match graph.map(|g| data.resolve(g)) {
        None => Some(LossGraphName::Default),
        Some(TermRef::Iri(iri)) => Some(LossGraphName::Iri(iri.to_owned())),
        Some(_) => None,
    }
}

/// The parts of a literal that its display cell leaves out, each a separate
/// cause. A language tag implies its datatype, so a tagged literal is charged
/// for the tag and not for the datatype.
pub(super) fn literal_features(
    string: bool,
    language: bool,
    direction: bool,
) -> [Option<Definition>; 3] {
    [
        (!language && !string).then_some(report::DATATYPE),
        language.then_some(report::LANGUAGE),
        direction.then_some(report::DIRECTION),
    ]
}

/// The parts of an object term that its display cell leaves out, each a
/// separate cause. A triple term is charged once for its display, and its
/// nested terms are part of that display.
fn features(data: &RdfDataset, object: TermId) -> [Option<Definition>; 3] {
    match data.resolve(object) {
        TermRef::Literal {
            datatype,
            language,
            direction,
            ..
        } => literal_features(
            matches!(data.resolve(datatype), TermRef::Iri(XSD_STRING)),
            language.is_some(),
            direction.is_some(),
        ),
        TermRef::Triple { .. } => [Some(report::TRIPLE), None, None],
        _ => [None; 3],
    }
}

/// The occurrences that a projection loses, gathered from the admitted input
/// before the target is written. Each occurrence has one cause.
#[derive(Default)]
pub(super) struct Charges(Vec<Occurrence>);

impl Charges {
    pub(super) fn charge(
        &mut self,
        definition: Definition,
        kind: &str,
        index: usize,
        graph: Option<LossGraphName>,
    ) {
        self.0.push(Occurrence::at(definition, kind, index, graph));
    }

    /// Charge an assertion that the target carries as display text: its term
    /// spelling and each feature of its object.
    pub(super) fn carried(
        &mut self,
        data: &RdfDataset,
        index: usize,
        graph: Option<TermId>,
        object: TermId,
    ) {
        let name = graph_name(data, graph);
        for definition in
            std::iter::once(report::TERM).chain(features(data, object).into_iter().flatten())
        {
            self.charge(definition, "assertion", index, name.clone());
        }
    }

    /// Charge a numbered cell that the target carries as display text: its
    /// term spelling and each feature of its value.
    pub(super) fn cell(&mut self, index: usize, features: [Option<Definition>; 3]) {
        for definition in std::iter::once(report::TERM).chain(features.into_iter().flatten()) {
            self.charge(definition, "cell", index, None);
        }
    }

    /// Charge an assertion that the target does not carry at all.
    pub(super) fn unmapped(
        &mut self,
        data: &RdfDataset,
        kind: &str,
        index: usize,
        graph: Option<TermId>,
    ) {
        self.charge(report::UNMAPPED, kind, index, graph_name(data, graph));
    }

    /// Charge each empty named graph once.
    pub(super) fn empty(&mut self, data: &RdfDataset, graphs: &[TermId]) {
        for (index, &graph) in graphs.iter().enumerate() {
            self.charge(
                report::EMPTY,
                "empty graph",
                index + 1,
                graph_name(data, Some(graph)),
            );
        }
    }

    pub(super) fn assets(&mut self, count: usize) {
        self.0.extend(report::omitted(count));
    }

    /// Predict every gathered occurrence.
    pub(super) fn predict(&self, step: &mut Step) {
        let mut counts: BTreeMap<Definition, usize> = BTreeMap::new();
        for occurrence in &self.0 {
            *counts.entry(occurrence.definition).or_default() += 1;
        }
        for (definition, count) in counts {
            step.predict(definition, count);
        }
    }

    /// Observe a typed file. Its writer reopened the file and compared every
    /// cell before it returned the bytes, so the file has lost each cause
    /// gathered for its source and nothing else.
    pub(super) fn observe_reopened(self, step: &mut Step) {
        step.observe(self.0);
    }

    /// Predict the gathered occurrences, write the rows and observe the
    /// table that the writer reopened.
    pub(super) fn write(
        self,
        engine: &Engine<'_>,
        step: &mut Step,
        rows: &[Vec<impl AsRef<str>>],
        format: &Format,
        limit: usize,
    ) -> Result<Vec<u8>> {
        self.predict(step);
        let written = if let Format::Tree(alias) = format {
            let written = engine
                .tree(alias)?
                .write_records(rows, limit, engine.stop)?;
            Written {
                bytes: written.bytes,
                lost: written.lost,
            }
        } else if *format == Format::Csv {
            csv_within(rows, limit)?
        } else {
            return Err(isotrip_format::Code::Capability.into());
        };
        self.observe(step, rows, &written)?;
        Ok(written.bytes)
    }

    /// Observe a reopened table read against its source rows. A table cell
    /// holds display text only, so a row that the table carries has lost each
    /// cause gathered for it. A source cell that the table does not carry is a
    /// loss that no prediction covers: the step is refused with `E_LOSS`, and
    /// its observation stays absent because no registered code names a lost
    /// cell.
    fn observe(
        self,
        step: &mut Step,
        rows: &[Vec<impl AsRef<str>>],
        written: &Written,
    ) -> Result<()> {
        if let Some(&(record, column)) = written.lost.first() {
            let header = rows.first().map_or(&[][..], Vec::as_slice);
            let occurrence = match column.and_then(|column| Some((column, header.get(column)?))) {
                Some((column, name)) => {
                    format!("record {record}, column {} ({})", column + 1, name.as_ref())
                }
                None => format!("record {record}"),
            };
            return Err(report::Ledger::default()
                .refuse(
                    step.clone(),
                    report::Finding {
                        code: report::E_LOSS,
                        loss: "cell".to_owned(),
                        occurrence,
                        reason: "the target lost more than predicted".to_owned(),
                    },
                )
                .into());
        }
        step.observe(self.0);
        Ok(())
    }
}

/// The rows of a dataset in the order of an Archive, so that the unit and the
/// unit read from its Archive number each row alike.
fn archive_rows<'d>(data: &'d RdfDataset, stop: &Cancellation) -> Result<ArchiveRows<'d>> {
    ArchiveRows::new(
        data,
        |rows, count| rows.try_reserve_exact(count).map_err(Error::from),
        || stop.check().map_err(Error::from),
    )
}

impl Engine<'_> {
    /// Charge every row of a dataset that a projection does not carry, and each
    /// of its empty named graphs. The rows are numbered in the order of an
    /// Archive, with the graph that each row names.
    pub(super) fn overlay_losses(&self, overlay: &RdfDataset, charges: &mut Charges) -> Result<()> {
        let mut empty = overlay
            .named_graphs()
            .collect::<std::collections::BTreeSet<_>>();
        for (index, q) in archive_rows(overlay, self.stop)?.rows().enumerate() {
            self.stop.check()?;
            if let Some(graph) = q.g {
                empty.remove(&graph);
            }
            charges.unmapped(overlay, "overlay assertion", index + 1, q.g);
        }
        charges.empty(overlay, &empty.into_iter().collect::<Vec<_>>());
        Ok(())
    }
}

/// The assertion rows of a dataset, a header first, with the graph and object
/// of each data row and the named graphs that hold no row.
pub(super) struct Assertions<'d> {
    pub(super) rows: Vec<Vec<Cow<'d, str>>>,
    pub(super) sources: Vec<(Option<TermId>, TermId)>,
    pub(super) empty: Vec<TermId>,
}

impl Engine<'_> {
    /// Spell each assertion of a dataset within `limits`: its text may take
    /// `limits.bytes` bytes and its rows `limits.items / 4`.
    pub(super) fn assertions<'d>(
        &self,
        data: &'d RdfDataset,
        limits: Limits,
    ) -> Result<Assertions<'d>> {
        let mut terms = DisplayTerms {
            data,
            blanks: HashMap::new(),
            remaining: limits.bytes,
            depth: portable_limits().2.rdf.depth,
        };
        // A unit read from an Archive holds each row once, as an ordinary row,
        // in the order of a frozen dataset. Read every row family once in that
        // order, so that the unit and the one read from its Archive number each
        // row and each loss alike.
        let archive = archive_rows(data, self.stop)?;
        let mut empty = data
            .named_graphs()
            .collect::<std::collections::BTreeSet<_>>();
        let mut rows = vec![
            ["graph", "subject", "predicate", "object"]
                .map(Cow::Borrowed)
                .to_vec(),
        ];
        let mut sources = Vec::new();
        for q in archive.rows() {
            self.stop.check()?;
            if rows.len() > limits.items / 4 {
                return Err("assertion cell limit".into());
            }
            if let Some(g) = q.g {
                empty.remove(&g);
            }
            sources.push((q.g, q.o));
            rows.push(vec![
                q.g.map(|g| terms.cell(g, 0))
                    .transpose()?
                    .unwrap_or_default(),
                terms.cell(q.s, 0)?,
                terms.cell(q.p, 0)?,
                terms.cell(q.o, 0)?,
            ]);
        }
        Ok(Assertions {
            rows,
            sources,
            empty: empty.into_iter().collect(),
        })
    }

    pub(super) fn project(
        &self,
        unit: &Unit,
        selection: View,
        format: &Format,
        step: &mut Step,
    ) -> Result<Vec<u8>> {
        let mut charges = Charges::default();
        if *format == Format::Csv
            && let [document] = unit.assets()
            && let Some(binding) = self.tree_media(&document.media)
            && isotrip_model::units_equal(
                unit,
                &self.read(Format::Tree(binding.alias().clone()), &document.source)?,
                portable_limits().2.comparison,
                self.stop,
            )?
            && let Some(rows) = binding.records(&document.source, self.stop)?
        {
            step.permit(&[report::SCHEMA, report::ASSET]);
            charges.charge(report::SCHEMA, "schema", 1, None);
            charges.assets(1);
            return charges.write(self, step, &rows, format, portable_limits().0.bytes);
        }
        if let [original, records] = unit.assets()
            && original.profile == 0
            && self.typed_format(&original.media).is_some()
            && records.profile == 2
        {
            step.permit(&[
                report::ASSET,
                report::SCHEMA,
                report::UNMAPPED,
                report::EMPTY,
                report::NULL,
                report::LIST,
            ]);
            self.overlay_losses(unit.explicit(), &mut charges)?;
            let checked = self.reread(original, &mut charges)?;
            let verified = csv(&checked)?;
            if !verified.lost.is_empty() || verified.bytes != records.source {
                return Err("typed record projection does not match the source file".into());
            }
            charges.assets(unit.assets().len());
            if *format != Format::Csv {
                drop(verified);
                return charges.write(self, step, &checked, format, portable_limits().0.bytes);
            }
            charges.predict(step);
            charges.observe(step, &checked, &verified)?;
            Ok(verified.bytes)
        } else if let [asset] = unit.assets()
            && asset.profile == 2
            && unit.explicit().rdf_row_count() == 0
            && unit.explicit().named_graphs().next().is_none()
        {
            step.permit(&[report::ASSET]);
            let rows = parse_csv(&asset.source)?;
            charges.assets(unit.assets().len());
            charges.write(self, step, &rows, format, portable_limits().0.bytes)
        } else {
            step.permit(&[
                report::ASSET,
                report::TERM,
                report::DATATYPE,
                report::LANGUAGE,
                report::DIRECTION,
                report::TRIPLE,
                report::EMPTY,
            ]);
            let data = crate::carrier::selected(unit, selection);
            let assertions = self.assertions(data, portable_limits().0)?;
            for (index, &(graph, object)) in assertions.sources.iter().enumerate() {
                charges.carried(data, index + 1, graph, object);
            }
            charges.empty(data, &assertions.empty);
            charges.assets(unit.assets().len());
            charges.write(
                self,
                step,
                &assertions.rows,
                format,
                portable_limits().0.bytes,
            )
        }
    }
}

/// Write mapped records as readable text. An absent value is an empty string
/// and a loss at its one-based cell number.
pub(super) fn mapped_text(
    engine: &Engine<'_>,
    format: &Format,
    names: &[&str],
    cells: Vec<Vec<Option<&str>>>,
    mut charges: Charges,
    step: &mut Step,
    limits: Limits,
) -> Result<Vec<u8>> {
    for (i, values) in cells.iter().enumerate() {
        for (j, cell) in values.iter().enumerate() {
            if cell.is_none() {
                charges.charge(report::MISSING, "cell", i * names.len() + j + 1, None);
            }
        }
    }
    let mut rows: Vec<Vec<&str>> = vec![names.to_vec()];
    rows.extend(
        cells
            .into_iter()
            .map(|v| v.into_iter().map(Option::unwrap_or_default).collect()),
    );
    charges.write(engine, step, &rows, format, limits.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_refuses_a_truncated_record_even_after_more_writes() {
        let mut out = crate::limits::Output::new(4);
        let writer = FieldWriter::new(Dialect::RFC4180);
        writer.write_record(["a", "b"], &mut out);
        writer.write_field("c", &mut out);
        assert!(out.result.is_err());
    }

    #[test]
    fn csv_carries_a_repeated_name_by_position() -> Result<()> {
        let rows = [vec!["a", "a"], vec!["1", "1"]];
        let written = csv(&rows)?;
        assert_eq!(written.bytes, b"a,a\r\n1,1\r\n");
        assert_eq!(written.lost, []);
        Ok(())
    }
}
