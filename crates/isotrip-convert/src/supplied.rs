// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The typed adapter for supplied bindings, and the execution of the prepared
//! queries that they select. A host that holds selected bindings from a program
//! it already authenticated fills in [`SuppliedBinding`]; isotrip prepares each
//! source selection once with the `PurRDF` evaluator and runs it under the
//! caller's ceilings and cancellation.

use super::execute::{Execution, Origin, Record, execution};
use super::prepared::{
    Binding, Body, Bound, Column, Flow, MapRefusal, Notes, Overlap, Parts, Prepared, Schema, Select,
};
use super::records::Charges;
use super::{Carrier, Endpoint, Engine, Preset, Result, Unit, View, report};
use isotrip_model::Limits;
use purrdf_core::{FallibleDatasetView, RdfLiteral, SparqlResult, TermValue};
use purrdf_sparql_algebra::{
    Expression, Function, GraphPattern, NodeRef, ProjectionNames, Query, walk_pre_post,
};
use purrdf_sparql_eval::{
    GovernedOutcome, NativeSparqlEngine, PreparedQuery, QueryGovernors, QueryOptions, StopCause,
    StopSignal, TrippedGovernor,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// The ceilings that a prepared query runs under. Each is inclusive, and the
/// evaluator stops at a ceiling before it finishes its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryLimits {
    /// Abstract execution steps.
    pub fuel: u64,
    /// Solutions in the answer.
    pub answers: u64,
    /// Cells of the largest intermediate result.
    pub cells: u64,
}

/// One template of a binding that the caller selected: the output field, the
/// variable that names the record, and the variable that holds its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    /// The output field. Names are unique across the bindings.
    pub field: String,
    /// The variable of the source selection whose IRI names the record.
    pub subject: String,
    /// The variable whose IRI or literal is the value of the field.
    pub value: String,
}

/// Stable spellings admitted for bound cells of a supplied record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RecordValues {
    /// Accept both IRIs and literal lexical forms.
    #[default]
    Text,
    /// Accept only IRIs.
    Iri,
    /// Accept only literal lexical forms.
    Literal,
}

/// Interpretation of the record names and values in one query answer.
/// Blank nodes and triple terms have no record spelling. Unbound values
/// leave a cell absent under every interpretation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordTerms {
    /// Required prefix of each record IRI. An empty prefix accepts every IRI.
    pub subject_prefix: String,
    /// Admitted terms for each bound value.
    pub values: RecordValues,
}

impl RecordTerms {
    fn name<'a>(&self, term: Option<&'a TermValue>) -> Option<&'a str> {
        match term {
            Some(TermValue::Iri(iri)) if iri.starts_with(&self.subject_prefix) => Some(iri),
            _ => None,
        }
    }
}

/// One binding of a program that the host supplies, as the host states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuppliedBinding {
    /// The identity of the binding.
    pub id: String,
    /// The position of the binding among the others. Orders are unique, and
    /// the output columns follow them.
    pub order: usize,
    /// The source selection: a SPARQL `SELECT` query over the selected dataset.
    pub source: String,
    /// The base IRI of the query, when it has relative IRIs.
    pub base: Option<String>,
    /// The template that the program constructs from the selection. It is part
    /// of the identity of the plan.
    pub template: String,
    /// The templates whose values the mapping reads, in column order.
    pub selected: Vec<Selected>,
    /// Admission for every template in this binding.
    pub terms: RecordTerms,
    /// The lossy drops that the program declares.
    pub drops: Vec<String>,
    /// The expressions that the lowering could not preserve. A binding with a
    /// residue is refused: a dropped filter can widen what its source matches.
    pub residue: Vec<String>,
    /// The proof references of the binding. A run returns them unchanged.
    pub proofs: Vec<String>,
    /// The diagnostics of the binding. A run returns them unchanged.
    pub diagnostics: Vec<String>,
}

/// The program that a host supplies: its bindings and everything that a plan
/// binds about its inputs.
#[derive(Debug, Clone, Copy)]
pub struct Supplied<'a> {
    /// The bindings of the program.
    pub bindings: &'a [SuppliedBinding],
    /// The predicates that an input holds.
    pub schema: &'a Schema,
    /// The dataset of the logical unit that the plan reads.
    pub selection: View,
    /// The external packages that an input requires.
    pub dependencies: &'a [[u8; 32]],
    /// The registered record writer.
    pub target: &'a Endpoint,
    /// The authorization of losses under which the plan runs. A run charges
    /// every assertion of the selected dataset as unmapped, an upper bound, so
    /// `Preset::Strict` refuses every dataset that holds an assertion.
    pub preset: Preset,
    /// The ceilings of the matches, cells, text and output that a run builds.
    pub limits: Limits,
    /// The ceilings of the prepared queries.
    pub ceilings: QueryLimits,
    /// The direction. Only [`Flow::Forward`] prepares.
    pub flow: Flow,
}

/// The cancellation token of an engine as the evaluator's stop signal.
#[derive(Debug)]
struct Halt(Arc<super::Cancellation>);

impl StopSignal for Halt {
    fn poll(&self) -> Option<StopCause> {
        self.0.requested().then_some(StopCause::Cancelled)
    }
}

/// One validated solution of a selected template: the record that it names
/// and its value, or `None` when the value is unbound.
pub(super) struct Matched<'a> {
    column: usize,
    row: usize,
    binding: usize,
    subject: &'a str,
    value: Option<Value<'a>>,
}

/// The whole term of a value, its spelling and what that spelling leaves out,
/// borrowed from the answer of a binding. Two values are equal only when their
/// terms are.
#[derive(Clone, Copy)]
struct Value<'a> {
    term: &'a TermValue,
    text: &'a str,
    features: [Option<report::Loss>; 3],
}

impl Engine<'_> {
    /// Prepare the bindings of a supplied program once. Each source selection
    /// is prepared with the evaluator, and its identity, order, template,
    /// selected templates, declared drops, residue, proof references and
    /// diagnostics are bound into the plan.
    ///
    /// Run the plan in an engine made by [`Engine::shared`] whose
    /// [`stop`](Engine::stop) stays on the shared token, so that cancellation
    /// reaches the evaluator.
    ///
    /// # Errors
    /// Refuse a reverse flow, a binding with a lowering residue
    /// ([`MapRefusal::Residue`]), bindings that share an order
    /// ([`MapRefusal::Order`]), an empty or repeated identity or field name, a
    /// source selection that does not parse, is not a SELECT query or calls
    /// `NOW`, `RAND`, `UUID` or `STRUUID`, a selected
    /// template whose variable the selection does not project
    /// ([`MapRefusal::Unprojected`]), and a target other than CSV, JSON, or a typed file. A typed target returns a [`TypedRefusal`](super::TypedRefusal)
    /// as [`Engine::prepare`] states. An engine made by [`Engine::new`] refuses
    /// with [`MapRefusal::Unshared`].
    pub fn prepare_supplied(&self, supplied: &Supplied<'_>) -> Result<Prepared> {
        self.stop.check()?;
        if supplied.flow == Flow::Reverse {
            return Err(MapRefusal::Reverse.into());
        }
        if self.shared.is_none() {
            return Err(MapRefusal::Unshared.into());
        }
        let format = &supplied.target.format;
        let ordered = ordered(supplied.bindings)?;
        let columns: Vec<Column> = ordered
            .iter()
            .flat_map(|b| &b.selected)
            .map(|s| Column::forward(&s.field, &s.value))
            .collect();
        let names: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
        let pins = Some(self.record_pins(format, &columns)?);
        let evaluator = NativeSparqlEngine::new();
        let mut query_bytes = 0;
        let mut counted = BTreeSet::new();
        let mut position = 0;
        let mut bindings = Vec::with_capacity(ordered.len());
        for binding in &ordered {
            let query = selection(&evaluator, binding)?;
            if counted.insert(Arc::as_ptr(&query).addr()) {
                query_bytes += query.retained_size_bytes();
            }
            let templates = binding
                .selected
                .iter()
                .map(|s| {
                    position += 1;
                    (position - 1, s.subject.clone(), s.value.clone())
                })
                .collect();
            bindings.push(Binding {
                id: binding.id.clone(),
                order: binding.order,
                source: binding.source.clone(),
                base: binding.base.clone(),
                template: binding.template.clone(),
                query,
                templates,
                terms: binding.terms.clone(),
            });
        }
        let body = Body::Select(Select {
            names,
            bindings,
            ceilings: supplied.ceilings,
        });
        let table = self.list_table(format, &body);
        let plan = Prepared::seal(
            Parts {
                body,
                bound: Bound {
                    schema: supplied.schema.clone(),
                    selection: supplied.selection,
                    dependencies: super::prepared::dependency_set(supplied.dependencies),
                    preset: supplied.preset,
                    target: supplied.target.clone(),
                    pins,
                    table,
                },
                limits: supplied.limits,
                notes: notes(&ordered),
                overlaps: overlaps(&ordered),
                preparations: 1 + evaluator.plan_cache_stats().misses,
                query_bytes,
            },
            self.stop,
        )?;
        self.prepared.fetch_add(1, Ordering::Relaxed);
        Ok(plan)
    }

    /// Run the prepared queries of a plan under its ceilings and the engine's
    /// cancellation, validate the whole final match, and only then build the
    /// records.
    pub(super) fn run_select<V: FallibleDatasetView>(
        &self,
        plan: &Prepared,
        select: &Select,
        carrier: &Carrier<'_, V>,
        unit: &Unit,
        preset: Preset,
    ) -> Result<Execution> {
        let data = super::carrier::selected(unit, carrier.selection);
        // The matches borrow from the answers, which hold the cells that a
        // selected template reads and live until the writer returns.
        let mut answers = Vec::new();
        answers.resize_with(select.bindings.len(), || None);
        let matched = self.final_match(select, data, plan.limits.items, &mut answers)?;
        let target = &plan.bound.target;
        let typed = target.format.codec().is_some();
        let mut step = self.target_step(&target.format, preset)?;
        step.permit(if typed {
            report::TYPED_FILE
        } else {
            super::execute::TEXT_LOSSES
        });
        let mut charges = Charges::default();
        if !typed {
            charges.charge(report::Loss::Schema, "schema", 1, None);
        }
        charges.assets(carrier.assets.len());
        // A solution does not say which assertions it covers, so every
        // assertion of the selected dataset is charged: an upper bound.
        let assertions = self.assertions(data, plan.limits)?;
        for (index, &(graph, _)) in assertions.sources.iter().enumerate() {
            charges.unmapped(data, "assertion", index + 1, graph);
        }
        charges.empty(data, &assertions.empty);
        let (cells, records) = assemble(plan, select, &matched, &mut charges)?;
        let names: Vec<&str> = select.names.iter().map(String::as_str).collect();
        let primary = if typed {
            self.mapped_file(
                &target.format,
                &cells,
                charges,
                &mut step,
                plan.limits.bytes,
            )?
        } else {
            super::records::mapped_text(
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

    /// Evaluate every binding and validate every value that a selected
    /// template reads, at most `items` of them. Each answer keeps the cells
    /// that a selected template reads and stays in its slot of `answers`, and
    /// the matches borrow from it. No record exists before the last value is
    /// validated.
    pub(super) fn final_match<'a>(
        &self,
        select: &Select,
        data: &Arc<purrdf_core::RdfDataset>,
        items: usize,
        answers: &'a mut [Option<SparqlResult>],
    ) -> Result<Vec<Matched<'a>>> {
        // The evaluator polls the shared pointer and the engine polls `stop`,
        // so a query runs only while both name one token.
        let shared = self
            .shared
            .filter(|shared| std::ptr::eq(Arc::as_ptr(shared), self.stop))
            .ok_or(MapRefusal::Unshared)?;
        let governors = QueryGovernors::UNBOUNDED
            .with_fuel(select.ceilings.fuel)
            .with_max_answers(select.ceilings.answers)
            .with_max_intermediate_cells(select.ceilings.cells)
            .with_stop_signal(Arc::new(Halt(Arc::clone(shared))));
        let evaluator = NativeSparqlEngine::new();
        let mut matched = Vec::new();
        for ((index, binding), slot) in select.bindings.iter().enumerate().zip(answers) {
            self.stop.check()?;
            let outcome = evaluator
                .query_prepared_governed_view(
                    &**data,
                    &binding.query,
                    &[],
                    &QueryOptions::EMPTY,
                    &governors,
                )
                .map_err(|diagnostic| MapRefusal::Evaluation {
                    binding: binding.id.clone(),
                    diagnostic: diagnostic.to_string(),
                })?;
            let mut result = match outcome {
                GovernedOutcome::Complete { result, .. } => result,
                GovernedOutcome::BudgetExhausted(exhausted) => {
                    if matches!(exhausted.tripped, TrippedGovernor::Stopped { .. }) {
                        self.stop.check()?;
                    }
                    return Err(MapRefusal::Budget {
                        binding: binding.id.clone(),
                        ceiling: format!("{:?}", exhausted.tripped),
                    }
                    .into());
                }
            };
            release(binding, &mut result);
            let answer = slot.insert(result);
            validate(index, binding, &select.names, answer, items, &mut matched)?;
        }
        if evaluator.plan_cache_stats().misses != 0 {
            return Err("the evaluator prepared a query while running a prepared plan".into());
        }
        Ok(matched)
    }
}

/// The bindings in order, after the checks that need no evaluator.
fn ordered(bindings: &[SuppliedBinding]) -> Result<Vec<&SuppliedBinding>> {
    if bindings.is_empty() {
        return Err(MapRefusal::NoSource.into());
    }
    let mut ids = BTreeSet::new();
    let mut fields = BTreeSet::new();
    let mut by_order: BTreeMap<usize, Vec<&SuppliedBinding>> = BTreeMap::new();
    for binding in bindings {
        if let Some(refused) = refuse(binding) {
            return Err(refused.into());
        }
        if binding.id.is_empty() || !ids.insert(binding.id.as_str()) {
            return Err(MapRefusal::Declaration(
                "a binding identity is empty or repeated".to_owned(),
            )
            .into());
        }
        for selected in &binding.selected {
            if selected.field.is_empty()
                || selected.subject.is_empty()
                || selected.value.is_empty()
                || !fields.insert(selected.field.as_str())
            {
                return Err(MapRefusal::Declaration(format!(
                    "binding {}: a selected template has an empty name or repeats a field",
                    binding.id
                ))
                .into());
            }
        }
        by_order.entry(binding.order).or_default().push(binding);
    }
    if let Some((&order, tied)) = by_order.iter().find(|(_, tied)| tied.len() > 1) {
        return Err(MapRefusal::Order {
            order,
            bindings: tied.iter().map(|b| b.id.clone()).collect(),
        }
        .into());
    }
    Ok(by_order.into_values().flatten().collect())
}

/// Prepare the source selection of a binding, which must be a SELECT query.
fn selection(
    evaluator: &NativeSparqlEngine,
    binding: &SuppliedBinding,
) -> std::result::Result<Arc<PreparedQuery>, MapRefusal> {
    let declaration = |reason: String| {
        MapRefusal::Declaration(format!(
            "binding {}: the source selection {reason}",
            binding.id
        ))
    };
    let query = evaluator
        .prepare_query(&binding.source, binding.base.as_deref())
        .map_err(|diagnostic| declaration(format!("does not prepare: {diagnostic}")))?;
    let Query::Select { pattern, .. } = query.query() else {
        return Err(declaration("is not a SELECT query".to_owned()));
    };
    if let Some(name) = volatile(pattern) {
        return Err(declaration(format!(
            "calls {name}, whose value differs between two runs over one input"
        )));
    }
    let projected = projection(pattern)
        .ok_or_else(|| declaration("has no projection that a template can read".to_owned()))?;
    for selected in &binding.selected {
        for variable in [&selected.subject, &selected.value] {
            if !projected.iter().any(|name| name.as_str() == variable) {
                return Err(MapRefusal::Unprojected {
                    binding: binding.id.clone(),
                    field: selected.field.clone(),
                    variable: variable.clone(),
                });
            }
        }
    }
    Ok(query)
}

/// The first function in a SELECT pattern whose value differs between two
/// runs over one input, wherever the pattern calls it. Recovery replays a
/// plan and compares the bytes, so no plan may read such a value.
fn volatile(pattern: &GraphPattern) -> Option<&'static str> {
    use purrdf_sparql_algebra::Flow as Walk;
    let mut found = None;
    walk_pre_post(NodeRef::Pattern(pattern), |_, node| {
        if let NodeRef::Expr(Expression::FunctionCall(function, _)) = node {
            found = match function {
                Function::Now => Some("NOW"),
                Function::Rand => Some("RAND"),
                Function::Uuid => Some("UUID"),
                Function::StrUuid => Some("STRUUID"),
                _ => None,
            };
        }
        if found.is_some() {
            Walk::Stop
        } else {
            Walk::Descend
        }
    });
    found
}

/// The variables that a SELECT pattern projects, below its modifiers.
fn projection(pattern: &GraphPattern) -> Option<ProjectionNames<'_>> {
    let mut at = pattern;
    loop {
        if let Some(names) = at.projected_names() {
            return Some(names);
        }
        at = match at {
            GraphPattern::Distinct { inner }
            | GraphPattern::Reduced { inner }
            | GraphPattern::Slice { inner, .. }
            | GraphPattern::OrderBy { inner, .. } => inner,
            _ => return None,
        };
    }
}

fn refuse(binding: &SuppliedBinding) -> Option<MapRefusal> {
    if !binding.residue.is_empty() {
        return Some(MapRefusal::Residue {
            binding: binding.id.clone(),
            expressions: binding.residue.clone(),
        });
    }
    binding
        .selected
        .is_empty()
        .then(|| MapRefusal::Declaration(format!("binding {} selects no template", binding.id)))
}

fn notes(bindings: &[&SuppliedBinding]) -> Vec<Notes> {
    bindings
        .iter()
        .map(|binding| Notes {
            binding: binding.id.clone(),
            proofs: binding.proofs.clone(),
            diagnostics: binding.diagnostics.clone(),
            drops: binding.drops.clone(),
        })
        .collect()
}

/// The bindings that select one source text.
fn overlaps(bindings: &[&SuppliedBinding]) -> Vec<Overlap> {
    let mut sources: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for binding in bindings {
        sources
            .entry(binding.source.as_str())
            .or_default()
            .push(binding.id.clone());
    }
    sources
        .into_iter()
        .filter(|(_, holders)| holders.len() > 1)
        .map(|(source, holders)| Overlap {
            selection: source.to_owned(),
            holders,
        })
        .collect()
}

/// Release every cell of an answer that no selected template of the binding
/// reads, with the name of its variable. The ceilings of the evaluator count
/// cells and not bytes, so such a cell could hold text of any length until the
/// writer returns.
fn release(binding: &Binding, result: &mut SparqlResult) {
    let SparqlResult::Solutions {
        variables, rows, ..
    } = result
    else {
        return;
    };
    let read: Vec<bool> = variables
        .iter()
        .map(|name| {
            binding
                .templates
                .iter()
                .any(|(_, subject, value)| subject == name || value == name)
        })
        .collect();
    if !read.contains(&false) {
        return;
    }
    // A cell beyond the variables has no name, so no template reads it.
    for row in rows.iter_mut() {
        let mut mask = read.iter();
        row.retain(|_| mask.next().is_some_and(|read| *read));
    }
    let mut mask = read.iter();
    variables.retain(|_| mask.next().is_some_and(|read| *read));
}

/// Validate each value of the answer that a selected template reads and keep
/// it with its position. The first malformed value, or the first match beyond
/// `items`, refuses the execution.
fn validate<'a>(
    index: usize,
    binding: &Binding,
    names: &[String],
    result: &'a SparqlResult,
    items: usize,
    matched: &mut Vec<Matched<'a>>,
) -> Result<()> {
    let SparqlResult::Solutions {
        variables, rows, ..
    } = result
    else {
        return Err(MapRefusal::Declaration(format!(
            "binding {}: the source selection is not a SELECT query",
            binding.id
        ))
        .into());
    };
    let malformed = |row: usize, variable: &str, reason: &str| MapRefusal::Malformed {
        binding: binding.id.clone(),
        row,
        variable: variable.to_owned(),
        reason: reason.to_owned(),
    };
    for (column, subject, value) in &binding.templates {
        let at = |name: &str| variables.iter().position(|v| v == name);
        let (Some(subject_at), Some(value_at)) = (at(subject), at(value)) else {
            let missing = if at(subject).is_none() {
                subject
            } else {
                value
            };
            return Err(MapRefusal::Unprojected {
                binding: binding.id.clone(),
                field: names[*column].clone(),
                variable: missing.clone(),
            }
            .into());
        };
        for (number, row) in rows.iter().enumerate() {
            let row_number = number + 1;
            let name = binding
                .terms
                .name(row.get(subject_at).and_then(Option::as_ref))
                .ok_or_else(|| {
                    malformed(
                        row_number,
                        subject,
                        "expected a record IRI with the declared prefix",
                    )
                })?;
            // An unbound value names its record and leaves its cell absent,
            // which the writer reports.
            let value = match row.get(value_at) {
                Some(Some(term)) => Some(
                    binding
                        .terms
                        .values
                        .spell(term)
                        .map_err(|reason| malformed(row_number, value, &reason))?,
                ),
                _ => None,
            };
            if matched.len() >= items {
                return Err("mapped cell limit".into());
            }
            matched.push(Matched {
                column: *column,
                row: row_number,
                binding: index,
                subject: name,
                value,
            });
        }
    }
    Ok(())
}

impl RecordValues {
    fn spell(self, term: &TermValue) -> std::result::Result<Value<'_>, String> {
        match term {
            TermValue::Iri(_) if self == Self::Literal => Err("expected a literal".to_owned()),
            TermValue::Literal { .. } if self == Self::Iri => Err("expected an IRI".to_owned()),
            TermValue::Iri(iri) => Ok(Value {
                term,
                text: iri,
                features: [None; 3],
            }),
            TermValue::Literal {
                lexical_form,
                datatype,
                language,
                direction,
            } => {
                RdfLiteral::validate_components(datatype, language.as_deref(), *direction)
                    .map_err(|error| format!("the literal is malformed: {error}"))?;
                Ok(Value {
                    term,
                    text: lexical_form,
                    features: super::records::literal_features(
                        datatype.as_str() == purrdf_core::datatype::XSD_STRING,
                        language.is_some(),
                        direction.is_some(),
                    ),
                })
            }
            TermValue::Blank { .. } | TermValue::Triple { .. } => {
                Err("a record cell needs a stable IRI or literal spelling".to_owned())
            }
        }
    }
}

type Assembled<'m> = (Vec<Vec<Option<&'m str>>>, Vec<Record>);

/// Group the validated values by record, in ascending subject order, charging
/// what each record and cell loses.
fn assemble<'m>(
    plan: &Prepared,
    select: &Select,
    matched: &'m [Matched<'m>],
    charges: &mut Charges,
) -> Result<Assembled<'m>> {
    let width = select.names.len();
    let mut groups: BTreeMap<&str, Vec<Option<(&Matched<'m>, Value<'m>)>>> = BTreeMap::new();
    let mut remaining = plan.limits.items;
    for found in matched {
        let at = groups.entry(found.subject);
        if matches!(at, std::collections::btree_map::Entry::Vacant(_)) {
            remaining = remaining.checked_sub(width).ok_or("mapped cell limit")?;
        }
        let cells = at.or_insert_with(|| vec![None; width]);
        let Some(value) = found.value else {
            continue;
        };
        // A solution sequence may repeat a term; only a different term
        // conflicts.
        match cells[found.column] {
            None => cells[found.column] = Some((found, value)),
            Some((_, held)) if held.term == value.term => {}
            Some((held, _)) => {
                return Err(MapRefusal::Multiple {
                    field: select.names[found.column].clone(),
                    graph: None,
                    subject: found.subject.to_owned(),
                    first: held.row,
                    second: found.row,
                }
                .into());
            }
        }
    }
    // One copy of each identity serves every cell that its binding fills.
    let ids: Vec<Arc<str>> = select
        .bindings
        .iter()
        .map(|binding| Arc::from(binding.id.as_str()))
        .collect();
    let mut texts = Vec::with_capacity(groups.len());
    let mut records = Vec::with_capacity(groups.len());
    for (r, (subject, cells)) in groups.into_iter().enumerate() {
        charges.charge(report::Loss::Identity, "record", r + 1, None);
        let mut row = Vec::with_capacity(width);
        let mut origins = Vec::with_capacity(width);
        for (c, cell) in cells.into_iter().enumerate() {
            if let Some((held, value)) = cell {
                charges.cell(r * width + c + 1, value.features);
                row.push(Some(value.text));
                origins.push(Some(Origin::Solution {
                    binding: Arc::clone(&ids[held.binding]),
                    row: held.row,
                }));
            } else {
                row.push(None);
                origins.push(None);
            }
        }
        texts.push(row);
        records.push(Record {
            graph: None,
            subject: subject.to_owned(),
            cells: origins,
        });
    }
    Ok((texts, records))
}
