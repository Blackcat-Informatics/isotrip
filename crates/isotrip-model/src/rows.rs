// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The rows of a dataset in the order that an Archive holds them, stated once
//! for the writer of the Archive, the expansion of a unit and the exports that
//! number their rows and losses.

use purrdf_core::{QuadIds, RdfDataset};

/// The rows of one dataset as an Archive holds them: every row once, as one
/// set, in the order of a frozen dataset, which is by subject, predicate,
/// object and graph identifier.
///
/// An Archive carries no row kind, so it stores a reifier or an annotation as
/// an ordinary row, and the unit read from an Archive holds every row of its
/// dataset in the one family of ordinary rows. The Archive keeps the order of
/// the identifiers of the terms it holds, so the rows of a dataset and those
/// of the unit read back from its Archive come in the same order here. A walk
/// that must give both the same result reads the rows through this type, and
/// does not walk the families of the dataset in turn.
///
/// A dataset that holds ordinary rows only is already in this order. The type
/// then keeps no copy and reads the dataset itself.
#[derive(Debug)]
pub struct ArchiveRows<'a> {
    data: &'a RdfDataset,
    merged: Option<Vec<QuadIds>>,
}

impl<'a> ArchiveRows<'a> {
    /// Gather the rows of `data`. A dataset with reifier or annotation rows
    /// has them merged with its ordinary rows into one sorted list.
    ///
    /// `reserve` makes room for the given number of rows in an empty list
    /// before the first row is read, under the allowance of the caller, and
    /// `checkpoint` runs before each row is read and after the sort.
    ///
    /// # Errors
    /// Returns the first error of `reserve` or `checkpoint`. Both run only when
    /// the dataset holds more than one family of rows.
    pub fn new<E>(
        data: &'a RdfDataset,
        reserve: impl FnOnce(&mut Vec<QuadIds>, usize) -> Result<(), E>,
        mut checkpoint: impl FnMut() -> Result<(), E>,
    ) -> Result<Self, E> {
        if data.rdf_row_count() == data.quad_count() {
            return Ok(Self { data, merged: None });
        }
        let mut rows = Vec::new();
        reserve(&mut rows, data.rdf_row_count())?;
        for row in data
            .quads()
            .chain(data.reifier_quads())
            .chain(data.annotation_quads())
        {
            checkpoint()?;
            rows.push(row);
        }
        rows.sort_unstable_by_key(|row| (row.s, row.p, row.o, row.g));
        rows.dedup();
        checkpoint()?;
        Ok(Self {
            data,
            merged: Some(rows),
        })
    }

    /// Whether the dataset holds reifier or annotation rows, which the list
    /// merges with its ordinary rows. Only then does the order of the list
    /// differ from the order in which the families of the dataset are walked.
    #[must_use]
    pub fn merged(&self) -> bool {
        self.merged.is_some()
    }

    /// Every row once, in the order of an Archive.
    pub fn rows(&self) -> impl Iterator<Item = QuadIds> + '_ {
        let plain = self.merged.is_none().then(|| self.data.quads());
        self.merged
            .iter()
            .flatten()
            .copied()
            .chain(plain.into_iter().flatten())
    }
}
