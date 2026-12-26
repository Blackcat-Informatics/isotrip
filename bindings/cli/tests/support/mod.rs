// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A directory of one test, removed with its files when the test ends.

use std::{fs, path::PathBuf};

pub(crate) struct Scratch {
    pub(crate) path: PathBuf,
}

impl Scratch {
    pub(crate) fn new(name: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("isotrip-{name}-{}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self { path })
    }

    /// The names that the directory holds, hidden ones included.
    pub(crate) fn names(&self) -> std::io::Result<Vec<String>> {
        let mut names = fs::read_dir(&self.path)?
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<std::io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A failed removal leaves only this test's own directory.
        let _ = fs::remove_dir_all(&self.path);
    }
}
