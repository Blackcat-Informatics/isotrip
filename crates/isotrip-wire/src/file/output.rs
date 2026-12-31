// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Self-contained, uncompressed file output.

use super::{Cancellation, Code, Error, FileLimits, Mode, Unit, admission, assets, checkpoint};
use crate::{Envelope, FrameLimits, Limits, Record, RowLayout, encode, encode_rows, rdf};

pub(crate) struct Records {
    frames: FrameLimits,
    bodies: Vec<(u8, u64, Vec<u8>)>,
}

impl Records {
    pub(crate) fn add(&mut self, kind: u8, key: u64, bytes: Vec<u8>) -> Result<(), Error> {
        let n = bytes.len();
        if n > self.frames.raw_record
            || n > self.frames.raw_total
            || self.bodies.len() >= self.frames.wire.items
        {
            return Err(Code::Limit.at(0).in_record(self.bodies.len()));
        }
        self.frames.raw_total -= n;
        self.bodies
            .try_reserve(1)
            .map_err(|_capacity| Code::Limit.at(0))?;
        self.bodies.push((kind, key, bytes));
        Ok(())
    }

    fn assets(
        &mut self,
        unit: &Unit,
        limits: &FileLimits<'_>,
        stop: &Cancellation,
    ) -> Result<(), Error> {
        let mut sources = limits.assets.assets.start(stop);
        let mut bodies = limits.assets.bodies.start(stop);
        for (i, asset) in unit.assets().iter().enumerate() {
            sources
                .charge(1, asset.media.len())
                .and_then(|()| sources.charge(0, asset.source.len()))
                .map_err(|e| Error::interrupt(e, 0))?;
            let fields = Limits {
                items: 5,
                bytes: bodies
                    .remaining()
                    .bytes
                    .min(self.frames.raw_record)
                    .min(self.frames.raw_total),
            };
            let bytes = assets::encode(asset, limits.unit.profiles, fields, stop)?;
            bodies
                .charge(1, bytes.len())
                .map_err(|e| Error::interrupt(e, 0))?;
            self.add(0x30, i as u64 + 1, bytes)?;
        }
        Ok(())
    }

    fn finish(
        &self,
        mode: Mode,
        limits: FrameLimits,
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        let mut records = Vec::new();
        records
            .try_reserve_exact(self.bodies.len())
            .map_err(|_capacity| Code::Limit.at(0))?;
        for (kind, key, stored) in &self.bodies {
            checkpoint(stop, 0)?;
            records.push(Record {
                kind: *kind,
                key: *key,
                codec: 0,
                raw_length: stored.len(),
                stored,
            });
        }
        let envelope = if mode == Mode::Stream {
            Envelope::Stream(records)
        } else {
            Envelope::Archive(records)
        };
        encode(&envelope, limits, stop)
    }
}

/// Emit the selected mode from one admitted unit with no external dependencies.
/// Archive uses ordinary groups, Stream uses a single independent batch when
/// RDF is present, and Compact uses uncompressed Rows or an empty payload.
///
/// # Errors
/// Returns a source, schema or ownership error if validation fails under
/// these limits and pins, `E_SELECTION` for Compact with assets, or a
/// framing, RDF, allocation, limit or cancellation failure. Reopen the
/// staged file and compare the complete unit. Return `E_EVIDENCE` if that
/// comparison establishes a difference. No mode fallback.
pub fn write_unit(
    unit: &Unit,
    mode: Mode,
    limits: FileLimits<'_>,
    stop: &Cancellation,
) -> Result<Vec<u8>, Error> {
    checkpoint(stop, 0)?;
    limits.reserve()?;
    // The unit states its assets under the rules that admitted it. Another
    // reading of a source would change the expanded view without a loss.
    if unit.assets().iter().any(|asset| {
        let target = asset.content(limits.unit.profiles);
        target.is_some() && target != asset.content(unit.profiles())
    }) {
        return Err(Code::Profile.at(0));
    }
    Unit::validate(unit.explicit(), unit.assets(), limits.unit, stop)
        .map_err(|e| admission(e, 0))?;
    let bytes = stage(unit, mode, &limits, stop)?;
    let reopened = super::Reader {
        mode,
        expected: None,
        store: &super::PriorStore::new(),
        predicate: false,
        limits,
    }
    .open(&bytes, stop)?;
    let equal = isotrip_model::units_equal(unit, &reopened.unit, limits.comparison, stop);
    checkpoint(stop, bytes.len())?;
    match equal {
        Ok(true) => Ok(bytes),
        Ok(false) => Err(Code::Evidence.at(bytes.len())),
        Err(error) => Err(Error {
            source: Some(std::io::Error::other(error)),
            ..Code::Limit.at(bytes.len())
        }),
    }
}

fn stage(
    unit: &Unit,
    mode: Mode,
    limits: &FileLimits<'_>,
    stop: &Cancellation,
) -> Result<Vec<u8>, Error> {
    let data = unit.explicit();
    let empty = data.rdf_row_count() == 0 && data.named_graphs().next().is_none();
    let mut rdf = limits.rdf;
    rdf.fields.bytes = rdf
        .fields
        .bytes
        .min(limits.frame.raw_total)
        .min(limits.frame.wire.bytes);
    let mut records = Records {
        frames: limits.frame,
        bodies: Vec::new(),
    };
    match mode {
        Mode::Compact => {
            if !unit.assets().is_empty() {
                return Err(Code::Selection.at(6));
            }
            let mut payload = Vec::new();
            if !empty {
                rdf.fields.bytes = rdf.fields.bytes.min(65535).min(limits.frame.raw_record);
                let body = encode_rows(data, RowLayout::Rows, rdf, stop)?;
                payload
                    .try_reserve_exact(body.len() + 1)
                    .map_err(|_capacity| Code::Limit.at(8))?;
                payload.push(0);
                payload.extend_from_slice(&body);
            }
            return encode(&Envelope::Compact(&payload), limits.frame, stop);
        }
        Mode::Stream => {
            if !empty {
                records.add(0x20, 1, Vec::new())?;
                rdf.fields.bytes = rdf.fields.bytes.min(limits.frame.raw_record);
                records.add(0x21, 0, encode_rows(data, RowLayout::Batch, rdf, stop)?)?;
            }
        }
        Mode::Archive => rdf::write::archive::archive(data, rdf, stop, &mut records)?,
    }
    records.assets(unit, limits, stop)?;
    if mode == Mode::Stream {
        records.add(0x7f, 0, Vec::new())?;
    }
    records.finish(mode, limits.frame, stop)
}
