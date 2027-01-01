// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Text projections share the canonical edition's resolved links and ordering.
use super::{Book, Result, Row, agent::project, digest, fs, setting, store};
use std::{collections::BTreeMap, fmt::Write as _};

#[derive(isotrip_value::Model)]
pub(super) struct Manifest {
    pub version: String,
    pub edition: String,
    pub license: String,
    pub source: String,
    pub files: BTreeMap<String, String>,
}

pub(super) fn fact_row(row: &Row, fact: &str) -> Result<Row> {
    let mut tokens = setting(setting("facts-version")?)?.split_whitespace();
    let mut fields = Row::default();
    for field in &mut fields {
        *field = match tokens.next() {
            Some("id") => &row[0],
            Some("kind") => &row[1],
            Some("label") => &row[2],
            Some("role") => &row[8],
            Some("fact") => fact,
            Some("zero") => "0",
            Some("empty") => "",
            _ => return Err("invalid projection column".into()),
        }
        .into();
    }
    if tokens.next().is_some() {
        return Err("too many projection columns".into());
    }
    Ok(fields)
}

fn page(key: &str) -> Result<String> {
    Ok(format!("{}{}", digest(key.as_bytes()), setting("suffix")?))
}

fn describe(p: &super::Page, credit: &str, overview_name: &str) -> Result<(String, Vec<Row>)> {
    let mut text = format!(
        "# {}\n\n{credit}\n\n[Overview]({overview_name}) · {}\n",
        p.title, p.role
    );
    let mut facts = Vec::new();
    for n in &p.nodes {
        writeln!(
            text,
            "\n<a id=\"{}\"></a>\n\n## {} · {}\n\n{}\n\n{} [{}..{})\n",
            digest(n.id.as_bytes()),
            n.id,
            n.kind,
            n.label,
            n.source,
            n.span.start,
            n.span.end
        )?;
        for line in n.body.split('\n') {
            writeln!(text, "    {line}")?;
        }
        if let Some(fact) = &n.fact {
            writeln!(text, "\n    {fact}")?;
            facts.push(fact_row(&n.row(&p.role), fact)?);
        }
        text.push('\n');
        for (rel, id) in n
            .edges
            .iter()
            .map(|(r, t)| (r.as_str(), t.as_str()))
            .chain((!n.parent.is_empty()).then_some(("parent", n.parent.as_str())))
        {
            let key = id.split_once('#').ok_or("invalid link")?.0;
            writeln!(
                text,
                "- {rel} · [{id}]({}#{})",
                page(key)?,
                digest(id.as_bytes())
            )?;
        }
    }
    Ok((text, facts))
}
pub(super) fn publish(book: &Book<'_>, header: &Row, pin: &str) -> Result<()> {
    let overview_name = setting("overview")?;
    let manifest_name = setting("manifest")?;
    let dir = book.out.join("agent");
    fs::create_dir(&dir)?;
    fs::create_dir(dir.join("objects"))?;
    let version = setting("facts-version")?;
    let mut manifest = Manifest {
        version: version.into(),
        edition: pin.into(),
        license: header[8].clone(),
        source: header[4].clone(),
        files: BTreeMap::new(),
    };
    let mut root = vec![
        [
            &header[0],
            version,
            "Published facts",
            "",
            pin,
            "0",
            "1",
            "",
            &header[8],
            "",
        ]
        .map(String::from),
    ];
    let credit = format!(
        "{} · {} · revision {} · SHA-256 {pin}\n\nSource {} · License {}",
        header[2], header[0], header[6], header[4], header[8]
    );
    let mut overview = format!(
        "# {}\n\n{credit}\n\n[Manifest]({manifest_name})\n\n",
        header[2]
    );
    for p in &book.pages {
        let name = page(&p.key)?;
        writeln!(overview, "- {} · [{}]({name}) · {}", p.role, p.key, p.title)?;
        let (text, facts) = describe(p, &credit, overview_name)?;
        fs::write(dir.join(&name), &text)?;
        manifest.files.insert(name, digest(text.as_bytes()));
        if !facts.is_empty() {
            let data = isotrip_format::bounded(&facts, book.limit)?;
            root.push([
                p.key.clone(),
                "page".into(),
                facts.len().to_string(),
                String::new(),
                store(&dir, &data)?,
                "0".into(),
                data.len().to_string(),
                String::new(),
                String::new(),
                String::new(),
            ]);
        }
    }
    fs::write(dir.join(overview_name), &overview)?;
    manifest
        .files
        .insert(overview_name.into(), digest(overview.as_bytes()));
    let bytes = project(&manifest)?;
    if bytes.len() > book.limit {
        return Err("agent manifest exceeds limit".into());
    }
    root[0][3] = digest(bytes.as_bytes());
    fs::write(dir.join(manifest_name), bytes)?;
    let data = isotrip_format::bounded(&root, book.limit)?;
    fs::write(dir.join("root.sha256"), digest(&data))?;
    fs::write(dir.join("directory"), data)?;
    fs::write(
        book.out.join("llms.txt"),
        format!(
            "# {}\n\n{credit}\n\n- [Rules, examples and evidence](agent/{overview_name})\n- [Manifest](agent/{manifest_name})\n",
            header[2]
        ),
    )?;
    Ok(())
}
