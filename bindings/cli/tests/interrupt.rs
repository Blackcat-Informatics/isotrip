// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! An interrupt cancels the running command, which then writes nothing.
#![cfg(unix)]

#[expect(dead_code, reason = "the test only sends the signal")]
#[path = "../src/interrupt.rs"]
mod interrupt;
mod support;

use std::{
    io::{self, Write},
    os::unix::process::ExitStatusExt,
    process::{Command, Output, Stdio},
};
use support::Scratch;

/// Several times what a pipe holds, so that writing it all proves that the
/// command is reading, which it does only with its handler installed.
const INPUT: usize = 512 * 1024;

/// Send `SIGINT` to a command that waits for the rest of its input, then end
/// the input.
fn interrupted(scratch: &Scratch, args: &[&str]) -> io::Result<Output> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_isotrip"))
        .args(args)
        .current_dir(&scratch.path)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("no pipe"))?;
    input.write_all(&vec![b'a'; INPUT])?;
    interrupt::send_interrupt(&child)?;
    // The signal is pending before the command can see the end of its input.
    drop(input);
    child.wait_with_output()
}

#[test]
fn an_interrupt_cancels_the_command_and_leaves_no_file() -> io::Result<()> {
    let scratch = Scratch::new("interrupt")?;
    for args in [
        &[
            "convert",
            "csv",
            "json",
            "/dev/stdin",
            "out.json",
            "ledger.json",
        ][..],
        &["/dev/stdin", "reply.json"],
    ] {
        let run = interrupted(&scratch, args)?;
        let message = String::from_utf8_lossy(&run.stderr);
        assert_eq!(run.status.signal(), None, "the signal ended the command");
        assert_eq!(run.status.code(), Some(1), "{message}");
        assert!(message.to_lowercase().contains("cancel"), "{message}");
        assert_eq!(scratch.names()?, [""; 0], "{args:?}");
    }
    Ok(())
}
