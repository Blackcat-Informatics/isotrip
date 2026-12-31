// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The entry functions. Each takes a plan that a registry compiled from a
//! definition, runs the operations that the plan lists with the operands that
//! the definition states. A read answers a feature of the input through
//! [`Plan::feature`], and a write answers a feature of the content from the
//! exclusions of the definition alone. A refusal that the definition makes
//! carries its identity.

use crate::lines::{self, Line};
use crate::members::{read_members, write_member};
use crate::{Error, Meter, whole_extent};
use isotrip_core::Cancellation;
use isotrip_format::{
    Algorithm, Amounts, Code, Direction, Feature, LineFraming, OctetsBinding, Plan, Storage,
};
use std::borrow::Cow;

/// Read the octets of a plan of the model of opaque octets: the operations in
/// the order of the reader, the outermost first.
/// # Errors
/// Refuse a plan of another model or direction, a whole sequence that is not
/// intact, a feature that the definition excludes or the registry lacks, input
/// or decoded octets above their ceilings, and a cancelled request.
pub fn read_octets<'a>(
    plan: &Plan,
    input: &'a [u8],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Cow<'a, [u8]>, Error> {
    let binding = octets(plan, Direction::Read)?;
    let admission = |feature| plan.feature(feature).map(drop);
    let mut meter = Meter::new(limits, stop, plan.pin(), &admission);
    let mut data = Cow::Borrowed(input);
    for &operation in &binding.read {
        data = apply(operation, binding, data, true, &mut meter)?;
    }
    Ok(data)
}

/// Write the octets of a plan of the model of opaque octets: the operations in
/// the reverse of the order of the writer, the innermost first.
/// # Errors
/// Refuse a plan of another model or direction, an operand out of range,
/// content or product above their ceilings, and a cancelled request.
pub fn write_octets<'a>(
    plan: &Plan,
    content: &'a [u8],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Cow<'a, [u8]>, Error> {
    let binding = octets(plan, Direction::Write)?;
    let admission = |feature| carried(plan, feature);
    let mut meter = Meter::new(limits, stop, plan.pin(), &admission);
    let mut data = Cow::Borrowed(content);
    for &operation in binding.write.iter().rev() {
        data = apply(operation, binding, data, false, &mut meter)?;
    }
    Ok(data)
}

/// Divide the UTF-8 text of a plan of the model of lines into its lines.
/// Compilation guarantees that a plan of that model holds the framing operation
/// alone in its direction, so this runs no other operation.
/// # Errors
/// Refuse a plan of another model or direction, octets that are no UTF-8, a
/// feature that the definition excludes or the registry lacks, input, lines or
/// scratch octets above their ceilings, and a cancelled request.
pub fn read_lines<'a>(
    plan: &Plan,
    input: &'a [u8],
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Vec<Line<'a>>, Error> {
    let framing = framing(plan, Direction::Read)?;
    let admission = |feature| plan.feature(feature).map(drop);
    let mut meter = Meter::new(limits, stop, plan.pin(), &admission);
    lines::split(input, framing, &mut meter)
}

/// Join the lines of a plan of the model of lines, each with its separator.
/// Compilation guarantees that a plan of that model holds the framing operation
/// alone in its direction, so this runs no other operation.
/// # Errors
/// Refuse a plan of another model or direction, lines that a reader would
/// divide otherwise, lines that hold a feature that the definition excludes, a
/// product above its ceiling, and a cancelled request.
pub fn write_lines<'a>(
    plan: &Plan,
    lines: impl IntoIterator<Item = &'a str>,
    limits: Amounts,
    stop: &Cancellation,
) -> Result<Vec<u8>, Error> {
    let framing = framing(plan, Direction::Write)?;
    let admission = |feature| carried(plan, feature);
    let mut meter = Meter::new(limits, stop, plan.pin(), &admission);
    lines::join(lines, framing, &mut meter)
}

/// The admission of a write. The writing operation carries every feature that
/// the definition does not exclude, so it needs no extension of the receiver.
fn carried(plan: &Plan, feature: Feature) -> Result<(), Code> {
    if plan.storage().exclusions().contains(&feature) {
        Err(Code::Excluded)
    } else {
        Ok(())
    }
}

fn octets(plan: &Plan, direction: Direction) -> Result<&OctetsBinding, Error> {
    plan.require(direction)
        .map_err(|_other| Error::Unsupported("plan of the other direction"))?;
    match plan.storage() {
        Storage::Octets(binding) => Ok(binding),
        Storage::Rows(_)
        | Storage::Lines(_)
        | Storage::Tree(_)
        | Storage::Matrix(_)
        | Storage::Dataset(_)
        | Storage::Events(_)
        | Storage::Image(_)
        | Storage::Unit(_)
        | Storage::Documents(_)
        | Storage::Outline(_)
        | Storage::Parts(_) => Err(Error::Unsupported("plan of a model other than octets")),
    }
}

fn framing(plan: &Plan, direction: Direction) -> Result<LineFraming, Error> {
    plan.require(direction)
        .map_err(|_other| Error::Unsupported("plan of the other direction"))?;
    let Storage::Lines(binding) = plan.storage() else {
        return Err(Error::Unsupported("plan of a model other than lines"));
    };
    Ok(binding.framing)
}

fn apply<'a>(
    operation: Algorithm,
    binding: &OctetsBinding,
    data: Cow<'a, [u8]>,
    reading: bool,
    meter: &mut Meter<'_>,
) -> Result<Cow<'a, [u8]>, Error> {
    match operation {
        Algorithm::WholeExtent => Ok(match data {
            Cow::Borrowed(octets) => Cow::Borrowed(whole_extent(octets, reading, meter)?),
            Cow::Owned(octets) => {
                whole_extent(&octets, reading, meter)?;
                Cow::Owned(octets)
            }
        }),
        Algorithm::Members => {
            let operands = binding.members.ok_or(Error::Operand(Code::Schema))?;
            Ok(Cow::Owned(if reading {
                read_members(&data, operands, meter)?
            } else {
                write_member(&data, operands, meter)?
            }))
        }
        _ => Err(Error::Unsupported("operation outside the model of octets")),
    }
}
