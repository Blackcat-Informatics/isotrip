// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::report::{Definition, Occurrence};
use super::{
    Carrier, Engine, Format, Result, Step, Unit, View, check_size, portable_limits, report,
};
use isotrip_ledger::LossGraphName;
use isotrip_value::{
    Compound, Encode, Event, InputLimits, ModelError, ModelPath, OrderedMap, ValueWriter,
    json::Json,
};
use purrdf_core::csv::{Dialect, FieldWriter, StringRecord};
use purrdf_core::sink::TextOut;
use purrdf_core::{FallibleDatasetView, RdfDataset, TermId, TermRef, datatype::XSD_STRING};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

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
    fn exact(self) -> Result<Vec<u8>> {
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
    const FIELDS: FieldWriter = FieldWriter::new(Dialect::RFC4180);
    let mut out = super::limits::Output::new(portable_limits().0.bytes);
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

/// One record as a map from field name to the cell in the same column.
/// `order` lists the columns in ascending name order, one for each distinct name,
/// and every listed column exists in `fields` and `row`.
struct Record<'a, F, V> {
    order: &'a [usize],
    fields: &'a [F],
    row: &'a [V],
}

impl<F: AsRef<str>, V: AsRef<str>> Encode for Record<'_, F, V> {
    fn encode(
        &self,
        path: &ModelPath<'_>,
        writer: &mut dyn ValueWriter,
    ) -> std::result::Result<(), ModelError> {
        writer.write(
            path,
            Event::Begin {
                kind: Compound::Map,
                members: Some(self.order.len()),
            },
        )?;
        for (index, &column) in self.order.iter().enumerate() {
            let at = path.index(index);
            self.fields[column].as_ref().encode(&at, writer)?;
            self.row[column].as_ref().encode(&at, writer)?;
        }
        writer.write(path, Event::End)
    }
}

/// The columns in ascending name order. The last column of a repeated name
/// stands for that name.
fn name_order(fields: &[impl AsRef<str>]) -> Vec<usize> {
    let name = |column: usize| fields[column].as_ref();
    let mut order: Vec<usize> = (0..fields.len()).collect();
    order.sort_unstable_by(|&a, &b| name(a).cmp(name(b)).then(b.cmp(&a)));
    order.dedup_by(|later, kept| name(*later) == name(*kept));
    order
}

fn json(rows: &[Vec<impl AsRef<str>>], limit: usize) -> Result<Written> {
    let (fields, body) = rows.split_first().ok_or("expected a header")?;
    // Bound repeated key comparisons before constructing the record maps.
    let mut remaining = limit;
    for field in fields {
        let repeated = field.as_ref().len().saturating_mul(body.len());
        remaining = remaining
            .checked_sub(repeated)
            .ok_or("JSON header byte limit")?;
    }
    let order = if body.is_empty() {
        Vec::new()
    } else {
        name_order(fields)
    };
    let records: Vec<_> = body
        .iter()
        .map(|row| Record {
            order: &order,
            fields,
            row,
        })
        .collect();
    let codec = Json::default();
    let mut output = super::limits::Output::new(limit);
    isotrip_value::encode(&codec, &records, &mut output)?;
    drop(records);
    drop(order);
    let bytes = output.result?;
    let lost = check_json(&codec, &bytes, fields, body, limit)?;
    Ok(Written { bytes, lost })
}

/// Reopen the encoded records and read each field against its source cell.
/// Return the cells that the records do not carry; data records count from
/// one. A column is carried only when a member of its own exists: of columns
/// that share a name the encoder writes the last one, so each earlier one is
/// lost whatever its value. A member that no column accounts for is an excess
/// of its record.
fn check_json(
    codec: &Json,
    bytes: &[u8],
    fields: &[impl AsRef<str>],
    body: &[Vec<impl AsRef<str>>],
    limit: usize,
) -> Result<Vec<(usize, Option<usize>)>> {
    let checked: Vec<OrderedMap<Cow<'_, str>, Cow<'_, str>>> =
        isotrip_value::decode(codec, bytes, InputLimits { max_bytes: limit })?;
    let owners = name_order(fields);
    let mut owned = vec![false; fields.len()];
    for &column in &owners {
        owned[column] = true;
    }
    let mut lost = Vec::new();
    for (index, row) in body.iter().enumerate() {
        let Some(record) = checked.get(index) else {
            lost.push((index + 1, None));
            continue;
        };
        for (column, (field, cell)) in fields.iter().zip(row).enumerate() {
            let carried = owned[column]
                && record.get(field.as_ref()).map(AsRef::as_ref) == Some(cell.as_ref());
            if !carried {
                lost.push((index + 1, Some(column)));
            }
        }
        if record.iter().len() > owners.len() {
            lost.push((index + 1, None));
        }
    }
    lost.extend((body.len()..checked.len()).map(|index| (index + 1, None)));
    Ok(lost)
}

/// Write a header and its rows as CSV, or as JSON records for any other format.
fn tabular(rows: &[Vec<impl AsRef<str>>], format: Format) -> Result<Written> {
    if format == Format::Csv {
        csv(rows)
    } else {
        json(rows, portable_limits().0.bytes)
    }
}

struct DisplayTerms<'a> {
    data: &'a RdfDataset,
    blanks: HashMap<TermId, usize>,
    remaining: usize,
}

impl<'a> DisplayTerms<'a> {
    fn cell(&mut self, id: TermId, depth: usize) -> Result<Cow<'a, str>> {
        if depth > 64 {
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

/// The parts of an object term that its display cell leaves out, each a
/// separate cause. A language tag implies its datatype, so a tagged literal is
/// charged for the tag and not for the datatype. A triple term is charged
/// once for its display, and its nested terms are part of that display.
fn features(data: &RdfDataset, object: TermId) -> [Option<Definition>; 3] {
    match data.resolve(object) {
        TermRef::Literal {
            datatype,
            language,
            direction,
            ..
        } => [
            (language.is_none() && !matches!(data.resolve(datatype), TermRef::Iri(XSD_STRING)))
                .then_some(report::DATATYPE),
            language.is_some().then_some(report::LANGUAGE),
            direction.is_some().then_some(report::DIRECTION),
        ],
        TermRef::Triple { .. } => [Some(report::TRIPLE), None, None],
        _ => [None; 3],
    }
}

/// The occurrences that a projection loses, gathered from the admitted input
/// before the target is written. Each occurrence has one cause.
#[derive(Default)]
pub(super) struct Charges(Vec<Occurrence>);

impl Charges {
    fn charge(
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
    fn carried(&mut self, data: &RdfDataset, index: usize, graph: Option<TermId>, object: TermId) {
        let name = graph_name(data, graph);
        for definition in
            std::iter::once(report::TERM).chain(features(data, object).into_iter().flatten())
        {
            self.charge(definition, "assertion", index, name.clone());
        }
    }

    /// Charge an assertion that the target does not carry at all.
    fn unmapped(&mut self, data: &RdfDataset, kind: &str, index: usize, graph: Option<TermId>) {
        self.charge(report::UNMAPPED, kind, index, graph_name(data, graph));
    }

    /// Charge each empty named graph once.
    fn empty(&mut self, data: &RdfDataset, graphs: &[TermId]) {
        for (index, &graph) in graphs.iter().enumerate() {
            self.charge(
                report::EMPTY,
                "empty graph",
                index + 1,
                graph_name(data, Some(graph)),
            );
        }
    }

    fn assets(&mut self, count: usize) {
        self.0.extend(report::omitted(count));
    }

    /// Predict every gathered occurrence.
    fn predict(&self, step: &mut Step) {
        let mut counts: BTreeMap<Definition, usize> = BTreeMap::new();
        for occurrence in &self.0 {
            *counts.entry(occurrence.definition).or_default() += 1;
        }
        for (definition, count) in counts {
            step.predict(definition, count);
        }
    }

    /// Predict the gathered occurrences, write the rows and observe the
    /// table that the writer reopened.
    fn write(
        self,
        step: &mut Step,
        rows: &[Vec<impl AsRef<str>>],
        format: Format,
    ) -> Result<Vec<u8>> {
        self.predict(step);
        let written = tabular(rows, format)?;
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

/// Charge every row of a dataset that a projection does not carry, and each
/// of its empty named graphs.
fn overlay_losses(overlay: &RdfDataset, charges: &mut Charges) {
    let mut seen = HashSet::new();
    let mut empty = overlay
        .named_graphs()
        .collect::<std::collections::BTreeSet<_>>();
    for (index, q) in overlay
        .quads()
        .chain(overlay.reifier_quads())
        .chain(overlay.annotation_quads())
        .filter(|q| seen.insert(*q))
        .enumerate()
    {
        if let Some(graph) = q.g {
            empty.remove(&graph);
        }
        charges.unmapped(overlay, "overlay assertion", index + 1, q.g);
    }
    charges.empty(overlay, &empty.into_iter().collect::<Vec<_>>());
}

/// The assertion rows of a dataset, a header first, with the graph and object
/// of each data row and the named graphs that hold no row.
struct Assertions<'d> {
    rows: Vec<Vec<Cow<'d, str>>>,
    sources: Vec<(Option<TermId>, TermId)>,
    empty: Vec<TermId>,
}

impl Engine<'_> {
    fn assertions<'d>(&self, data: &'d RdfDataset) -> Result<Assertions<'d>> {
        let mut terms = DisplayTerms {
            data,
            blanks: HashMap::new(),
            remaining: portable_limits().0.bytes,
        };
        // A unit read from an Archive holds each row once, as an ordinary row,
        // in the order of a frozen dataset, which is the order the Archive
        // writer emits. Read every row family once in that order, so that the
        // unit and the one read from its Archive number each loss alike.
        let families = data.rdf_row_count() != data.quad_count();
        let mut union = Vec::new();
        if families {
            union.try_reserve_exact(data.rdf_row_count())?;
            for q in data
                .quads()
                .chain(data.reifier_quads())
                .chain(data.annotation_quads())
            {
                self.stop.check()?;
                union.push(q);
            }
            union.sort_unstable_by_key(|q| (q.s, q.p, q.o, q.g));
            union.dedup();
            self.stop.check()?;
        }
        let plain = (!families).then(|| data.quads());
        let mut empty = data
            .named_graphs()
            .collect::<std::collections::BTreeSet<_>>();
        let mut rows = vec![
            ["graph", "subject", "predicate", "object"]
                .map(Cow::Borrowed)
                .to_vec(),
        ];
        let mut sources = Vec::new();
        for q in union.iter().copied().chain(plain.into_iter().flatten()) {
            self.stop.check()?;
            if rows.len() > portable_limits().0.items / 4 {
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
        format: Format,
        step: &mut Step,
    ) -> Result<Vec<u8>> {
        let mut charges = Charges::default();
        if format == Format::Csv
            && let [document] = unit.assets()
            && document.media == Format::Json.media()
            && isotrip_model::units_equal(
                unit,
                &self.read(Format::Json, &document.source)?,
                portable_limits().2.comparison,
                self.stop,
            )?
            && let Some(rows) = json_records(&document.source)?
        {
            step.permit(&[report::SCHEMA, report::ASSET]);
            charges.charge(report::SCHEMA, "schema", 1, None);
            charges.assets(1);
            return charges.write(step, &rows, format);
        }
        if let [original, records] = unit.assets()
            && original.profile == 0
            && original.media == "application/vnd.apache.parquet"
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
            overlay_losses(unit.explicit(), &mut charges);
            let checked = self.parquet_rows(&original.source, Some(&mut charges))?;
            let verified = csv(&checked)?;
            if !verified.lost.is_empty() || verified.bytes != records.source {
                return Err("Parquet record projection does not match the source file".into());
            }
            charges.assets(unit.assets().len());
            if format != Format::Csv {
                drop(verified);
                return charges.write(step, &checked, format);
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
            charges.write(step, &rows, format)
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
            let assertions = self.assertions(data)?;
            for (index, &(graph, object)) in assertions.sources.iter().enumerate() {
                charges.carried(data, index + 1, graph, object);
            }
            charges.empty(data, &assertions.empty);
            charges.assets(unit.assets().len());
            charges.write(step, &assertions.rows, format)
        }
    }
}

impl Engine<'_> {
    /// Project one row per subject and graph through a declared field correspondence.
    /// Fields resolve over the unit's predicates as [`correspond`](super::correspond)
    /// states, before any row is built. Columns follow the declaration order.
    /// Repeated values require a separate aggregation policy and are refused.
    /// This is [`Engine::mapped_view`] over [`Carrier::unit`].
    /// # Errors
    /// Reject ambiguous values, invalid declarations, unresolved fields, incompatible
    /// targets and strict losses. A requested inference that fails or is cancelled
    /// returns [`InferenceError`](super::InferenceError) and no product.
    pub fn mapped(
        &self,
        unit: &Unit,
        resolution: &super::Resolution<'_>,
        fields: &[super::Field],
        target: &super::Endpoint,
        preset: super::Preset,
    ) -> Result<super::Product> {
        let carrier = Carrier::unit(unit, View::Expanded);
        self.mapped_view(&carrier, resolution, fields, target, preset)
    }

    /// Project one row per subject and graph of a carrier's selected dataset
    /// through a declared field correspondence, as [`Engine::mapped`] does.
    /// The view is frozen once, as [`Engine::freeze`] states, and the unit is
    /// shared with every other export of the carrier.
    /// # Errors
    /// Reject what [`Engine::mapped`] rejects, a failed or inadmissible view
    /// and an exhausted limit.
    pub fn mapped_view<V: FallibleDatasetView>(
        &self,
        carrier: &Carrier<'_, V>,
        resolution: &super::Resolution<'_>,
        fields: &[super::Field],
        target: &super::Endpoint,
        preset: super::Preset,
    ) -> Result<super::Product> {
        self.stop.check()?;
        self.admit(carrier)?;
        let unit = self.freeze(carrier)?;
        let data = crate::carrier::selected(unit, carrier.selection);
        let predicates = properties(data);
        let mapping = super::correspond(resolution, &predicates, fields, self.stop)?;
        let mut step = Step::new("unit", target.format.name(), preset);
        step.permit(&[
            report::ASSET,
            report::TERM,
            report::DATATYPE,
            report::LANGUAGE,
            report::DIRECTION,
            report::TRIPLE,
            report::EMPTY,
            report::SCHEMA,
            report::UNMAPPED,
            report::MISSING,
            report::IDENTITY,
        ]);
        if !matches!(target.format, Format::Csv | Format::Json) {
            return Err("expected a CSV or JSON target".into());
        }
        let mut charges = Charges::default();
        charges.charge(report::SCHEMA, "schema", 1, None);
        charges.assets(carrier.assets.len());
        let assertions = self.assertions(data)?;
        let mut groups = std::collections::BTreeMap::new();
        let mut cells = portable_limits().0.items;
        for (index, row) in assertions.rows.iter().enumerate().skip(1) {
            let mut selected = false;
            self.stop.check()?;
            for (column, &predicate) in mapping.iter().enumerate() {
                if row[2] != predicates[predicate] {
                    continue;
                }
                selected = true;
                if !groups.contains_key(&(&row[0], &row[1])) {
                    cells = cells.checked_sub(fields.len()).ok_or("mapped cell limit")?;
                    charges.charge(report::IDENTITY, "record", groups.len() + 1, None);
                }
                let values = groups
                    .entry((&row[0], &row[1]))
                    .or_insert_with(|| vec![None; fields.len()]);
                if values[column].replace(&*row[3]).is_some() {
                    return Err("multiple values for one mapped field".into());
                }
            }
            let (graph, object) = assertions.sources[index - 1];
            if selected {
                charges.carried(data, index, graph, object);
            } else {
                charges.unmapped(data, "assertion", index, graph);
            }
        }
        charges.empty(data, &assertions.empty);
        for (i, values) in groups.values().enumerate() {
            for (j, cell) in values.iter().enumerate() {
                if cell.is_none() {
                    charges.charge(report::MISSING, "cell", i * fields.len() + j + 1, None);
                }
            }
        }
        let mut rows: Vec<Vec<&str>> = vec![fields.iter().map(|f| f.name.as_str()).collect()];
        rows.extend(
            groups
                .into_values()
                .map(|v| v.into_iter().map(Option::unwrap_or_default).collect()),
        );
        let primary = charges.write(&mut step, &rows, target.format)?;
        self.publish(carrier, target, preset, step, primary)
    }
}

impl Engine<'_> {
    pub(super) fn parquet_rows(
        &self,
        bytes: &[u8],
        mut evidence: Option<&mut Charges>,
    ) -> Result<Rows> {
        let reader = self
            .parquet
            .ok_or("Parquet conversion requires a physical reader")?;
        let table = reader(bytes, self.stop)?;
        let width = table.first().ok_or("missing Parquet header")?.len();
        if width == 0 {
            return Err("empty Parquet schema".into());
        }
        if let Some(charges) = evidence.as_mut() {
            charges.charge(report::SCHEMA, "schema", 1, None);
        }
        let mut result = Vec::with_capacity(table.len());
        let mut index = 0;
        for (i, row) in table.into_iter().enumerate() {
            self.stop.check()?;
            if row.len() != width {
                return Err("Parquet row width mismatch".into());
            }
            let mut values = Vec::with_capacity(width);
            for cell in row {
                if i != 0 {
                    index += 1;
                }
                let (text, loss) = match cell {
                    super::ParquetCell::Scalar(value) => (value, None),
                    super::ParquetCell::Null => (String::new(), Some(report::NULL)),
                    super::ParquetCell::List(value) => (value, Some(report::LIST)),
                };
                if let Some(definition) = loss {
                    if i == 0 {
                        return Err("invalid Parquet header".into());
                    }
                    if let Some(charges) = evidence.as_mut() {
                        charges.charge(definition, "cell", index, None);
                    }
                }
                values.push(text);
            }
            result.push(values);
        }
        Ok(result)
    }

    /// Carry the verified Parquet bytes and their readable row view in one unit.
    /// The supplied dataset contains any independently checked semantic projection.
    /// # Errors
    /// Reject ragged records, unrepresentable CSV, invalid datasets and exhausted limits.
    pub fn parquet_records(
        &self,
        source: &[u8],
        rows: &[Vec<String>],
        data: std::sync::Arc<RdfDataset>,
    ) -> Result<Unit> {
        use isotrip_model::Asset;
        check_size(source)?;
        let assets = vec![
            Asset {
                profile: 0,
                media: "application/vnd.apache.parquet".into(),
                source: source.to_vec(),
            },
            Asset {
                profile: 2,
                media: "text/csv".into(),
                source: csv(rows)?.exact()?,
            },
        ];
        Ok(Unit::attach(
            data,
            assets,
            portable_limits().2.unit,
            self.stop,
        )?)
    }
}

fn properties(data: &RdfDataset) -> Vec<String> {
    data.quads()
        .chain(data.reifier_quads())
        .chain(data.annotation_quads())
        .filter_map(|q| match data.resolve(q.p) {
            TermRef::Iri(p) => Some(p),
            _ => None,
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>()
}

// Only select records when the source declares unambiguous object fields.
// Other JSON documents retain the complete assertion export.
fn json_records(bytes: &[u8]) -> Result<Option<Rows>> {
    use isotrip_json::{Kind, Profile, SourceDocument, analyze};
    let doc = analyze(
        SourceDocument {
            id: "urn:isotrip:source",
            bytes,
        },
        &Profile::standard()?,
    )?;
    let mut names = Vec::new();
    let mut rows = Vec::new();
    let mut record = None;
    // Names stay in their escaped pointer form, which is injective, until every
    // record has matched them.
    let mut first = std::collections::BTreeSet::new();
    for (index, value) in doc.values().iter().enumerate() {
        match value.kind() {
            Kind::Array if index == 0 => continue,
            Kind::Object
                if index == 0
                    || value.parent() == Some(0) && doc.values()[0].kind() == Kind::Array =>
            {
                if record.is_some() && rows.last().map(Vec::len) != Some(names.len()) {
                    return Ok(None);
                }
                record = Some(index);
                rows.push(Vec::new());
                continue;
            }
            kind if kind.is_scalar() && record.is_some() && value.parent() == record => {}
            _ => return Ok(None),
        }
        let key = value.path().rsplit('/').next().ok_or("missing JSON key")?;
        if key.is_empty() {
            return Ok(None);
        }
        if rows.len() == 1 {
            if !first.insert(key) {
                return Ok(None);
            }
            names.push(key);
        } else if names.get(value.ordinal()) != Some(&key) {
            return Ok(None);
        }
        let span = value.span();
        let text = if value.kind() == Kind::String {
            let start = span.start.checked_sub(1).ok_or("string start")?;
            let input = bytes.get(start..=span.end).ok_or("string end")?;
            isotrip_value::decode(
                &Json::default(),
                input,
                InputLimits {
                    max_bytes: portable_limits().0.bytes,
                },
            )?
        } else {
            doc.text().get(span).ok_or("invalid JSON span")?.to_owned()
        };
        rows.last_mut().ok_or("missing record")?.push(text);
    }
    if names.is_empty() || rows.last().map(Vec::len) != Some(names.len()) {
        return Ok(None);
    }
    drop(first);
    let header = names
        .into_iter()
        .map(|name| name.replace("~1", "/").replace("~0", "~"))
        .collect();
    rows.insert(0, header);
    Ok(Some(rows))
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
    fn json_limits_cover_repeated_keys_and_escapes() -> Result<()> {
        let rows = [vec!["name"], vec!["a"], vec!["\""]];
        let expected = br#"[{"name":"a"},{"name":"\""}]"#;
        assert_eq!(json(&rows, expected.len())?.bytes, expected);
        assert!(json(&rows, expected.len() - 1).is_err());
        assert!(
            json(&rows, 7)
                .expect_err("repeated name")
                .to_string()
                .contains("header byte limit")
        );
        // A repeated field name writes its last column, and the reopened
        // record lacks the first. An output refusal takes precedence.
        let repeated = [vec!["a", "a"], vec!["1", "2"]];
        assert_eq!(json(&repeated, 11)?.lost, [(1, Some(0))]);
        assert!(json(&repeated, 10).is_err());
        // The loss does not depend on the values: equal cells lose a column
        // too, and each record of the table is charged.
        let equal = [vec!["a", "a"], vec!["1", "1"], vec!["1", "2"]];
        assert_eq!(json(&equal, 64)?.lost, [(1, Some(0)), (2, Some(0))]);
        let distinct = [vec!["a", "b"], vec!["1", "1"]];
        assert_eq!(json(&distinct, 64)?.lost, []);
        // A member that no column accounts for is an excess of its record.
        let fields = ["a"];
        let body = [vec!["1"]];
        let codec = Json::default();
        let extra = br#"[{"a":"1","z":"2"}]"#;
        assert_eq!(check_json(&codec, extra, &fields, &body, 64)?, [(1, None)]);
        Ok(())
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
