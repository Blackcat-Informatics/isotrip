// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Run one file command and publish its complete reply to a new file.
#![forbid(unsafe_code)]
#![expect(
    clippy::disallowed_methods,
    reason = "the binary owns the process streams and has no console"
)]

use isotrip::Cancellation;
use isotrip::convert::{Error, Refusal};
use std::{
    env,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
};
use tempfile::NamedTempFile;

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
        #[cfg(not(target_os = "wasi"))]
        cancel_on_interrupt(&stop)?;
        return convert(rest, &stop);
    }
    let (source, target) = match args.as_slice() {
        [source, target] => (source, target),
        [option, source, target] if option == "--cancel" => {
            stop.cancel();
            (source, target)
        }
        _ => return Err("usage: isotrip --version | [--cancel] COMMAND.json REPLY.json".into()),
    };
    let pre_cancelled = stop.requested();
    #[cfg(not(target_os = "wasi"))]
    cancel_on_interrupt(&stop)?;
    let mut bytes = Vec::new();
    File::open(source)?
        .take(64 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    let result = isotrip::execute(&bytes, &stop);
    let parent = Path::new(target)
        .parent()
        .ok_or("expected an output file")?;
    let mut stage = NamedTempFile::new_in(parent)?;
    stage.write_all(&result)?;
    stage.flush()?;
    if !pre_cancelled {
        stop.check()?;
    }
    stage.persist_noclobber(target)?;
    Ok(())
}

/// Requests cancellation when the user interrupts the process.
#[cfg(not(target_os = "wasi"))]
fn cancel_on_interrupt(stop: &Arc<Cancellation>) -> Result<(), ctrlc::Error> {
    let signal = Arc::clone(stop);
    ctrlc::set_handler(move || signal.cancel())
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

/// Write each file to its new path. Every file is staged before the first
/// one appears, and an existing or repeated path writes nothing.
fn publish(files: Vec<(PathBuf, Vec<u8>)>, stop: &Cancellation) -> Result<(), Error> {
    let mut stages = Vec::new();
    for (path, content) in files {
        if path.try_exists()? || stages.iter().any(|(p, _)| p == &path) {
            return Err(format!("output exists or repeats: {}", path.display()).into());
        }
        let mut stage = NamedTempFile::new_in(path.parent().ok_or("expected a file")?)?;
        stage.write_all(&content)?;
        stage.flush()?;
        stages.push((path, stage));
    }
    stop.check()?;
    for (path, stage) in stages {
        stage.persist_noclobber(path)?;
    }
    Ok(())
}

fn convert(args: &[std::ffi::OsString], stop: &Cancellation) -> Result<(), Error> {
    let [from, to, source, target, options @ ..] = args else {
        return Err("usage: isotrip convert FROM TO INPUT OUTPUT [LEDGER.json|LEDGER.trig]".into());
    };
    let from = from.to_str().ok_or("expected a UTF-8 source format")?;
    let to = to.to_str().ok_or("expected a UTF-8 target format")?;
    let ledger = match options {
        [] => None,
        [path] => Some(Path::new(path)),
        _ => return Err("expected one optional ledger path".into()),
    };
    let mut bytes = Vec::new();
    File::open(source)?
        .take((8 << 20) + 1)
        .read_to_end(&mut bytes)?;
    let product = match isotrip::transcode(from, to, &bytes, &[], stop) {
        Ok(product) => product,
        Err(error) => {
            // A refused conversion has no product. The requested ledger
            // receives its evidence before the failure is returned. When the
            // ledger cannot be written, the failure names both.
            if let (Some(path), Some(refusal)) = (ledger, error.downcast_ref::<Refusal>()) {
                let written = rendered(path, || refusal.json(), || refusal.trig())
                    .and_then(|report| publish(vec![(path.to_owned(), report)], stop));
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
    publish(files, stop)?;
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
