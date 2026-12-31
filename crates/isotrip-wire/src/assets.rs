// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Binary §9 body processing for Archive and Stream.
//! Reconstruct the complete asset sequence before logical unit admission.

mod map;
mod table;

pub use map::{Location, MapIndex};

use crate::{
    Cancellation, Code, Decoder, Encoder, Error, Limits, checkpoint, debit, frame::cursor, hash,
};
use isotrip_format::{AssetContent, AssetRule};
use isotrip_matrix::{Binding, Code as Refusal};
use isotrip_model::Asset;

#[derive(Clone, Copy)]
struct Source<'a> {
    profiles: &'a [AssetRule],
    matrix: Option<&'a Binding>,
    key: usize,
    stop: &'a Cancellation,
}

impl Source<'_> {
    fn refused(self, source: Refusal, at: usize, malformed: Code) -> Error {
        match source {
            Refusal::Cancel => Code::Cancel.at(at),
            Refusal::Limit => Code::Limit.at(at),
            Refusal::Type => malformed.at(at),
            _ => Error {
                source: Some(std::io::Error::other(isotrip_model::UnitError::Matrix {
                    key: self.key,
                    source,
                })),
                ..Code::Profile.at(at)
            },
        }
    }

    fn binding(self, scratch: usize, at: usize) -> Result<Binding, Error> {
        self.matrix
            .ok_or(Refusal::Capability)
            .and_then(Binding::asset)
            .map(|binding| binding.with_scratch(scratch))
            .map_err(|code| self.refused(code, at, Code::Profile))
    }
}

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
pub fn encode(
    asset: &Asset,
    profiles: &[AssetRule],
    limits: Limits,
    stop: &Cancellation,
) -> Result<Vec<u8>, Error> {
    checkpoint(stop, 0)?;
    AssetRule::admitting(profiles, asset.profile, &asset.media)
        .filter(|rule| crate::definition::compatible(rule))
        .ok_or_else(|| Code::Profile.at(0))?;
    let mut out = Encoder::new(limits, stop);
    out.put(&[asset.profile])?;
    out.t(&asset.media)?;
    out.b(&asset.source)?;
    out.finish()
}

/// Reconstruct all assets from the contiguous asset section after framing,
/// codec and decoded-length checks. Supply the zero-based record index of
/// the first body. The first asset key is always one. This entry uses the
/// installed matrix grammar and its portable limits. Supply a binding to
/// [`decode_with`] to choose other matrix ceilings.
///
/// # Errors
/// Returns a field, order, profile, MAP, TABLE, digest, limit or cancellation
/// failure without returning a prefix. Check JSON grammar, typed bindings,
/// generated graphs and ownership at the logical unit boundary.
pub fn decode(
    bodies: &[Body<'_>],
    first_record: usize,
    limits: AssetLimits,
    stop: &Cancellation,
) -> Result<DecodedAssets, Error> {
    decode_with(
        bodies,
        first_record,
        limits,
        AssetRule::installed(),
        Some(isotrip_matrix::installed()),
        stop,
    )
}

/// Reconstruct the complete sequence as in [`decode`], using the supplied
/// matrix binding for the rows asset. Both sets of ceilings apply. With no
/// binding, a body requiring the matrix reader fails with a profile error.
///
/// # Errors
/// Return the first body, order, profile, integrity, resource or cancellation
/// error. Submit the whole result to unit admission before exposing it.
pub fn decode_with(
    bodies: &[Body<'_>],
    first_record: usize,
    mut limits: AssetLimits,
    profiles: &[AssetRule],
    matrix: Option<&Binding>,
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
            .read(
                &bodies[pos..],
                record,
                Source {
                    profiles,
                    matrix,
                    key,
                    stop,
                },
            )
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
    fn check_matrix(
        &mut self,
        text: &str,
        index: Option<&MapIndex>,
        at: usize,
        admission: Source<'_>,
        invalid: impl Fn(usize) -> Error,
    ) -> Result<(), Error> {
        let paid = index.and_then(MapIndex::csv_width);
        let binding = admission.binding(self.scratch, at)?;
        let summary = binding.visit(
            text.as_bytes(),
            false,
            admission.stop,
            |problem| match problem {
                isotrip_matrix::Problem::Syntax(offset) if offset < text.len() => invalid(offset),
                _ => admission.refused(problem.code(), at, Code::Profile),
            },
            |_| {
                if paid.is_some() {
                    Ok(())
                } else {
                    debit(&mut self.cells, 1, at)
                }
            },
        )?;
        if paid.is_some_and(|width| summary.width != Some(width)) {
            return Err(Code::Map.at(at));
        }
        Ok(())
    }

    fn read(
        &mut self,
        bodies: &[Body<'_>],
        record: usize,
        admission: Source<'_>,
    ) -> Result<(Asset, Option<MapIndex>), Error> {
        let key = admission.key;
        let body = bodies[0];
        let at = body.offset;
        if body.key != key as u64 || !matches!(body.kind, 0x30 | 0x31 | 0x33) {
            return Err(Code::Order.at(at));
        }
        debit(&mut self.assets.items, 1, at)?;
        debit(&mut self.scratch, size_of::<Asset>(), at)?;
        let mut fields = cursor(body.bytes, at, admission.stop)?;
        let (profile, media) = if body.kind == 0x33 {
            let rows = AssetRule::reading(admission.profiles, AssetContent::Rows);
            let named = rows.and_then(|rule| Some((rule.profile, rule.media.as_ref()?.first()?)));
            let (profile, media) = named.ok_or_else(|| Code::Profile.at(at))?;
            (profile, media.as_str())
        } else {
            (fields.octet()?, fields.t(self.assets.bytes)?)
        };
        let rule = AssetRule::admitting(admission.profiles, profile, media)
            .filter(|rule| body.kind != 0x33 || rule.content == AssetContent::Rows)
            .filter(|rule| crate::definition::compatible(rule))
            .ok_or_else(|| Code::Profile.at(at))?;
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
                index = Some(self.mapped(
                    fields,
                    bodies,
                    rule.content,
                    record,
                    &mut source,
                    admission,
                )?);
            }
            _ => {
                self.table(fields, None, &mut source, admission)?;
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
        if rule.content != AssetContent::Opaque {
            let invalid = |byte| source_error(bodies, record, index.as_ref(), source.len(), byte);
            let text = str::from_utf8(&source).map_err(|utf8| invalid(utf8.valid_up_to()))?;
            if !rule.mark && text.starts_with('\u{feff}') {
                return Err(invalid(0));
            }
            if rule.content == AssetContent::Rows {
                self.check_matrix(text, index.as_ref(), at, admission, invalid)?;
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
}

fn append(out: &mut Vec<u8>, bytes: &[u8], at: usize) -> Result<(), Error> {
    out.try_reserve(bytes.len())
        .map_err(|_reserve| Code::Limit.at(at))?;
    out.extend_from_slice(bytes);
    Ok(())
}

#[cfg(test)]
mod tests;
