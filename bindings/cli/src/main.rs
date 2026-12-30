// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Run one file command and publish its complete reply to a new file.
#![deny(unsafe_code)]
#![expect(
    clippy::disallowed_methods,
    reason = "the binary owns the process streams and has no console"
)]

#[cfg_attr(
    not(target_os = "wasi"),
    expect(
        unsafe_code,
        reason = "the standard library has no call that handles an interrupt"
    )
)]
#[cfg_attr(
    all(test, unix),
    expect(dead_code, reason = "only `tests/interrupt.rs` sends the signal")
)]
mod interrupt;
mod publish;

use isotrip::Cancellation;
use isotrip::convert::{Error, Refusal};
use isotrip::format::{Amounts, Quantity};
use std::{
    env,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
};

use publish::Staged;

/// Run the command and report a failure by the message of the error, never
/// by its debugging form, which holds the evidence of a refusal. The message
/// of a refusal is one line: it escapes control characters and shows at most
/// 160 characters of each text that it quotes. Another message quotes an
/// argument of the command as it was typed.
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // A closed stderr leaves nothing to report to; the status still
            // states the failure.
            let _ = writeln!(std::io::stderr().lock(), "Error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Error> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let [option] = args.as_slice()
        && option == "--version"
    {
        writeln!(
            std::io::stdout().lock(),
            "isotrip {}",
            env!("CARGO_PKG_VERSION")
        )?;
        return Ok(());
    }
    let stop = Arc::new(Cancellation::default());
    if let [op, rest @ ..] = args.as_slice()
        && op == "convert"
    {
        interrupt::install(&stop)?;
        return convert(rest, &stop);
    }
    let mut limits = isotrip::CommandLimits::portable();
    let args = match args.as_slice() {
        [option, size, rest @ ..] if option == "--command-bytes" => {
            limits.bytes = size.to_str().ok_or("expected a byte count")?.parse()?;
            rest
        }
        rest => rest,
    };
    let (source, target) =
        match args {
            [source, target] => (source, target),
            [option, source, target] if option == "--cancel" => {
                stop.cancel();
                (source, target)
            }
            _ => return Err(
                "usage: isotrip --version | [--command-bytes N] [--cancel] COMMAND.json REPLY.json"
                    .into(),
            ),
        };
    let pre_cancelled = stop.requested();
    interrupt::install(&stop)?;
    let mut bytes = Vec::new();
    File::open(source)?
        .take((limits.bytes as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    let result = limits.execute(&bytes, &stop);
    let stage = Staged::new(Path::new(target), &result)?;
    if !pre_cancelled {
        stop.check()?;
    }
    stage.publish()?;
    Ok(())
}

/// Render the report that a ledger path names by its extension.
fn rendered(
    path: &Path,
    json: impl FnOnce() -> Result<String, Error>,
    trig: impl FnOnce() -> Result<String, Error>,
) -> Result<Vec<u8>, Error> {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("json") => Ok(json()?.into_bytes()),
        Some("trig") => Ok(trig()?.into_bytes()),
        _ => Err("expected .json or .trig ledger".into()),
    }
}

/// The directory entry that a path names, so that two spellings of one output
/// compare equal. WASI resolves no path, so there only `.` parts are dropped.
fn entry(path: &Path) -> Result<PathBuf, Error> {
    let name = path.file_name().ok_or("expected an output file")?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    #[cfg(not(target_os = "wasi"))]
    let parent = parent.canonicalize()?;
    #[cfg(target_os = "wasi")]
    let parent: PathBuf = parent
        .components()
        .filter(|part| *part != std::path::Component::CurDir)
        .collect();
    Ok(parent.join(name))
}

/// Write each file to its new path. Every file is staged before the first
/// one appears, and an existing or repeated path writes nothing.
fn publish_all(files: Vec<(PathBuf, Vec<u8>)>, stop: &Cancellation) -> Result<(), Error> {
    let mut stages = Vec::new();
    for (path, content) in files {
        let taken = || format!("output exists or repeats: {}", path.display());
        if path.try_exists()? {
            return Err(taken().into());
        }
        // Staging first reports a missing directory by the name of the output.
        // Returning drops every stage, which removes its temporary file.
        let stage = Staged::new(&path, &content)?;
        let named = entry(&path)?;
        if stages.iter().any(|(other, _)| other == &named) {
            return Err(taken().into());
        }
        stages.push((named, stage));
    }
    stop.check()?;
    for (_, stage) in stages {
        stage.publish()?;
    }
    Ok(())
}

fn options(args: &[std::ffi::OsString]) -> Result<(Amounts, usize, Option<&Path>), Error> {
    let mut limits = Amounts::default();
    let mut input = isotrip::convert::portable_limits().0.bytes;
    let mut seen = [false; Quantity::ALL.len()];
    let mut ledger = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--limit" {
            let (name, value) = args
                .next()
                .and_then(|v| v.to_str())
                .and_then(|s| s.split_once('='))
                .ok_or("expected --limit Quantity=COUNT")?;
            let key = limits.set_named(name, value)?;
            if std::mem::replace(&mut seen[key as usize], true) {
                return Err(format!("repeated limit {name}").into());
            }
            if key == Quantity::Input {
                input = limits[key];
            }
        } else if ledger.replace(Path::new(arg)).is_some() {
            return Err("expected one optional ledger path".into());
        }
    }
    Ok((limits, input, ledger))
}

fn convert(args: &[std::ffi::OsString], stop: &Cancellation) -> Result<(), Error> {
    let [from, to, source, target, rest @ ..] = args else {
        return Err("usage: isotrip convert FROM TO INPUT OUTPUT [LEDGER.json|LEDGER.trig] [--limit Quantity=COUNT]...".into());
    };
    let from = from.to_str().ok_or("expected a UTF-8 source format")?;
    let to = to.to_str().ok_or("expected a UTF-8 target format")?;
    let (limits, input, ledger) = options(rest)?;
    let mut bytes = Vec::new();
    File::open(source)?
        .take((input as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() > input {
        return Err(isotrip::format::Code::Limit.into());
    }
    let product = match isotrip::transcode(from, to, &bytes, &[], limits, stop) {
        Ok(product) => product,
        Err(error) => {
            // A refused conversion has no product. The requested ledger
            // receives its evidence before the failure is returned. When the
            // ledger cannot be written, the failure names both.
            if let (Some(path), Some(refusal)) = (ledger, error.downcast_ref::<Refusal>()) {
                let written = rendered(path, || refusal.json(), || refusal.trig())
                    .and_then(|report| publish_all(vec![(path.to_owned(), report)], stop));
                if let Err(unwritten) = written {
                    return Err(
                        format!("{refusal}; the ledger was not written: {unwritten}").into(),
                    );
                }
            }
            return Err(error);
        }
    };
    let mut files = Vec::new();
    if let Some(path) = ledger {
        let report = rendered(path, || product.ledger.json(), || product.ledger.trig())?;
        files.push((path.to_owned(), report));
    }
    if let Some(witness) = product.witness {
        let mut path = target.clone();
        path.push(".itp");
        files.push((path.into(), witness));
    }
    files.push((target.into(), product.primary));
    publish_all(files, stop)?;
    let mut stderr = std::io::stderr().lock();
    writeln!(
        stderr,
        "{from} -> {to}, {} primary losses",
        product.ledger.count()
    )?;
    for row in product.ledger.counts() {
        if let Some(count) = row.count.filter(|&count| count > 0) {
            writeln!(stderr, "  {} ({count}) {}", row.code, row.note)?;
        }
    }
    Ok(())
}
