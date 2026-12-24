// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a view as its assertion set while canonical labelling reads it.
//!
//! The adapter holds no copy of the view. It charges the input limits for
//! each row and term as the labelling reads them, flattens storage roles
//! into assertions and gives every explicit datatype an opaque name.

use std::cell::RefCell;
use std::convert::Infallible;
use std::sync::{Mutex, MutexGuard, PoisonError};

use isotrip_core::{Budget, Cancellation, Interrupt};
use purrdf_core::{
    DatasetView, FallibleDatasetView, GraphMatch, Nested, QuadIds, RdfStoreCapabilities,
    StopSignal, TermGuard, TermRef, TermValue, ViewOperationStatus, ViewTermId,
    canonical_labelling::{
        Labelling, LabellingCapacity, Limit, Scope, ViewError, label_view_with_capacity,
    },
    ir::try_fold_nested_with_memory,
};
use purrdf_lex::allocation::{Memory, Resident, StorageError};

use crate::{ComparisonError, Side};

impl Side {
    fn read(self, source: impl std::error::Error + Send + Sync + 'static) -> ComparisonError {
        ComparisonError::Read {
            side: self,
            source: Box::new(source),
        }
    }
}

pub(super) fn checkpoint<V: FallibleDatasetView>(
    view: &V,
    side: Side,
) -> Result<(), ComparisonError> {
    match view.operation_status() {
        ViewOperationStatus::Ready { .. } => Ok(()),
        ViewOperationStatus::Failed { error, .. } => Err(side.read(error)),
    }
}

/// The stop signal of one comparison: the caller's request, or the first
/// failure either side met while the labelling read it.
#[derive(Debug)]
pub(super) struct Halt<'a> {
    stop: &'a Cancellation,
    failure: Mutex<Option<ComparisonError>>,
}

impl<'a> Halt<'a> {
    pub(super) const fn new(stop: &'a Cancellation) -> Self {
        Self {
            stop,
            failure: Mutex::new(None),
        }
    }

    fn slot(&self) -> MutexGuard<'_, Option<ComparisonError>> {
        self.failure.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // The first failure stands. A later one is its consequence.
    fn fail(&self, error: ComparisonError) {
        self.slot().get_or_insert(error);
    }

    fn failed(&self) -> bool {
        self.slot().is_some()
    }

    fn take(&self) -> Option<ComparisonError> {
        self.slot().take()
    }
}

impl StopSignal for Halt<'_> {
    fn stopped(&self) -> bool {
        self.stop.requested() || self.failed()
    }
}

/// Label the assertion set of `view` under the comparison's shared account.
pub(super) fn label<'s, V: FallibleDatasetView>(
    view: &V,
    side: Side,
    budget: &RefCell<Budget<'s>>,
    halt: &Halt<'s>,
    capacity: &mut LabellingCapacity<'_>,
) -> Result<Labelling<Node<V::Id>>, ComparisonError> {
    budget.borrow_mut().charge(0, 0)?;
    checkpoint(view, side)?;
    view.require_named_graphs().map_err(|e| side.read(e))?;
    if !view.supports_named_graphs() {
        return Err(ComparisonError::GraphsUnavailable(side));
    }
    // A failed iterator can look exhausted. Check the session before
    // accepting even an empty labelling.
    let labelled = view
        .checked_read(|view| {
            let assertions = Assertions {
                view,
                side,
                budget,
                halt,
            };
            label_view_with_capacity(
                &assertions,
                &[],
                Scope::Dataset,
                Limit::ENGINE,
                Some(halt as &dyn StopSignal),
                capacity,
            )
        })
        .map_err(|e| side.read(e))?;
    if let Some(error) = halt.take() {
        return Err(error);
    }
    let labelling = labelled.map_err(|error| match error {
        ViewError::Stopped => ComparisonError::Interrupted(Interrupt::Cancelled),
        other => ComparisonError::Canonical(Box::new(other)),
    })?;
    budget.borrow_mut().charge(0, 0)?;
    checkpoint(view, side)?;
    Ok(labelling)
}

// Prefix every explicit type injectively. Even CDT lexical forms are
// opaque under U.2. Language types are implied.
const OPAQUE: &str = "urn:isotrip:datatype:";

/// A term of the assertion set: a term of the source, or the opaque name
/// that replaces the explicit datatype of a literal.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(super) enum Node<I> {
    Source(I),
    Opaque(I),
}

impl<I: ViewTermId> ViewTermId for Node<I> {
    type JoinKeyAtom = (u8, I::JoinKeyAtom);

    fn encode(self) -> Self::JoinKeyAtom {
        match self {
            Self::Source(id) => (0, id.encode()),
            Self::Opaque(id) => (1, id.encode()),
        }
    }

    fn encode_computed(scratch_index: u32) -> Self::JoinKeyAtom {
        (2, I::encode_computed(scratch_index))
    }
}

/// A resolved term: the source's pin, or an owned opaque datatype name.
pub(super) enum Guard<'a, V: DatasetView + 'a> {
    Source(V::TermGuard<'a>),
    Text(String),
}

impl<V: DatasetView> TermGuard<Node<V::Id>> for Guard<'_, V> {
    fn term(&self) -> TermRef<'_, Node<V::Id>> {
        let term = match self {
            Self::Source(guard) => guard.term(),
            Self::Text(iri) => return TermRef::Iri(iri),
        };
        match term {
            TermRef::Iri(iri) => TermRef::Iri(iri),
            TermRef::Blank { label, scope } => TermRef::Blank { label, scope },
            TermRef::Literal {
                lexical,
                datatype,
                language,
                direction,
            } => TermRef::Literal {
                lexical,
                datatype: if language.is_some() {
                    Node::Source(datatype)
                } else {
                    Node::Opaque(datatype)
                },
                language,
                direction,
            },
            TermRef::Triple { s, p, o } => TermRef::Triple {
                s: Node::Source(s),
                p: Node::Source(p),
                o: Node::Source(o),
            },
        }
    }
}

/// The view as the labelling reads it. Reifier and annotation rows are
/// ordinary assertions here, so the labelling's set of rows merges them
/// with equal rows of any role.
///
/// A failure cannot pass through the labelling unchanged. The adapter
/// records it in [`Halt`], whose signal ends the labelling at its next
/// poll, and answers the read in progress with a placeholder that the
/// caller discards with the labelling.
struct Assertions<'a, 'b, V> {
    view: &'a V,
    side: Side,
    budget: &'a RefCell<Budget<'b>>,
    halt: &'a Halt<'b>,
}

impl<V: DatasetView> Assertions<'_, '_, V> {
    // Charge one row and its terms before the labelling sees it.
    fn admit(&self, row: QuadIds<V::Id>) -> Option<QuadIds<Node<V::Id>>> {
        self.settle(|account| {
            account.charge(1, 0)?;
            for id in [row.s, row.p, row.o].into_iter().chain(row.g) {
                account.occurrence(id)?;
            }
            Ok(())
        })?;
        Some(QuadIds {
            s: Node::Source(row.s),
            p: Node::Source(row.p),
            o: Node::Source(row.o),
            g: row.g.map(Node::Source),
        })
    }

    fn declare(&self, graph: V::Id) -> Option<Node<V::Id>> {
        self.settle(|account| {
            account.charge(1, 0)?;
            account.occurrence(graph)
        })?;
        Some(Node::Source(graph))
    }

    // End the read at the first failure of either side.
    fn settle(
        &self,
        charge: impl FnOnce(&mut Account<'_, '_, V>) -> Result<(), ComparisonError>,
    ) -> Option<()> {
        if self.halt.failed() {
            return None;
        }
        let mut budget = self.budget.borrow_mut();
        let mut account = Account {
            view: self.view,
            side: self.side,
            budget: &mut budget,
        };
        charge(&mut account)
            .map_err(|error| self.halt.fail(error))
            .ok()
    }

    fn opaque(&self, datatype: V::Id) -> String {
        let mut text = String::new();
        let written = match self.view.resolve(datatype) {
            Err(error) => Err(self.side.read(error)),
            Ok(guard) => match guard.term() {
                TermRef::Iri(iri) => text
                    .try_reserve(OPAQUE.len() + iri.len())
                    .map(|()| {
                        text.push_str(OPAQUE);
                        text.push_str(iri);
                    })
                    .map_err(|_refused| ComparisonError::Storage(StorageError::AllocationFailed)),
                _ => Err(ComparisonError::InvalidDatatype(self.side)),
            },
        };
        if let Err(error) = written {
            self.halt.fail(error);
        }
        text
    }
}

impl<V: DatasetView> DatasetView for Assertions<'_, '_, V> {
    type Id = Node<V::Id>;
    type ReadError = Infallible;
    type TermGuard<'g>
        = Guard<'g, V>
    where
        Self: 'g;
    type ProbePlan = ();

    fn quads(&self) -> impl Iterator<Item = QuadIds<Self::Id>> + '_ {
        let view = self.view;
        view.quads()
            .chain(view.reifier_quads())
            .chain(view.annotation_quads())
            .map_while(|row| self.admit(row))
    }

    fn named_graphs(&self) -> impl Iterator<Item = Self::Id> + '_ {
        self.view
            .named_graphs()
            .map_while(|graph| self.declare(graph))
    }

    fn resolve(&self, id: Self::Id) -> Result<Self::TermGuard<'_>, Self::ReadError> {
        Ok(match id {
            Node::Source(id) => match V::resolve(self.view, id) {
                Ok(guard) => Guard::Source(guard),
                Err(error) => {
                    self.halt.fail(self.side.read(error));
                    Guard::Text(String::new())
                }
            },
            Node::Opaque(id) => Guard::Text(self.opaque(id)),
        })
    }

    fn term_id_by_value(&self, value: &TermValue) -> Result<Option<Self::Id>, Self::ReadError> {
        // The labelling looks up the blank nodes it read, which are terms of
        // the source.
        Ok(match self.view.term_id_by_value(value) {
            Ok(id) => id.map(Node::Source),
            Err(error) => {
                self.halt.fail(self.side.read(error));
                None
            }
        })
    }

    fn capabilities(&self) -> RdfStoreCapabilities {
        RdfStoreCapabilities {
            reifiers: false,
            annotations: false,
            ..self.view.capabilities()
        }
    }

    fn probe_plan(
        &self,
        _s_bound: bool,
        _p_bound: bool,
        _o_bound: bool,
        _g: GraphMatch<Self::Id>,
    ) -> Self::ProbePlan {
    }

    fn quads_for_pattern_with_plan(
        &self,
        _plan: &Self::ProbePlan,
        s: Option<Self::Id>,
        p: Option<Self::Id>,
        o: Option<Self::Id>,
        g: GraphMatch<Self::Id>,
    ) -> impl Iterator<Item = QuadIds<Self::Id>> + '_ {
        // The trait requires this method, and the labelling never calls it.
        // Index-free: filter the rows of `quads`, each charged as it is read.
        let bound = [s, p, o];
        self.quads().filter(move |row| {
            g.matches(row.g)
                && bound
                    .into_iter()
                    .zip([row.s, row.p, row.o])
                    .all(|(want, id)| want.is_none_or(|want| want == id))
        })
    }

    fn term_count(&self) -> u64 {
        self.view.term_count()
    }
}

// The input limits as one row or declaration is charged. Each occurrence
// of a term costs one item and its text bytes. A literal adds one item with
// its language bytes, then its datatype bytes. A triple term costs one item
// and its components.
struct Account<'a, 'b, V> {
    view: &'a V,
    side: Side,
    budget: &'a mut Budget<'b>,
}

impl<V: DatasetView> Account<'_, '_, V> {
    fn charge(&mut self, items: usize, bytes: usize) -> Result<(), ComparisonError> {
        Ok(self.budget.charge(items, bytes)?)
    }

    fn occurrence(&mut self, id: V::Id) -> Result<(), ComparisonError> {
        try_fold_nested_with_memory(
            id,
            self,
            |account, node, _| account.enter(node),
            |account, _, (), (), (), _| account.charge(0, 0),
            |_, (), _| {},
            |error, _| ComparisonError::Storage(error),
            &mut Memory::new(&mut Resident),
        )
    }

    fn enter(&mut self, id: V::Id) -> Result<Nested<V::Id, ()>, ComparisonError> {
        self.charge(1, 0)?;
        let view = self.view;
        let guard = view.resolve(id).map_err(|e| self.side.read(e))?;
        match guard.term() {
            TermRef::Iri(iri) => self.charge(0, iri.len())?,
            TermRef::Blank { label, .. } => self.charge(0, label.len())?,
            TermRef::Triple { s, p, o } => return Ok(Nested::Triple(s, p, o)),
            TermRef::Literal {
                lexical,
                datatype,
                language,
                ..
            } => {
                self.charge(0, lexical.len())?;
                self.charge(1, language.map_or(0, str::len))?;
                let dt = view.resolve(datatype).map_err(|e| self.side.read(e))?;
                let TermRef::Iri(iri) = dt.term() else {
                    return Err(ComparisonError::InvalidDatatype(self.side));
                };
                self.charge(0, iri.len())?;
            }
        }
        Ok(Nested::Leaf(()))
    }
}
