// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Unsigned vectors. Packed values may straddle octets, including at bit 63.

use super::{Buffers, storage};
use crate::{Code, Decoder, Encoder, Error};

#[derive(Clone, Copy)]
pub(super) struct Located {
    pub(super) id: u64,
    pub(super) at: usize,
}

impl Located {
    pub(super) fn read(input: &mut Decoder<'_, '_>) -> Result<Self, Error> {
        Ok(Self {
            at: input.offset(),
            id: input.u()?,
        })
    }
}

pub(super) fn read(
    input: &mut Decoder<'_, '_>,
    n: usize,
    mem: &mut Buffers<'_>,
) -> Result<Vec<Located>, Error> {
    let at = input.offset();
    let tag = input.octet()?;
    if tag > 2 {
        return Err(Code::Vector.at(at));
    }
    input.charge(n)?;
    if tag == 1 {
        packed(input, n, at, mem)
    } else {
        varints(input, n, tag == 2, at, mem)
    }
}

/// The `width` low bits of the little-endian bit string at bit `bit`, with
/// `width` at most 64. The bit string extends past `bytes` as zeros.
fn unpack(bytes: &[u8], bit: usize, width: u32) -> u64 {
    let tail = bytes.get(bit / 8..).unwrap_or_default();
    let window = if let Some(chunk) = tail.first_chunk::<16>() {
        u128::from_le_bytes(*chunk)
    } else {
        let mut padded = [0; 16];
        padded[..tail.len()].copy_from_slice(tail);
        u128::from_le_bytes(padded)
    };
    let shifted = (window >> (bit % 8)).to_le_bytes();
    let mut low = [0; 8];
    low.copy_from_slice(&shifted[..8]);
    let mask = u64::MAX.checked_shr(64 - width).unwrap_or(0);
    u64::from_le_bytes(low) & mask
}

fn packed(
    input: &mut Decoder<'_, '_>,
    n: usize,
    at: usize,
    mem: &mut Buffers<'_>,
) -> Result<Vec<Located>, Error> {
    let base = input.u()?;
    let start = input.offset();
    let raw = input.octet()?;
    let width = usize::from(raw);
    if width > 64 {
        return Err(Code::Vector.at(start));
    }
    let bits = width.checked_mul(n).ok_or_else(|| Code::Vector.at(start))?;
    let origin = input.offset();
    let bytes = input.take(bits.div_ceil(8))?;
    if !bits.is_multiple_of(8) && bytes[bits / 8] >> (bits % 8) != 0 {
        return Err(Code::Vector.at(origin + bits / 8));
    }
    let mut values = Vec::new();
    mem.reserve(&mut values, n).map_err(storage(at))?;
    let mut bit = 0;
    for _ in 0..n {
        input.charge(0)?;
        let (offset, at) = if width == 0 {
            (0, start)
        } else {
            (unpack(bytes, bit, u32::from(raw)), origin + bit / 8)
        };
        let id = base
            .checked_add(offset)
            .ok_or_else(|| Code::Vector.at(at))?;
        values.push(Located { id, at });
        bit += width;
    }
    Ok(values)
}

fn varints(
    input: &mut Decoder<'_, '_>,
    n: usize,
    delta: bool,
    at: usize,
    mem: &mut Buffers<'_>,
) -> Result<Vec<Located>, Error> {
    // A malformed count alone cannot request a large vector.
    // Each U takes at least one octet. Reading fields as we go retains
    // the first varint failure where the available input is short.
    let mut values = Vec::new();
    mem.reserve(&mut values, n.min(input.remaining().len()))
        .map_err(storage(at))?;
    let mut sum = 0_u64;
    for _ in 0..n {
        let mut next = Located::read(input)?;
        if delta {
            sum = sum
                .checked_add(next.id)
                .ok_or_else(|| Code::Vector.at(next.at))?;
            next.id = sum;
        }
        values.push(next);
    }
    Ok(values)
}

fn octets(n: u64) -> usize {
    ((64 - n.leading_zeros()).max(1).div_ceil(7)) as usize
}

/// Choose a shortest form, preferring plain integers on ties.
pub(super) fn write(out: &mut Encoder<'_>, values: &[u64]) -> Result<(), Error> {
    let mut plain = 0_u128;
    let mut gaps = Some(0_u128);
    let mut previous = 0;
    let mut base = u64::MAX;
    let mut high = 0;
    for &id in values {
        out.checkpoint()?;
        base = base.min(id);
        high = high.max(id);
        plain += octets(id) as u128;
        gaps = gaps.and_then(|sum| {
            id.checked_sub(previous)
                .map(|gap| sum + octets(gap) as u128)
        });
        previous = id;
    }
    if !values.is_empty() {
        let width = (64 - (high - base).leading_zeros()).to_le_bytes()[0];
        let packed =
            (values.len() as u128 * u128::from(width)).div_ceil(8) + 1 + octets(base) as u128;
        if packed < plain && gaps.is_none_or(|len| packed <= len) {
            return write_packed(out, values, base, width);
        }
    }
    let delta = gaps.is_some_and(|len| len < plain);
    out.put(&[if delta { 2 } else { 0 }])?;
    previous = 0;
    for &id in values {
        out.u(if delta { id - previous } else { id })?;
        previous = id;
    }
    Ok(())
}

fn write_packed(out: &mut Encoder<'_>, values: &[u64], base: u64, width: u8) -> Result<(), Error> {
    out.put(&[1])?;
    out.u(base)?;
    out.put(&[width])?;
    let mut pending = 0_u128;
    let mut used = 0_u32;
    for &id in values {
        out.checkpoint()?;
        pending |= u128::from(id - base) << used;
        used += u32::from(width);
        while used >= 8 {
            out.put(&[pending.to_le_bytes()[0]])?;
            pending >>= 8;
            used -= 8;
        }
    }
    if used != 0 {
        out.put(&[pending.to_le_bytes()[0]])?;
    }
    Ok(())
}
