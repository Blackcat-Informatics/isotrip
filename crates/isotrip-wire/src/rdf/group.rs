// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Validate one Archive group and all of its prescribed columns.

use super::{Buffers, Located, RdfReader, Role, storage, vector};
use crate::{Code, Decoder, Error, Payload};
use purrdf_lex::allocation::{Ceiling, Memory};

struct Group {
    graph: Located,
    subjects: Vec<Located>,
    predicates: Vec<Located>,
}

fn increasing(values: &[Located]) -> Result<(), Error> {
    for pair in values.windows(2) {
        if pair[0].id >= pair[1].id {
            return Err(Code::Order.at(pair[1].at));
        }
    }
    Ok(())
}

fn dimension(input: &mut Decoder<'_, '_>, limit: usize) -> Result<usize, Error> {
    let at = input.offset();
    let n = input.length(limit)?;
    if n == 0 {
        return Err(Code::Order.at(at));
    }
    Ok(n)
}

impl RdfReader<'_> {
    fn group_header(&mut self, body: &Payload<'_>, mem: &mut Buffers<'_>) -> Result<Group, Error> {
        let mut input = Decoder::new(&body.bytes, body.offset, self.left.fields, self.stop)?;
        let graph = Located::read(&mut input)?;
        if graph.id != 0 {
            self.lookup(graph, Role::Name)?;
        }
        let rows = dimension(&mut input, self.left.vector.min(self.left.rows))?;
        let columns = dimension(&mut input, self.left.vector.min(self.left.rows / rows))?;
        let subjects = vector::read(&mut input, rows, mem)?;
        let predicates = vector::read(&mut input, columns, mem)?;
        self.left.fields = input.unspent();
        self.end = input.offset();
        input.finish()?;
        for (values, role) in [(&subjects, Role::Name), (&predicates, Role::Predicate)] {
            increasing(values)?;
            for &r in values {
                self.lookup(r, role)?;
            }
        }
        Ok(Group {
            graph,
            subjects,
            predicates,
        })
    }

    fn column(
        &mut self,
        body: &Payload<'_>,
        group: &Group,
        predicate: Located,
        indexed: bool,
        mem: &mut Buffers<'_>,
    ) -> Result<Vec<(u64, u64)>, Error> {
        let mut input = Decoder::new(&body.bytes, body.offset, self.left.fields, self.stop)?;
        let rows = group.subjects.len();
        let extras = match input.octet()? {
            0 => Vec::new(),
            1 => vector::read(&mut input, rows, mem)?,
            _ => return Err(Code::Vector.at(body.offset)),
        };
        let total = extras.iter().try_fold(rows as u64, |n, r| {
            n.checked_add(r.id).ok_or_else(|| Code::Vector.at(r.at))
        })?;
        let count = usize::try_from(total)
            .ok()
            .filter(|&n| n <= self.left.rows && n <= self.left.vector)
            .ok_or_else(|| Code::Limit.at(input.offset()))?;
        self.left.rows -= count;
        let objects = vector::read(&mut input, count, mem)?;
        let mut pairs = Vec::new();
        if indexed {
            pairs
                .try_reserve_exact(count)
                .map_err(|_capacity| Code::Limit.at(body.offset))?;
        }
        let mut start = 0;
        for (i, &subject) in group.subjects.iter().enumerate() {
            let extra = extras.get(i).map_or(0, |r| r.id);
            // The degree and prefix sum are bounded by the checked total.
            let end =
                start + 1 + usize::try_from(extra).map_err(|_range| Code::Limit.at(body.offset))?;
            let cell = &objects[start..end];
            increasing(cell)?;
            for &object in cell {
                input.charge(0)?;
                self.emit([group.graph, subject, predicate, object], mem)?;
                if indexed {
                    pairs.push((subject.id, object.id));
                }
            }
            start = end;
        }
        self.left.fields = input.unspent();
        self.end = input.offset();
        input.finish()?;
        for values in [extras, objects] {
            mem.release_vec(values).map_err(storage(self.end))?;
        }
        Ok(pairs)
    }

    pub(super) fn group(
        &mut self,
        records: &[Payload<'_>],
        at: usize,
        mut index: Option<&mut super::index::Builder>,
    ) -> Result<usize, Error> {
        let mut ceiling = Ceiling(self.left.memory);
        let mut mem = Memory::resume(&mut ceiling, self.live);
        let body = &records[at];
        let group = self
            .group_header(body, &mut mem)
            .map_err(|e| e.in_record(at))?;
        if index.is_some() && group.predicates.len() != 1 {
            return Err(Code::Layout.at(body.offset).in_record(at));
        }
        let mut pos = at + 1;
        for &predicate in &group.predicates {
            let column = records
                .get(pos)
                .ok_or_else(|| Code::Order.at(self.end).in_record(at))?;
            if column.record.kind != 0x13 || column.record.key != predicate.id {
                return Err(super::prefix::order(records, pos, false, 0x13));
            }
            let pairs = self
                .column(column, &group, predicate, index.is_some(), &mut mem)
                .map_err(|e| e.in_record(pos))?;
            if let Some(builder) = index.as_mut() {
                builder.insert(group.graph.id, predicate.id, records, at, pairs)?;
            }
            pos += 1;
        }
        for values in [group.subjects, group.predicates] {
            mem.release_vec(values).map_err(storage(self.end))?;
        }
        self.live = mem.admitted_bytes();
        Ok(pos)
    }
}
