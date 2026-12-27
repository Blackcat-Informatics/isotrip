// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check that reading the structured record of a refusal through a reused
//! buffer makes no allocation.
//!
//! The typed JSON reader of `isotrip-value` refuses the integer 2^128 - 1 for
//! a field of type `u8` inside a sequence. The program reads the record of
//! that refusal into a buffer that holds 16 events before the read, and the
//! counting allocator counts the allocations of the reading thread during the
//! read. The limit holds when the count is zero. The record must also name
//! the kind of the refusal, the index and the field of its path, the whole
//! integer and the conversion that failed, so a read of nothing does not pass.
//!
//! The program prints one line with the count, the requested bytes and the
//! events it read, and it ends with a failure when the limit does not hold.
//! `make limits` runs it.

#![expect(
    clippy::disallowed_methods,
    reason = "the probe owns the process streams and has no console"
)]

use isotrip_value::error::ErrorValue;
use isotrip_value::{Codec, InputLimits, decode, json::Json};
use purrdf_testkit::error_capture::Capture;
use std::error::Error;
use std::io::Write as _;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[derive(Debug, isotrip_value::Model)]
struct Narrow {
    value: u8,
}

fn read<'de, T: isotrip_value::Decode<'de>>(
    codec: &impl Codec,
    input: &'de [u8],
) -> Result<T, isotrip_value::ModelError> {
    decode(codec, input, InputLimits { max_bytes: 128 })
}

fn main() -> Result<(), Box<dyn Error>> {
    let json = Json::default();
    let Err(error) = read::<Vec<Narrow>>(
        &json,
        br#"[{"value":340282366920938463463374607431768211455}]"#,
    ) else {
        return Err("the reader admitted an integer beyond the field".into());
    };
    let buffer = Vec::with_capacity(16);
    let window = CurrentThreadWindow::open();
    let capture = Capture::read_with_buffer(&error, buffer);
    let measured = window.close();
    assert_eq!(capture.code, Capture::read(error.kind()).code);
    let path = capture.records("path");
    assert!(matches!(path[0].field("index"), ErrorValue::Unsigned(0)));
    assert!(matches!(path[1].field("name"), ErrorValue::Text("value")));
    let range = capture.child("cause");
    assert!(matches!(
        range.field("value"),
        ErrorValue::Unsigned(u128::MAX)
    ));
    assert_eq!(range.child("cause").code, "integer-conversion-range");
    writeln!(
        std::io::stdout().lock(),
        "refusal_allocations: allocations={} requested_bytes={} events={} capacity={}",
        measured.allocations,
        measured.requested_bytes,
        capture.events.len(),
        capture.events.capacity(),
    )?;
    if measured.allocations == 0 {
        Ok(())
    } else {
        Err("reading the record of a refusal through a reused buffer allocates".into())
    }
}
