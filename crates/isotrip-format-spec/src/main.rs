// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Publish a recipe into a fresh directory.
mod author;
mod command;
mod companion;
mod review;
mod sarif;
mod site;
use isotrip_format_spec::{Result, publish};
use {
    evidence_events as _, isotrip_columnar as _, isotrip_outline as _, purrdf_core as _,
    purrdf_rdf as _, thin_rust_hex as _, thin_rust_sha2 as _,
};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "--help") {
        return command::help();
    }
    if let Some(cmd @ ("query" | "export" | "verify")) = args.first().and_then(|s| s.to_str()) {
        return command::run(cmd, &args[1..]);
    }
    if let Some(
        cmd @ ("preview" | "build" | "check" | "init" | "index" | "annotate" | "refs" | "discover"),
    ) = args.first().and_then(|s| s.to_str())
    {
        return author::run(cmd, &args[1..]);
    }
    let [recipe, input, out, limit, ..] = args.as_slice() else {
        return Err("usage: isotrip-format-spec RECIPE INPUT OUTPUT MAX_PART_BYTES [PEERS]".into());
    };
    if args.len() > 5 {
        return Err("unexpected arguments".into());
    }
    publish(
        recipe.as_ref(),
        input.as_ref(),
        out.as_ref(),
        limit.to_str().ok_or("bad limit")?.parse()?,
        args.get(4).map(AsRef::as_ref),
    )?;
    Ok(())
}
