// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Translate storage roles into the assertion set before canonical labelling.

use isotrip_core::{Budget, Interrupt};
use purrdf_core::{
    DatasetView, FallibleDatasetView, FastMap, Nested, RdfDataset, RdfDatasetBuilder,
    RdfTextDirection, TermGuard, TermId, TermRef, ViewOperationStatus,
    ir::try_fold_nested_with_memory,
};
use purrdf_lex::allocation::{Memory, Resident, StorageError};
use std::sync::Arc;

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

pub(super) fn project<V: FallibleDatasetView>(
    view: &V,
    side: Side,
    budget: &mut Budget<'_>,
) -> Result<Arc<RdfDataset>, ComparisonError> {
    budget.charge(0, 0)?;
    checkpoint(view, side)?;
    view.require_named_graphs().map_err(|e| side.read(e))?;
    if !view.supports_named_graphs() {
        return Err(ComparisonError::GraphsUnavailable(side));
    }
    // A failed iterator can look exhausted. Check the session before
    // publishing even an empty projection.
    let builder = view
        .checked_read(|dataset| {
            let mut projection = Projection {
                view: dataset,
                side,
                budget,
                builder: RdfDatasetBuilder::new(),
                leaves: FastMap::default(),
                datatype: String::new(),
            };
            projection.copy_rows()?;
            Ok::<_, ComparisonError>(projection.builder)
        })
        .map_err(|e| side.read(e))??;
    budget.charge(0, 0)?;
    checkpoint(view, side)?;
    let validated = builder
        .validate()
        .map_err(|source| ComparisonError::InvalidProjection {
            side,
            source: Box::new(source),
        })?;
    budget.charge(0, 0)?;
    Ok(validated.freeze()?)
}

// Prefix every explicit type injectively. Even CDT lexical forms are
// opaque under U.2. Language types are implied.
const OPAQUE: &str = "urn:isotrip:datatype:";

struct Projection<'a, 'stop, V: DatasetView> {
    view: &'a V,
    side: Side,
    budget: &'a mut Budget<'stop>,
    builder: RdfDatasetBuilder,
    // Every projected IRI, blank node and literal by its source ID.
    leaves: FastMap<V::Id, Leaf>,
    // The prefixed datatype of the literal being projected.
    datatype: String,
}

// A projected leaf and the charges of its first visit. Each later visit
// replays them in order: one item, the text bytes and, for a literal, one
// item with the language bytes, then the datatype bytes.
#[derive(Clone, Copy)]
struct Leaf {
    id: TermId,
    text: usize,
    literal: Option<(usize, usize)>,
}

impl Leaf {
    fn replay(self, budget: &mut Budget<'_>) -> Result<TermId, Interrupt> {
        budget.charge(1, 0)?;
        budget.charge(0, self.text)?;
        if let Some((language, datatype)) = self.literal {
            budget.charge(1, language)?;
            budget.charge(0, datatype)?;
        }
        Ok(self.id)
    }
}

impl<V: DatasetView> Projection<'_, '_, V> {
    fn copy_rows(&mut self) -> Result<(), ComparisonError> {
        let view = self.view;
        for graph in view.named_graphs() {
            self.budget.charge(1, 0)?;
            let id = self.term(graph)?;
            self.builder.declare_named_graph(id)?;
        }
        // One builder set deduplicates assertions even across row roles.
        for row in view
            .quads()
            .chain(view.reifier_quads())
            .chain(view.annotation_quads())
        {
            self.budget.charge(1, 0)?;
            let s = self.term(row.s)?;
            let p = self.term(row.p)?;
            let o = self.term(row.o)?;
            let g = row.g.map(|id| self.term(id)).transpose()?;
            self.builder.push_quad(s, p, o, g)?;
        }
        Ok(())
    }

    fn term(&mut self, id: V::Id) -> Result<TermId, ComparisonError> {
        if let Some(&leaf) = self.leaves.get(&id) {
            return Ok(leaf.replay(self.budget)?);
        }
        try_fold_nested_with_memory(
            id,
            self,
            |ctx, node, _| ctx.enter(node),
            |ctx, _, s, p, o, _| {
                ctx.budget.charge(0, 0)?;
                Ok(ctx.builder.intern_triple(s, p, o)?)
            },
            |_, _, _| {},
            |error, _| ComparisonError::Storage(error),
            &mut Memory::new(&mut Resident),
        )
    }

    fn enter(&mut self, id: V::Id) -> Result<Nested<V::Id, TermId>, ComparisonError> {
        if let Some(&leaf) = self.leaves.get(&id) {
            return Ok(Nested::Leaf(leaf.replay(self.budget)?));
        }
        self.budget.charge(1, 0)?;
        let view = self.view;
        let guard = view.resolve(id).map_err(|e| self.side.read(e))?;
        let leaf = match guard.term() {
            TermRef::Iri(iri) => {
                self.budget.charge(0, iri.len())?;
                Leaf {
                    id: self.builder.intern_iri(iri)?,
                    text: iri.len(),
                    literal: None,
                }
            }
            TermRef::Blank { label, scope } => {
                self.budget.charge(0, label.len())?;
                Leaf {
                    id: self.builder.intern_blank(label, scope)?,
                    text: label.len(),
                    literal: None,
                }
            }
            TermRef::Triple { s, p, o } => return Ok(Nested::Triple(s, p, o)),
            TermRef::Literal {
                lexical,
                datatype,
                language,
                direction,
            } => self.literal(lexical, datatype, language, direction)?,
        };
        self.leaves
            .try_reserve(1)
            .map_err(|_refused| StorageError::AllocationFailed)?;
        self.leaves.insert(id, leaf);
        Ok(Nested::Leaf(leaf.id))
    }

    fn literal(
        &mut self,
        lexical: &str,
        datatype: V::Id,
        language: Option<&str>,
        direction: Option<RdfTextDirection>,
    ) -> Result<Leaf, ComparisonError> {
        self.budget.charge(0, lexical.len())?;
        let tag = language.map_or(0, str::len);
        self.budget.charge(1, tag)?;
        let view = self.view;
        let dt = view.resolve(datatype).map_err(|e| self.side.read(e))?;
        let TermRef::Iri(iri) = dt.term() else {
            return Err(ComparisonError::InvalidDatatype(self.side));
        };
        self.budget.charge(0, iri.len())?;
        let datatype = if language.is_none() {
            self.datatype.clear();
            self.datatype
                .try_reserve(OPAQUE.len() + iri.len())
                .map_err(|_refused| StorageError::AllocationFailed)?;
            self.datatype.push_str(OPAQUE);
            self.datatype.push_str(iri);
            Some(self.datatype.as_str())
        } else {
            None
        };
        let live = self.builder.native_buffer_bytes()?;
        let id = self.builder.intern_literal_parts_with_memory(
            lexical,
            datatype,
            language,
            direction,
            &mut Memory::resume(&mut Resident, live),
        )?;
        Ok(Leaf {
            id,
            text: lexical.len(),
            literal: Some((tag, iri.len())),
        })
    }
}
