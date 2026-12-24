// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Run one file command and publish its complete reply to a new file.
#![forbid(unsafe_code)]
#![expect(
    clippy::disallowed_methods,
    reason = "the binary owns the process streams and has no console"
)]

use isotrip::Cancellation;
use std::{
    env,
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::Arc,
};
use tempfile::NamedTempFile;

fn main() -> Result<(), isotrip::convert::Error> {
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

fn convert(
    args: &[std::ffi::OsString],
    stop: &Cancellation,
) -> Result<(), isotrip::convert::Error> {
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
    let product = isotrip::transcode(from, to, &bytes, &[], stop)?;
    let mut files = Vec::new();
    if let Some(path) = ledger {
        let report = match path.extension().and_then(|ext| ext.to_str()) {
            Some("json") => product.ledger.json()?,
            Some("trig") => product.ledger.trig()?,
            _ => return Err("expected .json or .trig ledger".into()),
        };
        files.push((path.to_owned(), report.into_bytes()));
    }
    if let Some(witness) = product.witness {
        let mut path = target.clone();
        path.push(".itp");
        files.push((path.into(), witness));
    }
    files.push((target.into(), product.primary));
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
    let mut stderr = std::io::stderr().lock();
    writeln!(
        stderr,
        "{from} -> {to}, {} primary losses",
        product.ledger.count()
    )?;
    for step in product.ledger.steps() {
        for entry in step.contract.entries() {
            let count = step
                .realized
                .entries()
                .iter()
                .filter(|e| e.code == entry.code)
                .count();
            if count > 0 {
                writeln!(stderr, "  {} ({count}) {}", entry.code, entry.note)?;
            }
        }
    }
    Ok(())
}
