// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Operations over octets: a whole extent, a sequence of compressed members
//! and UTF-8 text as ordered lines. The entry functions run the operations
//! that a compiled plan lists, with the operands that its definition states
//! and under the ceilings of the caller, and return no partial result.
//! [`registry`] states which operations this package implements.

mod entry;
mod lines;
mod members;
/// Operations over the bytes of a format. They name nothing of the declaration
/// language or of this package outside their own module.
mod operation {
    pub(crate) mod framing;
}
#[cfg(test)]
mod tests;

pub use entry::{read_lines, read_octets, write_lines, write_octets};
pub use lines::Line;

use isotrip_core::{Cancellation, Interrupt};
use isotrip_format::{Algorithm, Amounts, Code, Feature, Pin, Quantity, Registry};

/// Contracts provided by the local operations over octets.
#[must_use]
pub fn registry() -> Registry {
    Registry::new([
        Algorithm::WholeExtent,
        Algorithm::Members,
        Algorithm::FurtherMembers,
        Algorithm::Lines,
        Algorithm::FinalLine,
        Algorithm::LeadingMark,
    ])
}

/// Whether an operation may carry an observed feature, or the code of the
/// refusal.
type Admission<'a> = dyn Fn(Feature) -> Result<(), Code> + 'a;

/// The account of one operation: what the caller still allows, its stop request,
/// the definition that it serves and the admission of features.
struct Meter<'a> {
    left: Amounts,
    stop: &'a Cancellation,
    definition: &'a Pin,
    admission: &'a Admission<'a>,
}

impl std::fmt::Debug for Meter<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Meter")
            .field("left", &self.left)
            .field("stop", &self.stop)
            .field("definition", &self.definition)
            .finish_non_exhaustive()
    }
}

impl<'a> Meter<'a> {
    /// Account for operations under the ceilings of the caller.
    const fn new(
        limits: Amounts,
        stop: &'a Cancellation,
        definition: &'a Pin,
        admission: &'a Admission<'a>,
    ) -> Self {
        Self {
            left: limits,
            stop,
            definition,
            admission,
        }
    }

    /// The refusal of what the definition excludes, with the identity of the definition.
    fn excluded(&self, reason: &'static str) -> Error {
        Error::Excluded {
            definition: Box::new(self.definition.clone()),
            reason,
        }
    }

    fn check(&self) -> Result<(), Error> {
        self.stop.check().map_err(Error::Cancelled)
    }

    fn charge(&mut self, quantity: Quantity, count: usize) -> Result<(), Error> {
        self.check()?;
        self.left.spend(quantity, count).map_err(Error::Limit)
    }

    fn admit(&self, feature: Feature) -> Result<(), Error> {
        self.check()?;
        match (self.admission)(feature) {
            Ok(()) => Ok(()),
            Err(Code::Excluded) => Err(self.excluded(match feature {
                Feature::FurtherMember => "a further member",
                Feature::UnterminatedLine => "a last line without a separator",
                Feature::ByteOrderMark => "a byte order mark",
                _ => "a feature of the input",
            })),
            Err(code) => Err(Error::Refused { feature, code }),
        }
    }
}

/// Why an operation returned no result.
#[derive(Debug)]
pub enum Error {
    /// Stopped by the caller.
    Cancelled(Interrupt),
    /// A ceiling of the caller was reached.
    Limit(Quantity),
    /// The registry of the receiver or the admission refused a feature of the
    /// input that no definition excludes.
    Refused {
        /// The observed feature.
        feature: Feature,
        /// The code that the admission gave.
        code: Code,
    },
    /// A typed operand is out of its range or selects what no operation does.
    Operand(Code),
    /// The definition excludes what the input holds.
    Excluded {
        /// The identity of the definition.
        definition: Box<Pin>,
        /// What the input holds.
        reason: &'static str,
    },
    /// The plan is of another model or direction than the entry function takes,
    /// or names an operation outside the model of octets.
    Unsupported(&'static str),
    /// The octets are no whole sequence of intact members.
    Member(thin_rust_deflate::Error),
    /// The octets are no UTF-8 text.
    Text(std::str::Utf8Error),
    /// Supplied lines would not be read back as the same lines.
    Framing(&'static str),
}

impl Error {
    /// The diagnostic code of this failure.
    #[must_use]
    pub const fn code(&self) -> Code {
        match self {
            Self::Cancelled(_) => Code::Cancel,
            Self::Limit(_) => Code::Limit,
            Self::Refused { code, .. } | Self::Operand(code) => *code,
            Self::Excluded { .. } => Code::Excluded,
            Self::Unsupported(_) => Code::Capability,
            Self::Member(_) | Self::Text(_) | Self::Framing(_) => Code::Type,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let code = self.code();
        match self {
            Self::Cancelled(value) => write!(f, "{code}: {value}"),
            Self::Limit(quantity) => write!(f, "{code}: {quantity:?}"),
            Self::Refused { feature, .. } => write!(f, "{code}: {feature:?}"),
            Self::Operand(_) => write!(f, "{code}: operand not admitted"),
            Self::Member(value) => write!(f, "{code}: {value}"),
            Self::Text(value) => write!(f, "{code}: {value}"),
            Self::Excluded { definition, reason } => write!(
                f,
                "{code}: {} revision {}: {reason}",
                definition.id, definition.revision
            ),
            Self::Unsupported(value) | Self::Framing(value) => write!(f, "{code}: {value}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cancelled(value) => Some(value),
            Self::Member(value) => Some(value),
            Self::Text(value) => Some(value),
            _ => None,
        }
    }
}

/// Append to a result, reporting a failed allocation against its quantity.
fn append(out: &mut Vec<u8>, octets: &[u8], quantity: Quantity) -> Result<(), Error> {
    out.try_reserve(octets.len())
        .map_err(|_allocation| Error::Limit(quantity))?;
    out.extend_from_slice(octets);
    Ok(())
}

/// Pass a whole extent through unchanged, in either direction. A read charges
/// the extent as input. A write charges it as input and as product.
/// # Errors
/// Refuse an extent above the input ceiling, a written extent above the
/// product ceiling, or a cancelled request.
fn whole_extent<'a>(
    octets: &'a [u8],
    reading: bool,
    meter: &mut Meter<'_>,
) -> Result<&'a [u8], Error> {
    meter.charge(Quantity::Input, octets.len())?;
    if !reading {
        meter.charge(Quantity::Product, octets.len())?;
    }
    Ok(octets)
}
