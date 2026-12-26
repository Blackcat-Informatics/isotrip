// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exercise the public library without invoking the file adapter.
#![forbid(unsafe_code)]
#![expect(
    clippy::disallowed_methods,
    reason = "the example owns the process streams and has no console"
)]

use isotrip::Cancellation;
use std::io::{self, Read, Write};

fn main() -> io::Result<()> {
    let mut command = Vec::new();
    io::stdin()
        .take(64 * 1024 * 1024 + 1)
        .read_to_end(&mut command)?;
    let stop = Cancellation::default();
    if std::env::args().nth(1).as_deref() == Some("--cancel") {
        stop.cancel();
    }
    io::stdout()
        .lock()
        .write_all(&isotrip::execute(&command, &stop))
}
