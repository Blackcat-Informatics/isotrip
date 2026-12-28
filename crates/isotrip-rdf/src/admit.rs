// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Admission of any dataset view under the interchange grammar and the model limits.

use isotrip_model::{Budget, ComparisonError, Side};
use purrdf_core::{DatasetView, FastMap, FastSet, QuadIds, TermGuard, TermRef, langtag};
use purrdf_lex::allocation::StorageError;

use super::{Adapter, Binding, Cancellation, Error, Interrupt};
use isotrip_format::Feature;

/// The work of one admission. Each distinct term is charged once, when the walk
/// first reaches it, and each row and graph declaration is charged as it is read.
struct Walk<'a, V: DatasetView> {
    data: &'a V,
    binding: Option<&'a Binding>,
    quads: Option<(usize, FastSet<QuadIds<V::Id>>)>,
    budget: Budget<'a>,
    stop: &'a Cancellation,
    /// Every term reached so far. The flag marks a triple term.
    seen: FastMap<V::Id, bool>,
    /// Whether a blank node has been reached.
    blank: bool,
    /// Terms whose components are not all seen yet. A triple term can nest
    /// without a bound, so the walk keeps this list instead of recursing.
    pending: Vec<V::Id>,
}

impl<V: DatasetView> Walk<'_, V> {
    fn row(&mut self, row: QuadIds<V::Id>) -> Result<(), Error> {
        self.stop.check()?;
        if let Some((limit, seen)) = &mut self.quads
            && !seen.contains(&row)
        {
            if seen.len() >= *limit {
                return Err(Interrupt::Items.into());
            }
            seen.try_reserve(1)
                .map_err(|_refused| StorageError::AllocationFailed)?;
            seen.insert(row);
        }
        self.budget.charge(1, 0)?;
        if self.term(row.s)? {
            return Err(Error::Term("subject is a triple term"));
        }
        self.term(row.p)?;
        self.term(row.o)?;
        if let Some(graph) = row.g {
            self.term(graph)?;
        }
        Ok(())
    }

    /// Reach `root` and every component below it. Return whether it is a triple term.
    fn term(&mut self, root: V::Id) -> Result<bool, Error> {
        self.pending.push(root);
        while let Some(&id) = self.pending.last() {
            self.stop.check()?;
            if self.seen.contains_key(&id) {
                self.pending.pop();
                continue;
            }
            let data = self.data;
            let guard = data.resolve(id).map_err(Error::read)?;
            match guard.term() {
                TermRef::Iri(iri) => self.leaf(id, iri.len())?,
                TermRef::Blank { label, .. } => {
                    self.blank = true;
                    self.leaf(id, label.len())?;
                }
                TermRef::Literal {
                    lexical,
                    datatype,
                    language,
                    direction,
                    ..
                } => {
                    if direction.is_some()
                        && let Some(b) = self.binding
                    {
                        b.feature(Feature::LiteralDirection)?;
                    }
                    if let Some(tag) = language
                        && !langtag::is_well_formed(tag)
                    {
                        return Err(Error::Term("invalid BCP 47 language tag"));
                    }
                    if self.seen.contains_key(&datatype) {
                        self.leaf(id, lexical.len() + language.map_or(0, str::len))?;
                    } else {
                        self.pending.push(datatype);
                    }
                }
                TermRef::Triple { s, p, o } => {
                    if let Some(b) = self.binding {
                        b.feature(Feature::TripleTerm)?;
                    }
                    let before = self.pending.len();
                    for part in [s, p, o] {
                        if !self.seen.contains_key(&part) {
                            self.pending.try_reserve(1)?;
                            self.pending.push(part);
                        }
                    }
                    if self.pending.len() == before {
                        if self.seen.get(&s) == Some(&true) {
                            return Err(Error::Term("quoted subject is a triple term"));
                        }
                        self.mark(id, true, 0)?;
                    }
                }
            }
        }
        Ok(self.seen.get(&root) == Some(&true))
    }

    fn leaf(&mut self, id: V::Id, bytes: usize) -> Result<(), Error> {
        self.mark(id, false, bytes)
    }

    fn mark(&mut self, id: V::Id, triple: bool, bytes: usize) -> Result<(), Error> {
        self.budget.charge(1, bytes)?;
        self.seen
            .try_reserve(1)
            .map_err(|_refused| StorageError::AllocationFailed)?;
        self.seen.insert(id, triple);
        self.pending.pop();
        Ok(())
    }
}

impl Adapter<'_> {
    /// Admit a view before any of it is written or retained.
    ///
    /// Charge each distinct term, row and declaration to the model limits. Refuse
    /// a tag that fails BCP 47 well-formedness, a triple term as the subject of a
    /// row or of another triple term, and a view that cannot name its graphs,
    /// because an equality claim over such a view would ignore declarations.
    /// Return whether the view holds a blank node.
    pub(super) fn admit<V: DatasetView>(
        &self,
        data: &V,
        binding: Option<&Binding>,
    ) -> Result<bool, Error> {
        if !data.supports_named_graphs() {
            return Err(Error::Comparison(ComparisonError::GraphsUnavailable(
                Side::Left,
            )));
        }
        let mut graphs = if let Some(b) = binding {
            b.rules()?.graphs_limit as usize
        } else {
            usize::MAX
        };
        let mut walk = Walk {
            data,
            binding,
            // Every occurrence costs a model item. Track distinct quads only
            // when the receiver sets a tighter limit on the assertion union.
            quads: binding
                .map(Binding::rows)
                .filter(|n| *n < self.limits.model.items)
                .map(|n| (n, FastSet::default())),
            budget: self.limits.model.start(self.stop),
            stop: self.stop,
            seen: FastMap::default(),
            blank: false,
            pending: Vec::new(),
        };
        for graph in data.named_graphs() {
            graphs = graphs.checked_sub(1).ok_or(Interrupt::Items)?;
            if let Some(b) = binding {
                b.feature(Feature::NamedGraph)?;
            }
            self.stop.check()?;
            walk.budget.charge(1, 0)?;
            walk.term(graph)?;
        }
        for row in data
            .quads()
            .chain(data.reifier_quads())
            .chain(data.annotation_quads())
        {
            walk.row(row)?;
        }
        Ok(walk.blank)
    }

    /// Charge the size a view reports for itself before a copy reserves storage for it.
    pub(super) fn charge_reported<V: DatasetView>(&self, data: &V) -> Result<(), Error> {
        let terms = usize::try_from(data.term_count()).map_err(|_overflow| Interrupt::Items)?;
        self.limits.model.start(self.stop).charge(terms, 0)?;
        Ok(())
    }
}
