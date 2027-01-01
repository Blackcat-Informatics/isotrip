// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bind the declaration to an explicit, closed directory of source files.
use super::{BTreeMap, Book, Page, Path, Pin, Result, Row, compare, corpus, document, fs};

fn collect(book: &mut Book<'_>, base: &Path, dir: &Path, rules: &[&[&str]]) -> Result<()> {
    let mut paths = fs::read_dir(dir)?
        .map(|p| p.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    paths.sort();
    for file in paths {
        let meta = file.symlink_metadata()?;
        if meta.is_dir() {
            collect(book, base, &file, rules)?;
            continue;
        }
        let path = file
            .strip_prefix(base)?
            .to_str()
            .ok_or("non-text path")?
            .replace(std::path::MAIN_SEPARATOR, "/");
        if !meta.is_file()
            || meta.len() > u64::try_from(book.limit)?
            || path.contains(['#', '\r', '\t', '\n'])
        {
            return Err(format!("invalid or oversized input {path}").into());
        }
        let bytes = fs::read(&file)?;
        book.asset(&path, &bytes)?;
        if path.ends_with(book.suffix) {
            let pattern = rules
                .iter()
                .find(|r| path.starts_with(r[1]))
                .ok_or_else(|| format!("unclassified {path}"))?;
            let role = pattern[2];
            let page = document::index(
                &path,
                role,
                std::str::from_utf8(&bytes)?,
                pattern.get(3).copied().unwrap_or(""),
                pattern.get(4).copied().unwrap_or(""),
                book.limit,
            )?;
            *book.counts.entry(format!("documents-{role}")).or_default() += 1;
            book.pages.push(page);
        }
    }
    Ok(())
}

fn annotate(book: &mut Book<'_>, rows: &[Vec<&str>]) -> Result<()> {
    let mut pages = BTreeMap::new();
    for row in rows {
        match row.as_slice() {
            ["page", key, role, title] => {
                if pages.insert(*key, Page::new(key, role, title)).is_some() {
                    return Err("repeated annotation page".into());
                }
            }
            ["node", key, id, kind, label, body, tail @ ..] => {
                if *kind == "asset" || id.is_empty() {
                    return Err("reserved kind or empty identifier".into());
                }
                let page = pages.get_mut(key).ok_or("unknown annotation page")?;
                let n = page.push(id, kind, label, body);
                if *kind == "observation" {
                    n.fact = Some(super::agent::project(&BTreeMap::from([
                        ("result", *label),
                        ("detail", *body),
                    ]))?);
                }
                match tail {
                    [] => (),
                    [path, start, end, pin] => {
                        if book.files.get(*path).map(|x| x.0.as_str()) != Some(*pin) {
                            return Err(format!("stale source {path}").into());
                        }
                        n.anchor(path, start.parse()?..end.parse()?);
                        n.link("source", &format!("assets#{path}"));
                    }
                    _ => return Err(format!("invalid annotation {id}").into()),
                }
            }
            _ => (),
        }
    }
    book.pages.extend(pages.into_values());
    for row in rows {
        if let ["link", from, rel, to] = row.as_slice() {
            if rel.is_empty() || !rel.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
                return Err("invalid relation".into());
            }
            let node = book
                .pages
                .iter_mut()
                .flat_map(|p| &mut p.nodes)
                .find(|n| n.id == *from)
                .ok_or_else(|| format!("unknown node {from}"))?;
            node.link(rel, to);
        }
    }
    Ok(())
}

/// Publish all files below a trusted input directory into a fresh output directory.
/// The caller bounds each source and encoded part in bytes.
///
/// # Errors
/// Reject invalid declarations, unreadable or oversized files, stale anchors,
/// unbound references, coverage mismatches and publication failures. Discard
/// the output directory on error.
pub fn publish(
    recipe: &Path,
    input: &Path,
    out: &Path,
    limit: usize,
    peers: Option<&Path>,
) -> Result<Pin> {
    let text = fs::read_to_string(recipe)?;
    let rows: Vec<Vec<_>> = text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split('\t').collect())
        .collect();
    let Some(["edition", iri, revision, title, subtitle, commit, license]) =
        rows.first().map(Vec::as_slice)
    else {
        return Err("missing edition declaration".into());
    };
    let Some(["authoring", suffix, media]) = rows.get(1).map(Vec::as_slice) else {
        return Err("missing source suffix and graph media type".into());
    };
    if suffix.is_empty()
        || media.is_empty()
        || iri.contains(['?', '#'])
        || input.canonicalize()?.is_file()
    {
        return Err("invalid edition declaration".into());
    }
    let header: Row = [
        iri,
        "isotrip-format-spec-1",
        title,
        subtitle,
        commit,
        "0",
        revision,
        media,
        license,
        "",
    ]
    .map(ToString::to_string);
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty())
        && parent.canonicalize()?.starts_with(input.canonicalize()?)
    {
        return Err("output must be outside input".into());
    }
    fs::create_dir(out)?;
    fs::create_dir(out.join("objects"))?;
    let mut book = Book {
        out,
        limit,
        suffix,
        pages: Vec::new(),
        counts: BTreeMap::new(),
        files: BTreeMap::new(),
    };
    let rules: Vec<_> = rows
        .iter()
        .map(Vec::as_slice)
        .filter(|v| v[0] == "document" && (3..=5).contains(&v.len()))
        .collect();
    collect(&mut book, input, input, &rules)?;
    if !book.files.contains_key(*license) {
        return Err("missing license".into());
    }
    complete(book, header, &rows, input, peers)
}

fn complete(
    mut book: Book<'_>,
    header: Row,
    rows: &[Vec<&str>],
    input: &Path,
    peers: Option<&Path>,
) -> Result<Pin> {
    let mut expected = BTreeMap::new();
    for row in &rows[2..] {
        match row.as_slice() {
            ["document", _, _, rest @ ..] if rest.len() <= 2 => (),
            ["page" | "link" | "definition" | "mapping" | "walk", _, _, _]
            | ["node", _, _, _, _, _, ..] => (),
            ["compare", key, pin, mode] => compare::against(
                &mut book,
                peers.ok_or("missing peer directory")?,
                key,
                pin,
                mode,
                rows,
            )?,
            ["align", key, _, _, _, _, _]
                if rows.iter().any(|r| {
                    r[0] == "compare" && r.get(1) == Some(key) && r.get(3) == Some(&"alignments")
                }) => {}
            ["classify", page, section, kind] => {
                let p = book
                    .pages
                    .iter_mut()
                    .find(|p| p.key == *page)
                    .ok_or("unbound section")?;
                let node = p
                    .nodes
                    .iter_mut()
                    .find(|n| n.id == format!("{page}#{section}") && n.kind == "section")
                    .ok_or_else(|| format!("missing section {page}#{section}"))?;
                node.kind = (*kind).to_string();
            }
            ["inventory", expected] => {
                let mut inventory = String::new();
                for (name, (hash, _)) in &book.files {
                    inventory.push_str(hash);
                    inventory.push_str("  ");
                    inventory.push_str(name);
                    inventory.push('\n');
                }
                let actual = super::digest(inventory.as_bytes());
                if actual != *expected {
                    return Err(format!("source inventory differs: {actual}").into());
                }
            }
            ["profiles"] => compare::profiles(&mut book),
            ["expect", key, n] => {
                expected.insert((*key).into(), n.parse()?);
            }
            ["suite", folder, docs, schedule] => {
                corpus::suite(&mut book, input, folder, docs, schedule)?;
            }
            ["evidence", path, kind] => corpus::evidence(&mut book, input, path, kind)?,
            ["exceptions", path] => corpus::exceptions(&mut book, input, path)?,
            _ => return Err(format!("invalid directive {row:?}").into()),
        }
    }
    super::definition::generate(&mut book, rows)?;
    annotate(&mut book, rows)?;
    document::connect(&mut book);
    book.finish(header, &expected)
}
