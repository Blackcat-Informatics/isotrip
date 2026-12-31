// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Comparisons require explicit pairing. Silence never establishes equivalence.
use super::{BTreeMap, BTreeSet, Book, Page, Path, Result, Row, digest, fs};

fn read(file: &Path, hash: &str, limit: usize) -> Result<Vec<Row>> {
    if fs::metadata(file)?.len() > u64::try_from(limit)? {
        return Err("peer exceeds limit".into());
    }
    let data = fs::read(file)?;
    if digest(&data) != hash {
        return Err(format!("peer commitment mismatch at {}", file.display()).into());
    }
    Ok(isotrip_format::unpack(&data, limit)?)
}

fn peer(dir: &Path, pin: &str, limit: usize) -> Result<(Row, BTreeMap<String, Row>)> {
    let rows = read(&dir.join("directory"), pin, limit)?;
    let (header, pages) = rows.split_first().ok_or("empty peer")?;
    if header[1] != "isotrip-format-spec-1" {
        return Err("unknown peer version".into());
    }
    let mut index = BTreeMap::new();
    for page in pages {
        if !matches!(page[8].as_str(), "Normative" | "Profile") {
            continue;
        }
        let key = &page[4];
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid peer digest".into());
        }
        for row in read(&dir.join("objects").join(key), key, limit)? {
            if index.insert(row[0].clone(), row).is_some() {
                return Err("duplicate peer node".into());
            }
        }
    }
    Ok((header.clone(), index))
}

fn changes(book: &Book<'_>, page: &mut Page, other: &BTreeMap<String, Row>) {
    let parent = format!("{}#top", page.key);
    let mut current = BTreeSet::new();
    for node in book.all().filter(|n| n.kind == "requirement") {
        current.insert(&node.id);
        let (change, before) = match other.get(&node.id) {
            None => ("added", ""),
            Some(old) if old[3] == node.body => ("unchanged", old[3].as_str()),
            Some(old) => ("changed", old[3].as_str()),
        };
        let n = page.push(&node.id, change, &node.label, before);
        n.link("current", &node.id);
        n.parent.clone_from(&parent);
    }
    for (key, row) in other {
        if row[1] == "requirement" && !current.contains(key) {
            let n = page.push(key, "removed", &row[2], &row[3]);
            n.parent.clone_from(&parent);
        }
    }
}

pub(super) fn against(
    book: &mut Book<'_>,
    peers: &Path,
    key: &str,
    pin: &str,
    mode: &str,
    rows: &[Vec<&str>],
) -> Result<()> {
    if key.is_empty() || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return Err("invalid comparison name".into());
    }
    let (header, other) = peer(&peers.join(key), pin, book.limit)?;
    let mut page = Page::new(&format!("compare/{key}"), "Comparison", &header[2]);
    page.push("top", "edition", &header[2], pin);
    match mode {
        "requirements" => {
            if rows[0][1] != header[0] {
                return Err("different requirement namespaces".into());
            }
            changes(book, &mut page, &other);
        }
        "alignments" => {
            for row in rows {
                if let ["align", name, kind, from, to, label, reason] = row.as_slice()
                    && *name == key
                {
                    if !matches!(*kind, "similar" | "different" | "unknown") {
                        return Err("invalid alignment".into());
                    }
                    let remote = other
                        .get(*to)
                        .ok_or_else(|| format!("unbound comparison {to}"))?;
                    let n = page.push(to, kind, label, &format!("{reason}\n\n{}", remote[2]));
                    n.link("current", from);
                    n.parent = format!("compare/{key}#top");
                }
            }
            if page.nodes.len() == 1 {
                return Err("missing alignments".into());
            }
        }
        _ => return Err("unknown comparison".into()),
    }
    book.pages.push(page);
    Ok(())
}

pub(super) fn profiles(book: &mut Book<'_>) {
    let profiles: Vec<_> = book.pages.iter().filter(|p| p.role == "Profile").collect();
    let mut pairs = vec![];
    for (i, a) in profiles.iter().enumerate() {
        for b in profiles.iter().skip(i + 1) {
            let mut page = Page::new(
                &format!("profiles/{}/{}", a.key, b.key),
                "Comparison",
                &format!("{} ↔ {}", a.title, b.title),
            );
            for (p, side) in [(a, "left"), (b, "right")] {
                let checks: Vec<_> = p.nodes.iter().filter(|n| n.kind == "check").collect();
                let n = page.push(
                    side,
                    "profile",
                    &p.title,
                    &format!(
                        "{} declared checks. Applicability and meaning are local to this profile.",
                        checks.len()
                    ),
                );
                n.link("defines", &format!("{}#top", p.key));
                for check in checks {
                    n.link("check", &check.id);
                }
            }
            pairs.push(page);
        }
    }
    book.pages.extend(pairs);
}
