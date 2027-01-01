// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Preparation and direct execution of declared mappings.

use super::prepared::{
    Body, Bound, Column, Direct, Flow, MapRefusal, Mapping, Notes, Overlap, Parts, Planned,
    Prepared, Presented, Read, Schema, Source,
};
use super::records::{Assertions, Charges, mapped_text};
use super::{Carrier, Engine, Preset, Product, Result, Unit, View, correspond, report};
use super::{Field, fields::MOST};
use isotrip_model::Limits;
use purrdf_core::{FallibleDatasetView, RdfDataset, TermRef};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// The source occurrence of one cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// An assertion of the selected dataset, numbered from one in the order of
    /// an Archive. The ledger numbers an `assertion` the same way.
    Assertion(usize),
    /// A solution of a supplied binding, numbered from one in the order of the
    /// answer.
    Solution {
        /// The identity of the binding. The cells that one binding fills
        /// share one copy of it.
        binding: Arc<str>,
        /// The number of the solution.
        row: usize,
    },
}

/// One output record and the source occurrences that filled its cells.
///
/// The ledger numbers a `record` and a `cell` in output order: record `n` is
/// `records[n - 1]` and cell `n` is the cell at column `(n - 1) % width` of
/// record `(n - 1) / width`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The graph of the record, or `None` for the default graph.
    pub graph: Option<String>,
    /// The subject that names the record: the subject of its forward
    /// assertions and the object of its reversed ones.
    pub subject: String,
    /// For each output column, the occurrence that filled it. A column that
    /// holds a fixed value or no value has none.
    pub cells: Vec<Option<Origin>>,
}

/// The product of one run of a plan with the evidence of what it selected.
#[derive(Debug)]
pub struct Execution {
    /// The checked primary, its ledger and its witness.
    pub product: Product,
    /// The output records in order, with the source occurrence of each cell.
    /// A fresh plan and a reused plan give equal records for one input.
    pub records: Vec<Record>,
    /// The overlaps of the plan: sources that fill more than one column.
    pub overlaps: Vec<Overlap>,
    /// The proof references, diagnostics and lossy drops of each supplied
    /// binding, unchanged and in binding order. A direct plan has none.
    pub notes: Vec<Notes>,
    /// The identity of the plan that ran.
    pub plan: [u8; 32],
}

/// One cell of a record under construction.
struct Cell<'r> {
    text: Cow<'r, str>,
    origin: Option<usize>,
}

type Group<'r> = Vec<Option<Cell<'r>>>;

impl Engine<'_> {
    /// Prepare a mapping once. Preparation validates the whole declaration,
    /// resolves each column to a source predicate over the schema (running a
    /// selected inference at most once), checks the target and its binding,
    /// finds the overlaps and computes the identity of the plan.
    ///
    /// # Errors
    /// Refuse a reverse flow ([`MapRefusal::Reverse`]), a declaration without a
    /// column that reads the source, an empty, repeated or excessive field, a
    /// binding that names no field, a field with no correspondence or an
    /// ambiguous one, a target other than CSV, JSON, Parquet or Arrow, and an
    /// IRI that the RDF model refuses. A typed target returns a
    /// [`TypedRefusal`](super::TypedRefusal) for an unsupplied direction, a
    /// missing or incompatible binding, columns that differ from the binding's,
    /// a conversion that differs from a column's type and a fixed value that a
    /// column cannot hold. For a CSV or JSON target, a fixed value that the
    /// declared conversion of its column cannot hold, or whose spelling it
    /// would change, is a [`MapRefusal::Declaration`] that names the field and
    /// the reason. A requested inference that fails or is cancelled
    /// returns [`InferenceError`](super::InferenceError).
    pub fn prepare(&self, mapping: &Mapping<'_>) -> Result<Prepared> {
        self.stop.check()?;
        if mapping.flow == Flow::Reverse {
            return Err(MapRefusal::Reverse.into());
        }
        let format = &mapping.target.format;
        let pins = Some(self.record_pins(format, mapping.columns)?);
        let (direct, overlaps) = self.direct(mapping)?;
        let body = Body::Direct(direct);
        let table = self.list_table(format, &body);
        let plan = Prepared::seal(
            Parts {
                body,
                bound: Bound {
                    schema: mapping.schema.clone(),
                    selection: mapping.selection,
                    dependencies: super::prepared::dependency_set(mapping.dependencies),
                    preset: mapping.preset,
                    target: mapping.target.clone(),
                    pins,
                    table,
                },
                limits: mapping.limits,
                notes: Vec::new(),
                overlaps,
                preparations: 1,
                query_bytes: 0,
            },
            self.stop,
        )?;
        self.prepared.fetch_add(1, Ordering::Relaxed);
        Ok(plan)
    }

    fn direct(&self, mapping: &Mapping<'_>) -> Result<(Direct, Vec<Overlap>)> {
        let mut names = BTreeSet::new();
        if mapping.columns.is_empty()
            || mapping.columns.len() > MOST
            || mapping
                .columns
                .iter()
                .any(|c| c.name.is_empty() || !names.insert(c.name.as_str()))
        {
            return Err("invalid field declaration".into());
        }
        let readers: Vec<Field> = mapping
            .columns
            .iter()
            .filter_map(|column| match &column.read {
                Read::Forward { property } | Read::Reverse { property } => Some(Field {
                    name: column.name.clone(),
                    property: property.clone(),
                }),
                Read::Fixed { .. } => None,
            })
            .collect();
        if readers.is_empty() {
            return Err(MapRefusal::NoSource.into());
        }
        let resolved = correspond(
            &mapping.resolution,
            mapping.schema.predicates(),
            &readers,
            self.stop,
        )?;
        let mut resolved = resolved.into_iter();
        let mut columns = Vec::with_capacity(mapping.columns.len());
        for column in mapping.columns {
            let mut predicate = || {
                resolved
                    .next()
                    .and_then(|index| mapping.schema.predicates().get(index))
                    .cloned()
            };
            let source = match &column.read {
                Read::Forward { .. } => Source::Forward(predicate().ok_or("unresolved field")?),
                Read::Reverse { .. } => Source::Reverse(predicate().ok_or("unresolved field")?),
                Read::Fixed { value } => Source::Fixed(value.clone()),
            };
            let planned = planned(column, source);
            // A fixed value has one spelling for every run, so a readable
            // target judges it here.
            if mapping.target.format.codec().is_none() {
                self.fixed(&planned)?;
            }
            columns.push(planned);
        }
        let (lookup, overlaps) = tables(&columns);
        Ok((Direct { columns, lookup }, overlaps))
    }

    /// Judge a fixed value under the declared conversion of its column.
    fn fixed(&self, planned: &Planned) -> Result<()> {
        if let (Source::Fixed(value), Some(convert)) = (&planned.source, &planned.convert)
            && self.stated_list(convert)?.is_none()
        {
            exact(self, convert, value)?.map_err(|reason| {
                MapRefusal::Declaration(format!(
                    "field {}: the declared conversion refuses the fixed value: {reason}",
                    planned.name
                ))
            })?;
        }
        Ok(())
    }

    /// Run a prepared mapping over one input. The input is admitted as
    /// [`Engine::export_view`] states, then compared with what the plan bound
    /// by [`Prepared::check`], then read once. Nothing of the plan is built
    /// again, and no inference runs.
    ///
    /// The run has no reverse operation and takes no decision about
    /// suppression or about which laws are accepted: the plan states its
    /// authorization, and a run under another one is refused.
    ///
    /// # Errors
    /// Refuse a failed or inadmissible view and an exhausted limit as
    /// [`Engine::freeze`] states. Refuse an input that differs from the plan
    /// with a [`Mismatch`](super::Mismatch), and an engine whose typed binding
    /// or whose reading of a text as a list differs from the plan's in the same
    /// way. Refuse a record with two
    /// values for one field, a reversed field over an object that cannot be a
    /// subject and a value that a declared conversion cannot hold, each as a
    /// [`MapRefusal`]. A plan of supplied bindings also refuses an exhausted
    /// ceiling, a failed evaluation and a malformed value anywhere in the final
    /// match as a [`MapRefusal`], and returns the engine's cancellation as an
    /// [`Interrupt`](isotrip_model::Interrupt). It runs only in an engine made
    /// by [`Engine::shared`] whose [`stop`](Engine::stop) names the shared
    /// token, and refuses another with [`MapRefusal::Unshared`]. More matches
    /// than the item limit of the plan, one for each solution that a selected
    /// template reads, are refused as `mapped cell limit`. A typed target also
    /// returns a [`TypedRefusal`](super::TypedRefusal) for a value that its
    /// column cannot hold and for rows, cells or text bytes beyond a ceiling of
    /// the binding, and refuses a file longer than the byte limit of the plan. A loss
    /// that the authorization or the reopened target refuses returns a
    /// [`Refusal`](super::Refusal) with its evidence. A refusal produces no
    /// product.
    pub fn execute<V: FallibleDatasetView>(
        &self,
        plan: &Prepared,
        carrier: &Carrier<'_, V>,
        preset: Preset,
    ) -> Result<Execution> {
        self.stop.check()?;
        self.admit(carrier)?;
        let unit = self.freeze(carrier)?;
        let data = super::carrier::selected(unit, carrier.selection);
        let presented = Presented::new(
            Schema::of(data),
            carrier.selection,
            carrier.dependencies,
            preset,
        );
        self.run(plan, carrier, unit, &presented)
    }

    /// Check an admitted input against the plan and run it.
    pub(super) fn run<V: FallibleDatasetView>(
        &self,
        plan: &Prepared,
        carrier: &Carrier<'_, V>,
        unit: &Unit,
        presented: &Presented,
    ) -> Result<Execution> {
        plan.check(presented)?;
        self.check_binding(plan)?;
        match &plan.body {
            Body::Direct(direct) => self.run_direct(plan, direct, carrier, unit, presented.preset),
            Body::Select(select) => self.run_select(plan, select, carrier, unit, presented.preset),
        }
    }

    fn run_direct<V: FallibleDatasetView>(
        &self,
        plan: &Prepared,
        direct: &Direct,
        carrier: &Carrier<'_, V>,
        unit: &Unit,
        preset: Preset,
    ) -> Result<Execution> {
        let data = super::carrier::selected(unit, carrier.selection);
        let target = &plan.bound.target;
        let typed = target.format.codec().is_some();
        if !typed {
            // The engine that prepared the plan can hold another table definition.
            for planned in &direct.columns {
                self.fixed(planned)?;
            }
        }
        let mut step = self.target_step(&target.format, preset)?;
        step.permit(if typed {
            report::TYPED_FILE
        } else {
            TEXT_LOSSES
        });
        let mut charges = Charges::default();
        if !typed {
            charges.charge(report::Loss::Schema, "schema", 1, None);
        }
        charges.assets(carrier.assets.len());
        let assertions = self.assertions(data, plan.limits)?;
        let groups = self.group(direct, data, &assertions, plan.limits, typed, &mut charges)?;
        charges.empty(data, &assertions.empty);
        let records = groups.iter().map(record).collect();
        let cells: Vec<Vec<Option<&str>>> = groups
            .iter()
            .map(|(_, cells)| {
                cells
                    .iter()
                    .map(|cell| cell.as_ref().map(|c| &*c.text))
                    .collect()
            })
            .collect();
        let names: Vec<&str> = direct.columns.iter().map(|c| c.name.as_str()).collect();
        let primary = if typed {
            self.mapped_file(
                &target.format,
                &cells,
                charges,
                &mut step,
                plan.limits.bytes,
            )?
        } else {
            mapped_text(
                self,
                &target.format,
                &names,
                cells,
                charges,
                &mut step,
                plan.limits,
            )?
        };
        let product = self.publish(carrier, target, preset, step, primary)?;
        Ok(execution(plan, product, records))
    }

    /// Collect the value of each selected assertion by record, and charge what
    /// the records of each assertion lose. A record holds one cell for each
    /// column in declaration order.
    fn group<'r>(
        &self,
        direct: &'r Direct,
        data: &RdfDataset,
        assertions: &'r Assertions<'_>,
        limits: Limits,
        typed: bool,
        charges: &mut Charges,
    ) -> Result<Vec<((&'r str, &'r str), Group<'r>)>> {
        let mut groups: BTreeMap<(&str, &str), Group<'r>> = BTreeMap::new();
        let mut remaining = limits.items;
        for (index, row) in assertions.rows.iter().enumerate().skip(1) {
            self.stop.check()?;
            let (graph, object) = assertions.sources[index - 1];
            let hits = direct.lookup.get(&*row[2]);
            for &(column, reverse) in hits.into_iter().flatten() {
                let planned = &direct.columns[column];
                if reverse
                    && !matches!(
                        data.resolve(object),
                        TermRef::Iri(_) | TermRef::Blank { .. }
                    )
                {
                    return Err(MapRefusal::Reversed {
                        field: planned.name.clone(),
                        assertion: index,
                    }
                    .into());
                }
                let (key, value) = if reverse {
                    (&row[3], &row[1])
                } else {
                    (&row[1], &row[3])
                };
                let at = (&*row[0], &**key);
                if !groups.contains_key(&at) {
                    remaining = remaining
                        .checked_sub(direct.columns.len())
                        .ok_or("mapped cell limit")?;
                    charges.charge(report::Loss::Identity, "record", groups.len() + 1, None);
                }
                let cells = groups.entry(at).or_insert_with(|| fresh(direct));
                let text = converted(self, planned, value, index, typed)?;
                let cell = Cell {
                    text,
                    origin: Some(index),
                };
                if let Some(held) = cells[column].replace(cell) {
                    return Err(MapRefusal::Multiple {
                        field: planned.name.clone(),
                        graph: (!row[0].is_empty()).then(|| row[0].to_string()),
                        subject: key.to_string(),
                        first: held.origin.unwrap_or_default(),
                        second: index,
                    }
                    .into());
                }
            }
            if hits.is_some() {
                charges.carried(data, index, graph, object);
            } else {
                charges.unmapped(data, "assertion", index, graph);
            }
        }
        Ok(groups.into_iter().collect())
    }

    /// Refuse a plan whose target was bound to other pins than this engine's
    /// binding of that target, and one whose lists this engine reads under
    /// another table definition than the plan was prepared with.
    pub(super) fn check_binding(&self, plan: &Prepared) -> Result<()> {
        let format = plan.bound.target.format.clone();
        if plan.bound.pins != self.pins(&format)
            || plan.bound.table != self.list_table(&format, &plan.body)
        {
            return Err(super::Mismatch::Binding { format }.into());
        }
        Ok(())
    }
}

/// Losses a readable mapped record can realize.
pub(super) const TEXT_LOSSES: &[report::Loss] = &[
    report::Loss::Asset,
    report::Loss::Term,
    report::Loss::Datatype,
    report::Loss::Language,
    report::Loss::Direction,
    report::Loss::TripleTerm,
    report::Loss::EmptyGraph,
    report::Loss::Schema,
    report::Loss::Unmapped,
    report::Loss::Missing,
    report::Loss::Identity,
];

impl Engine<'_> {
    /// Project one row per subject and graph through a declared field correspondence.
    /// Fields resolve over the unit's predicates as [`correspond`] states, once,
    /// when the mapping is prepared. Columns follow the declaration order.
    /// Repeated values require a separate aggregation policy and are refused.
    ///
    /// A CSV or JSON target receives readable text, with an absent value as an
    /// empty string. A typed file target is a newly bound typed file: the
    /// engine's declared binding for that codec fixes the column types, and
    /// the fields must name its columns in order. Each value is read as its
    /// column's type, an absent value is a null in a nullable column, and a
    /// value that the type cannot hold exactly is refused.
    ///
    /// This is [`Engine::mapped_view`] over [`Carrier::unit`]: it prepares a
    /// plan for the schema of this unit and runs it once. To run one plan over
    /// several inputs, use [`Engine::prepare`] and [`Engine::execute`].
    /// # Errors
    /// Reject ambiguous values, invalid declarations, unresolved fields, incompatible
    /// targets and strict losses. A requested inference that fails or is cancelled
    /// returns [`InferenceError`](super::InferenceError) and no product. A typed
    /// target also returns a [`TypedRefusal`](super::TypedRefusal) for an
    /// unsupplied direction, a missing or incompatible binding, fields that
    /// differ from the binding's columns, a value that a column cannot hold
    /// and rows, cells or text bytes beyond a ceiling of the binding.
    /// A loss that the preset or the reopened target refuses returns a
    /// [`Refusal`](super::Refusal) with its evidence.
    pub fn mapped(
        &self,
        unit: &Unit,
        resolution: &super::Resolution<'_>,
        fields: &[Field],
        target: &super::Endpoint,
        preset: Preset,
    ) -> Result<Product> {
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
        fields: &[Field],
        target: &super::Endpoint,
        preset: Preset,
    ) -> Result<Product> {
        self.stop.check()?;
        if target.format.codec().is_some() {
            self.writer(&target.format)?;
        }
        self.admit(carrier)?;
        let unit = self.freeze(carrier)?;
        let data = super::carrier::selected(unit, carrier.selection);
        let columns: Vec<Column> = fields.iter().map(Column::from).collect();
        let presented = Presented::new(
            Schema::of(data),
            carrier.selection,
            carrier.dependencies,
            preset,
        );
        let plan = self.prepare(&Mapping {
            columns: &columns,
            resolution: *resolution,
            schema: &presented.schema,
            selection: carrier.selection,
            dependencies: carrier.dependencies,
            target,
            preset,
            limits: self.document,
            flow: Flow::Forward,
        })?;
        Ok(self.run(&plan, carrier, unit, &presented)?.product)
    }

    /// Replay a prepared mapping over the witness of a product and compare the
    /// result with the product. The replay runs the plan forward over the
    /// recovered source, under the authorization and with the dependencies of
    /// the product, and grants no permission to edit the source.
    /// # Errors
    /// Refuse a missing witness, a substituted artifact or a different mapping
    /// result, and propagate every error of [`Engine::execute`].
    pub fn recover_prepared(&self, product: &Product, plan: &Prepared) -> Result<Unit> {
        self.recover_with(product, |unit| {
            let carrier =
                Carrier::unit(unit, product.selection).with_dependencies(&product.dependencies);
            Ok(self.execute(plan, &carrier, product.policy)?.product)
        })
    }

    /// The number of plans that this engine has prepared, directly and through
    /// [`Engine::mapped`].
    #[must_use]
    pub fn preparations(&self) -> u64 {
        self.prepared.load(Ordering::Relaxed)
    }
}

pub(super) fn execution(plan: &Prepared, product: Product, records: Vec<Record>) -> Execution {
    Execution {
        product,
        records,
        overlaps: plan.overlaps().to_vec(),
        notes: plan.notes.clone(),
        plan: plan.identity(),
    }
}

fn planned(column: &Column, source: Source) -> Planned {
    let convert = column.convert.as_ref().map(|kind| isotrip_profile::Field {
        name: column.name.clone(),
        predicate: match &source {
            Source::Forward(p) | Source::Reverse(p) => p.clone(),
            Source::Fixed(_) => String::new(),
        },
        distinction: String::new(),
        nullable: true,
        kind: kind.clone(),
    });
    let declared = match &column.read {
        Read::Forward { property } | Read::Reverse { property } => Some(property.clone()),
        Read::Fixed { .. } => None,
    };
    Planned {
        name: column.name.clone(),
        declared,
        source,
        convert,
    }
}

/// The lookup from a predicate to the columns that read it, and the overlaps:
/// a predicate that two columns read in one direction.
type Tables = (BTreeMap<String, Vec<(usize, bool)>>, Vec<Overlap>);

fn tables(columns: &[Planned]) -> Tables {
    let mut lookup: BTreeMap<String, Vec<(usize, bool)>> = BTreeMap::new();
    let mut readers: BTreeMap<(String, bool), Vec<String>> = BTreeMap::new();
    for (index, column) in columns.iter().enumerate() {
        let (Source::Forward(p) | Source::Reverse(p)) = &column.source else {
            continue;
        };
        let reverse = matches!(column.source, Source::Reverse(_));
        lookup.entry(p.clone()).or_default().push((index, reverse));
        readers
            .entry((p.clone(), reverse))
            .or_default()
            .push(column.name.clone());
    }
    let overlaps = readers
        .into_iter()
        .filter(|(_, holders)| holders.len() > 1)
        .map(|((predicate, reverse), holders)| Overlap {
            selection: if reverse {
                format!("^{predicate}")
            } else {
                predicate
            },
            holders,
        })
        .collect();
    (lookup, overlaps)
}

/// The cells of a new record: the fixed values, and nothing else.
fn fresh(direct: &Direct) -> Group<'_> {
    direct
        .columns
        .iter()
        .map(|column| match &column.source {
            Source::Fixed(value) => Some(Cell {
                text: Cow::Borrowed(value.as_str()),
                origin: None,
            }),
            _ => None,
        })
        .collect()
}

/// Whether a readable target can hold a value under a conversion. It admits
/// the conversion only when it keeps the spelling of the value, because no
/// registered loss reports a normalized spelling there. The inner result is
/// the verdict on the value.
/// # Errors
/// Refuse cancellation, which gives no verdict.
pub(super) fn exact(
    engine: &Engine<'_>,
    column: &isotrip_profile::Field,
    value: &str,
) -> Result<std::result::Result<(), &'static str>> {
    let digits = engine.physical.digits();
    let spelled = column
        .parse_cell(value, digits, engine.stop)
        .and_then(|cell| column.display_cell(&cell, digits, engine.stop));
    engine.stop.check()?;
    Ok(spelled.and_then(|text| {
        if text == value {
            Ok(())
        } else {
            Err("the type would change the spelling of the value")
        }
    }))
}

/// The text of a value under the declared conversion of its column, which
/// [`exact`] judges for a readable target. A typed target applies the type of
/// its column when it writes the file.
fn converted<'r>(
    engine: &Engine<'_>,
    planned: &Planned,
    value: &'r str,
    assertion: usize,
    typed: bool,
) -> Result<Cow<'r, str>> {
    let Some(column) = planned.convert.as_ref().filter(|_| !typed) else {
        return Ok(Cow::Borrowed(value));
    };
    if engine.stated_list(column)?.is_some() {
        return Ok(Cow::Borrowed(value));
    }
    exact(engine, column, value)?.map_err(|reason| MapRefusal::Conversion {
        field: planned.name.clone(),
        assertion,
        reason,
    })?;
    Ok(Cow::Borrowed(value))
}

fn record(group: &((&str, &str), Group<'_>)) -> Record {
    let ((graph, subject), cells) = group;
    Record {
        graph: (!graph.is_empty()).then(|| (*graph).to_owned()),
        subject: (*subject).to_owned(),
        cells: cells
            .iter()
            .map(|cell| {
                cell.as_ref()
                    .and_then(|c| c.origin)
                    .map(super::execute::Origin::Assertion)
            })
            .collect(),
    }
}
