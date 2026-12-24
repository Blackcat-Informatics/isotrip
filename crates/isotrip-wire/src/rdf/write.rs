// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Emit a single self-contained body from the reachable RDF term closure.

pub(crate) mod archive;

use purrdf_core::{
    QuadIds, RdfDataset, RdfTextDirection, TermId, TermRef,
    datatype::{XSD_INTEGER, XSD_STRING},
    langtag,
};
use purrdf_lex::allocation::{Ceiling, Memory};

use super::{BodyLimits, Buffers, Role, Weight, role, storage, vector};
use crate::{Cancellation, Code, Encoder, Error, checkpoint};

/// Uncompressed row layout. The caller adds selectors or record framing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowLayout {
    /// Dictionary, graph declarations and interleaved U fields, §7.2.
    Rows,
    /// Dictionary, graph declarations and four unsigned vectors, §7.
    Batch,
}

#[derive(Clone, Copy)]
struct Slot {
    number: u64,
    weight: Weight,
}

const PENDING: Slot = Slot {
    number: 0,
    weight: Weight {
        items: 0,
        bytes: 0,
        depth: 0,
    },
};

fn id_at(index: usize) -> Result<TermId, Error> {
    u32::try_from(index)
        .ok()
        .and_then(|n| TermId::from_index(n).ok())
        .ok_or_else(|| Code::Limit.at(0))
}

fn quads(data: &RdfDataset) -> impl Iterator<Item = QuadIds> + '_ {
    data.quads()
        .chain(data.reifier_quads())
        .chain(data.annotation_quads())
}

/// The value of a canonical decimal: no plus sign, no leading zero, no `-0`.
fn integer(lexical: &str) -> Option<i64> {
    let digits = lexical.strip_prefix('-').unwrap_or(lexical);
    if digits.starts_with(['+', '0']) && lexical != "0" {
        return None;
    }
    lexical.parse().ok()
}

struct Writer<'a> {
    data: &'a RdfDataset,
    slots: Vec<Option<Slot>>,
    limits: BodyLimits,
    out: Encoder<'a>,
}

impl Writer<'_> {
    // Dependencies are interned before their users. Walk backwards to include
    // only referenced terms, excluding unused preloads and implicit datatypes.
    fn mark(&mut self, mem: &mut Buffers<'_>) -> Result<(usize, usize), Error> {
        let n = self.data.term_count();
        mem.reserve(&mut self.slots, n).map_err(storage(0))?;
        self.slots.resize(n, None);
        let mut graphs = 0;
        for graph in self.data.named_graphs() {
            self.out.checkpoint()?;
            if graphs >= self.limits.graphs {
                return Err(Code::Limit.at(0));
            }
            graphs += 1;
            self.slots[graph.index()] = Some(PENDING);
        }
        for row in quads(self.data) {
            self.out.checkpoint()?;
            for id in [row.s, row.p, row.o].into_iter().chain(row.g) {
                self.slots[id.index()] = Some(PENDING);
            }
        }
        let mut count = 0;
        for index in (0..n).rev() {
            self.out.checkpoint()?;
            if self.slots[index].is_none() {
                continue;
            }
            if count >= self.limits.terms {
                return Err(Code::Limit.at(0));
            }
            count += 1;
            let mut require = |id: TermId| -> Result<(), Error> {
                if id.index() >= index {
                    return Err(Code::Reference.at(0));
                }
                self.slots[id.index()] = Some(PENDING);
                Ok(())
            };
            match self.data.resolve(id_at(index)?) {
                TermRef::Triple { s, p, o } => {
                    require(s)?;
                    require(p)?;
                    require(o)?;
                }
                TermRef::Literal {
                    lexical,
                    datatype,
                    language: None,
                    ..
                } => {
                    let TermRef::Iri(dt) = self.data.resolve(datatype) else {
                        return Err(Code::Term.at(0));
                    };
                    if dt != XSD_STRING && !(dt == XSD_INTEGER && integer(lexical).is_some()) {
                        require(datatype)?;
                    }
                }
                _ => {}
            }
        }
        Ok((count, graphs))
    }

    fn slot(&self, id: TermId, pos: Role) -> Result<Slot, Error> {
        let at = self.out.bytes.len();
        role(self.data.resolve(id), pos, at)?;
        self.slots[id.index()]
            .filter(|slot| slot.number != 0)
            .ok_or_else(|| Code::Reference.at(at))
    }

    fn dictionary(&mut self, count: usize) -> Result<(), Error> {
        self.out.u(count as u64)?;
        let mut number = 0_u64;
        let mut previous = &[][..];
        for index in 0..self.slots.len() {
            self.out.checkpoint()?;
            if self.slots[index].is_none() {
                continue;
            }
            number += 1;
            let at = self.out.bytes.len();
            let weight = match self.data.resolve(id_at(index)?) {
                TermRef::Iri(iri) => {
                    let weight = Weight::leaf(iri.len());
                    weight.charge(&mut self.limits, at)?;
                    write_iri(&mut self.out, previous, iri)?;
                    previous = iri.as_bytes();
                    weight
                }
                TermRef::Blank { .. } => {
                    let weight = Weight::leaf(number.ilog10() as usize + 1);
                    weight.charge(&mut self.limits, at)?;
                    self.out.put(&[1])?;
                    self.out.u(number)?;
                    weight
                }
                TermRef::Triple { s, p, o } => {
                    let parts = [
                        self.slot(s, Role::Name)?,
                        self.slot(p, Role::Predicate)?,
                        self.slot(o, Role::Object)?,
                    ];
                    let weight = Weight::triple(parts.map(|part| part.weight), at)?;
                    weight.charge(&mut self.limits, at)?;
                    self.out.put(&[4])?;
                    for part in parts {
                        self.out.u(part.number)?;
                    }
                    weight
                }
                TermRef::Literal {
                    datatype,
                    lexical,
                    language,
                    direction,
                } => self.literal(datatype, lexical, language, direction)?,
            };
            self.slots[index] = Some(Slot { number, weight });
        }
        Ok(())
    }

    fn literal(
        &mut self,
        datatype: TermId,
        lexical: &str,
        language: Option<&str>,
        direction: Option<RdfTextDirection>,
    ) -> Result<Weight, Error> {
        let at = self.out.bytes.len();
        let TermRef::Iri(dt) = self.data.resolve(datatype) else {
            return Err(Code::Term.at(at));
        };
        let weight = Weight::literal(lexical, dt, language, at)?;
        weight.charge(&mut self.limits, at)?;
        if let Some(tag) = language {
            if !langtag::is_well_formed(tag) || !langtag::is_identity_folded(tag) {
                return Err(Code::Term.at(at));
            }
            self.out.put(&[3])?;
            self.out.t(tag)?;
            self.out.put(&[match direction {
                None => 0,
                Some(RdfTextDirection::Ltr) => 1,
                Some(RdfTextDirection::Rtl) => 2,
            }])?;
        } else if dt == XSD_STRING {
            self.out.put(&[7])?;
        } else if dt == XSD_INTEGER
            && let Some(n) = integer(lexical)
        {
            self.out.put(&[6])?;
            let bits = u64::from_le_bytes(n.to_le_bytes());
            self.out.u((bits << 1) ^ if n < 0 { u64::MAX } else { 0 })?;
            return Ok(weight);
        } else {
            let slot = self.slot(datatype, Role::Predicate)?;
            self.out.put(&[2])?;
            self.out.u(slot.number)?;
        }
        self.out.t(lexical)?;
        Ok(weight)
    }

    fn number(&mut self, id: TermId, pos: Role) -> Result<u64, Error> {
        let slot = self.slot(id, pos)?;
        slot.weight.charge(&mut self.limits, self.out.bytes.len())?;
        Ok(slot.number)
    }

    fn rows(&mut self, layout: RowLayout, mem: &mut Buffers<'_>) -> Result<(), Error> {
        let n = self.data.rdf_row_count();
        self.out.u(n as u64)?;
        let mut columns: [Vec<u64>; 4] = std::array::from_fn(|_| Vec::new());
        if layout == RowLayout::Batch {
            for column in &mut columns {
                mem.reserve(column, n)
                    .map_err(storage(self.out.bytes.len()))?;
            }
        }
        for row in quads(self.data) {
            self.out.checkpoint()?;
            let ids = [
                row.g.map_or(Ok(0), |g| self.number(g, Role::Name))?,
                self.number(row.s, Role::Name)?,
                self.number(row.p, Role::Predicate)?,
                self.number(row.o, Role::Object)?,
            ];
            if layout == RowLayout::Rows {
                for id in ids {
                    self.out.u(id)?;
                }
            } else {
                for (col, value) in columns.iter_mut().zip(ids) {
                    col.push(value);
                }
            }
        }
        if layout == RowLayout::Batch {
            for column in &columns {
                vector::write(&mut self.out, column)?;
            }
        }
        Ok(())
    }
}

/// The length of the longest common prefix of two byte strings.
fn shared(a: &[u8], b: &[u8]) -> usize {
    let len = a.len().min(b.len());
    let (a, b) = (&a[..len], &b[..len]);
    let (a_words, a_tail) = a.as_chunks::<8>();
    let (b_words, b_tail) = b.as_chunks::<8>();
    for (i, (x, y)) in a_words.iter().zip(b_words).enumerate() {
        let diff = u64::from_le_bytes(*x) ^ u64::from_le_bytes(*y);
        if diff != 0 {
            return i * 8 + (diff.trailing_zeros() / 8) as usize;
        }
    }
    let tail = a_tail.iter().zip(b_tail).take_while(|(x, y)| x == y);
    a_words.len() * 8 + tail.count()
}

fn write_iri(out: &mut Encoder<'_>, previous: &[u8], iri: &str) -> Result<(), Error> {
    let keep = shared(previous, iri.as_bytes());
    if keep >= 2 {
        out.put(&[5])?;
        out.u(keep as u64)?;
        out.b(&iri.as_bytes()[keep..])
    } else {
        out.put(&[0])?;
        out.t(iri)
    }
}

/// Encode the explicit RDF dataset in one independent uncompressed body.
/// Include empty graph names, reifier and annotation assertions. Preserve term
/// spelling and blank identity up to unit-wide renaming. No record framing,
/// payload selector or source assets are included.
///
/// # Errors
/// Returns a diagnostic for inadmissible language tags or RDF roles,
/// missing dependencies, exceeded limits or cancellation. Rows have a
/// 65,536 byte body ceiling. Apply the separate Compact payload ceiling
/// after adding its selector and any compression.
pub fn encode_rows(
    data: &RdfDataset,
    layout: RowLayout,
    mut limits: BodyLimits,
    stop: &Cancellation,
) -> Result<Vec<u8>, Error> {
    checkpoint(stop, 0)?;
    let n = data.rdf_row_count();
    if n > limits.rows || (layout == RowLayout::Batch && n > limits.vector) {
        return Err(Code::Limit.at(0));
    }
    if layout == RowLayout::Rows {
        limits.fields.bytes = limits.fields.bytes.min(65_536);
    }
    let mut ceiling = Ceiling(limits.memory);
    let mut mem = Memory::new(&mut ceiling);
    let mut writer = Writer {
        data,
        slots: Vec::new(),
        limits,
        out: Encoder::new(limits.fields, stop),
    };
    let (terms, graphs) = writer.mark(&mut mem)?;
    writer.dictionary(terms)?;
    writer.out.u(graphs as u64)?;
    for graph in data.named_graphs() {
        let id = writer.number(graph, Role::Name)?;
        writer.out.u(id)?;
    }
    writer.rows(layout, &mut mem)?;
    writer.out.finish()
}
