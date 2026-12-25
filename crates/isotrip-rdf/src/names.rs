// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The rows and labels that RDF text writes for a view.
//!
//! An Archive carries no row kind and labels each blank node by its key: the
//! rank of the node among the terms of the Archive dictionary. The unit read
//! from an Archive therefore holds reifiers and annotations as ordinary rows,
//! and each of its blank nodes under the label of its key. A text writer sorts
//! the rows of each row family by their spelling and writes the families
//! apart. The view that the writer reads holds every row of the dataset once,
//! as an ordinary row, and names each blank node by its key in the dataset that
//! a witness archives, so the unit read back from the witness writes the same
//! text.

use std::{fmt::NumBuffer, num::NonZeroU64};

use isotrip_model::{Budget, datatype_is_implied, unit_blank_label};
use purrdf_core::{
    BlankScope, DatasetView, FastMap, GraphMatch, QuadIds, RdfDataset, RdfStoreCapabilities,
    TermGuard, TermId, TermRef, TermValue,
};
use purrdf_lex::allocation::StorageError;

use super::{Adapter, Cancellation, Error, Interrupt};

/// The key of each blank node that a view holds, in the order that an Archive
/// of the view numbers its dictionary: the number of a node is its rank among
/// the terms that the dictionary holds, ordered by identifier. The pairs are
/// sorted by identifier.
#[derive(Debug)]
pub(super) struct Keys<Id> {
    keys: Vec<(Id, NonZeroU64)>,
}

/// The terms of an Archive dictionary, found from the graph declarations and
/// every row, and each blank node among them.
struct Dictionary<'a, V: DatasetView> {
    data: &'a V,
    budget: Budget<'a>,
    stop: &'a Cancellation,
    /// Every dictionary term reached so far. The flag marks a blank node.
    members: FastMap<V::Id, bool>,
    /// The number of blank nodes among the members.
    blanks: usize,
    /// Terms whose own dependencies are not reached yet. A triple term can nest
    /// without a bound, so the walk keeps this list instead of recursing.
    pending: Vec<V::Id>,
}

impl<V: DatasetView> Dictionary<'_, V> {
    /// Reach `root` and what the dictionary entry of each term needs: the three
    /// parts of a triple term, and the datatype of a literal that has no
    /// language and whose datatype the dictionary does not imply.
    fn reach(&mut self, root: V::Id) -> Result<(), Error> {
        self.pending.try_reserve(1)?;
        self.pending.push(root);
        while let Some(id) = self.pending.pop() {
            self.stop.check()?;
            if self.members.contains_key(&id) {
                continue;
            }
            self.budget.charge(1, 0)?;
            let data = self.data;
            let guard = data.resolve(id).map_err(Error::read)?;
            let blank = match guard.term() {
                TermRef::Blank { .. } => true,
                TermRef::Triple { s, p, o } => {
                    self.pending.try_reserve(3)?;
                    self.pending.extend([s, p, o]);
                    false
                }
                TermRef::Literal {
                    lexical,
                    datatype,
                    language: None,
                    ..
                } => {
                    let named = data.resolve(datatype).map_err(Error::read)?;
                    let TermRef::Iri(iri) = named.term() else {
                        return Err(Error::Term("literal datatype is not an IRI"));
                    };
                    if !datatype_is_implied(iri, lexical) {
                        self.pending.try_reserve(1)?;
                        self.pending.push(datatype);
                    }
                    false
                }
                _ => false,
            };
            self.members
                .try_reserve(1)
                .map_err(|_refused| StorageError::AllocationFailed)?;
            self.members.insert(id, blank);
            self.blanks += usize::from(blank);
        }
        Ok(())
    }
}

impl Adapter<'_> {
    /// Number the blank nodes of a view as an Archive of it would.
    ///
    /// The walk holds one table entry for each dictionary term. The table is
    /// released into a list sorted by identifier, which is released in turn
    /// while the keys are listed, one pair for each blank node.
    pub(super) fn keys<V: DatasetView>(&self, data: &V) -> Result<Keys<V::Id>, Error> {
        let mut walk = Dictionary {
            data,
            budget: self.limits.model.start(self.stop),
            stop: self.stop,
            members: FastMap::default(),
            blanks: 0,
            pending: Vec::new(),
        };
        for graph in data.named_graphs() {
            self.stop.check()?;
            walk.budget.charge(1, 0)?;
            walk.reach(graph)?;
        }
        for row in data
            .quads()
            .chain(data.reifier_quads())
            .chain(data.annotation_quads())
        {
            self.stop.check()?;
            walk.budget.charge(1, 0)?;
            for id in [row.s, row.p, row.o].into_iter().chain(row.g) {
                walk.reach(id)?;
            }
        }
        let Dictionary {
            members, blanks, ..
        } = walk;
        let mut order = Vec::new();
        order.try_reserve_exact(members.len())?;
        order.extend(members);
        order.sort_unstable_by_key(|&(id, _)| id);
        self.stop.check()?;
        let mut keys = Vec::new();
        keys.try_reserve_exact(blanks)?;
        let mut number = NonZeroU64::MIN;
        for (id, blank) in order {
            if blank {
                keys.push((id, number));
            }
            number = number.checked_add(1).ok_or(Interrupt::Items)?;
        }
        Ok(Keys { keys })
    }
}

impl<Id: Ord> Keys<Id> {
    fn get(&self, id: &Id) -> Option<NonZeroU64> {
        let at = self.keys.binary_search_by(|(key, _)| key.cmp(id)).ok()?;
        self.keys.get(at).map(|&(_, number)| number)
    }
}

/// The keys that name the blank nodes of a written view.
pub(super) enum Naming<'a, Id> {
    /// The keys of the identifiers of the view itself.
    Own(Keys<Id>),
    /// The keys of a dataset that holds every blank node of the view, found by
    /// the label and scope of each node.
    Of(&'a RdfDataset, Keys<TermId>),
}

/// The identifiers of a row, in the order of a frozen dataset.
fn order<Id: Copy>(row: &QuadIds<Id>) -> (Id, Id, Id, Option<Id>) {
    (row.s, row.p, row.o, row.g)
}

impl Adapter<'_> {
    /// The reifier and annotation rows of a view that no ordinary row of the
    /// view repeats, each once, in the order of a frozen dataset.
    ///
    /// The list holds the identifiers of those rows and one flag for each
    /// while the ordinary rows are read once.
    pub(super) fn statements<V: DatasetView>(
        &self,
        data: &V,
    ) -> Result<Vec<QuadIds<V::Id>>, Error> {
        let mut rows = Vec::new();
        for row in data.reifier_quads().chain(data.annotation_quads()) {
            self.stop.check()?;
            rows.try_reserve(1)?;
            rows.push(row);
        }
        if rows.is_empty() {
            return Ok(rows);
        }
        rows.sort_unstable_by_key(order);
        rows.dedup_by_key(|row| order(row));
        self.stop.check()?;
        let mut asserted = Vec::new();
        asserted.try_reserve_exact(rows.len())?;
        asserted.resize(rows.len(), false);
        for row in data.quads() {
            self.stop.check()?;
            if let Ok(at) = rows.binary_search_by_key(&order(&row), order)
                && let Some(flag) = asserted.get_mut(at)
            {
                *flag = true;
            }
        }
        let mut flags = asserted.into_iter();
        rows.retain(|_| !flags.next().unwrap_or(false));
        Ok(rows)
    }
}

/// The view that a text writer reads: every row of a view once, as an
/// ordinary row, and each blank node under the label of its key at the default
/// scope. Only the identifiers of the reifier and annotation rows that no
/// ordinary row repeats are copied. Its reifier and annotation families are
/// the empty ones that a view without those families has.
pub(super) struct Presented<'a, V: DatasetView> {
    pub(super) original: &'a V,
    /// The reifier and annotation rows that no ordinary row repeats.
    pub(super) statements: Vec<QuadIds<V::Id>>,
    /// The keys of the blank nodes. A view without a blank node has none.
    pub(super) naming: Option<Naming<'a, V::Id>>,
}

impl<V: DatasetView> Presented<'_, V> {
    /// The key of the blank node `id` with `label` and `scope`.
    fn key(
        naming: &Naming<'_, V::Id>,
        id: V::Id,
        label: &str,
        scope: BlankScope,
    ) -> Option<NonZeroU64> {
        match naming {
            Naming::Own(keys) => keys.get(&id),
            Naming::Of(names, keys) => {
                let value = TermValue::Blank {
                    label: label.to_owned(),
                    scope,
                };
                let Ok(found) = DatasetView::term_id_by_value(*names, &value);
                keys.get(&found?)
            }
        }
    }
}

/// A read of a presented view that failed.
#[derive(Debug, Clone)]
pub(super) enum PresentedError<E> {
    /// The original view failed.
    View(E),
    /// The presented view cannot answer this read.
    Unsupported(&'static str),
}

impl<E: std::fmt::Display> std::fmt::Display for PresentedError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::View(error) => error.fmt(f),
            Self::Unsupported(what) => write!(f, "a written view cannot {what}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for PresentedError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::View(error) => Some(error),
            Self::Unsupported(_) => None,
        }
    }
}

/// A term of a presented view: the term of the original view, or a blank node
/// whose label is its key.
pub(super) enum Guard<'a, V: DatasetView + 'a> {
    Source(V::TermGuard<'a>),
    Blank(String),
}

impl<V: DatasetView> TermGuard<V::Id> for Guard<'_, V> {
    fn term(&self) -> TermRef<'_, V::Id> {
        match self {
            Self::Source(guard) => guard.term(),
            Self::Blank(label) => TermRef::Blank {
                label,
                scope: BlankScope::DEFAULT,
            },
        }
    }
}

impl<V: DatasetView> DatasetView for Presented<'_, V> {
    type Id = V::Id;
    type ReadError = PresentedError<V::ReadError>;
    type TermGuard<'g>
        = Guard<'g, V>
    where
        Self: 'g;
    type ProbePlan = V::ProbePlan;

    fn read_error(&self) -> Option<Self::ReadError> {
        self.original.read_error().map(PresentedError::View)
    }

    fn supports_named_graphs(&self) -> bool {
        self.original.supports_named_graphs()
    }

    fn quads(&self) -> impl Iterator<Item = QuadIds<Self::Id>> + '_ {
        self.original.quads().chain(self.statements.iter().copied())
    }

    fn named_graphs(&self) -> impl Iterator<Item = Self::Id> + '_ {
        self.original.named_graphs()
    }

    fn resolve(&self, id: Self::Id) -> Result<Self::TermGuard<'_>, Self::ReadError> {
        let guard = self.original.resolve(id).map_err(PresentedError::View)?;
        let key = match (&self.naming, guard.term()) {
            (Some(naming), TermRef::Blank { label, scope }) => {
                Some(Self::key(naming, id, label, scope))
            }
            _ => None,
        };
        match key {
            None => Ok(Guard::Source(guard)),
            Some(Some(key)) => {
                let mut digits = NumBuffer::new();
                Ok(Guard::Blank(unit_blank_label(key, &mut digits).to_owned()))
            }
            Some(None) => Err(PresentedError::Unsupported(
                "name a blank node that its naming does not number",
            )),
        }
    }

    fn term_id_by_value(&self, _value: &TermValue) -> Result<Option<Self::Id>, Self::ReadError> {
        Err(PresentedError::Unsupported("look a term up by its value"))
    }

    fn capabilities(&self) -> RdfStoreCapabilities {
        self.original.capabilities()
    }

    fn len_hint(&self) -> Option<u64> {
        self.original.len_hint()
    }

    fn term_count(&self) -> u64 {
        self.original.term_count()
    }

    fn term_bytes_hint(&self) -> Option<u64> {
        self.original.term_bytes_hint()
    }

    fn probe_plan(
        &self,
        s_bound: bool,
        p_bound: bool,
        o_bound: bool,
        g: GraphMatch<Self::Id>,
    ) -> Self::ProbePlan {
        self.original.probe_plan(s_bound, p_bound, o_bound, g)
    }

    fn quads_for_pattern_with_plan(
        &self,
        plan: &Self::ProbePlan,
        s: Option<Self::Id>,
        p: Option<Self::Id>,
        o: Option<Self::Id>,
        g: GraphMatch<Self::Id>,
    ) -> impl Iterator<Item = QuadIds<Self::Id>> + '_ {
        let matches = move |row: &QuadIds<Self::Id>| {
            s.is_none_or(|s| row.s == s)
                && p.is_none_or(|p| row.p == p)
                && o.is_none_or(|o| row.o == o)
                && g.matches(row.g)
        };
        self.original
            .quads_for_pattern_with_plan(plan, s, p, o, g)
            .chain(self.statements.iter().copied().filter(matches))
    }
}
