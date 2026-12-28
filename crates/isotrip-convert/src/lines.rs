// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The operation of lines of a unit, run from the plan of a definition.

use isotrip_format::{Amounts, Code, Plan, Quantity};
use isotrip_model::{Cancellation, Interrupt, Limits, Line, LineOperation, LinesError};

/// The operation of lines that a receiver hands to a unit: the plan that it
/// compiled from a definition of the model of lines, the bounds of the unit and
/// the stop request.
#[derive(Debug, Clone, Copy)]
pub struct LineReader<'a> {
    plan: std::result::Result<&'a Plan, Code>,
    bounds: Limits,
    stop: &'a Cancellation,
}

impl<'a> LineReader<'a> {
    /// Bind a plan, or the reason why the receiver has none, to the input
    /// bounds of the unit and the stop request. A text holds at most as many
    /// octets and lines as `bounds` admits octets and items. With an error for
    /// a plan, every text is refused with it.
    #[must_use]
    pub const fn new(
        plan: std::result::Result<&'a Plan, Code>,
        bounds: Limits,
        stop: &'a Cancellation,
    ) -> Self {
        Self { plan, bounds, stop }
    }

    fn ceilings(&self) -> Amounts {
        let mut ceilings = Amounts::ZERO;
        ceilings.set(Quantity::Input, self.bounds.bytes);
        ceilings.set(Quantity::Rows, self.bounds.items);
        // The index of the lines holds one entry for each line.
        ceilings.set(
            Quantity::Scratch,
            self.bounds
                .items
                .saturating_mul(size_of::<isotrip_octets::Line<'_>>()),
        );
        ceilings
    }
}

impl LineOperation for LineReader<'_> {
    fn split<'t>(&self, text: &'t str) -> std::result::Result<Vec<Line<'t>>, LinesError> {
        let plan = self.plan.map_err(|code| {
            let cause = format!("{code}: no definition of lines is selected").into();
            if code == Code::Conflict {
                LinesError::Conflict(cause)
            } else {
                LinesError::Capability(cause)
            }
        })?;
        let lines = isotrip_octets::read_lines(plan, text.as_bytes(), self.ceilings(), self.stop)
            .map_err(refused)?;
        let mut result = Vec::new();
        result
            .try_reserve_exact(lines.len())
            .map_err(|_allocation| LinesError::Interrupted(Interrupt::Bytes))?;
        result.extend(lines.into_iter().enumerate().map(|(index, line)| Line {
            index,
            start: line.range.start,
            end: line.range.end,
            value: line.value,
        }));
        Ok(result)
    }
}

/// Keep the kind of a refusal of the operation, and the operation's own account.
fn refused(error: isotrip_octets::Error) -> LinesError {
    match error {
        isotrip_octets::Error::Cancelled(interrupt) => LinesError::Interrupted(interrupt),
        isotrip_octets::Error::Limit(Quantity::Rows) => LinesError::Interrupted(Interrupt::Items),
        isotrip_octets::Error::Limit(_) => LinesError::Interrupted(Interrupt::Bytes),
        other => match other.code() {
            Code::Excluded => LinesError::Excluded(other.into()),
            Code::Capability => LinesError::Capability(other.into()),
            Code::Conflict => LinesError::Conflict(other.into()),
            _ => LinesError::Type(other.into()),
        },
    }
}
