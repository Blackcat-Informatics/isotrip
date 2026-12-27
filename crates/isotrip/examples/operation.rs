// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Run one local qualification command against the public operation API.

use isotrip::{Cancellation, execute};
use std::{
    env,
    fs::File,
    io::{Read, Write},
};
use {
    isotrip_columnar as _, isotrip_exchange as _, isotrip_format as _, isotrip_model as _,
    isotrip_profile as _, isotrip_rdf as _, isotrip_wire as _, purrdf_core as _, purrdf_lex as _,
    thin_rust_alloc_probe as _, thin_rust_hex as _, thin_rust_sha2 as _,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let [source, target] = args.as_slice() else {
        return Err("usage: observe COMMAND REPLY".into());
    };
    let mut bytes = Vec::new();
    File::open(source)?
        .take((64 << 20) + 1)
        .read_to_end(&mut bytes)?;
    let reply = execute(&bytes, &Cancellation::default());
    File::create_new(target)?.write_all(&reply)?;
    Ok(())
}
