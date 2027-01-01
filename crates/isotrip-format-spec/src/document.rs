// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Attach identities to the physical lines, headings, fences and links of
//! the existing outline operation. Keep the original spelling of each block.
use super::{Book, Page, Result, digest};
use isotrip_outline::syntax::{SyntaxLimits, authoring};
use std::collections::{BTreeMap, BTreeSet};

fn slug(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .flat_map(char::to_lowercase)
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

fn ordinal(s: &str) -> Option<(&str, &str)> {
    let (n, t) = s.split_once(". ")?;
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some((n, t))
}

fn requirement<'a>(s: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    let bold = s
        .split_once("**")
        .and_then(|(_, s)| s.split_once(".**"))
        .map(|(s, _)| s);
    let id = ordinal(s)
        .and_then(|(_, t)| t.strip_prefix('`')?.split_once('`'))
        .map(|(s, _)| s)
        .or(bold)?;
    let (prefix, num) = id.rsplit_once('-')?;
    let digits = num.trim_end_matches(|c: char| c.is_ascii_lowercase());
    ((prefixes.contains(&prefix) || prefixes.contains(&"*"))
        && !digits.is_empty()
        && digits.bytes().all(|c| c.is_ascii_digit())
        && num.len() - digits.len() <= 1)
        .then_some(id)
}

fn heading_id(title: &str) -> String {
    let name = slug(title);
    if name.is_empty() {
        format!("section-{}", digest(title.as_bytes()))
    } else {
        name
    }
}

fn outline_kind(text: &str, role: &str, fenced: bool) -> &'static str {
    if fenced {
        return if text.contains('→') || text.contains('┌') || text.starts_with("```mermaid") {
            "diagram"
        } else {
            "grammar"
        };
    }
    if text.starts_with('|') {
        if role == "Observations"
            && text
                .split('|')
                .nth(3)
                .is_some_and(|v| v.trim().parse::<usize>().is_ok())
        {
            return "observation";
        }
        if role == "Registry" {
            return "assignment";
        }
        return "row";
    }
    if text.starts_with("- ") && text.contains("**") {
        return "term";
    }
    if text.starts_with("If ") || text.starts_with("When ") {
        return "condition";
    }
    if text.contains(" MUST ")
        || text.contains(" MUST\n")
        || text.contains(" SHALL ")
        || text.contains(" MAY ")
        || text.contains(" SHOULD ")
    {
        return "obligation";
    }
    if ordinal(text).is_some() {
        return "step";
    }
    if text.starts_with("CLAIM") {
        return "claim";
    }
    if text.starts_with("Example") {
        return "example";
    }
    if role == "Rationale" {
        return "rationale";
    }
    "paragraph"
}

struct Index<'a> {
    page: Page,
    prefixes: Vec<&'a str>,
    heading: Vec<(u32, String)>,
    ids: BTreeMap<String, usize>,
    checks: &'a str,
}

impl Index<'_> {
    fn record(
        &mut self,
        path: &str,
        body: &str,
        span: std::ops::Range<usize>,
        fenced: bool,
        heading: Option<&(u32, String)>,
    ) -> Result<()> {
        let std::ops::Range { start, end } = span;
        let row = !fenced && body.starts_with('|');
        if row
            && self
                .page
                .nodes
                .last()
                .is_none_or(|n| !n.body.starts_with('|') || n.span.end + 1 < start)
        {
            let id = format!("table-{start}");
            let table = self.page.push(&id, "table", body.trim(), "");
            table.parent = self
                .heading
                .last()
                .map_or_else(|| format!("{path}#top"), |x| x.1.clone());
            table.anchor(path, start..end);
        }
        self.block(body, start, fenced, heading);
        if row {
            let last = self.page.nodes.len() - 1;
            let table = self.page.nodes[..last]
                .iter_mut()
                .rev()
                .find(|n| n.kind == "table")
                .ok_or("missing table")?;
            table.span.end = end;
            let id = table.id.clone();
            self.page.nodes[last].parent = id;
        }

        Ok(())
    }

    fn identify(
        &mut self,
        body: &str,
        fenced: bool,
        heading: Option<&(u32, String)>,
    ) -> (String, String, String) {
        let role = &self.page.role;
        let text = body.trim();
        if let Some((level, title)) = heading {
            self.heading.retain(|(n, _)| n < level);
            let name = heading_id(title);
            let kind = if role == "Fixtures"
                && self
                    .prefixes
                    .iter()
                    .any(|prefix| !prefix.is_empty() && title.starts_with(prefix))
            {
                "fixture"
            } else {
                "section"
            };
            return (name, kind.into(), title.clone());
        }
        if !fenced && let Some(name) = requirement(text, &self.prefixes) {
            return (name.into(), "requirement".into(), name.into());
        }
        if !fenced && role == "Profile" {
            let record: Vec<_> = text.trim_matches('|').split('|').map(str::trim).collect();
            if text.starts_with('|')
                && let [id, label] = record.as_slice()
                && id.parse::<usize>().is_ok()
                && label.starts_with('`')
                && label.contains('_')
            {
                return (
                    format!("check-{id}"),
                    "check".into(),
                    label.trim_matches('`').into(),
                );
            }
            if !self.checks.is_empty()
                && self
                    .heading
                    .last()
                    .is_some_and(|(_, h)| h.ends_with(self.checks))
                && let Some((n, _)) = ordinal(text)
            {
                return (format!("check-{n}"), "check".into(), format!("Check {n}"));
            }
        }
        let kind = if self.checks == "registry" && !fenced && text.starts_with('|') {
            "assignment"
        } else {
            outline_kind(text, role, fenced)
        };
        if kind == "term"
            && let Some(label) = text.split("**").nth(1)
        {
            return (
                format!("term-{}", heading_id(label)),
                kind.into(),
                label.to_owned(),
            );
        }
        let label = text
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(88)
            .collect();
        (
            format!(
                "{kind}-{}",
                digest(body.as_bytes()).chars().take(16).collect::<String>()
            ),
            kind.into(),
            label,
        )
    }

    fn block(&mut self, body: &str, start: usize, fenced: bool, heading: Option<&(u32, String)>) {
        let (mut name, kind, label) = self.identify(body, fenced, heading);
        let k = self.ids.entry(name.clone()).or_default();
        if *k > 0 && kind != "requirement" && kind != "check" {
            name = format!("{name}-{k}");
        }
        *k += 1;
        let path = self.page.key.clone();
        let node = self.page.push(&name, &kind, &label, body);
        node.anchor(&path, start..start + body.len());
        node.parent = self
            .heading
            .last()
            .map_or_else(|| format!("{path}#top"), |x| x.1.clone());
        if let Some((level, _)) = heading {
            self.heading.push((*level, node.id.clone()));
        }
    }
}

fn target(path: &str, dest: &str) -> Option<String> {
    if dest.contains(':') || dest.starts_with('/') {
        return None;
    }
    let (file, anchor) = dest.split_once('#').unwrap_or((dest, "top"));
    let mut parts: Vec<_> = path.split('/').collect();
    if !file.is_empty() {
        parts.pop();
        for p in file.split('/') {
            match p {
                ".." => {
                    parts.pop()?;
                }
                "." | "" => (),
                _ => parts.push(p),
            }
        }
    }
    Some(format!("{}#{anchor}", parts.join("/")))
}

/// Resolve local references to their exact UTF-8 byte ranges in source order.
///
/// # Errors
/// Reject invalid markup, unrepresentable positions and exhausted outline limits.
pub fn references(
    path: &str,
    text: &str,
    limit: usize,
) -> Result<Vec<(String, std::ops::Range<usize>)>> {
    let doc = authoring(text, bounds(limit)?).map_err(|e| format!("{path}: {e}"))?;
    let mut found = Vec::new();
    for l in doc.links().iter().chain(doc.split_links()) {
        if let Some(to) = target(path, &l.destination.decoded) {
            found.push((
                to,
                usize::try_from(l.source.start)?..usize::try_from(l.source.end)?,
            ));
        }
    }
    found.sort_by_key(|(_, span)| span.start);
    Ok(found)
}

fn bounds(limit: usize) -> Result<SyntaxLimits> {
    let mut limits = SyntaxLimits::portable();
    limits.source_bytes = limit;
    limits.auxiliary_bytes = limit.saturating_mul(32);
    limits.work = u64::try_from(limit)?.saturating_mul(128);
    Ok(limits)
}

pub(super) fn index(
    path: &str,
    role: &str,
    text: &str,
    prefixes: &str,
    checks: &str,
    limit: usize,
) -> Result<Page> {
    let doc = authoring(text, bounds(limit)?).map_err(|e| format!("{path}: {e}"))?;
    let mut heads = BTreeMap::new();
    for h in doc.headings() {
        heads.insert(h.source.start, (h.level, h.text.to_string()));
    }
    let title = doc.headings().first().map_or(path, |h| h.text.as_ref());
    let mut idx = Index {
        page: Page::new(path, role, title),
        prefixes: prefixes.split(',').collect(),
        heading: vec![],
        ids: BTreeMap::new(),
        checks,
    };
    let root = idx.page.push("top", "document", title, path);
    root.anchor(path, 0..text.len());
    root.link("source", &format!("assets#{path}"));
    let lines = doc.lines();
    let mut i = 0;
    while i < lines.len() {
        let first = &lines[i];
        let start = usize::try_from(first.source.start)?;
        let heading = heads.get(&first.source.start);
        i += 1;
        if !first.fenced
            && first.visible.trim().is_empty()
            && text
                .get(start..usize::try_from(first.source.end)?)
                .ok_or("invalid outline range")?
                .trim()
                .is_empty()
        {
            continue;
        }
        if heading.is_none() && !first.visible.starts_with('|') {
            while let Some(next) = lines.get(i) {
                let s = next.visible.as_ref();
                if first.fenced != next.fenced
                    || (!first.fenced
                        && (s.trim().is_empty()
                            || heads.contains_key(&next.source.start)
                            || s.starts_with(['|', '-', '*'])
                            || ordinal(s).is_some()
                            || requirement(s, &idx.prefixes).is_some()))
                {
                    break;
                }
                i += 1;
            }
        }
        let end = usize::try_from(lines[i - 1].source.end)?;
        let body = text.get(start..end).ok_or("bad outline extent")?;
        idx.record(path, body, start..end, first.fenced, heading)?;
    }
    for l in doc.links().iter().chain(doc.split_links()) {
        let pos = usize::try_from(l.source.start)?;
        let at = idx.page.nodes.partition_point(|n| n.span.start <= pos);
        if let Some(to) = target(path, &l.destination.decoded)
            && let Some(node) = idx.page.nodes.get_mut(at.saturating_sub(1))
        {
            node.link("reference", &to);
        }
    }
    Ok(idx.page)
}

pub(super) fn connect(book: &mut Book<'_>) {
    let ids: BTreeSet<_> = book.all().map(|n| n.id.clone()).collect();
    let mut cases: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for n in book.all().filter(|n| n.kind == "case") {
        cases
            .entry(n.source.clone())
            .or_default()
            .push(n.id.clone());
    }
    let mut rules: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for n in book.all().filter(|n| n.kind == "requirement") {
        rules
            .entry(n.label.clone())
            .or_default()
            .push((n.source.clone(), n.id.clone()));
    }
    let mut missing = Page::new("unresolved-links", "Evidence", "Unresolved source links");
    for node in book.pages.iter_mut().flat_map(|p| &mut p.nodes) {
        let raw = std::mem::take(&mut node.edges);
        for (rel, id) in raw {
            if rel != "reference" {
                node.link(&rel, &id);
                continue;
            }
            let (path, _) = id.split_once('#').unwrap_or_default();
            if let Some(group) = cases.get(path) {
                for case in group {
                    node.link("example", case);
                }
            }
            if ids.contains(&id) {
                node.link("cites", &id);
            } else if book.files.contains_key(path) && id.ends_with("#top") {
                node.link("asset", &format!("assets#{path}"));
            } else {
                let key = digest(format!("{}\t{id}", node.id).as_bytes());
                let gap = missing.push(
                    &key,
                    "unresolved-link",
                    &id,
                    "No exact target in this edition.",
                );
                gap.anchor(&node.source, node.span.clone());
                if ids.contains(&format!("{path}#top")) {
                    gap.link("document", &format!("{path}#top"));
                }
                node.link("unresolved", &gap.id);
            }
        }
        for word in node.body.split(|c: char| !c.is_alphanumeric() && c != '-') {
            if let Some(candidates) = rules.get(word) {
                let mut local = candidates
                    .iter()
                    .filter(|(source, _)| source == &node.source);
                let ((Some((_, id)), None, _) | (None, None, [(_, id)])) =
                    (local.next(), local.next(), candidates.as_slice())
                else {
                    continue;
                };
                if *id != node.id {
                    node.edges.insert(("cites".into(), id.clone()));
                }
            }
        }
    }
    if !missing.nodes.is_empty() {
        book.pages.push(missing);
    }
}
