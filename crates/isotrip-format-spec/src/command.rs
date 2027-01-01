// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Parse native knowledge requests. All resolution and rendering belongs to the library.
use isotrip_format::Cancellation;
use isotrip_format_spec::{
    Result,
    agent::{Library, Output, Query, Selection},
    setting,
};
use std::{ffi::OsString, io::Write, path::PathBuf};

const USAGE:&str="isotrip-format-spec query list|search|explain|implement|inspect|evidence|review|compare|impact [TERM...] --catalog FILE
  --edition NAME --base NAME --kind KIND --page KEY --role ROLE --actor NAME --profile NAME
  --severity LEVEL --byte N --bit N --depth N --expand --budget BYTES --cursor TOKEN
  --format ENCODING --catalog-pin SHA256 --collection SHA256 --limit BYTES --stats
isotrip-format-spec export --catalog FILE --out DIRECTORY [--edition NAME] [--collection SHA256]
isotrip-format-spec verify DIRECTORY --pin SHA256";

#[expect(
    clippy::disallowed_methods,
    reason = "the native command owns the process streams and has no console"
)]
fn emit(text: &str, stats: Option<u64>) -> Result<()> {
    std::io::stdout().lock().write_all(text.as_bytes())?;
    if let Some(bytes) = stats {
        writeln!(std::io::stderr().lock(), "bytes_read={bytes}")?;
    }
    Ok(())
}

pub(super) fn help() -> Result<()> {
    emit(
        &format!(
            "{USAGE}\nEncodings: {}, {}, {}\n",
            setting("brief")?,
            setting("envelope")?,
            setting("lines")?
        ),
        None,
    )
}

struct Request<'a> {
    cmd: &'a str,
    sel: Selection,
    catalog: PathBuf,
    q: Query,
    out: Option<PathBuf>,
    pin: Option<&'a str>,
    stats: bool,
}
pub(super) fn run(cmd: &str, args: &[OsString]) -> Result<()> {
    let Request {
        cmd,
        sel,
        catalog,
        q,
        out,
        pin,
        stats,
    } = parse(cmd, args)?;
    let stop = Cancellation::default();
    if cmd == "verify" {
        let [dir] = q.terms.as_slice() else {
            return Err(USAGE.into());
        };
        return isotrip_format_spec::agent::verify(
            dir.as_ref(),
            pin.ok_or("trusted --pin required")?,
            sel.limit,
            &stop,
        );
    }
    let (answer, bytes) = if cmd == "export" {
        let lib = Library::open(&catalog, &sel, &stop)?;
        (
            format!("{}\n", lib.export(&out.ok_or("--out required")?, &stop)?),
            lib.bytes_read(),
        )
    } else {
        Library::request(&catalog, &sel, &q, &stop)?
    };
    emit(&answer, stats.then_some(bytes))
}
fn validate(cmd: &str, q: &Query, selected: usize) -> Result<()> {
    if cmd == "export" && !q.terms.is_empty() {
        return Err(USAGE.into());
    }
    if cmd == "query" {
        if q.task != "list" && q.task != "compare" && selected > 1 {
            return Err("select one edition".into());
        }
        if q.task == "compare" && selected != 2 {
            return Err("compare requires --base and --edition".into());
        }
        if matches!(q.task.as_str(), "list" | "review" | "compare") && !q.terms.is_empty() {
            return Err("unexpected terms".into());
        }
    }
    Ok(())
}

fn parse<'a>(cmd: &'a str, args: &'a [OsString]) -> Result<Request<'a>> {
    let mut args = args
        .iter()
        .map(|v| v.to_str().ok_or("expected UTF-8 argument"));
    let mut sel = Selection::default();
    let mut catalog = PathBuf::from(setting("catalog")?);
    let mut q = Query::default();
    let mut out = None;
    let mut pin = None;
    let mut stats = false;
    if cmd == "query" {
        q.task = args.next().ok_or(USAGE)??.into();
    }
    let mut selected = Vec::new();
    let structured = setting("structured")?;
    let formats = [
        (setting("brief")?, Output::Brief),
        (setting("envelope")?, Output::Envelope),
        (setting("lines")?, Output::Lines),
    ];
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(USAGE)?.map_err(String::from);
        match arg? {
            "--out" if cmd == "export" => out = Some(PathBuf::from(value()?)),
            "--pin" if cmd == "verify" => pin = Some(value()?),
            "--catalog" => catalog = value()?.into(),
            "--catalog-pin" => sel.catalog_pin = Some(value()?.into()),
            "--edition" => {
                q.edition = value()?.into();
                selected.push(q.edition.clone());
            }
            "--collection" => sel.collections.push(value()?.into()),
            "--base" => {
                q.base = value()?.into();
                selected.push(q.base.clone());
            }
            "--limit" => sel.limit = value()?.parse()?,
            "--kind" => q.kind = value()?.into(),
            "--page" => q.page = value()?.into(),
            "--actor" => q.actor = value()?.into(),
            "--profile" => q.profile = value()?.into(),
            "--severity" => q.severity = value()?.into(),
            "--role" => q.role = value()?.into(),
            "--bit" => q.bit = Some(value()?.parse()?),
            "--byte" => q.byte = Some(value()?.parse()?),
            "--depth" => q.depth = value()?.parse()?,
            "--budget" => q.budget = value()?.parse()?,
            "--cursor" => q.cursor = value()?.into(),
            "--expand" => q.expand = true,
            "--stats" => stats = true,
            s if s == structured => q.output = Output::Envelope,
            "--format" => {
                let name = value()?;
                q.output = formats.iter().find(|v| v.0 == name).ok_or(USAGE)?.1;
            }
            s if s.starts_with('-') => return Err(USAGE.into()),
            s => q.terms.push(s.into()),
        }
    }
    validate(cmd, &q, selected.len())?;
    if q.task == "list" {
        q.edition.clear();
    }
    sel.editions = selected;
    Ok(Request {
        cmd,
        sel,
        catalog,
        q,
        out,
        pin,
        stats,
    })
}
