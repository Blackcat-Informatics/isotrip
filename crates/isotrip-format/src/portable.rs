// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The bootstrap encoding and exact byte commitments.
use super::{Amounts, Cancellation, Code, Quantity};
use isotrip_events::items::{ItemCodec, Presence};
use isotrip_value::{
    ConversionError, Decode, Encode, InputLimits, ModelError, Sink, TextBounds, decode, encode,
};
use purrdf_lex::cbor::head;

/// Decode the embedded bootstrap envelope with the exact length of the publication.
pub(super) fn distribution() -> Result<(super::Distribution, Amounts), Code> {
    let bytes = include_bytes!("../tables.cbor");
    // The store holds every distinct declaration once. Every element,
    // nesting level and edge occupies at least one byte in this publication.
    let mut budget = Amounts::ZERO;
    for key in Quantity::ALL {
        budget.set(key, bytes.len());
    }
    // Replay, one value header per octet and four scratch bytes per text byte.
    budget.set(Quantity::Scratch, bytes.len().saturating_mul(1 + 96 + 4));
    Ok((unpack(bytes, bytes.len())?, budget))
}

/// Encode a portable value in deterministic typed CBOR.
/// # Errors
/// Reject values outside the encoding grammar.
pub fn canonical(value: &(impl Encode + ?Sized)) -> Result<Vec<u8>, Code> {
    bounded(value, usize::MAX)
}

// A declaration has at most one encoded item per octet. Allow for a
// growing index, open frames, key tables and the writer's staging arena.
// The fixed bootstrap grammar cannot depend on a catalog it is reading.
const fn bootstrap(limit: usize) -> ItemCodec<'static> {
    let depth = purrdf_lex::cbor::Limits::DEFAULT.max_depth;
    let scratch = limit.saturating_mul(256).saturating_add(4096);
    ItemCodec::new(depth, scratch, Presence::Array)
}

struct Output {
    bytes: Vec<u8>,
    left: usize,
    refused: bool,
}

impl Sink for Output {
    fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.left || self.bytes.try_reserve(bytes.len()).is_err() {
            self.refused = true;
            return Err(std::io::ErrorKind::OutOfMemory.into());
        }
        self.left -= bytes.len();
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
}

/// Write deterministic typed CBOR into a bounded output buffer.
/// # Errors
/// Refuse an invalid value, allocation failure or output beyond the ceiling.
pub fn bounded(value: &(impl Encode + ?Sized), limit: usize) -> Result<Vec<u8>, Code> {
    let mut output = Output {
        bytes: Vec::new(),
        left: limit,
        refused: false,
    };
    encode(&bootstrap(limit), value, &mut output).map_err(|encoding| {
        if output.refused || matches!(encoding.kind(), isotrip_value::ModelErrorKind::Storage(_)) {
            Code::Limit
        } else {
            Code::Schema
        }
    })?;
    Ok(output.bytes)
}

/// The code with which the decoder of a value refused it, such as a definition
/// of a model that the receiver lacks, or a type beyond the bounds of its reader.
#[must_use]
pub fn stated(error: &ModelError) -> Option<Code> {
    std::error::Error::source(error)
        .and_then(|cause| cause.downcast_ref::<ConversionError<Code>>())
        .map(|conversion| conversion.cause)
}

/// The [`stated`] code. Any other refusal is evidence that is not canonical.
fn refusal(error: &ModelError) -> Code {
    if matches!(error.kind(), isotrip_value::ModelErrorKind::Storage(_)) {
        return Code::Limit;
    }
    stated(error).unwrap_or(Code::Evidence)
}

/// Decode a single canonical value with a byte bound.
/// # Errors
/// Reject oversized, malformed or noncanonical evidence, and a value that its
/// own decoder refuses with a code, which this returns unchanged.
pub fn unpack<'a, T: Decode<'a> + Encode>(bytes: &'a [u8], limit: usize) -> Result<T, Code> {
    unpack_from(&bootstrap(limit), bytes, limit)
}

fn unpack_from<'a, T: Decode<'a> + Encode>(
    codec: &ItemCodec<'_>,
    bytes: &'a [u8],
    limit: usize,
) -> Result<T, Code> {
    if bytes.len() > limit {
        return Err(Code::Limit);
    }
    let result: T = decode(codec, bytes, InputLimits { max_bytes: limit })
        .map_err(|invalid| refusal(&invalid))?;
    if bounded(&result, limit)? != bytes {
        return Err(Code::Evidence);
    }
    Ok(result)
}

/// Decode a portable declaration or evidence after charging its definite
/// items. The caller charges the extent to declaration or input bytes first.
/// Each item costs one value and 96 scratch bytes. Text costs its UTF-8
/// length and four scratch bytes per octet. The extent covers replay. A type
/// expression obeys the digit ceiling and the stop request as it is read.
/// # Errors
/// Refuse malformed, indefinite or noncanonical input, exhausted ceilings
/// and cancellation. Discard the account after a failed operation.
pub fn unpack_with<'a, T: Decode<'a> + Encode>(
    bytes: &'a [u8],
    left: &mut Amounts,
    stop: &Cancellation,
) -> Result<T, Code> {
    charge(bytes, left, stop)?;
    let codec = bootstrap(bytes.len()).with_bounds(TextBounds {
        digits: left[Quantity::Digits],
        stop: Some(stop),
    });
    let value = unpack_from(&codec, bytes, bytes.len())?;
    stop.check().map_err(|_stop| Code::Cancel)?;
    Ok(value)
}

// Scan the exact generated report with the same account as its decoder
// without constructing a second schema or serializing it a second time.
pub(super) fn charge(bytes: &[u8], left: &mut Amounts, stop: &Cancellation) -> Result<(), Code> {
    stop.check().map_err(|_stop| Code::Cancel)?;
    left.spend(Quantity::Scratch, bytes.len())
        .map_err(|_quantity| Code::Limit)?;
    let mut rest = bytes;
    // One root. A container adds only its remaining count, never storage
    // proportional to a count from the wire.
    let mut open = vec![1_u64];
    while let Some(count) = open.last_mut() {
        if *count == 0 {
            open.pop();
            continue;
        }
        *count -= 1;
        stop.check().map_err(|_stop| Code::Cancel)?;
        left.spend(Quantity::Values, 1)
            .map_err(|_quantity| Code::Limit)?;
        left.spend(Quantity::Scratch, 96)
            .map_err(|_quantity| Code::Limit)?;
        let major = rest.first().ok_or(Code::Evidence)? >> 5;
        let n = head::read_argument(&mut rest, major).ok_or(Code::Evidence)?;
        match major {
            head::MAP | head::ARRAY => {
                if open.len() > left[Quantity::Depth] {
                    return Err(Code::Limit);
                }
                let children = if major == head::MAP {
                    n.checked_mul(2).ok_or(Code::Evidence)?
                } else {
                    n
                };
                if children > rest.len() as u64 {
                    return Err(Code::Evidence);
                }
                open.push(children);
            }
            head::TEXT | head::BYTES => {
                let len = usize::try_from(n).map_err(|_range| Code::Evidence)?;
                rest = rest.get(len..).ok_or(Code::Evidence)?;
                if major == head::TEXT {
                    left.spend(Quantity::Text, len)
                        .map_err(|_quantity| Code::Limit)?;
                }
                left.spend(Quantity::Scratch, len.saturating_mul(4))
                    .map_err(|_quantity| Code::Limit)?;
            }
            head::UNSIGNED | head::NEGATIVE => {
                let magnitude = u128::from(n) + u128::from(major == head::NEGATIVE);
                if magnitude.checked_ilog10().unwrap_or(0) as usize >= left[Quantity::Digits] {
                    return Err(Code::Limit);
                }
            }
            head::SIMPLE if matches!(n, 20..=22) => (),
            _ => return Err(Code::Evidence),
        }
    }
    if !rest.is_empty() {
        return Err(Code::Evidence);
    }
    Ok(())
}
