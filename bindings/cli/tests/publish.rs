// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Publication never replaces a file and leaves no temporary file behind.

use isotrip as _;

#[path = "../src/publish.rs"]
mod publish;
mod support;

use publish::Staged;
use std::{fmt::Write as _, fs, io, path::Path, process::Command, sync::Barrier, thread};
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

/// Each preset decides which files one lossy conversion publishes. A refusal
/// keeps its evidence in the ledger and publishes no product.
#[test]
fn each_preset_publishes_its_own_files() -> io::Result<()> {
    let scratch = Scratch::new("presets")?;
    fs::write(scratch.path.join("in.csv"), "a,b\n1,2\n")?;
    for (preset, converted, files) in [
        ("useful", true, &["ledger.json", "out"][..]),
        ("sidecar", true, &["ledger.json", "out", "out.itp"]),
        ("strict", false, &["ledger.json"]),
        ("archive", true, &["ledger.json", "out", "out.itp"]),
    ] {
        let run = Command::new(env!("CARGO_BIN_EXE_isotrip"))
            .args(["convert", "csv", &format!("json+{preset}")])
            .args(["in.csv", "out", "ledger.json"])
            .current_dir(&scratch.path)
            .output()?;
        assert_eq!(run.status.success(), converted, "{preset}: {run:?}");
        let ledger = fs::read_to_string(scratch.path.join("ledger.json"))?;
        assert!(
            ledger.contains("source-cover-omitted"),
            "{preset}: {ledger}"
        );
        let mut names = scratch.names()?;
        names.retain(|name| name != "in.csv");
        assert_eq!(names, files, "{preset}");
        for name in names {
            fs::remove_file(scratch.path.join(name))?;
        }
    }
    Ok(())
}

/// A graph of blank nodes that every permutation of its rows and columns maps
/// to itself: the cells of a square board, joined along each row and column.
fn board(side: usize) -> String {
    let cells = side * side;
    let mut lines = String::new();
    for from in 0..cells {
        for to in 0..cells {
            if (from / side == to / side) != (from % side == to % side) {
                // A string takes every write.
                let _ = writeln!(lines, "_:b{from} <http://e/p> _:b{to} .");
            }
        }
    }
    lines
}

/// The writer of a witness reopens its complete bytes and compares the two
/// datasets. The labels of this graph exhaust the work that the comparison may
/// spend, so the conversion fails after its primary and its witness exist.
#[test]
fn a_failed_verification_withholds_every_file_and_keeps_the_destination() -> io::Result<()> {
    let scratch = Scratch::new("verification")?;
    fs::write(scratch.path.join("in.nq"), board(8))?;
    fs::write(scratch.path.join("taken"), "kept")?;
    let run = |to: &str, output: &str, ledger: &str| {
        Command::new(env!("CARGO_BIN_EXE_isotrip"))
            .args(["convert", "nq", to, "in.nq", output, ledger])
            .current_dir(&scratch.path)
            .output()
    };

    // Without a witness the same input converts.
    let plain = run("csv", "plain.csv", "plain.json")?;
    assert!(plain.status.success(), "{plain:?}");

    let refused = run("csv+archive", "taken", "ledger.json")?;
    let message = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{message}");
    // The offset is the length of the witness that the comparison refused.
    assert!(message.contains("E_LIMIT at byte "), "{message}");
    assert_eq!(refused.stdout, b"");

    assert_eq!(fs::read(scratch.path.join("taken"))?, b"kept");
    assert_eq!(
        scratch.names()?,
        ["in.nq", "plain.csv", "plain.json", "taken"]
    );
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
