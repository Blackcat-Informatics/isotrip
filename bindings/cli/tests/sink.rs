// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A full sink stops the staged reply in the shipped command: the write of the
//! temporary file fails, the command exits nonzero, and no output or temporary
//! name remains.
#![cfg(unix)]

mod support;

use std::{fs, io, process::Command};
use support::Scratch;

/// The reply of `discover` is larger than this bound, so the write of the
/// staged reply exceeds the file size limit and the command cannot finish it.
const FILE_LIMIT: &str = "64";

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
    assert!(fs::metadata(scratch.path.join("unlimited.json"))?.len() > 64);

    // `RLIMIT_FSIZE` applies to the file the command writes. Its signal is
    // ignored before the command starts, so the write fails with `EFBIG`
    // rather than ending the process.
    let limited = Command::new("prlimit")
        .arg(format!("--fsize={FILE_LIMIT}"))
        .arg("--")
        .args(["sh", "-c", r#"trap "" XFSZ && exec "$0" "$@""#])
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
