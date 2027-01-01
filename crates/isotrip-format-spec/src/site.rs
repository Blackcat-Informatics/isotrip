// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{
    Result,
    author::{Options, setting},
    companion::{self, Row},
};
use std::{collections::BTreeMap, fmt::Write as _, fs, path::Path};

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn index(rows: &[Row]) -> BTreeMap<&str, &str> {
    rows.iter()
        .filter(|r| {
            matches!(
                r[1].as_str(),
                "grammar"
                    | "diagram"
                    | "row"
                    | "example"
                    | "paragraph"
                    | "condition"
                    | "obligation"
                    | "step"
                    | "requirement"
                    | "check"
                    | "term"
                    | "section"
                    | "assignment"
            )
        })
        .map(|r| (r[0].as_str(), r[3].as_str()))
        .collect()
}

fn changes(
    base: &Path,
    header: &Row,
    rows: &[Row],
    limit: usize,
    notices: &BTreeMap<&str, String>,
    report: &mut String,
) -> Result<()> {
    let dir = if base.join("edition").is_dir() {
        base.join("edition")
    } else {
        base.to_owned()
    };
    let mut old = vec![];
    let (pin, prior) = companion::visit(&dir, limit, |row| {
        old.push(row);
        Ok(())
    })?;
    if prior[0] != header[0] {
        return Err("base belongs to another specification".into());
    }
    let old_notices = rights(&old)?;
    let previous = index(&old);
    let current = index(rows);
    writeln!(
        report,
        "<h2>Text changes</h2><p>Base {pin}. Compare behavior independently.</p>"
    )?;
    for (id, text) in &current {
        let kind = match previous.get(id) {
            Some(t) if *t == *text => continue,
            Some(_) => "Changed",
            None => "Added",
        };
        writeln!(report, "<h3>{kind} {}</h3>", escape(id))?;
        if let Some(before) = previous.get(id) {
            writeln!(
                report,
                "<del>{}</del>",
                old_notices
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| escape(before))
            )?;
        }
        writeln!(
            report,
            "<p>{}</p>",
            notices.get(id).cloned().unwrap_or_else(|| escape(text))
        )?;
        for r in rows.iter().filter(|r| {
            r[9].lines().any(|e| {
                e.split_once('\t')
                    .is_some_and(|(rel, t)| !rel.starts_with('~') && t == *id)
            })
        }) {
            writeln!(report, "<div>Review dependency · {}</div>", escape(&r[0]))?;
        }
    }
    for id in previous.keys().filter(|id| !current.contains_key(*id)) {
        writeln!(
            report,
            "<p>Removed {} <del>{}</del></p>",
            escape(id),
            old_notices
                .get(id)
                .cloned()
                .unwrap_or_else(|| escape(previous[id]))
        )?;
        for r in &old {
            if r[9].lines().any(|e| {
                e.split_once('\t')
                    .is_some_and(|(rel, t)| !rel.starts_with('~') && t == *id)
            }) {
                writeln!(report, "<div>Review dependency · {}</div>", escape(&r[0]))?;
            }
        }
    }
    Ok(())
}

fn keyword(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|s| {
        matches!(
            s,
            "MUST" | "SHALL" | "MAY" | "SHOULD" | "OPTIONAL" | "REQUIRED" | "RECOMMENDED"
        )
    })
}

fn standards_review(rows: &[Row], findings: &mut Vec<String>) {
    let mut statements = BTreeMap::new();
    let mut assignments = BTreeMap::new();
    for row in rows {
        if row[1] == "assignment"
            && let Some(key) = row[3]
                .trim_start_matches('|')
                .split('|')
                .next()
                .map(str::trim)
            && !key.is_empty()
            && key.bytes().all(|c| c.is_ascii_digit())
            && let Some(other) = assignments.insert((&row[4], key), &row[0])
        {
            findings.push(format!(
                "{} · Check repeated assignment {key} against {other}.",
                row[0]
            ));
        }
        if row[8] != "Normative" || matches!(row[1].as_str(), "diagram" | "grammar" | "document") {
            continue;
        }
        let words = row[3].split(|c: char| !c.is_alphabetic());
        if !keyword(&row[3])
            && words
                .clone()
                .any(|w| matches!(w, "must" | "shall" | "required" | "never" | "always"))
        {
            findings.push(format!("{} · Check unmarked normative language.", row[0]));
        }

        if keyword(&row[3]) {
            let normalized = row[3].split_whitespace().collect::<Vec<_>>().join(" ");
            let negated = normalized.contains(" MUST NOT ") || normalized.contains(" SHALL NOT ");
            let key = normalized
                .replace(" MUST NOT ", " MUST ")
                .replace(" SHALL NOT ", " SHALL ");
            if let Some((prior, opposite)) = statements.insert(key, (&row[0], negated))
                && opposite != negated
            {
                findings.push(format!(
                    "{} · Check opposite obligations against {prior} and compare scope.",
                    row[0]
                ));
            }
        }
    }
    {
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
                findings.push(format!("Check {hint}. No mention of “{term}” found."));
            }
        }
    }
}
fn review(rows: &[Row], standards: bool, report: &mut String) -> Result<usize> {
    let mut missing = 0;
    let mut candidates = 0;
    let mut findings = Vec::new();

    let mut identified = 0;

    for row in rows {
        if row[1] == "unresolved-link" {
            missing += 1;
            findings.push(format!(
                "{} at byte {} · Unresolved {}",
                row[4], row[5], row[2]
            ));
        }
        if row[8] != "Normative" || matches!(row[1].as_str(), "diagram" | "grammar" | "document") {
            continue;
        }
        let words = row[3].split(|c: char| !c.is_alphabetic());
        if keyword(&row[3]) {
            if row[1] == "requirement" {
                identified += 1;
            }
            candidates += 1;
            if row[1] != "requirement" {
                findings.push(format!(
                    "{} · Review normative force and assign an identifier if applicable.",
                    row[0]
                ));
            }
            if words.clone().any(|w| {
                matches!(
                    w,
                    "appropriate"
                        | "reasonable"
                        | "normally"
                        | "usually"
                        | "quickly"
                        | "sufficient"
                )
            }) {
                findings.push(format!("{} · Specify an observable condition.", row[0]));
            }
        }
    }
    if standards {
        standards_review(rows, &mut findings);
    }
    writeln!(
        report,
        "<h2>Editorial review</h2><p>{identified} of {candidates} keyword passages have rule identifiers · {missing} unresolved references. Check suggestions in context. Unmarked text can carry requirements.</p>"
    )?;
    if standards {
        writeln!(
            report,
            "<p>Execution, conformance, interoperability and reproducibility each require independent evidence. This text review leaves those measures unassessed.</p>"
        )?;
    }
    for note in findings {
        writeln!(report, "<p>{}</p>", escape(&note))?;
    }
    Ok(missing)
}

fn rights_field(line: &str) -> Option<(&'static str, &str)> {
    let (key, value) = line.trim().split_once(':')?;
    let name = match key {
        "SPDX-FileCopyrightText" => "Copyright",
        "SPDX-License-Identifier" => "License",
        _ => return None,
    };
    (!value.trim().is_empty()).then_some((name, value.trim()))
}

// Consume only complete leading comments so a literal example stays intact.
fn rights_header<'a>(
    rows: &'a [Row],
    notices: &mut BTreeMap<&'a str, String>,
) -> Result<(usize, bool)> {
    let Some(first) = rows.first() else {
        return Ok((0, false));
    };
    let mut rendered = Vec::new();
    let mut open = false;
    let mut fields = 0;
    for (index, row) in rows.iter().enumerate() {
        if !matches!(
            row[1].as_str(),
            "paragraph" | "rationale" | "obligation" | "requirement"
        ) || row[4] != first[4]
        {
            break;
        }
        let mut text = row[3].trim();
        let mut content = String::new();
        loop {
            if !open {
                let Some(rest) = text.strip_prefix("<!--") else {
                    return Ok((0, false));
                };
                text = rest;
                open = true;
                fields = 0;
            }
            let (lines, after) = text
                .match_indices("--")
                .find_map(|(at, _)| {
                    let (before, delimiter) = text.split_at(at);
                    let rest = delimiter.strip_prefix("--")?;
                    rest.strip_prefix('>')
                        .or_else(|| rest.strip_prefix("!>"))
                        .map(|after| (before, after))
                })
                .map_or((text, None), |(a, b)| (a, Some(b)));
            for line in lines.trim().lines() {
                let Some((name, value)) = rights_field(line) else {
                    return Ok((0, false));
                };
                write!(content, "<strong>{name}</strong> · {}<br>", escape(value))?;
                fields += 1;
            }
            let Some(rest) = after else { break };
            if fields == 0 {
                return Ok((0, false));
            }
            open = false;
            text = rest.trim();
            if !text.starts_with("<!--") {
                content.push_str(&escape(text));
                break;
            }
        }
        rendered.push((row[0].as_str(), content));
        if !open {
            notices.extend(rendered);
            return Ok((index + 1, !text.is_empty()));
        }
    }
    Ok((0, false))
}

fn rights(rows: &[Row]) -> Result<BTreeMap<&str, String>> {
    let mut notices = BTreeMap::new();
    for (document, _) in rows.iter().enumerate().filter(|(_, r)| r[1] == "document") {
        let mut passages = &rows[document + 1..];
        while let (count @ 1.., has_prose) = rights_header(passages, &mut notices)? {
            passages = &passages[count..];
            if has_prose {
                break;
            }
        }
    }
    Ok(notices)
}

fn publication(out: &Path, header: &Row, pin: &str, rows: &[Row], opt: &Options) -> Result<usize> {
    let title = escape(&header[2]);
    let mut report = format!(
        "{}<title>{title}</title><main class=paper><h1>{title}</h1><p>{} · Revision {} · {pin}</p>",
        setting("report")?,
        escape(&header[0]),
        escape(&header[6])
    );
    let notices = rights(rows)?;
    let missing = review(rows, opt.standards, &mut report)?;
    if let Some(base) = &opt.base {
        changes(base, header, rows, opt.limit, &notices, &mut report)?;
    }
    for (heading, kind) in [
        ("Glossary", "term"),
        ("Implementation checklist", "requirement"),
    ] {
        writeln!(report, "<h2>{heading}</h2>")?;
        for r in rows.iter().filter(|r| {
            r[1] == kind
                || (kind == "requirement"
                    && r[8] == "Normative"
                    && !matches!(r[1].as_str(), "document" | "diagram" | "grammar")
                    && keyword(&r[3]))
        }) {
            if let Some(content) = notices.get(r[0].as_str()) {
                writeln!(report, "<p>{content}</p>")?;
                continue;
            }
            writeln!(
                report,
                "<p><b>{}</b> · {}</p>",
                escape(&r[2]),
                escape(&r[3])
            )?;
        }
    }
    writeln!(report, "<h2>Source passages</h2>")?;
    for r in rows {
        if r[4].is_empty() || r[1] == "table" {
            continue;
        }
        let tag = match r[1].as_str() {
            "document" => "h2",
            "section" => "h3",
            "grammar" | "diagram" => "pre",
            _ => "p",
        };
        writeln!(
            report,
            "<{tag} id=\"{}\">{}</{tag}>",
            escape(&r[0]),
            notices
                .get(r[0].as_str())
                .cloned()
                .unwrap_or_else(|| escape(&r[3]))
        )?;
    }
    report.push_str(setting("end")?);
    fs::write(out.join(setting("print")?), report)?;
    fs::write(
        out.join("citation.txt"),
        format!(
            "{}. Revision {}. {}. Source {}. SHA-256 {pin}\n",
            header[2], header[6], header[0], header[4]
        ),
    )?;
    Ok(missing)
}

fn inline(site: &Path, catalog: &str, wasm: &[u8], limit: usize) -> Result<()> {
    let mut payload = String::new();
    for folder in ["edition", "index"] {
        let path = site.join(folder);
        let mut keys = vec!["directory".to_owned()];
        for file in fs::read_dir(path.join("objects"))? {
            keys.push(format!(
                "objects/{}",
                file?.file_name().to_str().ok_or("object name")?
            ));
        }
        keys.sort();
        for key in keys {
            let bytes = companion::read(&path.join(&key), limit)?;
            write!(
                payload,
                "'{folder}/{key}':'{}',",
                thin_rust_hex::encode(&bytes)
            )?;
        }
    }
    let js = fs::read_to_string(site.join("explorer.mjs"))?
        .replace("import { library } from './host.mjs'", "")
        .replace(
            "import { notices, noticeEntry, noticeText } from './rights.mjs'",
            &fs::read_to_string(site.join("rights.mjs"))?,
        );
    let script = format!(
        "{}\nconst payload={{{payload}}},catalog={catalog},binary='{}';\n{}\n{js}",
        fs::read_to_string(site.join("reader.mjs"))?,
        thin_rust_hex::encode(wasm),
        include_str!("preview.mjs")
    );
    let document = fs::read_to_string(site.join(setting("entry")?))?.replace(
        "<script type=\"module\" src=\"explorer.mjs\"></script>",
        &format!("<script type=\"module\">{script}</script>"),
    );
    let document = document.replace(
        r#"<link rel="stylesheet" href="style.css">"#,
        &format!(
            "<style>{}</style>",
            fs::read_to_string(site.join("style.css"))?
        ),
    );
    fs::write(site.join(setting("preview")?), document)?;
    Ok(())
}

pub(super) fn build(site: &Path, opt: &Options, cmd: &str) -> Result<()> {
    let dir = site.join("edition");
    let mut rows = vec![];
    let (pin, header) = companion::visit(&dir, opt.limit, |r| {
        rows.push(r);
        Ok(())
    })?;
    let missing = publication(site, &header, &pin, &rows, opt)?;
    if cmd == "check" {
        fs::remove_dir_all(dir)?;
        if missing != 0 {
            fs::write(site.join("unresolved.txt"), format!("{missing}\n"))?;
        }
        return Ok(());
    }
    let index = site.join("index");
    fs::create_dir(&index)?;
    companion::compile(&dir, None, &index, opt.limit)?;
    let hash = fs::read_to_string(index.join("root.sha256"))?;
    let catalog = format!(
        r#"[{{"path":"edition","pin":"{pin}","index":{{"path":"index","pin":"{hash}"}},"print":true}}]"#
    );
    fs::write(site.join(setting("catalog")?), &catalog)?;
    let wasm = companion::read(&opt.reader, opt.limit)?;
    if !wasm.starts_with(b"\0asm") {
        return Err("invalid reader.wasm".into());
    }
    fs::write(site.join("reader.wasm"), &wasm)?;
    let dist = opt.reader.parent().ok_or("missing reader directory")?;
    let web = dist.parent().ok_or("missing browser bundle")?.join("web");
    for name in setting("assets")?.split_whitespace() {
        fs::copy(web.join(name), site.join(name))?;
    }
    for name in setting("notices")?.split_whitespace() {
        fs::copy(dist.join(name), site.join(format!("reader-{name}")))?;
    }
    let entry = setting("entry")?;
    let template = fs::read_to_string(web.join(entry))?;
    fs::write(
        site.join(entry),
        template.replace(
            "isotrip <small>",
            &format!("{} <small>", escape(&header[2])),
        ),
    )?;
    if cmd == "preview" {
        inline(site, &catalog, &wasm, opt.limit)?;
    }
    Ok(())
}
