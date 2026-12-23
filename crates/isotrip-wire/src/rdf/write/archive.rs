// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ordinary Archive layout. Each assertion gets a one-row, one-column group.

use super::{BodyLimits, Cancellation, Code, Encoder, Error, RdfDataset, Role, Writer, quads};
use crate::file::output::Records;

impl Writer<'_> {
    fn end_record(&mut self, records: &mut Records, kind: u8, key: u64) -> Result<(), Error> {
        records.add(kind, key, std::mem::take(&mut self.out.bytes))
    }
}

pub(crate) fn archive(
    data: &RdfDataset,
    limits: BodyLimits,
    stop: &Cancellation,
    records: &mut Records,
) -> Result<(), Error> {
    if data.rdf_row_count() > limits.rows || (data.rdf_row_count() != 0 && limits.vector == 0) {
        return Err(Code::Limit.at(0));
    }
    let mut writer = Writer {
        data,
        slots: Vec::new(),
        limits,
        out: Encoder::new(limits.fields, stop),
    };
    let mut ceiling = super::Ceiling(limits.memory);
    let mut mem = super::Memory::new(&mut ceiling);
    let (terms, graphs) = writer.mark(&mut mem)?;
    if terms > 0 {
        writer.dictionary(terms)?;
        writer.end_record(records, 0x10, 0)?;
    }
    if graphs > 0 {
        writer.out.u(graphs as u64)?;
        for graph in data.named_graphs() {
            let id = writer.number(graph, Role::Name)?;
            writer.out.u(id)?;
        }
        writer.end_record(records, 0x11, 0)?;
    }
    // A reifier or annotation can also appear as an ordinary assertion.
    // Reopening constructs the set union, so emit only the first occurrence.
    let mut seen = purrdf_lex::allocation::OrderedTable::default();
    let has_roles = data.rdf_row_count() != data.quad_count();
    let mut group = 0;
    for row in quads(data) {
        writer.out.checkpoint()?;
        if has_roles
            && seen
                .insert((row.g, row.s, row.p, row.o), (), &mut mem)
                .map_err(super::storage(0))?
                .is_some()
        {
            continue;
        }
        group += 1;
        let graph = row.g.map_or(Ok(0), |g| writer.number(g, Role::Name))?;
        let subject = writer.number(row.s, Role::Name)?;
        let predicate = writer.number(row.p, Role::Predicate)?;
        let object = writer.number(row.o, Role::Object)?;
        writer.out.u(graph)?;
        writer.out.put(&[1, 1, 0])?;
        writer.out.u(subject)?;
        writer.out.put(&[0])?;
        writer.out.u(predicate)?;
        writer.end_record(records, 0x12, group)?;
        writer.out.put(&[0, 0])?;
        writer.out.u(object)?;
        writer.end_record(records, 0x13, predicate)?;
    }
    Ok(())
}
