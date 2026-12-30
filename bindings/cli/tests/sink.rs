// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A full sink stops the staged reply in the shipped command: the write of the
//! temporary file fails, the command exits nonzero, and no output or temporary
//! name remains. Standard output carries only the version, and a failed write
//! to it is a failure of the command.
#![cfg(target_os = "linux")]

mod support;

use std::{fs, io, process::Command};
use support::Scratch;

/// The reply of `discover` is larger than one block of the shell's file size
/// limit, which is at most this many bytes, so the command cannot finish the
/// write of the staged reply.
const LARGEST_BLOCK: u64 = 1024;

#[test]
fn a_full_sink_fails_the_staged_reply_and_publishes_nothing() -> io::Result<()> {
    let scratch = Scratch::new("sink")?;
    fs::write(scratch.path.join("command.json"), r#"{"op":"discover"}"#)?;

    // The unlimited run shows the reply is larger than the bound, so the
    // refusal below comes from the write and not from the command.
    let unlimited = Command::new(env!("CARGO_BIN_EXE_isotrip"))
        .args(["command.json", "unlimited.json"])
        .current_dir(&scratch.path)
        .output()?;
    assert!(unlimited.status.success(), "{unlimited:?}");
    assert!(fs::metadata(scratch.path.join("unlimited.json"))?.len() > LARGEST_BLOCK);

    // The shell limits the size of the file that the command writes. The signal
    // of that limit is ignored before the command starts, so the write fails
    // with `EFBIG` rather than ending the process.
    let limited = Command::new("sh")
        .args(["-c", r#"trap "" XFSZ && ulimit -f 1 && exec "$0" "$@""#])
        .arg(env!("CARGO_BIN_EXE_isotrip"))
        .args(["command.json", "reply.json"])
        .current_dir(&scratch.path)
        .output()?;
    let message = String::from_utf8_lossy(&limited.stderr);
    assert_eq!(limited.status.code(), Some(1), "{message}");
    assert!(message.contains("cannot write"), "{message}");
    assert_eq!(
        scratch.names()?,
        ["command.json", "unlimited.json"],
        "no reply and no temporary name"
    );
    Ok(())
}

#[test]
fn standard_output_carries_the_version_and_reports_a_full_sink() -> io::Result<()> {
    let version = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_isotrip"));
        command.arg("--version");
        command
    };
    let run = version().output()?;
    assert!(run.status.success(), "{run:?}");
    assert_eq!(
        run.stdout,
        concat!("isotrip ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
    assert_eq!(run.stderr, b"", "{run:?}");

    let full = fs::OpenOptions::new().write(true).open("/dev/full")?;
    let run = version().stdout(full).output()?;
    assert_eq!(run.status.code(), Some(1), "{run:?}");
    assert!(run.stderr.starts_with(b"Error: "), "{run:?}");
    Ok(())
}

/// A stream is an existing name, so the command never publishes a product to it.
#[test]
fn a_product_is_never_written_to_standard_output() -> io::Result<()> {
    let scratch = Scratch::new("stream")?;
    fs::write(scratch.path.join("in.csv"), "a,b\n1,2\n")?;
    let run = Command::new(env!("CARGO_BIN_EXE_isotrip"))
        .args(["convert", "csv", "json", "in.csv", "/dev/stdout"])
        .current_dir(&scratch.path)
        .output()?;
    let message = String::from_utf8_lossy(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{message}");
    assert!(message.contains("output exists"), "{message}");
    assert_eq!(run.stdout, b"");
    assert_eq!(scratch.names()?, ["in.csv"]);
    Ok(())
}
