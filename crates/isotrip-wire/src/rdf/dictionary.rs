// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Append wire slots without collapsing distinct IDs for equal terms.

use purrdf_core::{
    RdfTextDirection, TermId, TermRef,
    datatype::{XSD_INTEGER, XSD_STRING},
    ir::validate::validate_iri_with_memory,
    langtag,
    vocab::rdf,
};
use std::{fmt::NumBuffer, num::NonZeroU64};

use super::{Buffers, Entry, Located, RdfReader, Role, Weight, native, storage};
use crate::{Code, Decoder, Error};

impl Weight {
    pub(super) fn literal(
        lexical: &str,
        datatype: &str,
        language: Option<&str>,
        at: usize,
    ) -> Result<Self, Error> {
        let bytes = lexical
            .len()
            .checked_add(language.map_or(0, str::len))
            .ok_or_else(|| Code::Limit.at(at))?;
        let mut weight = Self::leaf(bytes);
        weight.include(Self::leaf(datatype.len()), at)?;
        Ok(weight)
    }
}

impl RdfReader<'_> {
    pub(super) fn dictionary(
        &mut self,
        input: &mut Decoder<'_, '_>,
        prelude: bool,
        mem: &mut Buffers<'_>,
    ) -> Result<(), Error> {
        let count = input.length(self.left.terms - self.ids.len())?;
        let mut previous = None;
        for _ in 0..count {
            let at = input.offset();
            let tag = input.octet()?;
            if prelude && matches!(tag, 1..=4 | 6) {
                return Err(Code::Prior.at(at));
            }
            let entry = match tag {
                0 | 5 => {
                    let iri = if tag == 0 {
                        self.iri(input.t(usize::MAX)?, at, mem)?
                    } else {
                        self.prefix(input, previous, at, mem)?
                    };
                    previous = Some(iri.id);
                    iri
                }
                1 => {
                    let key = NonZeroU64::new(input.u()?).ok_or_else(|| Code::Term.at(at))?;
                    let weight = Weight::leaf(key.ilog10() as usize + 1);
                    weight.charge(&mut self.left, at)?;
                    let id =
                        isotrip_model::intern_unit_blank_with_memory(&mut self.builder, key, mem)
                            .map_err(storage(at))?;
                    Entry { id, weight }
                }
                2 => self.typed(input, at, mem)?,
                3 => self.language(input, at, mem)?,
                4 => self.triple(input, at, mem)?,
                6 => {
                    let z = input.u()?;
                    let half = i64::from_le_bytes((z >> 1).to_le_bytes());
                    let integer = if z % 2 == 0 { half } else { !half };
                    let mut digits = NumBuffer::new();
                    let lexical = integer.format_into(&mut digits);
                    self.literal(lexical, XSD_INTEGER, None, None, at, mem)?
                }
                7 => self.literal(input.t(usize::MAX)?, XSD_STRING, None, None, at, mem)?,
                _ => return Err(Code::Term.at(at)),
            };
            mem.push(&mut self.ids, entry).map_err(storage(at))?;
        }
        Ok(())
    }

    fn iri(&mut self, iri: &str, at: usize, mem: &mut Buffers<'_>) -> Result<Entry, Error> {
        let weight = Weight::leaf(iri.len());
        weight.charge(&mut self.left, at)?;
        validate_iri_with_memory(iri, mem).map_err(native(at))?;
        let id = self
            .builder
            .intern_iri_with_memory(iri, mem)
            .map_err(storage(at))?;
        Ok(Entry { id, weight })
    }

    fn prefix(
        &mut self,
        input: &mut Decoder<'_, '_>,
        previous: Option<TermId>,
        at: usize,
        mem: &mut Buffers<'_>,
    ) -> Result<Entry, Error> {
        let bytes = match previous.map(|id| self.builder.resolve(id)) {
            None => &[][..],
            Some(TermRef::Iri(iri)) => iri.as_bytes(),
            _ => return Err(Code::Term.at(at)),
        };
        let keep = usize::try_from(input.u()?)
            .ok()
            .filter(|&n| n <= bytes.len())
            .ok_or_else(|| Code::Term.at(at))?;
        let tail = input.b(usize::MAX)?;
        let len = keep
            .checked_add(tail.len())
            .filter(|&n| n <= self.left.expanded.bytes)
            .ok_or_else(|| Code::Limit.at(at))?;
        let mut joined = Vec::new();
        mem.reserve(&mut joined, len).map_err(storage(at))?;
        joined.extend_from_slice(&bytes[..keep]);
        joined.extend_from_slice(tail);
        let tail_at = input.offset() - tail.len();
        let iri = str::from_utf8(&joined)
            .map_err(|utf8| Code::Utf8.at(tail_at + utf8.valid_up_to().saturating_sub(keep)))?;
        let entry = self.iri(iri, at, mem)?;
        mem.release_vec(joined).map_err(storage(at))?;
        Ok(entry)
    }

    fn typed(
        &mut self,
        input: &mut Decoder<'_, '_>,
        at: usize,
        mem: &mut Buffers<'_>,
    ) -> Result<Entry, Error> {
        let dt = self.lookup(Located::read(input)?, Role::Predicate)?;
        let TermRef::Iri(datatype) = self.builder.resolve(dt.id) else {
            return Err(Code::Term.at(at));
        };
        if matches!(datatype, rdf::LANG_STRING | rdf::DIR_LANG_STRING) {
            return Err(Code::Term.at(at));
        }
        let lexical = input.t(usize::MAX)?;
        let datatype = mem.string(datatype).map_err(storage(at))?;
        let entry = self.literal(lexical, &datatype, None, None, at, mem)?;
        mem.release_string(datatype).map_err(storage(at))?;
        Ok(entry)
    }

    fn language(
        &mut self,
        input: &mut Decoder<'_, '_>,
        at: usize,
        mem: &mut Buffers<'_>,
    ) -> Result<Entry, Error> {
        let tag = input.t(usize::MAX)?;
        if !langtag::is_identity_folded(tag) || !langtag::is_well_formed(tag) {
            return Err(Code::Term.at(at));
        }
        let (direction, datatype) = match input.octet()? {
            0 => (None, rdf::LANG_STRING),
            1 => (Some(RdfTextDirection::Ltr), rdf::DIR_LANG_STRING),
            2 => (Some(RdfTextDirection::Rtl), rdf::DIR_LANG_STRING),
            _ => return Err(Code::Term.at(at)),
        };
        self.literal(
            input.t(usize::MAX)?,
            datatype,
            Some(tag),
            direction,
            at,
            mem,
        )
    }

    fn literal(
        &mut self,
        lexical: &str,
        datatype: &str,
        language: Option<&str>,
        direction: Option<RdfTextDirection>,
        at: usize,
        mem: &mut Buffers<'_>,
    ) -> Result<Entry, Error> {
        let weight = Weight::literal(lexical, datatype, language, at)?;
        weight.charge(&mut self.left, at)?;
        let id = self
            .builder
            .intern_literal_parts_with_memory(lexical, Some(datatype), language, direction, mem)
            .map_err(storage(at))?;
        Ok(Entry { id, weight })
    }

    fn triple(
        &mut self,
        input: &mut Decoder<'_, '_>,
        at: usize,
        mem: &mut Buffers<'_>,
    ) -> Result<Entry, Error> {
        let s = self.lookup(Located::read(input)?, Role::Name)?;
        let p = self.lookup(Located::read(input)?, Role::Predicate)?;
        let o = self.lookup(Located::read(input)?, Role::Object)?;
        let weight = Weight::triple([s.weight, p.weight, o.weight], at)?;
        weight.charge(&mut self.left, at)?;
        let id = self
            .builder
            .intern_triple_with_memory(s.id, p.id, o.id, mem)
            .map_err(storage(at))?;
        Ok(Entry { id, weight })
    }
}
