// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{
    Result,
    author::{Options, setting},
    companion::{self, Row},
};
use std::{collections::BTreeMap, fmt::Write as _, fs, path::Path};

pub(super) fn escape(s: &str) -> String {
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

pub(super) fn changes(
    pin: &str,
    old: &[Row],
    rows: &[Row],
    report: &mut String,
    delta: &mut String,
) -> Result<()> {
    let notices = rights(rows)?;
    let old_notices = rights(old)?;
    let previous = index(old);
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
        writeln!(delta, "\n## {kind} {id}\n")?;
        writeln!(report, "<h3>{kind} {}</h3>", escape(id))?;
        if let Some(before) = previous.get(id) {
            writeln!(delta, "Before\n\n    {}\n", before.replace('\n', "\n    "))?;
            writeln!(
                report,
                "<del>{}</del>",
                old_notices
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| escape(before))
            )?;
        }
        writeln!(delta, "After\n\n    {}\n", text.replace('\n', "\n    "))?;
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
            delta,
            "\n## Removed {id}\n\n    {}\n",
            previous[id].replace('\n', "\n    ")
        )?;
        writeln!(
            report,
            "<p>Removed {} <del>{}</del></p>",
            escape(id),
            old_notices
                .get(id)
                .cloned()
                .unwrap_or_else(|| escape(previous[id]))
        )?;
        for r in old {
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

use super::review::{self, keyword};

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

fn publication(out: &Path, header: &Row, pin: &str, rows: &[Row], opt: &Options) -> Result<bool> {
    let title = escape(&header[2]);
    let mut report = format!(
        "{}<title>{title}</title><main class=paper><h1>{title}</h1><p>{} · Revision {} · {pin}</p>",
        setting("report")?,
        escape(&header[0]),
        escape(&header[6])
    );
    let notices = rights(rows)?;
    let missing = review::publish(out, header, pin, rows, opt, &mut report)?;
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
    passages(rows, &notices, &mut report)?;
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
    for folder in ["edition", "index", "review", "search", "agent"] {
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

fn catalog_title(title: &str, limit: usize) -> Result<String> {
    let encoded = isotrip_tree::installed().encode(
        &title,
        limit,
        &isotrip_format::Cancellation::default(),
    )?;
    Ok(String::from_utf8(encoded)?.replace('<', "\\u003c"))
}

pub(super) fn build(site: &Path, opt: &Options, cmd: &str) -> Result<()> {
    let dir = site.join("edition");
    let mut rows = vec![];
    let (pin, header) = companion::visit(&dir, opt.limit, |r| {
        rows.push(r);
        Ok(())
    })?;
    let missing = publication(site, &header, &pin, &rows, opt)?;
    let mut changes = format!("- [Editorial review]({})\n", setting("findings")?);
    if opt.base.is_some() {
        writeln!(changes, "- [Text changes]({})", setting("changes")?)?;
    }
    let title = catalog_title(&header[2], opt.limit)?;
    let revision = &header[6];
    if cmd == "check" {
        fs::write(
            site.join("llms.txt"),
            format!("# {} · Review\n\n{changes}", header[2]),
        )?;
        let review = fs::read_to_string(site.join("review/root.sha256"))?;
        fs::write(
            site.join(setting("catalog")?),
            format!(
                r#"[{{"path":"edition","pin":"{pin}","title":{title},"report_only":true,"report_revision":"{revision}","review":{{"path":"review","pin":"{review}"}}}}]"#
            ),
        )?;
        fs::remove_dir_all(dir)?;
        if missing {
            let count = rows.iter().filter(|r| r[1] == "unresolved-link").count();
            fs::write(site.join("unresolved.txt"), format!("{count}\n"))?;
        }
        return Ok(());
    }
    for file in ["agent", "llms.txt"] {
        fs::rename(dir.join(file), site.join(file))?;
    }
    std::io::Write::write_all(
        &mut fs::OpenOptions::new()
            .append(true)
            .open(site.join("llms.txt"))?,
        changes.as_bytes(),
    )?;
    let agent = fs::read_to_string(site.join("agent/root.sha256"))?;
    let index = site.join("index");
    fs::create_dir(&index)?;
    companion::compile(&dir, None, &index, opt.limit)?;
    let hash = fs::read_to_string(index.join("root.sha256"))?;
    let search = companion::search(site, &header, &pin, &rows, opt.limit)?;
    let review = fs::read_to_string(site.join("review/root.sha256"))?;
    let catalog = format!(
        r#"[{{"path":"edition","pin":"{pin}","title":{title},"index":{{"path":"index","pin":"{hash}"}},"review":{{"path":"review","pin":"{review}"}},"search":{{"path":"search","pin":"{search}"}},"agent":{{"path":"agent","pin":"{agent}"}},"print":true}}]"#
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

fn passages(rows: &[Row], notices: &BTreeMap<&str, String>, report: &mut String) -> Result<()> {
    writeln!(report, "<h2>Source passages</h2>")?;
    let mut table = None;
    let mut row_number = 0;
    for r in rows {
        if let Some(parent) = table {
            if r[7] == parent {
                print_row(r, row_number, report)?;
                row_number += 1;
                continue;
            }
            report.push_str("</tbody></table>");
            table = None;
        }
        if r[1] == "table" {
            writeln!(report, "<table id=\"{}\">", escape(&r[0]))?;
            table = Some(r[0].as_str());
            row_number = 0;
            continue;
        }
        if r[4].is_empty() && matches!(r[1].as_str(), "asset" | "count" | "measure") {
            continue;
        }
        let tag = match r[1].as_str() {
            "document" => "h2",
            "section" => "h3",
            "grammar" | "diagram" => "pre",
            _ => "p",
        };
        let text = if matches!(r[1].as_str(), "section" | "document") {
            &r[2]
        } else {
            &r[3]
        };
        let label = if r[4].is_empty() || matches!(r[1].as_str(), "field" | "example") {
            format!("<strong>{}</strong> · ", escape(&r[2]))
        } else {
            String::new()
        };
        write!(
            report,
            "<{tag} id=\"{}\">{label}{}",
            escape(&r[0]),
            notices
                .get(r[0].as_str())
                .cloned()
                .unwrap_or_else(|| escape(text))
        )?;
        for (rel, target) in r[9].lines().filter_map(|s| s.split_once('\t')) {
            if !rel.starts_with('~') && !matches!(rel, "source" | "asset" | "parent") {
                write!(
                    report,
                    " · <a href=\"#{}\">{}</a>",
                    review::fragment(target),
                    escape(rel)
                )?;
            }
        }
        writeln!(report, "</{tag}>")?;
    }
    if table.is_some() {
        report.push_str("</tbody></table>");
    }
    Ok(())
}

fn print_row(r: &Row, row_number: usize, report: &mut String) -> Result<()> {
    let parts = isotrip_outline::syntax::pipe_table::cells(&r[3]);
    let heading = row_number == 0;
    if row_number == 1 && isotrip_outline::syntax::pipe_table::is_delimiter_row(&parts) {
        return Ok(());
    }
    let tag = if heading { "th" } else { "td" };
    if heading {
        report.push_str("<thead>");
    }
    write!(report, "<tr id=\"{}\">", escape(&r[0]))?;
    for cell in parts {
        write!(report, "<{tag}>{}</{tag}>", escape(&cell))?;
    }
    report.push_str("</tr>");
    if heading {
        report.push_str("</thead><tbody>");
    }

    Ok(())
}
