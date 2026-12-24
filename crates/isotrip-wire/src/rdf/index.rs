// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Root-scoped predicate-1 access after complete Archive admission.

use purrdf_core::{RdfDataset, TermRef};
use std::{collections::BTreeMap, ops::Range, sync::Arc};

use super::{Entry, RdfReader};
use crate::{Code, Error, Payload, checkpoint};

/// Record extents and numeric subject/object pairs of one explicit relation.
/// Both ranges are half-open byte positions in the original Archive.
#[derive(Debug)]
pub struct Relation {
    /// GROUP record.
    pub group: Range<usize>,
    /// Immediately following COLUMN record.
    pub column: Range<usize>,
    /// Numeric subject and object IDs, in wire order.
    pub pairs: Vec<(u64, u64)>,
}

/// A complete predicate-1 index for one revision 00 02 Archive.
#[derive(Debug)]
pub struct PredicateIndex {
    root: [u8; 32],
    data: Arc<RdfDataset>,
    ids: Vec<Entry>,
    // Wire ID by term index. Zero marks a term with no wire ID.
    numbers: Vec<u64>,
    relations: BTreeMap<(u64, u64), Relation>,
    iris: usize,
}

/// Borrowed numeric namespace tied to a verified root. IDs are local to this view.
#[derive(Debug, Clone, Copy)]
pub struct PredicateView<'a>(&'a PredicateIndex);

impl PredicateIndex {
    /// Bind a query to the complete root supplied by the caller.
    ///
    /// # Errors
    /// Returns `E_LAYOUT` if the requested root does not match.
    pub fn at_root(&self, root: [u8; 32]) -> Result<PredicateView<'_>, Error> {
        if self.root != root {
            return Err(Code::Layout.at(0));
        }
        Ok(PredicateView(self))
    }
}

impl<'a> PredicateView<'a> {
    /// Largest ID in each dictionary's cumulative range. IRI IDs start at one.
    #[must_use]
    pub fn ranges(self) -> (usize, usize) {
        (self.0.iris, self.0.ids.len())
    }

    /// Resolve an exact IRI in the first dictionary.
    #[must_use]
    pub fn iri(self, spelling: &str) -> Option<u64> {
        self.0.ids[..self.0.iris].iter().position(|entry| {
            matches!(self.0.data.resolve(entry.id), TermRef::Iri(value) if value == spelling)
        }).map(|i| i as u64 + 1)
    }

    /// Resolve a wire ID to a term, or return none for zero or an unknown ID.
    #[must_use]
    pub fn term(self, id: u64) -> Option<TermRef<'a>> {
        let i = usize::try_from(id.checked_sub(1)?).ok()?;
        Some(self.0.data.resolve(self.0.ids.get(i)?.id))
    }

    /// Resolve the three numeric components of a quoted term.
    #[must_use]
    pub fn triple(self, id: u64) -> Option<[u64; 3]> {
        let TermRef::Triple { s, p, o } = self.term(id)? else {
            return None;
        };
        Some([s, p, o].map(|part| self.0.numbers[part.index()]))
    }

    /// Iterate named graphs including those with no explicit assertions.
    /// The default graph is always available as zero.
    pub fn named_graphs(self) -> impl Iterator<Item = u64> + 'a {
        self.0
            .data
            .named_graphs()
            .map(|id| self.0.numbers[id.index()])
    }

    /// Select the explicit relation at one graph and predicate ID.
    /// An absent pair has no explicit rows.
    #[must_use]
    pub fn relation(self, graph: u64, predicate: u64) -> Option<&'a Relation> {
        self.0.relations.get(&(graph, predicate))
    }
}

pub(super) struct Builder {
    iris: usize,
    numbers: Vec<u64>,
    relations: BTreeMap<(u64, u64), Relation>,
}

impl Builder {
    pub(super) fn new(
        reader: &RdfReader<'_>,
        iris: usize,
        records: &[Payload<'_>],
    ) -> Result<Self, Error> {
        let terms = reader.builder.term_count();
        let mut numbers = Vec::new();
        numbers
            .try_reserve_exact(terms)
            .map_err(|_capacity| Code::Limit.at(reader.end))?;
        numbers.resize(terms, 0);
        for (i, entry) in reader.ids.iter().enumerate() {
            checkpoint(reader.stop, reader.end)?;
            let iri = matches!(reader.builder.resolve(entry.id), TermRef::Iri(_));
            let number = &mut numbers[entry.id.index()];
            if iri != (i < iris) || *number != 0 {
                let index = usize::from(i >= iris);
                return Err(Code::Layout.at(records[index].offset).in_record(index));
            }
            *number = i as u64 + 1;
        }
        Ok(Self {
            iris,
            numbers,
            relations: BTreeMap::new(),
        })
    }

    pub(super) fn insert(
        &mut self,
        graph: u64,
        predicate: u64,
        records: &[Payload<'_>],
        at: usize,
        pairs: Vec<(u64, u64)>,
    ) -> Result<(), Error> {
        let end = |i: usize| records[i].offset + records[i].record.stored.len();
        let relation = Relation {
            group: end(at - 1)..end(at),
            column: end(at)..end(at + 1),
            pairs,
        };
        if self
            .relations
            .insert((graph, predicate), relation)
            .is_some()
        {
            return Err(Code::Layout.at(records[at].offset).in_record(at));
        }
        Ok(())
    }

    pub(super) fn finish(
        self,
        root: [u8; 32],
        data: Arc<RdfDataset>,
        ids: Vec<Entry>,
    ) -> PredicateIndex {
        PredicateIndex {
            root,
            data,
            ids,
            numbers: self.numbers,
            relations: self.relations,
            iris: self.iris,
        }
    }
}
