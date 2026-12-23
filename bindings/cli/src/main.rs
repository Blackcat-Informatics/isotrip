// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Run one file command and publish its complete reply to a new file.
#![forbid(unsafe_code)]

use isotrip::Cancellation;
use std::{
    env,
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::Arc,
};
use tempfile::NamedTempFile;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let stop = Arc::new(Cancellation::default());
    let (source, target) = match args.as_slice() {
        [source, target] => (source, target),
        [option, source, target] if option == "--cancel" => {
            stop.cancel();
            (source, target)
        }
        _ => return Err("usage: isotrip [--cancel] COMMAND.json REPLY.json".into()),
    };
    let pre_cancelled = stop.requested();
    let signal = Arc::clone(&stop);
    ctrlc::set_handler(move || signal.cancel())?;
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
