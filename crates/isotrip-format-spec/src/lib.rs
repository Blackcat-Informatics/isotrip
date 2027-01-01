// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Compile linked specification editions into immutable, independently readable parts.
//! See the specification publication contract for the ten columns of each row.
pub mod agent;
mod compare;
mod corpus;
mod definition;
mod discovery;
mod document;
mod graph;
mod recipe;
#[cfg(test)]
mod tests;

use isotrip_format::{Pin, artifact, canonical};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::ops::Range;
use std::path::Path;
use thin_rust_hex::encode;
use thin_rust_sha2::Sha256;

pub use document::references;
pub use recipe::publish;

/// A publication error retains the offending source or reference.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
/// Resolve a required key from the bundled publication profile.
/// # Errors
/// Reject unknown profile keys.
pub fn setting(key: &str) -> Result<&'static str> {
    include_str!("publisher.profile")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find_map(|(name, value)| (name == key).then_some(value))
        .ok_or_else(|| format!("missing publisher profile setting {key}").into())
}

type Row = [String; 10];

fn digest(bytes: &[u8]) -> String {
    encode(&Sha256::digest(bytes))
}

fn store(out: &Path, bytes: &[u8]) -> Result<String> {
    let key = digest(bytes);
    let path = out.join("objects").join(&key);
    if path.try_exists()? {
        if digest(&fs::read(&path)?) != key {
            return Err(format!("damaged object {key}").into());
        }
    } else {
        fs::write(path, bytes)?;
    }
    Ok(key)
}

#[derive(Debug, Clone)]
struct Node {
    id: String,
    kind: String,
    label: String,
    body: String,
    source: String,
    span: Range<usize>,
    parent: String,
    fact: Option<String>,
    edges: BTreeSet<(String, String)>,
}

impl Node {
    fn new(id: &str, kind: &str, label: &str, body: &str) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            label: label.into(),
            body: body.into(),
            source: String::new(),
            span: 0..0,
            parent: String::new(),
            fact: None,
            edges: BTreeSet::new(),
        }
    }

    fn anchor(&mut self, source: &str, span: Range<usize>) {
        self.source = source.into();
        self.span = span;
    }

    fn link(&mut self, relation: &str, target: &str) {
        self.edges.insert((relation.into(), target.into()));
    }

    fn row(&self, role: &str) -> Row {
        let links = self
            .edges
            .iter()
            .map(|(rel, id)| format!("{rel}\t{id}"))
            .collect::<Vec<_>>()
            .join("\n");
        [
            self.id.clone(),
            self.kind.clone(),
            self.label.clone(),
            self.body.clone(),
            self.source.clone(),
            self.span.start.to_string(),
            self.span.end.to_string(),
            self.parent.clone(),
            role.into(),
            links,
        ]
    }
}

#[derive(Debug)]
struct Page {
    key: String,
    role: String,
    title: String,
    nodes: Vec<Node>,
}

impl Page {
    fn new(key: &str, role: &str, title: &str) -> Self {
        Self {
            key: key.into(),
            role: role.into(),
            title: title.into(),
            nodes: Vec::new(),
        }
    }

    fn push(&mut self, local: &str, kind: &str, label: &str, body: &str) -> &mut Node {
        let i = self.nodes.len();
        self.nodes.push(Node::new(
            &format!("{}#{local}", self.key),
            kind,
            label,
            body,
        ));
        &mut self.nodes[i]
    }
}

#[derive(Debug)]
struct Book<'a> {
    out: &'a Path,
    pages: Vec<Page>,
    files: BTreeMap<String, (String, usize)>,
    counts: BTreeMap<String, usize>,
    limit: usize,
    suffix: &'a str,
}

impl Book<'_> {
    fn asset(&mut self, path: &str, bytes: &[u8]) -> Result<()> {
        let hash = store(self.out, bytes)?;
        if let Some(prior) = self.files.insert(path.into(), (hash.clone(), bytes.len()))
            && prior != (hash, bytes.len())
        {
            return Err(format!("conflicting asset {path}").into());
        }
        Ok(())
    }

    fn all(&self) -> impl Iterator<Item = &Node> {
        self.pages.iter().flat_map(|p| &p.nodes)
    }

    fn assets(&mut self) {
        let mut page = Page::new("assets", "Assets", "Source inventory");
        for (path, (hash, size)) in &self.files {
            let item = page.push(path, "asset", path, hash);
            item.span = 0..*size;
        }
        self.pages.push(page);
    }

    fn resolve(&mut self) -> Result<()> {
        let mut ids = BTreeMap::new();
        let mut keys = BTreeSet::new();
        let mut edges = vec![];
        for (p, page) in self.pages.iter().enumerate() {
            if page.nodes.is_empty()
                || page.key.is_empty()
                || page.key.contains('#')
                || !keys.insert(page.key.clone())
            {
                return Err(format!("invalid or repeated page {}", page.key).into());
            }
            for (i, n) in page.nodes.iter().enumerate() {
                if n.kind.is_empty()
                    || n.id.ends_with('#')
                    || n.id.contains(['\t', '\n', '\r'])
                    || ids.insert(n.id.clone(), (p, i)).is_some()
                {
                    return Err(format!("invalid or repeated node {}", n.id).into());
                }
                if !n.source.is_empty() {
                    let Some((_, size)) = self.files.get(&n.source) else {
                        return Err(format!("{} missing source {}", n.id, n.source).into());
                    };
                    if n.span.start > n.span.end || n.span.end > *size {
                        return Err(format!("{} outside source {}", n.id, n.source).into());
                    }
                }
                if !n.parent.is_empty() {
                    edges.push((n.id.clone(), "parent".into(), n.parent.clone()));
                }
                for (rel, id) in &n.edges {
                    edges.push((n.id.clone(), rel.clone(), id.clone()));
                }
            }
        }
        for (from, rel, to) in edges {
            let &(p, i) = ids
                .get(&to)
                .ok_or_else(|| format!("unresolved {rel} from {from} to {to}"))?;
            self.pages[p].nodes[i].link(&format!("~{rel}"), &from);
        }
        Ok(())
    }

    fn finish(mut self, header: Row, expected: &BTreeMap<String, usize>) -> Result<Pin> {
        self.assets();

        let mut counts = BTreeMap::new();
        for node in self.all() {
            *counts.entry(node.kind.clone()).or_default() += 1;
        }
        let facets: BTreeSet<_> = counts.keys().cloned().collect();
        for (k, v) in std::mem::take(&mut self.counts) {
            if counts.insert(k.clone(), v).is_some() {
                return Err(format!("conflicting count {k}").into());
            }
        }
        for (key, n) in expected {
            if counts.get(key) != Some(n) {
                return Err(
                    format!("coverage {key} expected {n}, got {:?}", counts.get(key)).into(),
                );
            }
        }
        let mut root = vec![header];
        let mut coverage = Page::new("coverage", "Evidence", "Edition coverage");
        for (k, v) in counts {
            let kind = if facets.contains(&k) {
                "count"
            } else {
                "measure"
            };
            coverage.push(&k, kind, &k, &v.to_string());
        }
        self.pages.push(coverage);
        self.resolve()?;
        for page in &self.pages {
            let (rows, graph) = graph::compile(&root[0], page)?;
            if graph.len() > self.limit {
                return Err(format!("graph {} exceeds limit", page.key).into());
            }
            let rdf = store(self.out, &graph)?;
            let data = isotrip_format::bounded(&rows, self.limit)?;
            root.push([
                page.key.clone(),
                "page".into(),
                page.title.clone(),
                page.nodes.len().to_string(),
                store(self.out, &data)?,
                "0".into(),
                data.len().to_string(),
                rdf,
                page.role.clone(),
                String::new(),
            ]);
        }
        let (pin, bytes) = artifact(&root[0][0], &root[0][6], &root)?;
        if bytes.len() > self.limit {
            return Err("directory exceeds publication limit".into());
        }
        fs::write(self.out.join("root.pin"), canonical(&pin)?)?;
        fs::write(self.out.join("directory"), bytes)?;
        fs::write(self.out.join("root.sha256"), encode(&pin.digest))?;
        discovery::publish(&self, &root[0], &encode(&pin.digest))?;
        Ok(pin)
    }
}
