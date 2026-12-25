// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stage a file beside its target and publish it without replacing anything.
//!
//! Publication is `std::fs::hard_link`, which creates the target name in one
//! step and fails when the name is taken, followed by the removal of the
//! temporary name. A filesystem without hard links refuses the publication.

use std::{
    collections::hash_map::RandomState,
    fs::{self, File, OpenOptions},
    hash::BuildHasher,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// The number of temporary names tried before staging fails.
const ATTEMPTS: u32 = 16;

/// A complete temporary file that waits for publication at its target.
/// Dropping it removes the temporary name.
#[derive(Debug)]
pub(crate) struct Staged {
    temporary: PathBuf,
    target: PathBuf,
    /// The temporary name is gone, so the drop has nothing to remove.
    removed: bool,
}

impl Staged {
    /// Write `content` to a new temporary file in the directory of `target`.
    /// The file has mode `0600` on Unix.
    ///
    /// # Errors
    /// Fails when `target` has no parent, or when the temporary file cannot be
    /// created or written. No temporary file remains after a failure.
    pub(crate) fn new(target: &Path, content: &[u8]) -> io::Result<Self> {
        let directory = target.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "expected an output file")
        })?;
        let (temporary, mut file) = create(directory).map_err(|error| {
            context(
                &error,
                &format!("cannot create a temporary file for {}", target.display()),
            )
        })?;
        let staged = Self {
            temporary,
            target: target.to_owned(),
            removed: false,
        };
        // The guard exists before the first write, and the file closes before
        // the guard can remove it.
        let written = file.write_all(content).and_then(|()| file.flush());
        drop(file);
        written.map_err(|error| context(&error, &format!("cannot write {}", target.display())))?;
        Ok(staged)
    }

    /// Give the staged file its target name, never replacing an existing one.
    ///
    /// # Errors
    /// Fails with the target untouched when the name exists or the filesystem
    /// cannot create a hard link. Fails with the target complete when the
    /// temporary name cannot be removed afterwards; the message says so.
    pub(crate) fn publish(mut self) -> io::Result<()> {
        fs::hard_link(&self.temporary, &self.target).map_err(|error| {
            let target = self.target.display();
            if error.kind() == io::ErrorKind::AlreadyExists {
                context(&error, &format!("output exists: {target}"))
            } else {
                context(
                    &error,
                    &format!(
                        "cannot publish {target} by a hard link; if its filesystem has no hard \
                         links (FAT, exFAT, some network mounts), write to one that has them and \
                         copy the file"
                    ),
                )
            }
        })?;
        self.removed = true;
        fs::remove_file(&self.temporary).map_err(|error| {
            context(
                &error,
                &format!(
                    "{} is complete, but its temporary name {} remains",
                    self.target.display(),
                    self.temporary.display()
                ),
            )
        })
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.removed {
            // A drop follows a failure or a cancellation that the caller
            // already reports, and it has no way to add to that report.
            let _ = fs::remove_file(&self.temporary);
        }
    }
}

/// Keep the kind of an error and state what it stopped.
fn context(error: &io::Error, what: &str) -> io::Error {
    io::Error::new(error.kind(), format!("{what}: {error}"))
}

/// Create a new hidden file in `directory` under a name that is hard to guess.
fn create(directory: &Path) -> io::Result<(PathBuf, File)> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    // WASI has no process identifiers, and asking for one panics.
    #[cfg(not(target_os = "wasi"))]
    let process = std::process::id();
    #[cfg(target_os = "wasi")]
    let process = 0_u32;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut attempt = 1;
    loop {
        // `RandomState` is keyed by the operating system's random source.
        let number =
            RandomState::new().hash_one((process, COUNTER.fetch_add(1, Ordering::Relaxed)));
        let path = directory.join(format!(".isotrip-{number:016x}.tmp"));
        match options.open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && attempt < ATTEMPTS => {
                attempt += 1;
            }
            Err(error) => return Err(error),
        }
    }
}
