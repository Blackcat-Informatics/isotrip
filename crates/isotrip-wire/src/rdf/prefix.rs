// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Archive and Stream explicit datasets. Asset records follow this prefix.

use purrdf_core::{RdfDataset, RdfDatasetBuilder, TermId, TermRef};
use std::{collections::BTreeMap, sync::Arc};

use super::{
    BodyLimits, RdfBody, RdfReader,
    index::{Builder, PredicateIndex},
};
use crate::{Cancellation, Code, Error, Payload, hash};

#[derive(Debug)]
pub(super) struct Pages {
    count: u64,
    current: usize,
    // A declaration outside the first bucket is legal only if some page
    // contains a quad in this graph. Keep the first suspect position.
    graphs: BTreeMap<usize, Option<(usize, usize)>>,
    // The subject whose hash already placed it on the current page.
    verified: Option<TermId>,
}

impl Pages {
    pub(super) fn declare(&mut self, name: TermId, at: usize) {
        if self.current != 0 {
            self.graphs
                .entry(name.index())
                .or_insert(Some((self.current, at)));
        }
    }

    pub(super) fn check(
        &mut self,
        builder: &RdfDatasetBuilder,
        subject: TermId,
        graph: Option<TermId>,
        at: usize,
        stop: &Cancellation,
    ) -> Result<(), Error> {
        if self.verified != Some(subject) {
            let TermRef::Iri(iri) = builder.resolve(subject) else {
                return Err(Code::Page.at(at));
            };
            let digest = hash(&[iri.as_bytes()], stop)?;
            let mut first = [0; 8];
            first.copy_from_slice(&digest[..8]);
            if u64::from_be_bytes(first) % self.count != self.current as u64 {
                return Err(Code::Page.at(at));
            }
            self.verified = Some(subject);
        }
        if let Some(g) = graph {
            self.graphs.insert(g.index(), None);
        }
        Ok(())
    }
}

pub(crate) struct Explicit {
    pub(crate) data: Arc<RdfDataset>,
    pub(crate) index: Option<PredicateIndex>,
}

pub(super) fn order(records: &[Payload<'_>], i: usize, stream: bool, kind: u8) -> Error {
    let start = if i == 0 {
        8
    } else {
        let previous = &records[i - 1];
        previous.offset + previous.record.stored.len() + if stream { 32 } else { 0 }
    };
    Code::Order
        .at(start + usize::from(records[i].record.kind == kind))
        .in_record(i)
}

impl RdfReader<'_> {
    fn record(self, records: &[Payload<'_>], i: usize, kind: RdfBody) -> Result<Self, Error> {
        let body = &records[i];
        let (bytes, base) = if let Some(prior) = &body.prior {
            let base = if prior.external {
                body.offset
            } else {
                body.offset + body.bytes.len() - prior.terms.len()
            };
            (prior.terms, base)
        } else {
            (body.bytes.as_ref(), body.offset)
        };
        self.append(kind, bytes, base).map_err(|e| e.in_record(i))
    }

    fn pages(mut self, records: &[Payload<'_>]) -> Result<Self, Error> {
        self.pages = Some(Pages {
            count: records.len() as u64,
            current: 0,
            graphs: BTreeMap::new(),
            verified: None,
        });
        for (i, body) in records.iter().enumerate() {
            if body.record.kind != 0x14 || body.record.key != i as u64 + 1 {
                return Err(order(records, i, false, 0x14));
            }
            if let Some(state) = &mut self.pages {
                state.current = i;
                state.verified = None;
            }
            self = self.reset().record(records, i, RdfBody::Batch)?;
        }
        if let Some(state) = self.pages.take()
            && let Some(&(i, at)) = state.graphs.values().flatten().min()
        {
            return Err(Code::Page.at(at).in_record(i));
        }
        Ok(self)
    }

    fn stream(mut self, records: &[Payload<'_>], end: usize) -> Result<Self, Error> {
        let mut i = 0;
        let mut epoch = 1;
        while let Some(reset) = records.get(i) {
            if reset.record.kind != 0x20 || reset.record.key != epoch {
                return Err(order(records, i, true, 0x20));
            }
            self = self.reset();
            i += 1;
            epoch += 1;
            if records.get(i).is_some_and(|p| p.record.kind == 0x0f) {
                self = self.record(records, i, RdfBody::Prelude)?;
                i += 1;
            }
            let first = i;
            while records.get(i).is_some_and(|p| p.record.kind == 0x21) {
                self = self.record(records, i, RdfBody::Batch)?;
                i += 1;
            }
            if i == first {
                return Err(Code::Order
                    .at(records.get(i).map_or(end, |r| r.offset))
                    .in_record(i));
            }
        }
        Ok(self)
    }

    fn global(
        mut self,
        records: &[Payload<'_>],
        numeric: bool,
    ) -> Result<(Self, Option<Builder>), Error> {
        let prior = records.first().is_some_and(|p| p.record.kind == 0x0f);
        let mut pos = 0;
        if prior {
            self = self.record(records, pos, RdfBody::Prelude)?;
            pos += 1;
        }
        let mut iris = 0;
        while records.get(pos).is_some_and(|p| p.record.kind == 0x10) {
            self = self.record(records, pos, RdfBody::Dictionary)?;
            if pos == 0 {
                iris = self.ids.len();
            }
            pos += 1;
        }
        let mut index = if numeric {
            if prior || pos != 2 {
                return Err(Code::Layout.at(self.end));
            }
            Some(Builder::new(&self, iris, records)?)
        } else {
            None
        };
        while records.get(pos).is_some_and(|p| p.record.kind == 0x11) {
            self = self.record(records, pos, RdfBody::Graphs)?;
            pos += 1;
        }
        let mut group = 1;
        while let Some(body) = records.get(pos) {
            if body.record.kind != 0x12 || body.record.key != group {
                return Err(order(records, pos, false, 0x12));
            }
            pos = self.group(records, pos, index.as_mut())?;
            group += 1;
        }
        Ok((self, index))
    }
}

pub(crate) fn archive(
    records: &[Payload<'_>],
    limits: BodyLimits,
    root: Option<[u8; 32]>,
    stop: &Cancellation,
) -> Result<Explicit, Error> {
    let reader = RdfReader::new(limits, stop);
    let (mut reader, builder) = if records.first().is_some_and(|r| r.record.kind == 0x14) {
        if root.is_some() {
            return Err(Code::Layout.at(records[0].offset).in_record(0));
        }
        let pages = records.iter().take_while(|r| r.record.kind == 0x14).count();
        if pages < records.len() {
            return Err(order(records, pages, false, 0x14));
        }
        (reader.pages(records)?, None)
    } else {
        reader.global(records, root.is_some())?
    };
    let ids = if builder.is_some() {
        std::mem::take(&mut reader.ids)
    } else {
        Vec::new()
    };
    let data = reader.finish()?;
    let index = builder
        .zip(root)
        .map(|(b, r)| b.finish(r, Arc::clone(&data), ids));
    Ok(Explicit { data, index })
}

pub(crate) fn stream(
    records: &[Payload<'_>],
    end: usize,
    limits: BodyLimits,
    stop: &Cancellation,
) -> Result<Explicit, Error> {
    let data = RdfReader::new(limits, stop)
        .stream(records, end)?
        .finish()?;
    Ok(Explicit { data, index: None })
}
