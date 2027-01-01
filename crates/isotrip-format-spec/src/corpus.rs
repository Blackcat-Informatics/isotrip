// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Import the public comparison schedule, original evidence and source maps.
use super::{BTreeMap, Book, Page, Path, Result, digest, fs};
use evidence_events::{Event, Limits, Reader};

pub(super) fn reader(s: &str) -> Result<Reader<'_>> {
    Ok(Reader::text(
        s,
        Limits {
            input: s.len(),
            work: s.len(),
            output: s.len(),
            ..Limits::default()
        },
    )?)
}

fn fields<'a, const N: usize>(s: &'a str, keys: [&str; N]) -> Result<[Option<&'a str>; N]> {
    let mut events = reader(s)?;
    let mut selected = keys.map(|k| (k, None));
    events.select_fields(&mut selected, &mut String::new())?;
    events.finish()?;
    Ok(selected.map(|(_, v)| v))
}

fn string(raw: Option<&str>) -> Result<String> {
    let Some(raw) = raw else {
        return Ok(String::new());
    };
    let Some(Event::String(s)) = reader(raw)?.next_event()? else {
        return Err("expected text".into());
    };
    Ok(s.into_owned())
}

fn job_key(id: &str) -> Result<String> {
    let (part, _) = id.split_once('/').ok_or("missing part")?;
    Ok(format!("cases/{part}#{id}"))
}

fn inputs(book: &Book<'_>, line: &str, folder: &str, job: &mut super::Node) -> Result<()> {
    let [source, pin, derived, refs] = fields(
        line,
        ["input_file", "input_sha256", "derived", "references"],
    )?;
    let base = format!("{folder}/{}", string(source)?);
    let path = if derived.is_some() {
        job.link("base", &format!("assets#{base}"));
        string(derived)?
    } else {
        base
    };
    let pin = string(pin)?;
    if book.files.get(&path).is_none_or(|(hash, _)| *hash != pin) {
        return Err(format!("wrong input for {}", job.id).into());
    }
    job.link("input", &format!("assets#{path}"));
    let mut references = reader(refs.ok_or("missing references")?)?;
    while let Some(event) = references.next_event()? {
        if let Event::String(name) = event {
            let file = format!("{folder}/{name}");
            if file != path {
                job.link("auxiliary", &format!("assets#{file}"));
            }
        }
    }
    Ok(())
}

fn jobs(book: &mut Book<'_>, input: &Path, folder: &str, docs: &str, schedule: &str) -> Result<()> {
    if !book.files.contains_key(schedule) {
        return Err("missing schedule".into());
    }
    let text = fs::read_to_string(input.join(schedule))?;
    let mut cases = BTreeMap::new();
    let mut descriptions = BTreeMap::new();
    let manifest = &book
        .files
        .get(&format!("{folder}/SHA256SUMS"))
        .ok_or("missing suite digest")?
        .0;
    for line in text.lines() {
        let [id, scope, access, fields_raw, suite, expectation] = fields(
            line,
            [
                "id",
                "scope",
                "access",
                "fields",
                "suite_sha256",
                "expectation",
            ],
        )?;
        if string(suite)? != *manifest {
            return Err("wrong suite".into());
        }
        let id = string(id)?;
        let (part, _) = id.split_once('/').ok_or("bad job")?;
        let (file, _) = id.split_once('#').ok_or("bad job id")?;
        let path = format!("{folder}/{file}");
        if !book.files.contains_key(&path) {
            return Err(format!("unknown description {path}").into());
        }
        if !descriptions.contains_key(&path) {
            let raw = fs::read_to_string(input.join(&path))?;
            let [note, status] = fields(&raw, ["note", "status"])?;
            descriptions.insert(path.clone(), (string(note)?, string(status)?, raw.len()));
        }
        let (note, status, size) = &descriptions[&path];
        let page = cases.entry(part.to_string()).or_insert_with(|| {
            Page::new(
                &format!("cases/{part}"),
                "Corpus",
                &format!("{part} · Comparison cases"),
            )
        });
        let scope = string(scope)?;
        let access = string(access)?;
        let summary = format!(
            "{scope} · {access}\n{note}\n{status}\nExpected fields · {}\n{line}",
            fields_raw.ok_or("missing expected fields")?
        );
        let job = page.push(&id, "case", &id, &summary);
        job.fact = Some(line.into());
        job.anchor(&path, 0..*size);
        job.link("description", &format!("assets#{path}"));
        job.link("expectation", &format!("assets#{}", string(expectation)?));
        job.link("part", &format!("{docs}/{part}{}#top", book.suffix));
        inputs(book, line, folder, job)?;
        *book.counts.entry(scope).or_default() += 1;
    }
    book.counts.insert("description".into(), descriptions.len());
    book.pages.extend(cases.into_values());
    Ok(())
}

pub(super) fn suite(
    book: &mut Book<'_>,
    input: &Path,
    folder: &str,
    docs: &str,
    schedule: &str,
) -> Result<()> {
    if !book.files.contains_key(&format!("{folder}/SHA256SUMS")) {
        return Err("missing suite manifest".into());
    }
    let manifest = fs::read_to_string(input.join(folder).join("SHA256SUMS"))?;
    for line in manifest.lines() {
        let (pin, name) = line.split_once("  ").ok_or("bad manifest row")?;
        let path = format!("{folder}/{name}");
        if book.files.get(&path).is_none_or(|(hash, _)| hash != pin) {
            return Err(format!("missing or changed corpus member {path}").into());
        }
        *book.counts.entry("corpus-file".into()).or_default() += 1;
    }
    jobs(book, input, folder, docs, schedule)
}

fn array_rows(text: &str, mut visit: impl FnMut(usize, Vec<String>) -> Result<()>) -> Result<()> {
    let mut depth = 0;
    let mut row = Vec::new();
    let mut events = reader(text)?;
    let mut index = 0;
    while let Some(event) = events.next_event()? {
        match event {
            Event::BeginArray => depth += 1,
            Event::EndArray => {
                if depth == 2 {
                    visit(index, std::mem::take(&mut row))?;
                    index += 1;
                }
                depth -= 1;
            }
            Event::String(s) if depth == 2 => row.push(s.into_owned()),
            Event::Number(n) if depth == 2 => row.push(n.into()),
            Event::String(s) if depth == 3 => row.push(s.into_owned()),
            _ => return Err("invalid evidence row".into()),
        }
    }
    Ok(())
}

pub(super) fn exceptions(book: &mut Book<'_>, input: &Path, path: &str) -> Result<()> {
    let mut page = Page::new("unresolved", "Evidence", "Unresolved comparisons");
    if !book.files.contains_key(path) {
        return Err("unbound evidence".into());
    }
    let text = fs::read_to_string(input.join(path))?;
    array_rows(&text, |_, row| {
        let [id, class, rest @ ..] = row.as_slice() else {
            return Err("bad exception".into());
        };
        let (reason, fields) = rest.split_last().ok_or("missing reason")?;
        let node = page.push(
            id,
            "discrepancy",
            id,
            &format!("{class}\n{reason}\nFields · {}", fields.join(", ")),
        );
        node.link("case", &job_key(id)?);
        node.link("source", &format!("assets#{path}"));
        Ok(())
    })?;
    book.pages.push(page);
    Ok(())
}

struct Source {
    path: String,
    text: String,
    starts: Vec<usize>,
    blocks: Vec<(std::ops::Range<usize>, String)>,
}

impl Source {
    fn load(book: &Book<'_>, input: &Path, part: &str) -> Result<Self> {
        let page = book
            .pages
            .iter()
            .find(|p| {
                p.key.ends_with(&format!("/{part}{}", book.suffix))
                    && matches!(p.role.as_str(), "Normative" | "Profile" | "Overview")
            })
            .ok_or_else(|| format!("unknown part {part}"))?;
        let text = fs::read_to_string(input.join(&page.key))?;
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        let blocks = page
            .nodes
            .iter()
            .skip(1)
            .filter(|n| n.kind != "table")
            .map(|n| (n.span.clone(), n.id.clone()))
            .collect();
        Ok(Self {
            path: page.key.clone(),
            text,
            starts,
            blocks,
        })
    }
}

pub(super) fn evidence(book: &mut Book<'_>, input: &Path, path: &str, kind: &str) -> Result<()> {
    let mut sources = BTreeMap::new();
    let mut pages = BTreeMap::new();
    if !book.files.contains_key(path) {
        return Err("unbound evidence".into());
    }
    let text = fs::read_to_string(input.join(path))?;
    array_rows(&text, |i, row| {
        let [part, start, end, hash, name] = row.as_slice() else {
            return Err("bad line witness".into());
        };
        if !sources.contains_key(part) {
            sources.insert(part.clone(), Source::load(book, input, part)?);
        }
        let s = &sources[part];
        let first = *s
            .starts
            .get(start.parse::<usize>()?.checked_sub(1).ok_or("zero line")?)
            .ok_or("unknown line")?;
        let end_line = end.parse::<usize>()?;
        if end_line > s.starts.len() - usize::from(s.text.ends_with('\n')) {
            return Err("unknown ending line".into());
        }
        let last = s.starts.get(end_line).copied().unwrap_or(s.text.len());
        let text = s.text.get(first..last).ok_or("bad line range")?;
        let range = text.strip_suffix('\n').unwrap_or(text);
        if digest(range.as_bytes()) != *hash {
            return Err(format!("stale evidence {part} lines {start} to {end}").into());
        }
        let page = pages.entry(part.to_owned()).or_insert_with(|| {
            Page::new(
                &format!("{kind}/{part}"),
                "Evidence",
                &format!("{part} · {kind}"),
            )
        });
        let node = page.push(
            &i.to_string(),
            kind,
            &format!("{part} · lines {start}–{end}"),
            name,
        );
        node.anchor(&s.path, first..first + range.len());
        node.link("source", &format!("assets#{path}"));
        let from = s.blocks.partition_point(|(span, _)| span.end <= first);
        for (_, id) in s
            .blocks
            .iter()
            .skip(from)
            .take_while(|(span, _)| span.start < last)
        {
            node.link("passage", id);
        }
        let target = name.strip_prefix("first_and_second ").unwrap_or(name);
        if let Some((file, n)) = target.split_once('#') {
            let (min, max) = n.split_once("..").unwrap_or((n, n));
            if let (Ok(a), Ok(b)) = (min.parse::<usize>(), max.parse::<usize>()) {
                if a > b || b - a > book.limit {
                    return Err("bad evidence range".into());
                }
                for j in a..=b {
                    node.link("case", &job_key(&format!("{file}#{j}"))?);
                }
            } else {
                node.link("case", &job_key(target)?);
            }
        }
        Ok(())
    })?;
    book.pages.extend(pages.into_values());
    Ok(())
}
