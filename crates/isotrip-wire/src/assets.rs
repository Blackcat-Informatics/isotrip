// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Binary §9 body processing for Archive and Stream.
//! Reconstruct the complete asset sequence before logical unit admission.

mod map;
mod table;

pub use map::{Location, MapIndex};

use crate::{Cancellation, Code, Decoder, Encoder, Error, Limits, checkpoint, frame::cursor, hash};
use isotrip_model::{Asset, csv_reader};
use purrdf_core::csv::Reader;

/// One integrity-checked, decompressed record body. Preserve physical order.
#[derive(Debug, Clone, Copy)]
pub struct Body<'a> {
    /// Record kind octet.
    pub kind: u8,
    /// One-based asset key.
    pub key: u64,
    /// Start of this body in the supplied diagnostic coordinate space.
    pub offset: usize,
    /// Exact uncompressed payload.
    pub bytes: &'a [u8],
}

/// Inclusive allowances shared by all bodies in a single operation.
#[derive(Debug, Clone, Copy)]
pub struct AssetLimits {
    /// Record count and uncompressed body bytes.
    pub bodies: Limits,
    /// Number of logical assets and combined media and source bytes.
    pub assets: Limits,
    /// Total number of MAP parts.
    pub parts: usize,
    /// Total logical CSV cells, including columns expanded from numeric codes.
    pub cells: usize,
    /// Logical bytes for descriptors, part indices, table cells and CSV reader work.
    pub scratch: usize,
}

/// The reconstructed sequence and indices for its mapped assets.
/// Submit the entire sequence to unit admission before exposing any result.
#[derive(Debug)]
pub struct DecodedAssets {
    /// Original assets in key order, starting at one.
    pub assets: Vec<Asset>,
    /// One per MAP, in increasing asset key order.
    pub maps: Vec<MapIndex>,
}

/// Encode the ASSET body of a previously admitted logical asset.
/// Retain the exact media spelling and original bytes. Supply the key in the enclosing record.
///
/// # Errors
/// Returns a profile, allocation, budget or cancellation failure. The caller
/// must validate sources and associations as one logical unit before encoding.
pub fn encode(asset: &Asset, limits: Limits, stop: &Cancellation) -> Result<Vec<u8>, Error> {
    checkpoint(stop, 0)?;
    if !Asset::accepts_media(asset.profile, &asset.media) {
        return Err(Code::Profile.at(0));
    }
    let mut out = Encoder::new(limits, stop);
    out.put(&[asset.profile])?;
    out.t(&asset.media)?;
    out.b(&asset.source)?;
    out.finish()
}

/// Reconstruct all assets from the contiguous asset section after framing,
/// codec and decoded-length checks. Supply the zero-based record index of
/// the first body. The first asset key is always one.
///
/// # Errors
/// Returns a field, order, profile, MAP, TABLE, digest, limit or cancellation
/// failure without returning a prefix. Check JSON grammar, typed bindings,
/// generated graphs and ownership at the logical unit boundary.
pub fn decode(
    bodies: &[Body<'_>],
    first_record: usize,
    mut limits: AssetLimits,
    stop: &Cancellation,
) -> Result<DecodedAssets, Error> {
    checkpoint(stop, 0)?;
    first_record
        .checked_add(bodies.len())
        .ok_or_else(|| Code::Length.at(0))?;
    let mut input = limits.bodies.start(stop);
    for (i, body) in bodies.iter().enumerate() {
        input
            .charge(1, body.bytes.len())
            .map_err(|e| Error::interrupt(e, body.offset).in_record(first_record + i))?;
        body.offset
            .checked_add(body.bytes.len())
            .ok_or_else(|| Code::Length.at(body.offset).in_record(first_record + i))?;
    }
    let mut result = DecodedAssets {
        assets: Vec::new(),
        maps: Vec::new(),
    };
    let mut pos = 0;
    while let Some(body) = bodies.get(pos) {
        let record = first_record + pos;
        let key = result.assets.len() + 1;
        let (asset, index) = limits
            .read(&bodies[pos..], key, record, stop)
            .map_err(|e| {
                if e.record.is_some() {
                    e
                } else {
                    e.in_record(record)
                }
            })?;
        pos += 1;
        if let Some(index) = index {
            pos += index.len();
            push(&mut result.maps, index, body.offset).map_err(|e| e.in_record(record))?;
        }
        push(&mut result.assets, asset, body.offset).map_err(|e| e.in_record(record))?;
    }
    checkpoint(stop, 0)?;
    Ok(result)
}

fn push<T>(items: &mut Vec<T>, item: T, at: usize) -> Result<(), Error> {
    items
        .try_reserve(1)
        .map_err(|_reserve| Code::Limit.at(at))?;
    items.push(item);
    Ok(())
}

fn debit(remaining: &mut usize, n: usize, at: usize) -> Result<(), Error> {
    *remaining = remaining.checked_sub(n).ok_or_else(|| Code::Limit.at(at))?;
    Ok(())
}

fn storage<T>(len: usize, at: usize) -> Result<usize, Error> {
    len.checked_mul(size_of::<T>())
        .ok_or_else(|| Code::Limit.at(at))
}

fn verify(source: &[u8], expected: &[u8], at: usize, stop: &Cancellation) -> Result<(), Error> {
    if hash(&[source], stop).map_err(|e| e.code.at(at))? != expected {
        return Err(Code::Hash.at(at));
    }
    Ok(())
}

fn source_error(
    bodies: &[Body<'_>],
    record: usize,
    index: Option<&MapIndex>,
    length: usize,
    byte: usize,
) -> Error {
    let head = bodies[0];
    if let Some(map) = index {
        let Some(loc) = map.byte(byte) else {
            return Code::Map.at(head.offset);
        };
        let part = bodies[loc.record - record];
        // TABLEPART has already passed independent UTF-8 admission.
        return Code::Profile
            .at(part.offset + loc.local)
            .in_record(loc.record);
    }
    Code::Profile.at(head.offset + head.bytes.len() - length + byte)
}

impl AssetLimits {
    fn read(
        &mut self,
        bodies: &[Body<'_>],
        key: usize,
        record: usize,
        stop: &Cancellation,
    ) -> Result<(Asset, Option<MapIndex>), Error> {
        let body = bodies[0];
        let at = body.offset;
        if body.key != key as u64 || !matches!(body.kind, 0x30 | 0x31 | 0x33) {
            return Err(Code::Order.at(at));
        }
        debit(&mut self.assets.items, 1, at)?;
        debit(&mut self.scratch, size_of::<Asset>(), at)?;
        let mut fields = cursor(body.bytes, at, stop)?;
        let (profile, media) = if body.kind == 0x33 {
            (2, "text/csv")
        } else {
            (fields.octet()?, fields.t(self.assets.bytes)?)
        };
        if !Asset::accepts_media(profile, media) {
            return Err(Code::Profile.at(at));
        }
        debit(&mut self.assets.bytes, media.len(), at)?;
        let mut name = String::new();
        name.try_reserve_exact(media.len())
            .map_err(|_reserve| Code::Limit.at(at))?;
        name.push_str(media);
        let mut source = Vec::new();
        let mut index = None;
        match body.kind {
            0x30 => {
                let bytes = fields.b(self.assets.bytes)?;
                fields.finish()?;
                debit(&mut self.assets.bytes, bytes.len(), at)?;
                append(&mut source, bytes, at)?;
            }
            0x31 => {
                index = Some(self.mapped(fields, bodies, profile, record, &mut source, stop)?);
            }
            _ => {
                self.table(fields, None, key, &mut source, stop)?;
                return Ok((
                    Asset {
                        profile,
                        media: name,
                        source,
                    },
                    None,
                ));
            }
        }
        if profile != 0 {
            let invalid = |byte| source_error(bodies, record, index.as_ref(), source.len(), byte);
            let text = str::from_utf8(&source).map_err(|utf8| invalid(utf8.valid_up_to()))?;
            if profile != 3 && text.starts_with('\u{feff}') {
                return Err(invalid(0));
            }
            if profile == 2 {
                self.csv(
                    text,
                    key,
                    at,
                    index.as_ref().and_then(MapIndex::csv_width),
                    stop,
                )?;
            }
        }
        Ok((
            Asset {
                profile,
                media: name,
                source,
            },
            index,
        ))
    }

    fn csv(
        &mut self,
        text: &str,
        key: usize,
        at: usize,
        paid_width: Option<usize>,
        stop: &Cancellation,
    ) -> Result<(), Error> {
        let width = if let Some(width) = paid_width {
            width
        } else {
            let (rows, width) = csv_dimensions(text.as_bytes(), at, Code::Profile, stop)?;
            let count = rows.checked_mul(width).ok_or_else(|| Code::Limit.at(at))?;
            debit(&mut self.cells, count, at)?;
            width
        };
        let mut reader = self.reader(text, key, width, at)?;
        for record in reader.records() {
            checkpoint(stop, at)?;
            record.map_err(|_csv| Code::Profile.at(at))?;
        }
        Ok(())
    }

    fn reader<'a>(
        &self,
        text: &'a str,
        key: usize,
        width: usize,
        at: usize,
    ) -> Result<Reader<'a>, Error> {
        // One row in the CSV parser plus its returned record. Charge a
        // conservative full-source bound for both text buffers.
        let mut scratch = self.scratch;
        debit(&mut scratch, storage::<[u8; 2]>(text.len(), at)?, at)?;
        debit(&mut scratch, storage::<[usize; 3]>(width, at)?, at)?;
        csv_reader(text, key).map_err(|_profile| Code::Profile.at(at))
    }
}

fn append(out: &mut Vec<u8>, bytes: &[u8], at: usize) -> Result<(), Error> {
    out.try_reserve(bytes.len())
        .map_err(|_reserve| Code::Limit.at(at))?;
    out.extend_from_slice(bytes);
    Ok(())
}

// Each adjacent quote pair toggles twice. The complete source receives
// a separate grammar check. Size rows before allocating CSV field buffers.
fn csv_dimensions(
    bytes: &[u8],
    at: usize,
    code: Code,
    stop: &Cancellation,
) -> Result<(usize, usize), Error> {
    let mut quoted = false;
    let mut width = 0;
    let mut rows = 0;
    let mut columns = 1;
    let ending = if bytes.is_empty() || bytes.ends_with(b"\n") {
        None
    } else {
        Some(b'\n')
    };
    for (i, b) in bytes.iter().copied().chain(ending).enumerate() {
        if i.is_multiple_of(65_536) {
            checkpoint(stop, at)?;
        }
        match b {
            b'"' => quoted = !quoted,
            b',' if !quoted => columns += 1,
            b'\n' if !quoted => {
                if width != 0 && width != columns {
                    return Err(code.at(at));
                }
                width = columns;
                columns = 1;
                rows += 1;
            }
            _ => {}
        }
    }
    if quoted {
        return Err(code.at(at));
    }
    Ok((rows, width))
}

#[cfg(test)]
mod tests;
