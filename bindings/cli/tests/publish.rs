// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Publication never replaces a file and leaves no temporary file behind.

use isotrip as _;

#[path = "../src/publish.rs"]
mod publish;
mod support;

use publish::Staged;
use std::{fs, io, path::Path, process::Command, sync::Barrier, thread};
use support::Scratch;

/// Run `isotrip convert csv json` in `directory` and report success.
fn convert(directory: &Path, output: &str, ledger: &str) -> io::Result<bool> {
    let run = Command::new(env!("CARGO_BIN_EXE_isotrip"))
        .args(["convert", "csv", "json", "in.csv", output, ledger])
        .current_dir(directory)
        .output()?;
    Ok(run.status.success())
}

#[test]
fn an_existing_target_is_never_replaced() -> io::Result<()> {
    let scratch = Scratch::new("existing")?;
    fs::write(scratch.path.join("in.csv"), "a,b\n1,2\n")?;
    fs::write(scratch.path.join("command.json"), r#"{"op":"discover"}"#)?;
    fs::write(scratch.path.join("taken"), "kept")?;

    // One output: the reply of a command.
    let run = Command::new(env!("CARGO_BIN_EXE_isotrip"))
        .args(["command.json", "taken"])
        .current_dir(&scratch.path)
        .output()?;
    assert!(!run.status.success());
    // Several outputs: nothing is written when one of them exists.
    assert!(!convert(&scratch.path, "taken", "ledger.json")?);
    // Two spellings of one output are one repeated path, so nothing is written.
    assert!(!convert(&scratch.path, "out.json", "./out.json")?);

    assert_eq!(fs::read(scratch.path.join("taken"))?, b"kept");
    assert_eq!(scratch.names()?, ["command.json", "in.csv", "taken"]);
    Ok(())
}

/// A dangling link passes the existence check, so the refusal comes from the
/// publication itself, after every file is staged.
#[cfg(unix)]
#[test]
fn a_name_taken_at_publication_is_refused_and_leaves_no_temporary_file() -> io::Result<()> {
    let scratch = Scratch::new("late")?;
    fs::write(scratch.path.join("in.csv"), "a,b\n1,2\n")?;
    std::os::unix::fs::symlink("nowhere", scratch.path.join("out.json"))?;

    assert!(!convert(&scratch.path, "out.json", "ledger.json")?);

    assert_eq!(
        fs::read_link(scratch.path.join("out.json"))?,
        Path::new("nowhere")
    );
    // The ledger precedes the output and stays.
    assert_eq!(scratch.names()?, ["in.csv", "ledger.json", "out.json"]);
    Ok(())
}

#[test]
fn a_failure_after_staging_leaves_no_temporary_file() -> io::Result<()> {
    let scratch = Scratch::new("staging")?;
    fs::write(scratch.path.join("in.csv"), "a,b\n1,2\n")?;

    // The ledger is staged before the output, whose directory is missing.
    assert!(!convert(&scratch.path, "missing/out.json", "ledger.json")?);

    assert_eq!(scratch.names()?, ["in.csv"]);
    Ok(())
}

#[test]
fn of_two_publications_of_one_target_exactly_one_wins() -> io::Result<()> {
    let scratch = Scratch::new("race")?;
    let target = scratch.path.join("out");
    let contents = [vec![b'a'; 4096], vec![b'b'; 4096]];
    let ready = Barrier::new(contents.len());
    let staged = [
        Staged::new(&target, &contents[0])?,
        Staged::new(&target, &contents[1])?,
    ];
    #[cfg(unix)]
    assert_private(&scratch.path)?;

    let results = thread::scope(|scope| {
        staged
            .map(|stage| {
                let ready = &ready;
                scope.spawn(move || {
                    ready.wait();
                    stage.publish()
                })
            })
            .map(|publisher| publisher.join().map_err(|_| io::Error::other("panicked")))
    });

    let mut winners = Vec::new();
    for (content, result) in contents.iter().zip(results) {
        match result? {
            Ok(()) => winners.push(content),
            Err(error) => assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}"),
        }
    }
    assert_eq!(winners.len(), 1);
    assert_eq!(&fs::read(&target)?, winners[0]);
    assert_eq!(scratch.names()?, ["out"]);
    Ok(())
}

/// Every staged file is readable and writable by its owner only.
#[cfg(unix)]
fn assert_private(directory: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    for entry in fs::read_dir(directory)? {
        assert_eq!(entry?.metadata()?.permissions().mode() & 0o077, 0);
    }
    Ok(())
}
