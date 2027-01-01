// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! SARIF projection of the exact findings used by the print report and reader.
use super::{
    Result,
    author::Options,
    review::{Finding, fragment},
};
use isotrip_value::Model;
use std::{collections::BTreeMap, fmt::Write as _, fs, path::Path};

#[derive(Model)]
struct Report {
    version: String,
    runs: Vec<Run>,
}
#[derive(Model)]
struct Run {
    tool: Tool,
    properties: BTreeMap<String, String>,
    results: Vec<Item>,
}
#[derive(Model)]
struct Tool {
    driver: BTreeMap<String, String>,
}
#[derive(Model)]
#[model(rename_all = "camelCase")]
struct Item {
    rule_id: String,
    level: String,
    message: BTreeMap<String, String>,
    locations: Vec<Location>,
    properties: Properties,
}
#[derive(Model)]
struct Properties {
    passage: String,
    related: Vec<String>,
    actor: String,
    state: String,
    source: String,
}
#[derive(Model)]
struct Location {
    #[model(rename = "physicalLocation")]
    physical: Physical,
}
#[derive(Model)]
struct Physical {
    #[model(rename = "artifactLocation")]
    artifact: BTreeMap<String, String>,
    region: BTreeMap<String, usize>,
}

fn item(f: &Finding, prefix: &str, base: &str) -> Item {
    let mut locations = vec![];
    if f.line > 0 {
        let path = fragment(&f.path);
        let uri = if f.state == "resolved" {
            format!("urn:sha256:{base}#{path}")
        } else {
            format!("{prefix}{path}")
        };
        locations.push(Location {
            physical: Physical {
                artifact: BTreeMap::from([("uri".into(), uri)]),
                region: BTreeMap::from([
                    ("startLine".into(), f.line),
                    ("byteOffset".into(), f.start),
                    ("byteLength".into(), f.end - f.start),
                ]),
            },
        });
    }
    Item {
        rule_id: f.code.clone(),
        level: if f.state == "resolved" {
            "note"
        } else {
            f.level
        }
        .into(),
        message: BTreeMap::from([("text".into(), f.message.clone())]),
        locations,
        properties: Properties {
            passage: f.target.clone(),
            related: f.related.clone(),
            state: f.state.into(),
            actor: f.actor.clone(),
            source: f.path.clone(),
        },
    }
}
pub(super) fn write(
    out: &Path,
    items: &[Finding],
    pin: &str,
    base: &str,
    opt: &Options,
) -> Result<()> {
    let input = opt.files.first().unwrap_or(&opt.project);
    let parent = input.parent().ok_or("invalid project path")?;
    let cwd = std::env::current_dir()?;
    let root = parent.strip_prefix(&cwd).unwrap_or(parent);
    let path = root
        .to_str()
        .ok_or("non-UTF-8 project path")?
        .replace(std::path::MAIN_SEPARATOR, "/");
    let prefix = if path.is_empty() || path == "." {
        String::new()
    } else if root.is_absolute() {
        format!("file:///{}/", fragment(path.trim_matches('/')))
    } else {
        format!("{}/", fragment(&path))
    };
    let mut text = String::new();
    for f in items {
        writeln!(
            text,
            "{}:{} [{}..{}) {} {} ({}) {}",
            f.path, f.line, f.start, f.end, f.level, f.code, f.state, f.message
        )?;
    }
    let report = Report {
        version: "2.1.0".into(),
        runs: vec![Run {
            tool: Tool {
                driver: BTreeMap::from([("name".into(), "isotrip-format-spec".into())]),
            },
            properties: BTreeMap::from([
                ("editionPin".into(), pin.into()),
                ("basePin".into(), base.into()),
            ]),
            results: items.iter().map(|f| item(f, &prefix, base)).collect(),
        }],
    };
    let bytes = isotrip_tree::installed().encode(
        &report,
        opt.limit,
        &isotrip_format::Cancellation::default(),
    )?;
    fs::write(out.join("review.sarif"), bytes)?;
    fs::write(out.join("review.txt"), text)?;
    Ok(())
}
