// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Editorial checks operate on authenticated source extents. Suggestions carry no normative force.
use super::{
    Result,
    author::Options,
    companion::{self, Row},
    sarif,
    site::escape,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::Path,
};

#[derive(Clone, Debug)]
pub(super) struct Finding {
    pub code: String,
    pub level: &'static str,
    pub message: String,
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub destination: String,
    pub target: String,
    pub related: Vec<String>,
    pub actor: String,
    pub state: &'static str,
}

pub(super) fn keyword(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|s| {
        matches!(
            s,
            "MUST" | "SHALL" | "MAY" | "SHOULD" | "OPTIONAL" | "REQUIRED" | "RECOMMENDED"
        )
    })
}

fn links<'a>(row: &'a Row, rel: &'a str) -> impl Iterator<Item = &'a str> {
    row[9]
        .lines()
        .filter_map(|s| s.split_once('\t'))
        .filter_map(move |(r, t)| (r == rel).then_some(t))
}

fn finding(row: &Row, code: &'static str, message: impl Into<String>) -> Result<Finding> {
    let target = links(row, "~unresolved")
        .next()
        .unwrap_or(&row[0])
        .to_string();
    Ok(Finding {
        code: code.into(),
        level: if code == "broken-reference" {
            "error"
        } else {
            "warning"
        },
        message: message.into(),
        path: row[4].clone(),
        start: row[5].parse()?,
        end: row[6].parse()?,
        line: 0,
        destination: row[2].clone(),
        target,
        related: vec![],
        actor: String::new(),
        state: "current",
    })
}

fn locate(dir: &Path, rows: &[Row], items: &mut Vec<Finding>, limit: usize) -> Result<()> {
    let assets: BTreeMap<_, _> = rows
        .iter()
        .filter(|r| r[1] == "asset")
        .map(|r| (&r[2], &r[3]))
        .collect();
    let mut paths: BTreeMap<String, Vec<&mut Finding>> = BTreeMap::new();
    for f in items
        .iter_mut()
        .filter(|f| !f.path.is_empty() && f.state != "resolved")
    {
        paths.entry(f.path.clone()).or_default().push(f);
    }
    let mut repeats = vec![];
    for (path, group) in paths {
        let key = assets
            .get(&path)
            .ok_or_else(|| format!("missing asset {path}"))?;
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid source digest".into());
        }
        let bytes = companion::read(&dir.join("objects").join(key), limit)?;
        if companion::hash(&bytes) != **key {
            return Err(format!("changed source {path}").into());
        }
        let refs = if group.iter().any(|f| f.code == "broken-reference") {
            isotrip_format_spec::references(&path, std::str::from_utf8(&bytes)?, limit)?
        } else {
            vec![]
        };
        let lines: Vec<_> = bytes
            .iter()
            .enumerate()
            .filter_map(|(i, b)| (*b == b'\n').then_some(i))
            .collect();
        for f in group {
            if f.start > f.end || f.end > bytes.len() {
                return Err(format!("bad source range in {path}").into());
            }
            if f.code == "broken-reference" {
                let begin = refs.partition_point(|(_, span)| span.start < f.start);
                let end = refs.partition_point(|(_, span)| span.start < f.end);
                for (ordinal, (_, span)) in refs[begin..end]
                    .iter()
                    .filter(|(dest, _)| *dest == f.destination)
                    .enumerate()
                {
                    if ordinal == 0 {
                        f.start = span.start;
                        f.end = span.end;
                    } else {
                        repeats.push(Finding {
                            start: span.start,
                            end: span.end,
                            line: 1 + lines.partition_point(|p| *p < span.start),
                            ..f.clone()
                        });
                    }
                }
            }
            f.line = 1 + lines.partition_point(|p| *p < f.start);
        }
    }
    items.extend(repeats);
    Ok(())
}

fn checks(rows: &[Row], standards: bool) -> Result<Vec<Finding>> {
    let mut issues = vec![];
    let mut assignments = BTreeMap::new();
    let mut statements = BTreeMap::new();
    let by_id: BTreeMap<_, _> = rows.iter().map(|r| (r[0].as_str(), r)).collect();
    for row in rows {
        if row[1] == "unresolved-link" {
            issues.push(finding(
                row,
                "broken-reference",
                format!(
                    "Unresolved {}. Correct the destination or include its source.",
                    row[2]
                ),
            )?);
        }
        if standards
            && row[1] == "assignment"
            && let Some(key) = row[3]
                .trim_start_matches('|')
                .split('|')
                .next()
                .map(str::trim)
            && !key.is_empty()
            && key.bytes().all(|c| c.is_ascii_digit())
            && let Some(prior) = assignments.insert((&row[7], key), &row[0])
        {
            let mut f = finding(
                row,
                "duplicate-assignment",
                format!("Check repeated assignment {key} in this registry."),
            )?;
            f.related.push(prior.clone());
            issues.push(f);
        }
        if standards
            && matches!(row[1].as_str(), "observation" | "failed")
            && !links(row, "implementation").any(|id| {
                by_id.get(id).is_some_and(|target| {
                    target[1] == "implementation" && !target[3].trim().is_empty()
                })
            })
        {
            issues.push(finding(
                row,
                "implementation",
                "Link the observed implementation and its revision.",
            )?);
        }
        if row[8] != "Normative"
            || matches!(
                row[1].as_str(),
                "diagram" | "grammar" | "document" | "table"
            )
        {
            continue;
        }
        let actor = actor(row, &by_id);
        let begin = issues.len();
        language(row, standards, &mut statements, &mut issues)?;
        if standards && row[1] == "requirement" {
            coverage(row, actor, &by_id, &mut issues)?;
        }
        for f in &mut issues[begin..] {
            actor.clone_into(&mut f.actor);
        }
    }
    if standards {
        topics(rows, &mut issues)?;
    }
    Ok(issues)
}

fn previous_review(dir: &Path, pin: &str, limit: usize) -> Result<Vec<Finding>> {
    let mut rows = vec![];
    let (_, header) = companion::visit_parts(dir, limit, Some(pin), |row| {
        rows.push(row);
        Ok(())
    })?;
    let mut previous = vec![];
    let mut ids = BTreeSet::new();
    for row in &rows {
        let mut parts = row[0].split(':');
        let state = parts.next().ok_or("missing finding state")?;
        let line = parts.next().ok_or("missing finding line")?;
        let ordinal = parts.next().ok_or("missing finding ordinal")?;
        if !ids.insert(&row[0])
            || parts.next().is_some()
            || line.parse::<usize>()?.to_string() != line
            || ordinal.parse::<usize>()?.to_string() != ordinal
            || row[1].is_empty()
            || row[3].is_empty()
            || !row[7].is_empty()
        {
            return Err("invalid base finding".into());
        }
        match state {
            "findings#current" if header[3].is_empty() => (),
            "findings#new" | "findings#persistent" if !header[3].is_empty() => (),
            "findings#resolved" if !header[3].is_empty() => continue,
            _ => return Err("invalid base review state".into()),
        }
        let level = match row[2].as_str() {
            "note" => "note",
            "warning" => "warning",
            "error" => "error",
            _ => return Err("invalid base review level".into()),
        };
        let start = row[5].parse()?;
        let end = row[6].parse()?;
        if start > end {
            return Err("invalid base review range".into());
        }
        previous.push(Finding {
            code: row[1].clone(),
            level,
            message: row[3].clone(),
            path: row[4].clone(),
            start,
            end,
            line: line.parse()?,
            destination: String::new(),
            target: links(row, "passage").next().unwrap_or_default().to_owned(),
            related: links(row, "related").map(String::from).collect(),
            actor: row[8].clone(),
            state: "current",
        });
    }
    Ok(previous)
}

fn compare(issues: &mut Vec<Finding>, previous: Vec<Finding>) {
    let mut old: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for f in previous.into_iter().rev() {
        old.entry((f.code.clone(), f.target.clone(), f.message.clone()))
            .or_default()
            .push(f);
    }
    for f in issues.iter_mut() {
        f.state = if old
            .get_mut(&(f.code.clone(), f.target.clone(), f.message.clone()))
            .and_then(Vec::pop)
            .is_some()
        {
            "persistent"
        } else {
            "new"
        };
    }
    for mut f in old.into_values().flatten() {
        f.state = "resolved";
        issues.push(f);
    }
}

impl Finding {
    fn row(&self, index: usize) -> Row {
        let mut edges = vec![];
        if !self.target.is_empty() {
            edges.push(format!("passage\t{}", self.target));
        }
        for id in &self.related {
            edges.push(format!("related\t{id}"));
        }
        [
            format!("findings#{}:{}:{index}", self.state, self.line),
            self.code.clone(),
            self.level.into(),
            self.message.clone(),
            self.path.clone(),
            self.start.to_string(),
            self.end.to_string(),
            String::new(),
            self.actor.clone(),
            edges.join("\n"),
        ]
    }
    fn render(&self, report: &mut String) -> Result<()> {
        let location = if self.path.is_empty() {
            "Whole edition".to_owned()
        } else {
            format!(
                "{}:{} · bytes [{}, {})",
                self.path, self.line, self.start, self.end
            )
        };
        let title = format!(
            "{} · {} · {} · {location}",
            self.level, self.code, self.state
        );
        write!(report, "<p>")?;
        if self.state == "resolved" || self.target.is_empty() {
            write!(report, "{}", escape(&title))?;
        } else {
            write!(
                report,
                "<a href=\"#{}\">{}</a>",
                fragment(&self.target),
                escape(&title)
            )?;
        }
        write!(report, " · {}", escape(&self.message))?;
        for link in &self.related {
            if self.state == "resolved" {
                write!(report, " · {}", escape(link))?;
            } else {
                write!(
                    report,
                    " · <a href=\"#{}\">{}</a>",
                    fragment(link),
                    escape(link)
                )?;
            }
        }
        writeln!(report, "</p>")?;
        Ok(())
    }
}

pub(super) fn fragment(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push('%');
            out.push_str(&thin_rust_hex::encode(&[b]));
        }
    }
    out
}

struct Baseline {
    pin: String,
    rows: Vec<Row>,
    findings: Vec<Finding>,
}

fn baseline(base: &Path, header: &Row, opt: &Options) -> Result<Baseline> {
    let dir = if base.join("edition").is_dir() {
        base.join("edition")
    } else {
        base.to_owned()
    };
    let mut prior = vec![];
    let (hash, old) = companion::visit(&dir, opt.limit, |r| {
        prior.push(r);
        Ok(())
    })?;
    if old[0] != header[0] {
        return Err("base belongs to another specification".into());
    }
    let edition = dir.canonicalize()?;
    let review = edition.with_file_name("review");
    let previous = if edition.ends_with("edition") && review.try_exists()? {
        previous_review(&review, &hash, opt.limit)?
    } else {
        let mut previous = checks(&prior, opt.standards)?;
        locate(&dir, &prior, &mut previous, opt.limit)?;
        previous
    };

    Ok(Baseline {
        pin: hash,
        rows: prior,
        findings: previous,
    })
}

pub(super) fn publish(
    out: &Path,
    header: &Row,
    pin: &str,
    rows: &[Row],
    opt: &Options,
    report: &mut String,
) -> Result<bool> {
    let mut items = checks(rows, opt.standards)?;
    let mut prior = opt
        .base
        .as_deref()
        .map(|base| baseline(base, header, opt))
        .transpose()?;
    if let Some(old) = &prior {
        impact(rows, old, &mut items)?;
    }
    locate(&out.join("edition"), rows, &mut items, opt.limit)?;
    let base_pin = if let Some(old) = &mut prior {
        compare(&mut items, std::mem::take(&mut old.findings));
        old.pin.as_str()
    } else {
        ""
    };
    let candidates: Vec<_> = rows
        .iter()
        .filter(|r| {
            r[8] == "Normative"
                && !matches!(r[1].as_str(), "grammar" | "diagram" | "document" | "table")
                && keyword(&r[3])
        })
        .collect();
    let identified = candidates.iter().filter(|r| r[1] == "requirement").count();
    writeln!(
        report,
        "<h2>Editorial review</h2><p>{identified} of {} keyword passages have rule identifiers. Editorial checks alone leave execution, conformance and interoperability unassessed.</p>",
        candidates.len()
    )?;
    let mut failed = false;
    for item in &items {
        item.render(report)?;
        if item.state != "resolved"
            && (item.level == "error" || opt.strict && item.level == "warning")
        {
            failed = true;
        }
    }
    sarif::write(out, &items, pin, base_pin, opt)?;
    let folder = out.join("review");
    fs::create_dir(&folder)?;
    let root = [
        &header[0],
        "isotrip-review-1",
        "Editorial review",
        base_pin,
        pin,
        "0",
        "1",
        "",
        "",
        "",
    ]
    .map(String::from);
    let mut groups = BTreeMap::new();
    if !items.is_empty() {
        groups.insert(
            "findings".to_owned(),
            items.iter().enumerate().map(|(i, f)| f.row(i)).collect(),
        );
    }
    companion::save(groups, root, header, &folder, opt.limit)?;
    changes(out, pin, base_pin, &items)?;
    if let Some(old) = prior {
        let mut delta = format!(
            "# Text changes\n\nBase {} · Edition {pin}\n\nCompare behavior independently.\n",
            old.pin
        );
        super::site::changes(&old.pin, &old.rows, rows, report, &mut delta)?;
        fs::write(out.join(super::author::setting("changes")?), delta)?;
    }
    Ok(failed)
}

fn changes(out: &Path, pin: &str, base_pin: &str, items: &[Finding]) -> Result<()> {
    let review_pin = fs::read_to_string(out.join("review/root.sha256"))?;
    let mut text = format!("# Editorial review\n\nEdition {pin} · Review {review_pin}\n\n");
    if !base_pin.is_empty() {
        writeln!(text, "Base {base_pin}\n")?;
    }
    for item in items {
        writeln!(
            text,
            "## {} · {} · {}\n\n{} [{}..{}) · {}\n\n    {}\n",
            item.code,
            item.level,
            item.state,
            item.path,
            item.start,
            item.end,
            item.target,
            item.message.replace('\n', "\n    ")
        )?;
    }
    fs::write(out.join(super::author::setting("findings")?), text)?;
    Ok(())
}

fn language<'a>(
    row: &'a Row,
    standards: bool,
    statements: &mut BTreeMap<String, (&'a String, bool)>,
    issues: &mut Vec<Finding>,
) -> Result<()> {
    let text = &row[3];
    let words = text.split(|c: char| !c.is_alphabetic());
    if keyword(text) {
        if row[1] != "requirement" {
            issues.push(finding(
                row,
                "rule-identity",
                "Review normative force and assign an identifier if applicable.",
            )?);
        }
        if words.clone().any(|w| {
            matches!(
                w,
                "appropriate" | "reasonable" | "normally" | "usually" | "quickly" | "sufficient"
            )
        }) {
            issues.push(finding(
                row,
                "precision",
                "Specify an observable condition or a measurable bound.",
            )?);
        }
        if standards {
            let norm = format!(
                " {} ",
                text.split_whitespace().collect::<Vec<_>>().join(" ")
            );
            let key = norm
                .replace(" MUST NOT ", " MUST ")
                .replace(" SHALL NOT ", " SHALL ");
            let negative = key != norm;
            if let Some((prior, other)) = statements.insert(key, (&row[0], negative))
                && other != negative
            {
                let mut f = finding(
                    row,
                    "opposite",
                    "Check opposite obligations and compare scope.",
                )?;
                f.related.push(prior.clone());
                issues.push(f);
            }
        }
    } else if standards
        && words
            .clone()
            .any(|w| matches!(w, "must" | "shall" | "required" | "never" | "always"))
    {
        issues.push(finding(
            row,
            "unmarked",
            "Check unmarked normative language.",
        )?);
    }

    Ok(())
}

fn topics(rows: &[Row], issues: &mut Vec<Finding>) -> Result<()> {
    for (term, hint) in [
        ("8174", "BCP 14 terminology (RFC 2119 and RFC 8174)"),
        ("security", "threats and mitigations (RFC 3552)"),
        ("privacy", "privacy implications (RFC 6973)"),
        ("registry", "assignment policy and duplicates (RFC 8126)"),
        ("extension", "unknown extensions (RFC 9413)"),
        ("limit", "resource bounds"),
        ("error", "error behavior"),
        ("compatib", "compatibility evidence"),
        ("implementation", "implementation status (RFC 7942)"),
    ] {
        if !rows
            .iter()
            .any(|r| r[8] == "Normative" && r[3].to_lowercase().contains(term))
        {
            let mut f = finding(
                &["", "", "", "", "", "0", "0", "", "", ""].map(String::from),
                "topic",
                format!("Check {hint}. No mention of “{term}” found."),
            )?;
            f.level = "note";
            issues.push(f);
        }
    }

    Ok(())
}

fn actor<'a>(row: &Row, by_id: &BTreeMap<&str, &'a Row>) -> &'a str {
    let subjects: Vec<_> = links(row, "~defines")
        .chain(links(row, "~governed-by"))
        .filter_map(|id| by_id.get(id).copied())
        .collect();
    subjects
        .iter()
        .find(|s| s[1] == "role")
        .map_or("", |s| s[2].as_str())
}

fn sample_changed(
    row: &Row,
    before: &BTreeMap<&String, &Row>,
    after: &BTreeMap<&String, &Row>,
) -> bool {
    matches!(row[1].as_str(), "example" | "case" | "fixture")
        && links(row, "source").any(|id| {
            let key = id.to_owned();
            let asset = |entry: &&Row| (entry[1] == "asset").then(|| entry[3].clone());
            before.get(&key).and_then(asset) != after.get(&key).and_then(asset)
        })
}

fn impact(current: &[Row], prior: &Baseline, issues: &mut Vec<Finding>) -> Result<()> {
    let before: BTreeMap<_, _> = prior.rows.iter().map(|r| (&r[0], r)).collect();
    let after: BTreeMap<_, _> = current.iter().map(|r| (&r[0], r)).collect();
    let mut stale = BTreeMap::<&String, BTreeSet<String>>::new();
    for warning in prior.findings.iter().filter(|f| f.code == "stale-evidence") {
        stale.entry(&warning.target).or_default().extend(
            warning
                .related
                .iter()
                .filter(|id| after.contains_key(*id))
                .cloned(),
        );
    }
    for row in current.iter().filter(|r| {
        matches!(
            r[1].as_str(),
            "requirement"
                | "definition"
                | "observation"
                | "field"
                | "implementation"
                | "mapping"
                | "example"
                | "case"
                | "fixture"
                | "failed"
        )
    }) {
        let Some(old) = before.get(&row[0]) else {
            continue;
        };
        let input_changed = sample_changed(row, &before, &after);
        if !input_changed && old[1..5] == row[1..5] && old[7..] == row[7..] {
            continue;
        }
        let change = if input_changed {
            "source bytes"
        } else if matches!(row[1].as_str(), "observation" | "failed") {
            "observed behavior"
        } else if old[2..4] == row[2..4] {
            "structure"
        } else {
            "wording"
        };
        let mut review = finding(
            row,
            "revision-impact",
            format!(
                "Changed {change} for {}. Reassess linked cases and observations before reusing their results.",
                row[1]
            ),
        )?;
        review.state = "new";
        review.level = "note";
        let affected = dependencies(old, row, &after);
        for id in &affected {
            if let Some(dep) = after.get(id)
                && dep[1] == "observation"
            {
                stale.entry(&dep[0]).or_default().insert(row[0].clone());
            }
        }
        review.related = affected.into_iter().collect();
        issues.push(review);
    }
    for (id, related) in stale {
        if let (Some(old), Some(dep)) = (before.get(id), after.get(id))
            && dep[1] == "observation"
            && old[1..5] == dep[1..5]
            && old[7..] == dep[7..]
        {
            let mut warning = finding(
                dep,
                "stale-evidence",
                "This observation is unchanged across a linked change. Repeat the run to confirm the result.",
            )?;
            warning.related = related.into_iter().collect();
            issues.push(warning);
        }
    }

    Ok(())
}

fn coverage(
    row: &Row,
    actor: &str,
    by_id: &BTreeMap<&str, &Row>,
    issues: &mut Vec<Finding>,
) -> Result<()> {
    if actor.is_empty()
        && !links(row, "applies-to").any(|id| {
            by_id
                .get(id)
                .is_some_and(|p| p[1] == "profile" || p[8] == "Profile")
        })
    {
        issues.push(finding(
            row,
            "applicability",
            "Declare an implementation role or applicable profile.",
        )?);
    }
    for (rel, code, msg) in [
        (
            "positive",
            "positive-case",
            "Link an example that satisfies this rule.",
        ),
        (
            "negative",
            "refusal-case",
            "Link a refusal or counterexample for this rule.",
        ),
    ] {
        if !links(row, rel).any(|id| {
            by_id.get(id).is_some_and(|t| {
                matches!(t[1].as_str(), "case" | "example" | "fixture")
                    || rel == "negative" && t[1] == "refusal"
            })
        }) {
            issues.push(finding(row, code, msg)?);
        }
    }
    Ok(())
}

fn dependencies(old: &Row, row: &Row, after: &BTreeMap<&String, &Row>) -> BTreeSet<String> {
    let mut affected = BTreeSet::new();
    for node in [old, row] {
        for (_, id) in node[9].lines().filter_map(|s| s.split_once('\t')) {
            if let Some(dep) = after.get(&id.to_owned())
                && !matches!(dep[1].as_str(), "section" | "document")
            {
                affected.insert(id.to_owned());
                for r in [
                    "observation",
                    "implementation",
                    "case",
                    "positive",
                    "negative",
                    "~evidence",
                    "~implementation",
                    "~definition",
                ] {
                    affected.extend(links(dep, r).map(String::from));
                }
            }
        }
    }
    affected.remove(&row[0]);

    let implementations: Vec<_> = affected
        .iter()
        .filter_map(|id| after.get(id))
        .flat_map(|dep| links(dep, "implementation").map(String::from))
        .collect();
    affected.extend(implementations);
    affected
}
