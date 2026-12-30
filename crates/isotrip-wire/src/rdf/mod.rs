// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Uncompressed RDF bodies. Keep record placement and transport integrity
//! separate from validating every dictionary entry and occurrence.

#[cfg(test)]
mod tests;

mod dictionary;
mod group;
pub(crate) mod index;
pub(crate) mod prefix;
mod vector;
pub(crate) mod write;

use std::sync::Arc;

use crate::{Cancellation, Code, Decoder, Error, Limits, checkpoint};
use purrdf_core::{RdfDataset, RdfDatasetBuilder, TermId, TermRef, ir::NativeBuildError};
use purrdf_lex::allocation::{Ceiling, Memory, StorageError};

use vector::Located;
pub use write::{RowLayout, encode_rows};

type Buffers<'a> = Memory<'a, Ceiling>;

/// Inclusive limits shared across all RDF bodies in a unit. Replenish no
/// cumulative allowance when starting another epoch or local dictionary.
#[derive(Clone, Copy, Debug)]
pub struct BodyLimits {
    /// Total uncompressed input or encoded output and field operations.
    pub fields: Limits,
    /// Logical term occurrences and expanded UTF-8 bytes across declarations,
    /// triple and datatype references, named graph declarations and rows.
    pub expanded: Limits,
    /// Maximum active wire IDs, counting equal entries separately.
    pub terms: usize,
    /// Maximum nested triple terms. Non-triple terms have depth zero.
    pub depth: usize,
    /// Maximum values in one unsigned vector, including width zero.
    pub vector: usize,
    /// Total row occurrences before set deduplication.
    pub rows: usize,
    /// Total explicit graph declarations before set deduplication.
    pub graphs: usize,
    /// Live buffer ceiling for the native builder, wire table and scratch.
    /// Caller-owned input and encoded output are separate.
    pub memory: usize,
}

/// Exact uncompressed component supplied to [`RdfReader::append`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RdfBody {
    /// Term prelude only, before any other body in this epoch. The caller resolves the enclosing prior.
    Prelude,
    /// DICT body.
    Dictionary,
    /// GRAPH body.
    Graphs,
    /// One BATCH body, without a selector.
    Batch,
}

fn storage(at: usize) -> impl FnOnce(StorageError) -> Error {
    move |error| Error {
        source: Some(std::io::Error::other(error)),
        ..Code::Limit.at(at)
    }
}

fn native(at: usize) -> impl FnOnce(NativeBuildError) -> Error {
    move |error| {
        let code = match error {
            NativeBuildError::Storage(_) => Code::Limit,
            NativeBuildError::Diagnostic(_) => Code::Term,
        };
        Error {
            source: Some(std::io::Error::other(error)),
            ..code.at(at)
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    id: TermId,
    weight: Weight,
}

#[derive(Clone, Copy, Debug)]
struct Weight {
    items: usize,
    bytes: usize,
    depth: usize,
}

impl Weight {
    fn leaf(bytes: usize) -> Self {
        Self {
            items: 1,
            bytes,
            depth: 0,
        }
    }

    fn include(&mut self, child: Self, at: usize) -> Result<(), Error> {
        self.items = self
            .items
            .checked_add(child.items)
            .ok_or_else(|| Code::Limit.at(at))?;
        self.bytes = self
            .bytes
            .checked_add(child.bytes)
            .ok_or_else(|| Code::Limit.at(at))?;
        Ok(())
    }

    fn triple(parts: [Self; 3], at: usize) -> Result<Self, Error> {
        let mut result = Self::leaf(0);
        for part in parts {
            result.include(part, at)?;
            result.depth = result.depth.max(
                part.depth
                    .checked_add(1)
                    .ok_or_else(|| Code::Limit.at(at))?,
            );
        }
        Ok(result)
    }

    fn charge(self, limits: &mut BodyLimits, at: usize) -> Result<(), Error> {
        if self.depth > limits.depth {
            return Err(Code::Limit.at(at));
        }
        limits.expanded.items = limits
            .expanded
            .items
            .checked_sub(self.items)
            .ok_or_else(|| Code::Limit.at(at))?;
        limits.expanded.bytes = limits
            .expanded
            .bytes
            .checked_sub(self.bytes)
            .ok_or_else(|| Code::Limit.at(at))?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Role {
    Name,
    Predicate,
    Object,
}

fn role(term: TermRef<'_>, position: Role, at: usize) -> Result<(), Error> {
    match (position, term) {
        (Role::Object, _) | (_, TermRef::Iri(_)) | (Role::Name, TermRef::Blank { .. }) => Ok(()),
        _ => Err(Code::Term.at(at)),
    }
}

/// Tentative RDF dataset for one unit. Each operation takes ownership so
/// a failed body invalidates the prefix. Only [`Self::finish`] publishes it.
#[derive(Debug)]
#[must_use]
pub struct RdfReader<'a> {
    stop: &'a Cancellation,
    left: BodyLimits,
    builder: RdfDatasetBuilder,
    ids: Vec<Entry>,
    live: usize,
    end: usize,
    started: bool,
    pages: Option<prefix::Pages>,
}

impl<'a> RdfReader<'a> {
    /// Start with no term IDs and a fresh unit blank scope.
    pub fn new(limits: BodyLimits, stop: &'a Cancellation) -> Self {
        Self {
            stop,
            left: limits,
            builder: RdfDatasetBuilder::new(),
            ids: Vec::new(),
            live: 0,
            end: 0,
            started: false,
            pages: None,
        }
    }

    /// Discard active IDs. Preserve declarations, quads, blank identities
    /// and cumulative work charges.
    pub fn reset(mut self) -> Self {
        self.ids.clear();
        self.started = false;
        self
    }

    /// Apply a complete decoded body. Supply its first byte position for
    /// diagnostics. The caller checks record integrity, prior authorization,
    /// mode-specific size ceilings, record placement and reset boundaries.
    ///
    /// # Errors
    /// Rejects malformed fields, invalid terms, references and vector data,
    /// trailing bytes, exceeded limits and cancellation.
    pub fn append(self, kind: RdfBody, data: &[u8], base: usize) -> Result<Self, Error> {
        self.consume(data, base, Some(kind))
    }

    fn consume(mut self, data: &[u8], base: usize, kind: Option<RdfBody>) -> Result<Self, Error> {
        let mut input = Decoder::new(data, base, self.left.fields, self.stop)?;
        if kind == Some(RdfBody::Prelude) && self.started {
            return Err(Code::Order.at(base));
        }
        self.started = true;
        let mut ceiling = Ceiling(self.left.memory);
        let mut mem = Memory::resume(&mut ceiling, self.live);
        if kind != Some(RdfBody::Graphs) {
            self.dictionary(&mut input, kind == Some(RdfBody::Prelude), &mut mem)?;
        }
        if matches!(kind, Some(RdfBody::Batch | RdfBody::Graphs) | None) {
            self.graphs(&mut input, &mut mem)?;
        }
        match kind {
            Some(RdfBody::Batch) => self.rows(&mut input, true, &mut mem)?,
            None => self.rows(&mut input, false, &mut mem)?,
            _ => {}
        }
        self.live = mem.admitted_bytes();
        self.left.fields = input.unspent();
        self.end = input.offset();
        input.finish()?;
        Ok(self)
    }

    /// Freeze the resulting RDF set with empty named graphs retained.
    /// This does not validate enclosing records, assets or bindings.
    ///
    /// # Errors
    /// Returns `E_TERM` on an invalid dataset, `E_LIMIT` on storage
    /// refusal or `E_CANCEL` on cancellation.
    pub fn finish(self) -> Result<Arc<RdfDataset>, Error> {
        checkpoint(self.stop, self.end)?;
        let mut ceiling = Ceiling(self.left.memory);
        let mut mem = Memory::resume(&mut ceiling, self.live);
        mem.release_vec(self.ids).map_err(storage(self.end))?;
        let data = self
            .builder
            .freeze_with_memory(&mut mem)
            .map_err(native(self.end))?;
        checkpoint(self.stop, self.end)?;
        Ok(Arc::new(data))
    }

    fn lookup(&self, r: Located, position: Role) -> Result<Entry, Error> {
        let entry =
            r.id.checked_sub(1)
                .and_then(|n| usize::try_from(n).ok())
                .and_then(|i| self.ids.get(i))
                .ok_or_else(|| Code::Reference.at(r.at))?;
        role(self.builder.resolve(entry.id), position, r.at)?;
        Ok(*entry)
    }

    fn resolve(&mut self, r: Located, position: Role) -> Result<TermId, Error> {
        let entry = self.lookup(r, position)?;
        entry.weight.charge(&mut self.left, r.at)?;
        Ok(entry.id)
    }

    fn graphs(&mut self, input: &mut Decoder<'_, '_>, mem: &mut Buffers<'_>) -> Result<(), Error> {
        let n = input.length(self.left.graphs)?;
        self.left.graphs -= n;
        for _ in 0..n {
            let r = Located::read(input)?;
            let id = self.resolve(r, Role::Name)?;
            if let Some(pages) = &mut self.pages {
                pages.declare(id, r.at);
            }
            self.builder
                .declare_named_graph_with_memory(id, mem)
                .map_err(storage(r.at))?;
        }
        Ok(())
    }

    fn emit(&mut self, [g, s, p, o]: [Located; 4], mem: &mut Buffers<'_>) -> Result<(), Error> {
        let graph = if g.id == 0 {
            None
        } else {
            Some(self.resolve(g, Role::Name)?)
        };
        let subject = self.resolve(s, Role::Name)?;
        if let Some(pages) = &mut self.pages {
            pages.check(&self.builder, subject, graph, s.at, self.stop)?;
        }
        let s = subject;
        let p = self.resolve(p, Role::Predicate)?;
        let object = self.resolve(o, Role::Object)?;
        self.builder
            .push_quad_with_memory(s, p, object, graph, mem)
            .map_err(storage(o.at))?;
        Ok(())
    }

    fn rows(
        &mut self,
        input: &mut Decoder<'_, '_>,
        batch: bool,
        mem: &mut Buffers<'_>,
    ) -> Result<(), Error> {
        let ceiling = if batch {
            self.left.rows.min(self.left.vector)
        } else {
            self.left.rows
        };
        let n = input.length(ceiling)?;
        self.left.rows -= n;
        if batch {
            let graphs = vector::read(input, n, mem)?;
            let subjects = vector::read(input, n, mem)?;
            let predicates = vector::read(input, n, mem)?;
            let objects = vector::read(input, n, mem)?;
            for i in 0..n {
                input.charge(0)?;
                self.emit([graphs[i], subjects[i], predicates[i], objects[i]], mem)?;
            }
            for v in [graphs, subjects, predicates, objects] {
                mem.release_vec(v).map_err(storage(input.offset()))?;
            }
        } else {
            for _ in 0..n {
                self.emit(
                    [
                        Located::read(input)?,
                        Located::read(input)?,
                        Located::read(input)?,
                        Located::read(input)?,
                    ],
                    mem,
                )?;
            }
        }
        Ok(())
    }
}

/// Read one raw Compact Rows body without the selector. Enforce its 65,536
/// byte ceiling. The enclosing Compact payload has its own independent cap.
///
/// # Errors
/// Rejects excessive size or any failure of [`RdfReader::append`] or [`RdfReader::finish`].
pub fn decode_rows(
    data: &[u8],
    base: usize,
    limits: BodyLimits,
    stop: &Cancellation,
) -> Result<Arc<RdfDataset>, Error> {
    if data.len() > crate::COMPACT_LIMIT {
        return Err(Code::Limit.at(base));
    }
    RdfReader::new(limits, stop)
        .consume(data, base, None)?
        .finish()
}
