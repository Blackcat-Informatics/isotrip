// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A sequence of compressed members with nothing before, between or after them.
//! The decoder reports each checked header before decoding its content. The
//! definition determines whether to admit the member and its metadata.

use crate::{Error, Meter, append};
use isotrip_format::{Code, Disposition, Feature, MemberSequence, Quantity};
use std::io::Write;
use thin_rust_deflate::{GzipDecoder, GzipWriter, Level, MemberHeader, MemberStatus};

/// The most octets handled between two checks for cancellation. It is a
/// granularity and bounds nothing: the ceilings of the caller do that.
pub(crate) const STEP: usize = 32 * 1024;

fn refusal(error: thin_rust_deflate::Error) -> Error {
    match error.kind() {
        thin_rust_deflate::ErrorKind::LimitExceeded { .. } => Error::Limit(Quantity::Decoded),
        _ => Error::Member(error),
    }
}

/// Apply the metadata operand to a header that the decoder accepted: a name,
/// a comment, an extra field or a modification time is metadata.
fn inspect(header: MemberHeader, metadata: Disposition, meter: &Meter<'_>) -> Result<(), Error> {
    let carried = header.has_extra()
        || header.has_name()
        || header.has_comment()
        || header.has_modification_time();
    if metadata == Disposition::Refuse && carried {
        return Err(meter.excluded("metadata in a member header"));
    }
    Ok(())
}

/// Decode every member of a sequence and check each one.
///
/// Each member header is decided before the content of its member is decoded: a
/// second member is admitted as [`Feature::FurtherMember`], and every member is
/// held to the metadata operand.
///
/// # Errors
/// Refuse an operand out of range, a damaged or cut member, other octets after
/// a member and an empty input. Refuse a second member that the admission
/// refuses, header metadata that the operand refuses, input, decoded or scratch
/// octets above their ceilings, and a cancelled request.
pub(crate) fn read_members(
    mut input: &[u8],
    operands: MemberSequence,
    meter: &mut Meter<'_>,
) -> Result<Vec<u8>, Error> {
    operands.check().map_err(Error::Operand)?;
    meter.charge(Quantity::Input, input.len())?;
    let size = STEP.min(meter.left[Quantity::Scratch]);
    if size == 0 {
        return Err(Error::Limit(Quantity::Scratch));
    }
    meter.charge(Quantity::Scratch, size)?;
    let mut decoder = GzipDecoder::new();
    decoder.set_limit(u64::try_from(meter.left[Quantity::Decoded]).unwrap_or(u64::MAX));
    let mut buffer = vec![0; size];
    let mut out = Vec::new();
    loop {
        meter.check()?;
        let piece = &input[..input.len().min(STEP)];
        let progress = decoder.feed_member(piece, &mut buffer).map_err(refusal)?;
        input = &input[progress.consumed..];
        if let MemberStatus::Header(header) = progress.status {
            // The decoder counts only completed members. Decide the extension
            // once, at the first checked header after the initial member.
            if decoder.members() == 1 {
                meter.admit(Feature::FurtherMember)?;
            }
            inspect(header, operands.metadata, meter)?;
        }
        meter.charge(Quantity::Decoded, progress.written)?;
        append(&mut out, &buffer[..progress.written], Quantity::Decoded)?;
        if input.is_empty() && progress.status != MemberStatus::OutputFull {
            break;
        }
    }
    decoder.finish().map_err(refusal)?;
    Ok(out)
}

/// A destination that charges the product before it keeps any octet.
struct Product<'m, 'a> {
    meter: &'m mut Meter<'a>,
    out: Vec<u8>,
    refused: Option<Error>,
}

impl Write for Product<'_, '_> {
    fn write(&mut self, octets: &[u8]) -> std::io::Result<usize> {
        let kept = self
            .meter
            .charge(Quantity::Product, octets.len())
            .and_then(|()| append(&mut self.out, octets, Quantity::Product));
        match kept {
            Ok(()) => Ok(octets.len()),
            Err(error) => {
                self.refused = Some(error);
                Err(std::io::ErrorKind::Other.into())
            }
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}

/// Encode the octets as one member at the declared level.
/// # Errors
/// Refuse a level out of range, content above the input ceiling, a member
/// above the product ceiling or a cancelled request.
pub(crate) fn write_member(
    input: &[u8],
    operands: MemberSequence,
    meter: &mut Meter<'_>,
) -> Result<Vec<u8>, Error> {
    operands.check().map_err(Error::Operand)?;
    let level = Level::new(operands.level).ok_or(Error::Operand(Code::Schema))?;
    meter.charge(Quantity::Input, input.len())?;
    let stop = meter.stop;
    let mut product = Product {
        meter,
        out: Vec::new(),
        refused: None,
    };
    let mut writer = GzipWriter::new(&mut product, level);
    // A step that yields no output still observes a stop request.
    let written = input.chunks(STEP).try_for_each(|step| {
        stop.check()
            .map_err(|_stop| std::io::ErrorKind::Interrupted)?;
        writer.write_all(step)
    });
    let finished = written.and_then(|()| writer.finish().map(|_product| ()));
    match finished {
        Ok(()) => Ok(product.out),
        Err(_io) => {
            // The destination keeps its reason. Otherwise the request stopped.
            product.meter.check()?;
            Err(product.refused.unwrap_or(Error::Limit(Quantity::Product)))
        }
    }
}
