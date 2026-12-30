// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stage one complete physical encoding, including its integrity bytes.

use crate::{
    Cancellation, Code, Encoder, Envelope, Error, FrameLimits, Limits, Mode, Record,
    frame::Admission, hash,
};

fn output(max: usize, stop: &Cancellation) -> Encoder<'_> {
    Encoder::new(
        Limits {
            items: max.saturating_mul(2).saturating_add(1),
            bytes: max,
        },
        stop,
    )
}

/// Stored bytes plus an allowance per record for its fields, digest and
/// directory entry.
fn estimate(value: &Envelope<'_>) -> usize {
    match value {
        Envelope::Compact(data) => data.len().saturating_add(96),
        Envelope::Stream(records) | Envelope::Archive(records) => {
            records.iter().fold(96, |sum: usize, record| {
                sum.saturating_add(record.stored.len()).saturating_add(96)
            })
        }
    }
}

/// Encode one physical envelope. Supply already encoded bodies. As for
/// [`crate::decode`], payload semantics and decompression are outside this
/// contract. Include exactly one terminal END in a Stream.
///
/// # Errors
/// Returns [`Error`] for invalid physical fields, missing END, surplus
/// records, cancellation, allocation failure or exceeded limits. No partial
/// encoding is returned.
pub fn encode(
    value: &Envelope<'_>,
    limits: FrameLimits,
    stop: &Cancellation,
) -> Result<Vec<u8>, Error> {
    let mut admission = Admission::new(limits, stop);
    let mut writer = output(limits.wire.bytes, stop);
    // A capacity hint within the wire limit. Each write still reserves and
    // refuses on its own, so a declined hint changes no verdict.
    let _hint = writer
        .bytes
        .try_reserve(estimate(value).min(limits.wire.bytes));
    match value {
        Envelope::Compact(data) => {
            writer.put(&Mode::Compact.header())?;
            if data.len() > crate::COMPACT_LIMIT {
                return Err(Code::Limit.at(8));
            }
            writer.u(data.len() as u64)?;
            let at = writer.bytes.len();
            writer.put(data)?;
            admission.compact(data, at)?;
            let commitment = hash(&[&writer.bytes], stop)?;
            writer.put(&commitment)?;
        }
        Envelope::Stream(records) => stream(&mut writer, records, &mut admission)?,
        Envelope::Archive(records) => archive(&mut writer, records, &mut admission)?,
    }
    writer.finish()
}

fn record(
    out: &mut Encoder<'_>,
    value: Record<'_>,
    mode: Mode,
    admission: &mut Admission<'_>,
) -> Result<(), Error> {
    let at = out.bytes.len();
    out.put(&[value.kind])?;
    let positive = Admission::key_rule(mode, value.kind, at)?;
    if (value.key != 0) != positive {
        return Err(Code::Order.at(at + 1));
    }
    out.u(value.key)?;
    Admission::codec(value.kind, value.codec, out.bytes.len())?;
    out.put(&[value.codec])?;
    admission.admit(value.kind, value.raw_length, at)?;
    out.u(value.raw_length as u64)?;
    out.u(value.stored.len() as u64)?;
    let payload = out.bytes.len();
    out.put(value.stored)?;
    admission.body(value.codec, value.raw_length, value.stored, payload)
}

fn stream(
    out: &mut Encoder<'_>,
    records: &[Record<'_>],
    admission: &mut Admission<'_>,
) -> Result<(), Error> {
    out.put(&Mode::Stream.header())?;
    let mut chain = hash(&[&out.bytes], admission.stop)?;
    for (index, &value) in records.iter().enumerate() {
        let at = out.bytes.len();
        let here = |e: Error| e.in_record(index);
        record(out, value, Mode::Stream, admission).map_err(here)?;
        chain =
            hash(&[&chain, &out.bytes[at..]], admission.stop).map_err(|e| here(e.code.at(at)))?;
        out.put(&chain).map_err(here)?;
        if value.kind == 0x7f {
            if index + 1 != records.len() {
                return Err(Code::Trailing.at(out.bytes.len()));
            }
            return Ok(());
        }
    }
    Err(Code::End.at(out.bytes.len()).in_record(records.len()))
}

fn archive(
    out: &mut Encoder<'_>,
    records: &[Record<'_>],
    admission: &mut Admission<'_>,
) -> Result<(), Error> {
    let limits = admission.limits;
    out.put(&Mode::Archive.header())?;
    let mut directory = output(limits.directory.min(limits.scratch), admission.stop);
    directory
        .u(records.len() as u64)
        .map_err(|e| e.code.at(out.bytes.len()))?;
    for (index, &value) in records.iter().enumerate() {
        let at = out.bytes.len();
        let here = |e: Error| e.in_record(index);
        record(out, value, Mode::Archive, admission).map_err(here)?;
        let data = &out.bytes[at..];
        let local = |e: Error| here(e.code.at(at));
        let digest = hash(&[data], admission.stop).map_err(local)?;
        directory.put(&[value.kind]).map_err(local)?;
        directory.u(value.key).map_err(local)?;
        directory.u(data.len() as u64).map_err(local)?;
        directory.put(&digest).map_err(local)?;
    }
    let start = out.bytes.len();
    let directory = directory.finish().map_err(|e| e.code.at(start))?;
    out.put(&directory)?;
    out.l64(directory.len() as u64)?;
    let root = hash(
        &[&Mode::Archive.header(), &out.bytes[start..], b"IEND"],
        admission.stop,
    )
    .map_err(|e| e.code.at(start))?;
    out.put(&root)?;
    out.put(b"IEND")
}
