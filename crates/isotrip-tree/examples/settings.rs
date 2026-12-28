// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reads settings from a TOML file into a derived structure and writes them
//! to another file.
//!
//! The program needs the model, the derive and the typed TOML reader and
//! writer of `isotrip-tree`. It resolves no package of the RDF model:
//! `tools/check.py workspace` lists its normal dependencies and refuses one.
//!
//! Run `cargo run --example settings -- INPUT.toml OUTPUT.toml`. A missing key
//! or table reads as the default that the declaration states, and a key that
//! the declaration does not name is refused with the names it accepts.

use std::error::Error;

use isotrip_tree::assignment::Assignment as Toml;
use isotrip_value::{InputLimits, Model, decode, encode};
use thin_rust_alloc_probe as _;
use {
    isotrip_core as _, isotrip_events as _, isotrip_format as _, purrdf_hash as _, purrdf_lex as _,
    purrdf_xsd as _,
};

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct Features {
    #[model(default = "calt")]
    ligatures: String,
}

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct Font {
    #[model(default = "Berkeley Mono")]
    family: String,
    #[model(default = 14)]
    size: u16,
    #[model(default)]
    features: Features,
}

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct Settings {
    #[model(default)]
    font: Font,
    #[model(default = true)]
    autosave: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut paths = std::env::args_os().skip(1);
    let (Some(input), Some(output), None) = (paths.next(), paths.next(), paths.next()) else {
        return Err("usage: settings INPUT.toml OUTPUT.toml".into());
    };
    let text = std::fs::read(input)?;
    let limits = InputLimits {
        max_bytes: text.len(),
    };
    let settings: Settings = decode(&Toml::default(), &text, limits)?;
    let mut written = Vec::new();
    encode(&Toml::default(), &settings, &mut written)?;
    std::fs::write(output, written)?;
    Ok(())
}
