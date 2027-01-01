// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Prepared declared mappings. A [`Mapping`] declares what to read; preparing
//! it yields a [`Prepared`] plan that holds everything that does not depend on
//! an input. An input passes [`Prepared::check`] before the plan runs.

use super::{Endpoint, Field, Format, Preset, Result};
use isotrip_model::Limits;
use isotrip_profile::{Kind, Pin};
use isotrip_rdf::View;
use isotrip_wire::{Encoder, Hex};
use purrdf_core::{RdfDataset, TermRef};
use purrdf_sparql_eval::PreparedQuery;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What one declared column reads from the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// The object of each assertion of the property, for the record that its
    /// subject names.
    Forward {
        /// IRI of the property, resolved like [`Field::property`].
        property: String,
    },
    /// The subject of each assertion of the property, for the record that its
    /// object names. The object must be an IRI or a blank node.
    Reverse {
        /// IRI of the property, resolved like [`Field::property`].
        property: String,
    },
    /// The same text in every record. It reads no source assertion.
    Fixed {
        /// The text of the cell.
        value: String,
    },
}

/// One declared output column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// Output name. Names are unique and nonempty.
    pub name: String,
    /// What the column reads.
    pub read: Read,
    /// The type that each value of a readable target must hold exactly. A
    /// value that the type cannot hold, or whose spelling the type would
    /// change, is refused: a value of an assertion by the run, and a fixed
    /// value by the preparation. A typed target declares its types in its
    /// binding, and a conversion there must equal the type of its column.
    pub convert: Option<Kind>,
}

impl Column {
    /// A column that reads the objects of `property`.
    #[must_use]
    pub fn forward(name: &str, property: &str) -> Self {
        Self::read(
            name,
            Read::Forward {
                property: property.to_owned(),
            },
        )
    }

    /// A column that reads the subjects of `property`.
    #[must_use]
    pub fn reverse(name: &str, property: &str) -> Self {
        Self::read(
            name,
            Read::Reverse {
                property: property.to_owned(),
            },
        )
    }

    /// A column that holds `value` in every record.
    #[must_use]
    pub fn fixed(name: &str, value: &str) -> Self {
        Self::read(
            name,
            Read::Fixed {
                value: value.to_owned(),
            },
        )
    }

    fn read(name: &str, read: Read) -> Self {
        Self {
            name: name.to_owned(),
            read,
            convert: None,
        }
    }

    /// Declare the type that this column's values must hold exactly.
    #[must_use]
    pub fn converting(mut self, kind: Kind) -> Self {
        self.convert = Some(kind);
        self
    }
}

impl From<&Field> for Column {
    fn from(field: &Field) -> Self {
        Self::forward(&field.name, &field.property)
    }
}

/// The direction of a mapping. Execution is forward only: the executor has no
/// reverse operation, and recovering a source grants no permission to edit it.
/// A reverse edit is a separate operation that its own authority admits.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// From the RDF source to the records.
    #[default]
    Forward,
    /// From records back to the source. Every plan refuses it.
    Reverse,
}

/// The predicates that a plan was prepared over: the IRIs of the assertions
/// of one selected dataset, sorted and without repeats.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Schema {
    iris: Vec<String>,
}

impl Schema {
    /// The schema of the given predicate IRIs.
    #[must_use]
    pub fn new<I, S>(predicates: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut all: Vec<String> = predicates.into_iter().map(Into::into).collect();
        all.sort_unstable();
        all.dedup();
        Self { iris: all }
    }

    /// The predicates of every ordinary, reifier and annotation assertion of a
    /// dataset that has an IRI predicate.
    #[must_use]
    pub fn of(data: &RdfDataset) -> Self {
        Self::new(
            data.quads()
                .chain(data.reifier_quads())
                .chain(data.annotation_quads())
                .filter_map(|q| match data.resolve(q.p) {
                    TermRef::Iri(p) => Some(p),
                    _ => None,
                }),
        )
    }

    /// The predicates in ascending order.
    #[must_use]
    pub fn predicates(&self) -> &[String] {
        &self.iris
    }
}

/// A declaration of a mapping from the RDF source to records. Prepare it with
/// [`Engine::prepare`](super::Engine::prepare).
#[derive(Debug, Clone, Copy)]
pub struct Mapping<'a> {
    /// The output columns in order. The first column is the first output
    /// field, whatever the order of the declaration of their sources.
    pub columns: &'a [Column],
    /// How each column finds its source predicate. A selected inference runs
    /// once, at preparation.
    pub resolution: super::Resolution<'a>,
    /// The predicates that the plan accepts. An input holds exactly these.
    pub schema: &'a Schema,
    /// The dataset of the logical unit that the plan reads.
    pub selection: View,
    /// The identifiers of the external packages that an input requires. An
    /// input requires exactly these.
    pub dependencies: &'a [[u8; 32]],
    /// The records to write: a CSV, JSON, typed file target.
    pub target: &'a Endpoint,
    /// The authorization of losses under which the plan runs.
    pub preset: Preset,
    /// The ceilings of the text, rows and output that the plan builds.
    pub limits: Limits,
    /// The direction. Only [`Flow::Forward`] prepares.
    pub flow: Flow,
}

/// Several columns or bindings that read one selection. Each carries the value
/// of every source occurrence; the overlap states the fanout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlap {
    /// The predicate IRI that the columns read, or the source selection that
    /// the bindings share.
    pub selection: String,
    /// The names of the columns, or the identities of the bindings, in
    /// declaration order.
    pub holders: Vec<String>,
}

/// The facts of one input that a plan compares with what it bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presented {
    /// The predicates of the input.
    pub schema: Schema,
    /// The dataset of the logical unit that the input selects.
    pub selection: View,
    /// The external packages that the input requires.
    pub dependencies: Vec<[u8; 32]>,
    /// The authorization of losses that the run asks for.
    pub preset: Preset,
}

impl Presented {
    /// Describe an input dataset: its predicates and the facts that its
    /// carrier states.
    #[must_use]
    pub fn of(
        data: &RdfDataset,
        selection: View,
        dependencies: &[[u8; 32]],
        preset: Preset,
    ) -> Self {
        Self::new(Schema::of(data), selection, dependencies, preset)
    }

    /// Describe an input, ordering its dependencies as a plan does.
    #[must_use]
    pub fn new(schema: Schema, selection: View, dependencies: &[[u8; 32]], preset: Preset) -> Self {
        Self {
            schema,
            selection,
            dependencies: dependency_set(dependencies),
            preset,
        }
    }
}

/// Dependencies in ascending order without repeats, as a plan binds them.
pub(super) fn dependency_set(dependencies: &[[u8; 32]]) -> Vec<[u8; 32]> {
    let mut all = dependencies.to_vec();
    all.sort_unstable();
    all.dedup();
    all
}

/// How an input or the engine differs from what a plan bound. The plan runs
/// no input that differs, and the difference is never reconciled by guessing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mismatch {
    /// The input holds other predicates than the plan.
    Schema {
        /// Predicates of the input that the plan does not hold.
        added: Vec<String>,
        /// Predicates of the plan that the input does not hold.
        removed: Vec<String>,
    },
    /// The input selects another dataset of its logical unit.
    Scope {
        /// The selection that the plan bound.
        bound: View,
        /// The selection that the input has.
        presented: View,
    },
    /// The input requires other external packages than the plan.
    Dependencies {
        /// Packages that the plan bound and the input lacks.
        missing: Vec<[u8; 32]>,
        /// Packages that the input requires and the plan did not bind.
        unexpected: Vec<[u8; 32]>,
    },
    /// The run asks for another authorization of losses.
    Authorization {
        /// The authorization that the plan bound.
        bound: Preset,
        /// The authorization that the run asks for.
        presented: Preset,
    },
    /// The engine holds another binding for the target than the plan, or reads
    /// the lists of the mapping under another table definition.
    Binding {
        /// The target.
        format: Format,
    },
}

fn hexes(packages: &[[u8; 32]]) -> String {
    packages
        .iter()
        .map(|package| Hex(package).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

impl std::fmt::Display for Mismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Schema { added, removed } => write!(
                f,
                "schema changed: the input holds predicates the plan does not ({}) and lacks \
                 predicates the plan holds ({}); prepare a plan for this schema",
                added.join(", "),
                removed.join(", ")
            ),
            Self::Scope { bound, presented } => write!(
                f,
                "scope changed: the plan reads the {bound:?} dataset and the input selects the \
                 {presented:?} dataset; select the dataset the plan bound"
            ),
            Self::Dependencies {
                missing,
                unexpected,
            } => write!(
                f,
                "dependencies changed: the input lacks packages the plan bound ({}) and requires \
                 packages the plan did not bind ({}); prepare a plan for these dependencies",
                hexes(missing),
                hexes(unexpected)
            ),
            Self::Authorization { bound, presented } => write!(
                f,
                "authorization changed: the plan runs under {} and the run asks for {}; prepare a \
                 plan under the authorization to run",
                bound.name(),
                presented.name()
            ),
            Self::Binding { format } => write!(
                f,
                "the {} binding of the engine, or its table definition, is not the one the plan \
                 was prepared with; \
                 prepare the plan again with this engine",
                format.name()
            ),
        }
    }
}

impl std::error::Error for Mismatch {}

/// A declaration, a source or a final match that a mapping refuses. A refusal
/// produces no product.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapRefusal {
    /// A reverse flow was requested. A reverse edit is a separate operation
    /// that its own authority admits, and recovering a source grants no
    /// permission to edit it.
    Reverse,
    /// The declaration has no column that reads the source.
    NoSource,
    /// A record holds two values for one field. Several values need a
    /// separate aggregation policy.
    Multiple {
        /// The output field.
        field: String,
        /// The graph of the record, or `None` for the default graph.
        graph: Option<String>,
        /// The subject of the record.
        subject: String,
        /// The number of the first assertion that filled the field, or of the
        /// solution for a supplied binding.
        first: usize,
        /// The number of the second assertion or solution.
        second: usize,
    },
    /// A reversed field met an assertion whose object cannot be a subject.
    Reversed {
        /// The output field.
        field: String,
        /// The number of the assertion.
        assertion: usize,
    },
    /// A declared conversion cannot hold a value exactly.
    Conversion {
        /// The output field.
        field: String,
        /// The number of the assertion.
        assertion: usize,
        /// Why the type refuses the value.
        reason: &'static str,
    },
    /// A supplied binding carries a lowering residue: expressions that the
    /// lowering could not preserve, so that its source may match more than
    /// the program states.
    Residue {
        /// The identity of the binding.
        binding: String,
        /// The expressions that the lowering dropped.
        expressions: Vec<String>,
    },
    /// Two supplied bindings have one order.
    Order {
        /// The shared order.
        order: usize,
        /// The identities of the bindings.
        bindings: Vec<String>,
    },
    /// The declaration is unusable for another reason.
    Declaration(String),
    /// A value of the final match is malformed. No constructed output is
    /// released.
    Malformed {
        /// The identity of the binding.
        binding: String,
        /// The number of the solution of the binding.
        row: usize,
        /// The variable of the value.
        variable: String,
        /// Why the value is refused.
        reason: String,
    },
    /// The evaluator stopped at a ceiling before the answer was complete.
    Budget {
        /// The identity of the binding.
        binding: String,
        /// The ceiling that stopped it.
        ceiling: String,
    },
    /// The evaluator failed.
    Evaluation {
        /// The identity of the binding.
        binding: String,
        /// The evaluator's diagnostic.
        diagnostic: String,
    },
    /// A selected template reads a variable that the source selection does not
    /// project.
    Unprojected {
        /// The identity of the binding.
        binding: String,
        /// The output field of the template.
        field: String,
        /// The variable, without its sigil.
        variable: String,
    },
    /// A plan of supplied bindings was prepared or run in an engine that cannot
    /// pass its cancellation to the evaluator: an engine made by
    /// [`Engine::new`](super::Engine::new), or a run in an engine whose
    /// [`stop`](super::Engine::stop) no longer names the token that
    /// [`Engine::shared`](super::Engine::shared) received.
    Unshared,
}

impl std::fmt::Display for MapRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Reverse => f.write_str(
                "a mapping runs forward only; a reverse edit is a separate admitted operation, \
                 and recovering a source grants no permission to edit it",
            ),
            Self::NoSource => f.write_str("declare a column that reads the source"),
            Self::Multiple { .. } => f.write_str("multiple values for one mapped field"),
            Self::Reversed { field, assertion } => write!(
                f,
                "field {field} reverses a predicate, but the object of assertion {assertion} is \
                 not an IRI or a blank node"
            ),
            Self::Conversion {
                field,
                assertion,
                reason,
            } => write!(
                f,
                "field {field}, assertion {assertion}: the declared conversion refuses the \
                 value: {reason}"
            ),
            Self::Residue {
                binding,
                expressions,
            } => write!(
                f,
                "binding {binding} has a lowering residue and cannot run: the lowering could not \
                 preserve {}",
                expressions.join("; ")
            ),
            Self::Order { order, bindings } => write!(
                f,
                "bindings {} share the order {order}; give each binding its own order",
                bindings.join(", ")
            ),
            Self::Declaration(reason) => write!(f, "invalid mapping: {reason}"),
            Self::Malformed {
                binding,
                row,
                variable,
                reason,
            } => write!(
                f,
                "binding {binding}, solution {row}, variable {variable}: {reason}; no output was \
                 released"
            ),
            Self::Budget { binding, ceiling } => write!(
                f,
                "binding {binding} stopped at the {ceiling} ceiling before its answer was \
                 complete; raise the ceiling"
            ),
            Self::Evaluation {
                binding,
                diagnostic,
            } => write!(f, "binding {binding} failed to evaluate: {diagnostic}"),
            Self::Unprojected {
                binding,
                field,
                variable,
            } => write!(
                f,
                "binding {binding}, field {field}: the source selection does not project \
                 ?{variable}; project it in the SELECT clause or name a projected variable"
            ),
            Self::Unshared => f.write_str(
                "a plan of supplied bindings runs in an engine made by Engine::shared, which \
                 passes its cancellation to the evaluator; make the engine with a shared token \
                 and leave its stop field on that token",
            ),
        }
    }
}

impl std::error::Error for MapRefusal {}

/// The source of one prepared column.
#[derive(Debug)]
pub(super) enum Source {
    Forward(String),
    Reverse(String),
    Fixed(String),
}

/// One prepared column.
#[derive(Debug)]
pub(super) struct Planned {
    pub(super) name: String,
    /// The property as the column declares it, before its resolution.
    pub(super) declared: Option<String>,
    pub(super) source: Source,
    pub(super) convert: Option<isotrip_profile::Field>,
}

/// The direct executor's tables.
#[derive(Debug)]
pub(super) struct Direct {
    pub(super) columns: Vec<Planned>,
    /// For each resolved predicate, the columns that read it and whether each
    /// reads the subject.
    pub(super) lookup: BTreeMap<String, Vec<(usize, bool)>>,
}

/// One prepared supplied binding.
#[derive(Debug)]
pub(super) struct Binding {
    pub(super) id: String,
    pub(super) order: usize,
    /// The source selection, its base IRI and the construction template, as
    /// the caller supplied them.
    pub(super) source: String,
    pub(super) base: Option<String>,
    pub(super) template: String,
    pub(super) query: Arc<PreparedQuery>,
    /// For each selected template, the output column, the subject variable and
    /// the value variable.
    pub(super) templates: Vec<(usize, String, String)>,
    pub(super) terms: super::RecordTerms,
}

/// The query executor's tables.
#[derive(Debug)]
pub(super) struct Select {
    pub(super) names: Vec<String>,
    pub(super) bindings: Vec<Binding>,
    pub(super) ceilings: super::QueryLimits,
}

/// How a plan produces its records.
#[derive(Debug)]
pub(super) enum Body {
    Direct(Direct),
    Select(Select),
}

/// What a plan binds about its inputs and its target.
#[derive(Debug)]
pub(super) struct Bound {
    pub(super) schema: Schema,
    pub(super) selection: View,
    pub(super) dependencies: Vec<[u8; 32]>,
    pub(super) preset: Preset,
    pub(super) target: Endpoint,
    /// The pins of the binding of a typed target, in postorder.
    pub(super) pins: Option<Vec<Pin>>,
    /// The pin of the table definition, where it decides how the mapping reads
    /// a text as a list.
    pub(super) table: Option<Pin>,
}

/// The notes that one supplied binding declares. A run returns them unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notes {
    /// The identity of the binding.
    pub binding: String,
    /// The proof references of the binding, in its order.
    pub proofs: Vec<String>,
    /// The diagnostics of the binding, in its order.
    pub diagnostics: Vec<String>,
    /// The lossy drops that the binding declares, in its order.
    pub drops: Vec<String>,
}

/// An immutable plan for one declared mapping. It binds the declared columns
/// and their resolution to source predicates, the source schema, the graph
/// selection, the authorized dependencies, the authorization of losses, the
/// target and the resource limits, and carries an identity over all of them.
/// A run passes [`Prepared::check`] with its input and rebuilds nothing of the
/// plan, so the plan is shared by every run and every thread.
///
/// A run makes one comparison of its own output: it reopens a CSV or JSON
/// target and compares each reopened record with the record written, by its
/// text, and it reopens a typed file and compares each cell with the cell
/// written. A typed target holds each value only when the column type parses
/// it exactly, and a witness that the authorization attaches is reopened and
/// compared with the input unit. [`Engine::recover_prepared`](super::Engine::recover_prepared)
/// compares a replay with the product byte for byte. The plan fixes no other
/// comparison, such as an equality of datasets or a law of recovery.
///
/// The plan has no reverse operation. Running it forward over a recovered
/// source never grants permission to edit that source.
#[derive(Debug)]
pub struct Prepared {
    pub(super) body: Body,
    pub(super) bound: Bound,
    pub(super) limits: Limits,
    pub(super) notes: Vec<Notes>,
    overlaps: Vec<Overlap>,
    sealed: Sealed,
}

/// What sealing computed about a plan.
#[derive(Debug, Clone, Copy)]
struct Sealed {
    identity: [u8; 32],
    preparations: u64,
    retained: usize,
}

const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Prepared>();
};

/// What a plan is made of before it is sealed.
pub(super) struct Parts {
    pub(super) body: Body,
    pub(super) bound: Bound,
    pub(super) limits: Limits,
    pub(super) notes: Vec<Notes>,
    pub(super) overlaps: Vec<Overlap>,
    /// Numbers of the declaration and of each prepared query.
    pub(super) preparations: u64,
    /// Bytes that the evaluator retains for the prepared queries.
    pub(super) query_bytes: usize,
}

impl Prepared {
    /// Seal a plan: compute its identity and the bytes that it retains.
    pub(super) fn seal(parts: Parts, stop: &super::Cancellation) -> Result<Self> {
        let Parts {
            body,
            bound,
            limits,
            notes,
            overlaps,
            preparations,
            query_bytes,
        } = parts;
        let identity = identity(&body, &bound, limits, &notes, stop)?;
        #[cfg(test)]
        super::tests::identities::note(identity);
        let mut plan = Self {
            body,
            bound,
            limits,
            notes,
            overlaps,
            sealed: Sealed {
                identity,
                preparations,
                retained: 0,
            },
        };
        plan.sealed.retained = size_of::<Self>() + plan.held() + query_bytes;
        Ok(plan)
    }

    /// The SHA-256 identity of everything the plan binds: the declared
    /// columns and their resolution, the schema, the selection, the
    /// dependencies, the authorization, the target and its binding, the
    /// limits, the direction, and the notes of supplied bindings. A typed
    /// target enters with the pins of its binding. The table definition enters
    /// with its pin only where it decides how the mapping reads a text as a
    /// list. Each layer of the target
    /// enters by the name of its registration alone: the definition that an
    /// engine holds for that name is no part of the identity.
    #[must_use]
    pub const fn identity(&self) -> [u8; 32] {
        self.sealed.identity
    }

    /// The output fields in order.
    #[must_use]
    pub fn fields(&self) -> Vec<&str> {
        match &self.body {
            Body::Direct(direct) => direct.columns.iter().map(|c| c.name.as_str()).collect(),
            Body::Select(select) => select.names.iter().map(String::as_str).collect(),
        }
    }

    /// The predicates that every input of the plan holds.
    #[must_use]
    pub const fn schema(&self) -> &Schema {
        &self.bound.schema
    }

    /// The overlaps that preparation found.
    #[must_use]
    pub fn overlaps(&self) -> &[Overlap] {
        &self.overlaps
    }

    /// How many preparations built the plan: one for its declaration and one
    /// for each query that the evaluator prepared. Running the plan prepares
    /// nothing, so the count never changes.
    #[must_use]
    pub const fn preparations(&self) -> u64 {
        self.sealed.preparations
    }

    /// The bytes that the plan retains: its own structure, the length of every
    /// text and list that it holds, and the evaluator's account of each
    /// distinct prepared query, counted once when bindings share it. These are
    /// logical bytes, without allocator overhead or spare capacity.
    #[must_use]
    pub const fn retained_bytes(&self) -> usize {
        self.sealed.retained
    }

    /// Compare an input with what the plan bound. The checks are separate
    /// from the plan's state and do not change it.
    /// # Errors
    /// Return the first [`Mismatch`] among the schema, the scope, the
    /// dependencies and the authorization.
    pub fn check(&self, input: &Presented) -> std::result::Result<(), Mismatch> {
        let bound = &self.bound;
        let outside = |left: &Schema, right: &Schema| {
            left.predicates()
                .iter()
                .filter(|p| right.predicates().binary_search(p).is_err())
                .cloned()
                .collect::<Vec<_>>()
        };
        let (added, removed) = (
            outside(&input.schema, &bound.schema),
            outside(&bound.schema, &input.schema),
        );
        if !added.is_empty() || !removed.is_empty() {
            return Err(Mismatch::Schema { added, removed });
        }
        if input.selection != bound.selection {
            return Err(Mismatch::Scope {
                bound: bound.selection,
                presented: input.selection,
            });
        }
        let apart = |left: &[[u8; 32]], right: &[[u8; 32]]| {
            left.iter()
                .filter(|d| right.binary_search(d).is_err())
                .copied()
                .collect::<Vec<_>>()
        };
        let (missing, unexpected) = (
            apart(&bound.dependencies, &input.dependencies),
            apart(&input.dependencies, &bound.dependencies),
        );
        if !missing.is_empty() || !unexpected.is_empty() {
            return Err(Mismatch::Dependencies {
                missing,
                unexpected,
            });
        }
        if input.preset != bound.preset {
            return Err(Mismatch::Authorization {
                bound: bound.preset,
                presented: input.preset,
            });
        }
        Ok(())
    }

    fn held(&self) -> usize {
        let body = match &self.body {
            Body::Direct(direct) => {
                direct.columns.iter().map(planned_bytes).sum::<usize>()
                    + direct
                        .lookup
                        .iter()
                        .map(|(predicate, readers)| {
                            size_of::<String>()
                                + predicate.len()
                                + size_of::<Vec<(usize, bool)>>()
                                + readers.len() * size_of::<(usize, bool)>()
                        })
                        .sum::<usize>()
            }
            Body::Select(select) => {
                list_bytes(&select.names) + select.bindings.iter().map(binding_bytes).sum::<usize>()
            }
        };
        let notes = self.notes.iter().map(|note| {
            size_of::<Notes>()
                + note.binding.len()
                + list_bytes(&note.proofs)
                + list_bytes(&note.diagnostics)
                + list_bytes(&note.drops)
        });
        let overlaps = self.overlaps.iter().map(|overlap| {
            size_of::<Overlap>() + overlap.selection.len() + list_bytes(&overlap.holders)
        });
        body + bound_bytes(&self.bound) + notes.sum::<usize>() + overlaps.sum::<usize>()
    }
}

/// The logical bytes of a list of texts: each element and its text.
fn list_bytes(items: &[String]) -> usize {
    items
        .iter()
        .map(|item| size_of::<String>() + item.len())
        .sum()
}

/// The logical bytes of one prepared column, its structure included.
fn planned_bytes(column: &Planned) -> usize {
    let (Source::Forward(text) | Source::Reverse(text) | Source::Fixed(text)) = &column.source;
    let convert = column.convert.as_ref().map_or(0, |field| {
        let labels = match &field.kind {
            Kind::Enum(labels) => list_bytes(labels),
            Kind::Tree(expression) => expression.text().len(),
            _ => 0,
        };
        field.name.len() + field.predicate.len() + field.distinction.len() + labels
    });
    size_of::<Planned>()
        + column.name.len()
        + column.declared.as_ref().map_or(0, String::len)
        + text.len()
        + convert
}

/// The logical bytes of one prepared binding, without its query.
fn binding_bytes(binding: &Binding) -> usize {
    let templates = binding.templates.iter().map(|(_, subject, value)| {
        size_of::<(usize, String, String)>() + subject.len() + value.len()
    });
    size_of::<Binding>()
        + binding.id.len()
        + binding.source.len()
        + binding.base.as_ref().map_or(0, String::len)
        + binding.template.len()
        + binding.terms.subject_prefix.len()
        + templates.sum::<usize>()
}

/// Each target layer binds its registered name in the plan identity.
/// The other fields of the shared registration belong to the catalog.
fn bound_bytes(bound: &Bound) -> usize {
    let text = |pin: &Pin| pin.id.len() + pin.revision.len();
    let pins = bound.pins.as_deref().unwrap_or_default().iter();
    list_bytes(bound.schema.predicates())
        + bound.dependencies.len() * size_of::<[u8; 32]>()
        + bound
            .target
            .layers
            .iter()
            .map(|layer| size_of::<super::Alias>() + layer.name.len())
            .sum::<usize>()
        + pins.map(|pin| size_of::<Pin>() + text(pin)).sum::<usize>()
        // The plan itself holds this pin, so only its text is beside it.
        + bound.table.as_ref().map_or(0, text)
}

fn count(out: &mut Encoder<'_>, n: usize) -> Result<()> {
    out.u(u64::try_from(n)?)?;
    Ok(())
}

fn pin(out: &mut Encoder<'_>, pin: &Pin) -> Result<()> {
    out.t(&pin.id)?;
    out.t(&pin.revision)?;
    out.b(&pin.digest)?;
    Ok(())
}

fn texts(out: &mut Encoder<'_>, items: &[String]) -> Result<()> {
    count(out, items.len())?;
    for item in items {
        out.t(item)?;
    }
    Ok(())
}

fn kind(out: &mut Encoder<'_>, kind: &Kind) -> Result<()> {
    match kind {
        Kind::Text => out.u(0)?,
        Kind::Enum(labels) => {
            out.u(1)?;
            texts(out, labels)?;
        }
        Kind::Scaled { scale, low, high } => {
            out.u(2)?;
            out.u(u64::from(*scale))?;
            out.t(&low.to_string())?;
            out.t(&high.to_string())?;
        }
        Kind::Utc => out.u(3)?,
        Kind::List => out.u(4)?,
        Kind::Instant => out.u(5)?,
        Kind::Tree(expression) => {
            out.u(6)?;
            out.t(expression.text())?;
        }
    }
    Ok(())
}

fn body_identity(out: &mut Encoder<'_>, body: &Body) -> Result<()> {
    match body {
        Body::Direct(direct) => {
            out.u(0)?;
            count(out, direct.columns.len())?;
            for column in &direct.columns {
                out.t(&column.name)?;
                match &column.declared {
                    Some(property) => {
                        out.u(1)?;
                        out.t(property)?;
                    }
                    None => out.u(0)?,
                }
                match &column.source {
                    Source::Forward(p) => {
                        out.u(0)?;
                        out.t(p)?;
                    }
                    Source::Reverse(p) => {
                        out.u(1)?;
                        out.t(p)?;
                    }
                    Source::Fixed(v) => {
                        out.u(2)?;
                        out.t(v)?;
                    }
                }
                match &column.convert {
                    Some(field) => {
                        out.u(1)?;
                        kind(out, &field.kind)?;
                    }
                    None => out.u(0)?,
                }
            }
        }
        Body::Select(select) => {
            out.u(1)?;
            texts(out, &select.names)?;
            for ceiling in [
                select.ceilings.fuel,
                select.ceilings.answers,
                select.ceilings.cells,
            ] {
                out.u(ceiling)?;
            }
            count(out, select.bindings.len())?;
            for binding in &select.bindings {
                out.t(&binding.id)?;
                count(out, binding.order)?;
                out.t(&binding.source)?;
                match &binding.base {
                    Some(base) => {
                        out.u(1)?;
                        out.t(base)?;
                    }
                    None => out.u(0)?,
                }
                out.t(&binding.template)?;
                out.t(&binding.terms.subject_prefix)?;
                out.u(match binding.terms.values {
                    super::RecordValues::Text => 0,
                    super::RecordValues::Iri => 1,
                    super::RecordValues::Literal => 2,
                })?;
                count(out, binding.templates.len())?;
                for (column, subject, value) in &binding.templates {
                    count(out, *column)?;
                    out.t(subject)?;
                    out.t(value)?;
                }
            }
        }
    }
    Ok(())
}

fn identity(
    body: &Body,
    bound: &Bound,
    limits: Limits,
    notes: &[Notes],
    stop: &super::Cancellation,
) -> Result<[u8; 32]> {
    let mut out = Encoder::new(
        Limits {
            items: usize::MAX,
            bytes: usize::MAX,
        },
        stop,
    );
    out.t("isotrip prepared mapping 1")?;
    out.u(0)?;
    out.u(match bound.selection {
        View::Explicit => 0,
        View::Expanded => 1,
    })?;
    out.t(bound.preset.name())?;
    out.t(bound.target.format.name())?;
    count(&mut out, bound.target.layers.len())?;
    for layer in &bound.target.layers {
        out.t(&layer.name)?;
    }
    match &bound.pins {
        Some(pins) => {
            out.u(1)?;
            count(&mut out, pins.len())?;
            for one in pins {
                pin(&mut out, one)?;
            }
        }
        None => out.u(0)?,
    }
    count(&mut out, limits.items)?;
    count(&mut out, limits.bytes)?;
    texts(&mut out, bound.schema.predicates())?;
    count(&mut out, bound.dependencies.len())?;
    for dependency in &bound.dependencies {
        out.b(dependency)?;
    }
    body_identity(&mut out, body)?;
    count(&mut out, notes.len())?;
    for note in notes {
        out.t(&note.binding)?;
        texts(&mut out, &note.proofs)?;
        texts(&mut out, &note.diagnostics)?;
        texts(&mut out, &note.drops)?;
    }
    // Every item above states its length, so the tag cannot continue one. A
    // mapping whose values do not depend on the definition states nothing.
    if let Some(table) = &bound.table {
        out.t("table definition")?;
        pin(&mut out, table)?;
    }
    let bytes = out.finish()?;
    Ok(isotrip_wire::hash(&[&bytes], stop)?)
}
