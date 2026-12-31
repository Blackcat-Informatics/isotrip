// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The value engine under the ceilings of a profile operation.

use super::{Code, Meter, Quantity, Result};
use isotrip_core::Interrupt;
use isotrip_gpd::{Bounds, Engine, Error as Refusal, Limits};

/// Run the value engine on what is left of the `Work`, `Scratch` and `Digits`
/// ceilings, and charge the first two. A refused value has `code`.
pub(super) fn run<T>(
    meter: &mut Meter<'_>,
    code: Code,
    work: impl FnOnce(&mut Engine<'_, '_>) -> std::result::Result<T, Refusal>,
) -> Result<T> {
    let limits = Limits {
        items: meter.limits[Quantity::Work] - meter.used[Quantity::Work],
        bytes: meter.limits[Quantity::Scratch] - meter.used[Quantity::Scratch],
    };
    let mut budget = limits.start(meter.stop);
    let bounds = Bounds {
        digits: meter.limits[Quantity::Digits],
        ..Bounds::default()
    };
    let result = work(&mut Engine::new(&mut budget, bounds));
    let left = budget.remaining();
    meter.add(Quantity::Work, limits.items - left.items)?;
    meter.add(Quantity::Scratch, limits.bytes - left.bytes)?;
    result.map_err(|e| {
        let error = match e {
            Refusal::Limit("numeric digits") => meter.limit(Quantity::Digits),
            Refusal::Interrupted(Interrupt::Items) => meter.limit(Quantity::Work),
            Refusal::Limit(_) | Refusal::Interrupted(Interrupt::Bytes) => {
                meter.limit(Quantity::Scratch)
            }
            Refusal::Interrupted(Interrupt::Cancelled) => {
                meter.error(Code::Cancel, "cancelled value")
            }
            _ => meter.error(code, "invalid value tree"),
        };
        error.caused(e)
    })
}

/// Convert between the two texts of a value that is already in memory. The
/// length of the text bounds each number in it and in its rescaled form.
pub(super) fn respell(
    text: &str,
    run: impl FnOnce(&mut Engine<'_, '_>) -> std::result::Result<String, Refusal>,
) -> Option<String> {
    let stop = super::Cancellation::default();
    let mut budget = Limits {
        items: usize::MAX,
        bytes: usize::MAX,
    }
    .start(&stop);
    let bounds = Bounds {
        digits: text.len().saturating_add(u8::MAX.into()),
        ..Bounds::default()
    };
    run(&mut Engine::new(&mut budget, bounds)).ok()
}
