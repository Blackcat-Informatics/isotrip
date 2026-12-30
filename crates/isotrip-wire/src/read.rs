// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Standalone physical envelopes. No record escapes a failed integrity check.

use std::io::{ErrorKind, Read};

use crate::{
    Cancellation, Code, Decoder, Envelope, Error, FrameLimits, Mode, Record, checkpoint,
    frame::{Admission, cursor},
    hash,
};

const COMPACT_PROBE: usize = 65_579 + 1;

/// Buffer a finite input through EOF and verify its physical envelope.
/// Interrupted reads retry. Short reads can split any field. The input
/// buffer counts toward scratch in addition to the record descriptors.
///
/// # Errors
/// Returns [`decode`] failures, `E_IO` with the original transport error,
/// or `E_LIMIT` before buffering excess input. No prefix is returned.
pub fn read(
    input: impl Read,
    mode: Mode,
    expected: Option<[u8; 32]>,
    mut limits: FrameLimits,
    stop: &Cancellation,
) -> Result<Vec<u8>, Error> {
    let bytes = buffer(input, mode, limits, stop)?;
    limits.scratch -= bytes.len();
    decode(&bytes, mode, expected, limits, stop)?;
    Ok(bytes)
}

pub(super) fn buffer(
    mut input: impl Read,
    mode: Mode,
    limits: FrameLimits,
    stop: &Cancellation,
) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    let cap = limits.wire.bytes.min(limits.scratch);
    // One byte beyond the largest Compact suffices to establish surplus.
    // Keep it for the framing check when the caller's limits allow it.
    let mut buffer = [0; 4096];
    loop {
        let at = bytes.len();
        checkpoint(stop, at)?;
        let mut want = buffer.len().min((cap - at).saturating_add(1));
        if mode == Mode::Compact {
            want = want.min(COMPACT_PROBE - at);
            if want == 0 {
                break;
            }
        }
        let n = match input.read(&mut buffer[..want]) {
            Ok(0) => break,
            Ok(n) if n <= want => n,
            Ok(_) => return Err(Code::Io.at(at)),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(Error {
                    source: Some(e),
                    ..Code::Io.at(at)
                });
            }
        };
        if n > cap - at {
            return Err(Code::Limit.at(cap));
        }
        bytes
            .try_reserve(n)
            .map_err(|_reserve| Code::Limit.at(at))?;
        bytes.extend_from_slice(&buffer[..n]);
    }
    Ok(bytes)
}

/// Verify exactly one physical envelope in the requested mode. Supply an
/// optional external Archive root, final chain or Compact commitment.
/// Returned records borrow stored bytes. This operation checks framing and
/// declared expansion only. Validate body grammar, compression content,
/// priors and semantic record order separately before committing a unit.
///
/// # Errors
/// Returns [`Error`] on an invalid boundary, failed integrity check,
/// exceeded limit, allocation refusal or cancellation.
pub fn decode<'a>(
    bytes: &'a [u8],
    mode: Mode,
    expected: Option<[u8; 32]>,
    limits: FrameLimits,
    stop: &Cancellation,
) -> Result<Envelope<'a>, Error> {
    checkpoint(stop, 0)?;
    if bytes.len() > limits.wire.bytes {
        return Err(Code::Limit.at(limits.wire.bytes));
    }
    let mut input = cursor(bytes, 0, stop)?;
    for (at, byte) in mode.header().into_iter().enumerate() {
        if input.octet()? != byte {
            return Err(match at {
                0..=3 => Code::Magic,
                4 | 5 => Code::Version,
                6 => Code::Mode,
                _ => Code::Flags,
            }
            .at(at));
        }
    }
    let mut admission = Admission::new(limits, stop);
    let (result, commitment, at) = match mode {
        Mode::Compact => {
            let data = input.b(crate::COMPACT_LIMIT)?;
            let at = input.offset();
            let digest = hash(&[&bytes[..at]], stop)?;
            verify(&mut input, digest, Code::Hash)?;
            input.finish()?;
            admission.compact(data, at - data.len())?;
            (Envelope::Compact(data), digest, at)
        }
        Mode::Stream => stream(input, &mut admission)?,
        Mode::Archive => archive(bytes, &mut admission)?,
    };
    if expected.is_some_and(|pin| pin != commitment) {
        let mismatch = Code::Hash.at(at);
        return Err(match &result {
            Envelope::Stream(records) => mismatch.in_record(records.len() - 1),
            _ => mismatch,
        });
    }
    checkpoint(stop, bytes.len())?;
    Ok(result)
}

fn verify(input: &mut Decoder<'_, '_>, digest: [u8; 32], code: Code) -> Result<(), Error> {
    let at = input.offset();
    if input.take(32)? != digest {
        return Err(code.at(at));
    }
    Ok(())
}

fn record<'a>(
    input: &mut Decoder<'a, '_>,
    mode: Mode,
    admission: &mut Admission<'_>,
) -> Result<Record<'a>, Error> {
    let at = input.offset();
    let kind = input.octet()?;
    let positive = Admission::key_rule(mode, kind, at)?;
    let key = input.u()?;
    if (key != 0) != positive {
        return Err(Code::Order.at(at + 1));
    }
    let codec = input.octet()?;
    Admission::codec(kind, codec, input.offset() - 1)?;
    let raw_length = input.length(admission.limits.raw_record)?;
    admission.admit(kind, raw_length, at)?;
    let stored = input.b(admission.limits.wire.bytes)?;
    let value = Record {
        kind,
        key,
        codec,
        raw_length,
        stored,
    };
    admission.body(codec, raw_length, stored, input.offset() - stored.len())?;
    Ok(value)
}

fn reserve(records: &mut Vec<Record<'_>>, limits: FrameLimits, at: usize) -> Result<(), Error> {
    let cap = limits
        .wire
        .items
        .min(limits.scratch / size_of::<Record<'_>>());
    let used = records.len();
    if used >= cap {
        return Err(Code::Limit.at(at));
    }
    if used == records.capacity() {
        records
            .try_reserve_exact(used.max(1).min(cap - used))
            .map_err(|_reserve| Code::Limit.at(at))?;
    }
    Ok(())
}

type Verified<'a> = (Envelope<'a>, [u8; 32], usize);

fn stream<'a>(
    mut input: Decoder<'a, '_>,
    admission: &mut Admission<'_>,
) -> Result<Verified<'a>, Error> {
    let mut records = Vec::new();
    let mut chain = hash(&[&Mode::Stream.header()], admission.stop)?;
    loop {
        let at = input.offset();
        let start = input.remaining();
        let index = records.len();
        let here = |e: Error| e.in_record(index);
        if start.is_empty() {
            return Err(here(Code::End.at(at)));
        }
        reserve(&mut records, admission.limits, at).map_err(here)?;
        let value = record(&mut input, Mode::Stream, admission).map_err(here)?;
        let end = input.offset();
        chain =
            hash(&[&chain, &start[..end - at]], admission.stop).map_err(|e| here(e.code.at(at)))?;
        verify(&mut input, chain, Code::Hash).map_err(here)?;
        records.push(value);
        if value.kind == 0x7f {
            input.finish()?;
            return Ok((Envelope::Stream(records), chain, end));
        }
    }
}

fn archive<'a>(bytes: &'a [u8], admission: &mut Admission<'_>) -> Result<Verified<'a>, Error> {
    let stop = admission.stop;
    let tail = bytes
        .len()
        .checked_sub(44)
        .filter(|&n| n >= 8)
        .ok_or_else(|| Code::Eof.at(bytes.len()))?;
    let mut trailer = cursor(&bytes[tail..], tail, stop)?;
    let length = usize::try_from(trailer.l64()?)
        .ok()
        .filter(|&n| n <= admission.limits.directory)
        .ok_or_else(|| Code::Limit.at(tail))?;
    let start = tail
        .checked_sub(length)
        .filter(|&n| n >= 8)
        .ok_or_else(|| Code::Index.at(tail))?;
    if !bytes.ends_with(b"IEND") {
        return Err(Code::Index.at(tail + 40));
    }
    let root = hash(
        &[&Mode::Archive.header(), &bytes[start..tail + 8], b"IEND"],
        stop,
    )
    .map_err(|e| e.code.at(start))?;
    verify(&mut trailer, root, Code::Root)?;
    let mut directory = cursor(&bytes[start..tail], start, stop)?;
    let count = directory.length(admission.limits.wire.items)?;
    let mut records = Vec::new();
    let mut at = 8usize;
    for index in 0..count {
        let here = |e: Error| e.in_record(index);
        reserve(&mut records, admission.limits, at).map_err(here)?;
        let kind = directory.octet().map_err(here)?;
        let key = directory.u().map_err(here)?;
        let extent = directory.u().map_err(here)?;
        let end = usize::try_from(extent)
            .ok()
            .and_then(|n| at.checked_add(n))
            .filter(|&end| end <= start && end > at)
            .ok_or_else(|| here(Code::Index.at(at)))?;
        let data = &bytes[at..end];
        verify(
            &mut directory,
            hash(&[data], stop).map_err(|e| here(e.code.at(at)))?,
            Code::Hash,
        )
        .map_err(here)?;
        let mut input = cursor(data, at, stop)?;
        let value = record(&mut input, Mode::Archive, admission).map_err(here)?;
        if !input.remaining().is_empty() || kind != value.kind || key != value.key {
            return Err(here(Code::Index.at(at)));
        }
        records.push(value);
        at = end;
    }
    if at != start {
        return Err(Code::Index.at(at));
    }
    if !directory.remaining().is_empty() {
        return Err(Code::Index.at(directory.offset()));
    }
    Ok((Envelope::Archive(records), root, tail + 8))
}
