// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::report::{Loss, Occurrence};
use super::{Asset, Cancellation, Engine, Error, Format, Result, Step, Unit, View, report};
use isotrip_ledger::LossGraphName;
use isotrip_matrix::Render;
use isotrip_model::{ArchiveRows, Limits};
use purrdf_core::{RdfDataset, TermId, TermRef, datatype::XSD_STRING};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

impl Engine<'_> {
    fn requests_companion(&self, format: &Format) -> Result<bool> {
        let Format::Matrix(alias) = format else {
            return Ok(false);
        };
        Ok(self.records_writer()? == Some(alias)
            && self.matrix(alias)?.controls().quote_empty
                == isotrip_matrix::installed().controls().quote_empty)
    }

    /// The empty asset of `profile` for the records of a table, and the matrix
    /// that writes it.
    pub(super) fn companion(
        &self,
        profile: u8,
    ) -> Result<(Asset, &isotrip_matrix::Binding, Render<'static>)> {
        let writer = self
            .records_writer()?
            .ok_or(isotrip_format::Code::Capability)?;
        let asset = Asset {
            profile,
            media: writer.media.clone(),
            source: Vec::new(),
        };
        let (matrix, render) =
            if asset.content(self.asset_rules()) == Some(isotrip_format::AssetContent::Rows) {
                (self.matrix_asset()?, Render::Companion)
            } else {
                (self.matrix(writer)?, Render::Records)
            };
        Ok((asset, matrix, render))
    }

    /// Write the readable records of a typed physical source as an asset of
    /// `profile`. The text matrix profile fixes the spelling of its assets, and
    /// under another profile the selected writer decides it.
    pub(super) fn write_companion(
        &self,
        profile: u8,
        rows: &[Vec<impl AsRef<str>>],
    ) -> Result<Asset> {
        let (mut asset, matrix, render) = self.companion(profile)?;
        let limits = self.document;
        asset.source = matrix
            .within(limits.bytes, limits.items)
            .write(rows, render, self.stop)?;
        Ok(asset)
    }

    /// Refuse stored records that do not spell the rows of their source file.
    pub(super) fn check_companion(
        &self,
        records: &Asset,
        rows: &[Vec<impl AsRef<str>>],
    ) -> Result<()> {
        if self.write_companion(records.profile, rows)?.source != records.source {
            return Err("typed record projection does not match the source file".into());
        }
        Ok(())
    }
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
        Some(TermRef::Iri(iri)) => Some(LossGraphName::Iri {
            value: iri.to_owned(),
        }),
        Some(_) => None,
    }
}

/// The parts of a literal that its display cell leaves out, each a separate
/// cause. A language tag implies its datatype, so a tagged literal is charged
/// for the tag and not for the datatype.
pub(super) fn literal_features(string: bool, language: bool, direction: bool) -> [Option<Loss>; 3] {
    [
        (!language && !string).then_some(report::Loss::Datatype),
        language.then_some(report::Loss::Language),
        direction.then_some(report::Loss::Direction),
    ]
}

/// The parts of an object term that its display cell leaves out, each a
/// separate cause. A triple term is charged once for its display, and its
/// nested terms are part of that display.
fn features(data: &RdfDataset, object: TermId) -> [Option<Loss>; 3] {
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
        TermRef::Triple { .. } => [Some(report::Loss::TripleTerm), None, None],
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
        loss: Loss,
        kind: &str,
        index: usize,
        graph: Option<LossGraphName>,
    ) {
        self.0.push(Occurrence::at(loss, kind, index, graph));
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
        for loss in
            std::iter::once(report::Loss::Term).chain(features(data, object).into_iter().flatten())
        {
            self.charge(loss, "assertion", index, name.clone());
        }
    }

    /// Charge a numbered cell that the target carries as display text: its
    /// term spelling and each feature of its value.
    pub(super) fn cell(&mut self, index: usize, features: [Option<Loss>; 3]) {
        for loss in std::iter::once(report::Loss::Term).chain(features.into_iter().flatten()) {
            self.charge(loss, "cell", index, None);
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
        self.charge(report::Loss::Unmapped, kind, index, graph_name(data, graph));
    }

    /// Charge each empty named graph once.
    pub(super) fn empty(&mut self, data: &RdfDataset, graphs: &[TermId]) {
        for (index, &graph) in graphs.iter().enumerate() {
            self.charge(
                report::Loss::EmptyGraph,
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
        let mut counts: BTreeMap<Loss, usize> = BTreeMap::new();
        for occurrence in &self.0 {
            *counts.entry(occurrence.loss).or_default() += 1;
        }
        // A report lists its predictions in the order of their codes.
        let mut counts: Vec<_> = counts.into_iter().collect();
        counts.sort_by_key(|&(loss, _)| step.spelled(loss).0);
        for (loss, count) in counts {
            step.predict(loss, count);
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
        let (bytes, lost) = match format {
            Format::Tree(alias) => {
                let written = engine
                    .tree(alias)?
                    .write_records(rows, limit, engine.stop)?;
                (written.bytes, written.lost)
            }
            Format::Matrix(alias) => {
                let matrix = engine.matrix(alias)?.within(limit, engine.document.items);
                (
                    matrix.write(rows, Render::Records, engine.stop)?,
                    Vec::new(),
                )
            }
            _ => return Err(isotrip_format::Code::Capability.into()),
        };
        self.observe(step, rows, &lost)?;
        Ok(bytes)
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
        lost: &[(usize, Option<usize>)],
    ) -> Result<()> {
        if let Some(&(record, column)) = lost.first() {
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
            depth: self.file.rdf.depth,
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
        if matches!(format, Format::Matrix(_))
            && let [document] = unit.assets()
            && let Some(binding) = self.tree_media(&document.media)
            && isotrip_model::units_equal(
                unit,
                &self.read(Format::Tree(binding.alias().clone()), &document.source)?,
                self.file.comparison,
                self.stop,
            )?
            && let Some(rows) = binding.records(&document.source, self.stop)?
        {
            step.permit(&[report::Loss::Schema, report::Loss::Asset]);
            charges.charge(report::Loss::Schema, "schema", 1, None);
            charges.assets(1);
            return charges.write(self, step, &rows, format, self.document.bytes);
        }
        if let Some(table) = self.table_unit(unit)? {
            step.permit(&[
                report::Loss::Asset,
                report::Loss::Schema,
                report::Loss::Unmapped,
                report::Loss::EmptyGraph,
                report::Loss::Null,
                report::Loss::List,
            ]);
            self.overlay_losses(unit.explicit(), &mut charges)?;
            let checked = self.reread(table.original, &mut charges)?;
            if let Some(records) = table.records {
                self.check_companion(records, &checked)?;
            }
            charges.assets(unit.assets().len());
            if let Some(records) = table.records
                && self.requests_companion(format)?
            {
                charges.predict(step);
                charges.observe(step, &checked, &[])?;
                return Ok(records.source.clone());
            }
            charges.write(self, step, &checked, format, self.document.bytes)
        } else if let [asset] = unit.assets()
            && asset.content(unit.profiles()) == Some(isotrip_format::AssetContent::Rows)
            && unit.explicit().rdf_row_count() == 0
            && unit.explicit().named_graphs().next().is_none()
        {
            step.permit(&[report::Loss::Asset]);
            let (rows, _) = self.matrix_asset()?.read(&asset.source, false, self.stop)?;
            charges.assets(unit.assets().len());
            charges.write(self, step, &rows, format, self.document.bytes)
        } else {
            step.permit(&[
                report::Loss::Asset,
                report::Loss::Term,
                report::Loss::Datatype,
                report::Loss::Language,
                report::Loss::Direction,
                report::Loss::TripleTerm,
                report::Loss::EmptyGraph,
            ]);
            let data = crate::carrier::selected(unit, selection);
            let assertions = self.assertions(data, self.document)?;
            for (index, &(graph, object)) in assertions.sources.iter().enumerate() {
                charges.carried(data, index + 1, graph, object);
            }
            charges.empty(data, &assertions.empty);
            charges.assets(unit.assets().len());
            charges.write(self, step, &assertions.rows, format, self.document.bytes)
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
                charges.charge(report::Loss::Missing, "cell", i * names.len() + j + 1, None);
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
    fn csv_carries_repeated_names_and_refuses_a_short_destination() -> Result<()> {
        let rows = [vec!["a", "a"], vec!["1", "1"]];
        let stop = Cancellation::default();
        let written = Engine::new(&stop).write_companion(2, &rows)?.source;
        assert_eq!(written, b"a,a\r\n1,1\r\n");
        let short = isotrip_matrix::installed().within(written.len() - 1, 4);
        assert_eq!(
            short.write(&rows, Render::Records, &stop),
            Err(isotrip_format::Code::Limit)
        );
        Ok(())
    }
}
