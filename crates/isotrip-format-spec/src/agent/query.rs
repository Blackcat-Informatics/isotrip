// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Deterministic task briefs over a selected library.
use super::{
    BTreeMap, BTreeSet, Cancellation, Edition, Library, Result, Row, digest, links, number, project,
};
use std::{collections::VecDeque, fmt::Write as _};

/// Response encoding. Each page uses the same records and source order.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// Readable brief with citations.
    #[default]
    Brief,
    /// Structured envelope with a column dictionary.
    Envelope,
    /// Envelope followed by one array per line.
    Lines,
}

/// Query one selected snapshot. Empty filters match every value.
#[derive(Debug, Clone)]
pub struct Query {
    /// list, search, implement, explain, inspect, review, evidence, compare or impact.
    pub task: String,
    /// Search text, identifiers or walkthrough key.
    pub terms: Vec<String>,
    /// Current edition selector.
    pub edition: String,
    /// Comparison edition selector.
    pub base: String,
    /// Page key.
    pub page: String,
    /// Record kind.
    pub kind: String,
    /// Collection role.
    pub role: String,
    /// Implementation subject token or declared role.
    pub actor: String,
    /// Profile key or document stem.
    pub profile: String,
    /// Review level.
    pub severity: String,
    /// Zero-based sample byte.
    pub byte: Option<usize>,
    /// Zero-based bit, low bit first.
    pub bit: Option<usize>,
    /// Maximum link distance from a named subject.
    pub depth: usize,
    /// Include all ten fields and explicit links.
    pub expand: bool,
    /// Response ceiling including metadata and newline.
    pub budget: usize,
    /// Opaque continuation returned by a previous page.
    pub cursor: String,
    /// Requested serialization.
    pub output: Output,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            task: "list".into(),
            terms: vec![],
            edition: String::new(),
            base: String::new(),
            page: String::new(),
            kind: String::new(),
            role: String::new(),
            actor: String::new(),
            profile: String::new(),
            severity: String::new(),
            bit: None,
            byte: None,
            depth: 1,
            expand: false,
            budget: 8192,
            cursor: String::new(),
            output: Output::default(),
        }
    }
}

struct Hit<'a> {
    row: &'a Row,
    relation: &'a str,
    edition: &'a Edition,
    part: &'a str,
}

#[derive(Default)]
struct Brief<'a> {
    hits: Vec<Hit<'a>>,
    gaps: BTreeSet<String>,
    next: BTreeSet<String>,
    status: &'static str,
    context: String,
}

impl<'a> Brief<'a> {
    fn push(&mut self, e: &'a Edition, r: &'a Row, rel: &'a str) {
        self.hits.push(Hit {
            row: r,
            relation: rel,
            edition: e,
            part: "edition",
        });
    }
    fn supplements(&mut self, e: &'a Edition, seen: &BTreeSet<&str>) -> bool {
        let mut observed = false;
        let mut stale = false;
        for (key, part) in &e.parts {
            if key == "review" || key.starts_with("claims-") {
                for item in &part.rows {
                    if (key == "review"
                        && !item[0].starts_with("findings#resolved:")
                        && links(item).any(|(_, id)| seen.contains(id)))
                        || (key != "review" && seen.contains(item[4].as_str()))
                    {
                        observed |= key != "review" && item[2] == "observation";
                        stale |= key == "review" && item[1] == "stale-evidence";
                        self.hits.push(Hit {
                            row: item,
                            relation: if key == "review" {
                                "editorial"
                            } else {
                                "independent claim"
                            },
                            edition: e,
                            part: key,
                        });
                    }
                }
            }
        }
        if stale {
            self.gaps
                .insert("Stale evidence. Recheck the affected observations before reuse.".into());
        }
        observed
    }
    fn related(
        &mut self,
        e: &'a Edition,
        r: &'a Row,
        q: &Query,
        stop: &Cancellation,
    ) -> Result<()> {
        let mut queue = VecDeque::from([(r, "subject", 0)]);
        let mut seen = BTreeSet::new();
        let mut observed = false;
        let mut negative = false;
        while let Some((item, rel, d)) = queue.pop_front() {
            stop.check()?;
            if !seen.insert(item[0].as_str()) {
                continue;
            }
            self.push(e, item, rel);
            observed |= matches!(item[1].as_str(), "observation" | "failed");
            negative |= matches!(rel, "negative" | "counterpart" | "counterexample");
            if d == q.depth {
                continue;
            }
            let mut edges: Vec<_> = links(item).collect();
            edges.sort_by_key(|(label, _)| match *label {
                "parent" | "governed-by" | "distinguish" | "positive" | "negative"
                | "counterexample" => 0,
                "~passage" | "~governed-by" | "observation" | "case" | "implementation"
                | "discrepancy" => 1,
                _ => 2,
            });
            for (label, id) in edges {
                let target = e.get(id).ok_or("missing edge target")?;
                if q.task == "impact"
                    && !label.starts_with('~')
                    && !matches!(
                        label,
                        "positive" | "negative" | "implementation" | "observation" | "case"
                    )
                {
                    continue;
                }
                if !q.expand && matches!(target[1].as_str(), "asset" | "document") {
                    continue;
                }
                queue.push_back((target, label, d + 1));
            }
        }
        observed |= self.supplements(e, &seen);
        if !observed {
            self.gaps.insert("No observed result in the visited records. A witness alone does not verify conformance.".into());
        }
        if !negative {
            self.gaps
                .insert("No explicit counterexample in the visited records.".into());
        }
        if !e.parts.contains_key("review") {
            self.gaps.insert("Editorial review unavailable.".into());
        }
        self.next.insert(format!(
            "{} {} --depth {}",
            if q.task == "evidence" {
                "impact"
            } else {
                "evidence"
            },
            r[0],
            q.depth.saturating_add(1)
        ));
        Ok(())
    }

    fn lookup(&mut self, e: &'a Edition, q: &Query, stop: &Cancellation) -> Result<()> {
        if q.terms.is_empty() {
            return Err("supply one or more identifiers".into());
        }
        for name in &q.terms {
            let mut found = Vec::new();
            if let Some(r) = e.get(name) {
                found.push(r);
            } else {
                for r in e.rows() {
                    if r[0].split_once('#').is_some_and(|(_, local)| local == name) {
                        found.push(r);
                    }
                }
                if found.is_empty() {
                    found.extend(e.rows().iter().filter(|r| r[2].eq_ignore_ascii_case(name)));
                }
            }
            found.retain(|r| q.matches(e, r));
            match found.as_slice() {
                [] => {
                    self.status = "missing";
                    self.gaps.insert(format!("Missing identifier {name}"));
                    self.next.insert(format!("search {name}"));
                }
                [r] => self.related(e, r, q, stop)?,
                _ => {
                    self.status = "ambiguous";
                    for r in found {
                        self.push(e, r, "candidate");
                    }
                }
            }
        }
        Ok(())
    }

    fn inspect(&mut self, lib: &Library, e: &'a Edition, q: &Query) -> Result<()> {
        let [page] = q.terms.as_slice() else {
            return Err("inspect requires one walkthrough".into());
        };
        let byte = match (q.byte, q.bit) {
            (Some(b), None) => b,
            (None, Some(b)) => b / 8,
            _ => return Err("choose one byte or bit".into()),
        };
        let mut examples = e.rows().iter().filter(|r| {
            r[1] == "example" && r[0].split_once('#').is_some_and(|(key, _)| key == page)
        });
        let Some(example) = examples.next() else {
            self.status = "missing";
            return Ok(());
        };
        if examples.next().is_some() {
            self.status = "ambiguous";
            return Ok(());
        }
        if example[4].is_empty() {
            self.status = "unsupported";
            return Ok(());
        }
        if !(number(&example[5])?..number(&example[6])?).contains(&byte) {
            self.status = "missing";
            return Ok(());
        }
        let data = lib.source(e, &example[4])?;
        let value = data[byte];
        self.context = format!("{} byte {byte} = 0x{value:02x}", example[4]);
        if let Some(bit) = q.bit {
            write!(self.context, ", bit {bit} = {}", (value >> (bit % 8)) & 1)?;
        }
        self.push(
            e,
            example,
            if e.fact(&example[0]).is_some() {
                "admission"
            } else {
                "example"
            },
        );
        self.overlaps(e, example, page, byte, q)
    }
    fn overlaps(
        &mut self,
        e: &'a Edition,
        example: &'a Row,
        page: &str,
        byte: usize,
        q: &Query,
    ) -> Result<()> {
        let mut seen = BTreeSet::from([&example[0]]);
        let mut extra = Vec::new();
        for r in e.rows().iter().filter(|r| {
            r[4] == example[4]
                && r[1] == "field"
                && r[0].split_once('#').is_some_and(|(key, _)| key == page)
        }) {
            if !(number(&r[5])?..number(&r[6])?).contains(&byte) {
                continue;
            }
            if let Some(bit) = q.bit {
                let Some((start, width)) =
                    links(r).find_map(|(l, _)| l.strip_prefix("bits-")?.split_once('-'))
                else {
                    self.status = "unsupported";
                    self.gaps.insert("Bit placement unavailable.".into());
                    continue;
                };
                let start = number(start)?;
                if bit < start || bit - start >= number(width)? {
                    continue;
                }
            }
            self.push(e, r, "overlap");
            seen.insert(&r[0]);
            for (label, id) in links(r) {
                if matches!(label, "presence" | "~presence" | "governed-by")
                    || label.starts_with("bits-")
                {
                    extra.push((label, id));
                    if let Some(field) = e.get(id) {
                        extra.extend(links(field).filter(|(rel, _)| *rel == "governed-by"));
                    }
                }
            }
        }
        extra.extend(links(example).filter(|(rel, _)| {
            matches!(
                *rel,
                "first-refusal"
                    | "counterpart"
                    | "~counterpart"
                    | "observation"
                    | "~negative"
                    | "~positive"
            )
        }));
        for (label, id) in extra {
            let r = e.get(id).ok_or("unbound field")?;
            if seen.insert(&r[0]) {
                self.push(e, r, label);
            }
        }
        if e.fact(&example[0]).is_none() {
            self.gaps
                .insert("Typed admission unavailable in this edition.".into());
        }
        self.next
            .insert(format!("evidence {} --depth 2", example[0]));
        Ok(())
    }
    fn search(&mut self, e: &'a Edition, q: &Query, stop: &Cancellation) -> Result<()> {
        if !q.page.is_empty() && !e.parts["edition"].pages.iter().any(|p| p[0] == q.page) {
            self.status = "missing";
        }
        let terms: Vec<_> = q.terms.iter().map(|s| s.to_ascii_lowercase()).collect();
        for r in e.rows() {
            stop.check()?;
            if q.task == "implement"
                && !matches!(
                    r[1].as_str(),
                    "requirement" | "obligation" | "check" | "condition" | "applicability"
                )
            {
                continue;
            }
            if q.matches(e, r)
                && terms.iter().all(|s| {
                    [0, 2, 3]
                        .iter()
                        .any(|i| r[*i].to_ascii_lowercase().contains(s))
                })
            {
                self.push(e, r, "match");
            }
        }
        if let Some(hit) = self.hits.first() {
            self.next.insert(format!("explain {}", hit.row[0]));
        }
        if q.task == "implement" {
            self.gaps.insert("Actor and profile filters select published wording. Check applicability and evidence for each rule.".into());
        }
        Ok(())
    }
    fn review(&mut self, e: &'a Edition, q: &Query) {
        if let Some(p) = e.parts.get("review") {
            if e.entry.report_only {
                self.gaps
                    .insert("Source unavailable in this report.".into());
            }
            for r in &p.rows {
                if (q.severity.is_empty() || q.severity == r[2])
                    && (q.kind.is_empty() || q.kind == r[1])
                    && (q.actor.is_empty() || q.actor.eq_ignore_ascii_case(&r[8]))
                {
                    self.hits.push(Hit {
                        row: r,
                        relation: "editorial",
                        edition: e,
                        part: "review",
                    });
                }
            }
        } else {
            self.status = "unsupported";
            self.gaps.insert("Review unavailable.".into());
        }
    }
    fn compare(&mut self, e: &'a Edition, base: &'a Edition, q: &Query) -> Result<()> {
        let current = &e.parts["edition"].header;
        let old = &base
            .parts
            .get("edition")
            .ok_or("comparison requires source")?
            .header;
        if old[0] == current[0] {
            for r in e
                .rows()
                .iter()
                .filter(|r| r[1] == "requirement" && q.matches(e, r))
            {
                match base.get(&r[0]).filter(|v| v[1] == "requirement") {
                    None => self.push(e, r, "added"),
                    Some(v) if v[3] == r[3] => self.push(e, r, "unchanged"),
                    Some(v) => {
                        self.push(e, r, "changed");
                        self.push(base, v, "before");
                    }
                }
            }
            for r in base
                .rows()
                .iter()
                .filter(|r| r[1] == "requirement" && q.matches(base, r))
            {
                if e.get(&r[0]).is_none_or(|v| v[1] != "requirement") {
                    self.push(base, r, "removed");
                }
            }
            self.gaps
                .insert("Text differences alone establish no behavioral difference.".into());
        } else {
            self.push(base, old, "base");
            self.push(e, current, "selected");
            for side in [base, e] {
                for r in side.rows().iter().filter(|r| {
                    r[8] == "Definitions"
                        && matches!(r[1].as_str(), "paragraph" | "section")
                        && q.matches(side, r)
                }) {
                    self.push(side, r, "assessment");
                }
            }
            self.gaps.insert(
                "Different namespaces. Correspondence unknown unless explicitly mapped.".into(),
            );
            for page in &e.parts["edition"].pages {
                if e.get(&format!("{}#top", page[0]))
                    .is_some_and(|r| r[1] == "edition" && r[3] == base.entry.pin)
                {
                    for r in e
                        .rows()
                        .iter()
                        .filter(|r| r[0].split_once('#').is_some_and(|(key, _)| key == page[0]))
                    {
                        self.push(e, r, "published comparison");
                    }
                }
            }
        }
        Ok(())
    }
}

impl Query {
    fn matches(&self, e: &Edition, r: &Row) -> bool {
        let page = r[0].split_once('#').map_or("", |v| v.0);
        (self.page.is_empty() || self.page == page)
            && (self.kind.is_empty() || self.kind == r[1])
            && (self.role.is_empty() || self.role == r[8])
            && (self.profile.is_empty()
                || (r[8] == "Profile"
                    && (page == self.profile
                        || std::path::Path::new(page)
                            .file_stem()
                            .is_some_and(|s| s == self.profile.as_str()))))
            && (self.actor.is_empty()
                || r[3]
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|s| s.eq_ignore_ascii_case(&self.actor))
                || links(r).any(|(_, id)| {
                    e.get(id)
                        .is_some_and(|a| a[1] == "role" && a[2].eq_ignore_ascii_case(&self.actor))
                }))
    }
}

impl Library {
    fn source(&self, e: &Edition, path: &str) -> Result<Vec<u8>> {
        let r = e.get(&format!("assets#{path}")).ok_or("missing asset")?;
        let bytes = self.object(&e.parts["edition"].dir, &r[3])?;
        if number(&r[6])? != bytes.len() {
            return Err("asset size mismatch".into());
        }
        Ok(bytes)
    }
    fn select(&self, name: &str) -> Result<&Edition> {
        let mut items = self
            .editions
            .iter()
            .filter(|e| name.is_empty() || e.entry.matches(name));
        let item = items.next().ok_or("missing edition")?;
        if items.next().is_some() {
            return Err("ambiguous edition, select --edition".into());
        }
        Ok(item)
    }
    /// Render one bounded page. Reuse this snapshot and pass back the cursor for more.
    /// # Errors
    /// Reject invalid filters, stale cursors, damaged material, cancellation and
    /// budgets too small to hold even the envelope.
    pub fn query(&self, q: &Query, stop: &Cancellation) -> Result<String> {
        stop.check()?;
        if q.task == "compare" && (q.base.is_empty() || q.edition.is_empty() || !q.terms.is_empty())
        {
            return Err("compare requires --base and --edition only".into());
        }
        if q.task != "inspect" && (q.bit.is_some() || q.byte.is_some()) {
            return Err("offset requires inspect".into());
        }
        if !q.severity.is_empty()
            && (q.task != "review" || !matches!(q.severity.as_str(), "note" | "warning" | "error"))
        {
            return Err("invalid review level".into());
        }
        let mut b = Brief::default();
        let e = if q.task == "list" {
            None
        } else {
            Some(self.select(&q.edition)?)
        };
        if let Some(e) = e {
            if e.entry.report_only && q.task != "review" {
                b.status = "unsupported";
                b.gaps.insert("Review only. Source unavailable.".into());
            } else {
                match q.task.as_str() {
                    "inspect" => b.inspect(self, e, q)?,
                    "search" | "implement" => b.search(e, q, stop)?,
                    "review" => b.review(e, q),
                    "compare" => b.compare(e, self.select(&q.base)?, q)?,
                    "explain" | "impact" | "evidence" => b.lookup(e, q, stop)?,
                    _ => return Err("unsupported query".into()),
                }
            }
        } else {
            for e in &self.editions {
                if !q.edition.is_empty() && !e.entry.matches(&q.edition) {
                    continue;
                }
                let part = if e.entry.report_only {
                    "review"
                } else {
                    "edition"
                };
                b.hits.push(Hit {
                    row: &e.parts[part].header,
                    relation: "catalog",
                    edition: e,
                    part,
                });
            }
        }
        self.render(q, &b, stop)
    }
}

#[derive(isotrip_value::Model)]
struct Meta {
    status: String,
    context: String,
    citations: BTreeMap<String, String>,
    #[model(default, skip_if=BTreeMap::is_empty)]
    supplements: BTreeMap<String, Row>,
    columns: Vec<String>,
    gaps: Vec<String>,
    next: Vec<String>,
    omitted: usize,
    cursor: String,
}

impl Meta {
    fn encode(&self, output: Output, body: &str) -> Result<String> {
        match output {
            Output::Brief => {
                let mut s = format!("# {} {}\n", self.status, self.context);
                for (k, v) in &self.citations {
                    writeln!(s, "{k} · {v}")?;
                }
                for (key, header) in &self.supplements {
                    writeln!(s, "{key} · {}", project(header)?)?;
                }
                s.push_str(body);
                for gap in &self.gaps {
                    writeln!(s, "\nGap · {gap}")?;
                }
                for next in &self.next {
                    writeln!(s, "\nNext · query {next}")?;
                }
                if self.omitted != 0 {
                    writeln!(s, "\n{} omitted · --cursor {}", self.omitted, self.cursor)?;
                }
                Ok(s)
            }
            Output::Envelope => {
                let mut s = project(self)?;
                s.pop();
                writeln!(s, ",\"rows\":[{body}]}}")?;
                Ok(s)
            }
            Output::Lines => Ok(format!("{}\n{body}", project(self)?)),
        }
    }
}
impl Hit<'_> {
    fn revision(&self) -> &String {
        if self.edition.entry.report_only {
            &self.edition.entry.report_revision
        } else {
            &self.row[6]
        }
    }

    fn write(
        &self,
        q: &Query,
        meta: &mut Meta,
        body: &mut String,
        exact: bool,
        compact: bool,
    ) -> Result<()> {
        let hit = self;
        let r = hit.row;
        let e = hit.edition;
        let p = &e.parts[hit.part];
        let title = if e.entry.title.is_empty() {
            &p.header[2]
        } else {
            &e.entry.title
        };
        let key = if hit.part == "edition" {
            e.entry.path.clone()
        } else {
            format!("{}/{}", e.entry.path, hit.part)
        };
        let fact = if hit.part == "edition"
            && !compact
            && (q.expand
                || q.task == "inspect"
                || matches!(
                    r[1].as_str(),
                    "definition" | "mapping" | "field" | "example" | "observation" | "case"
                )) {
            e.fact(&r[0])
        } else {
            None
        };
        if q.task != "list" {
            meta.citations
                .insert(e.entry.path.clone(), e.entry.pin.clone());
            if hit.part != "edition" {
                meta.citations.insert(key.clone(), p.pin.clone());
                meta.supplements.insert(key.clone(), p.header.clone());
            }
            if fact.is_some() {
                let name = format!("{}/agent", e.entry.path);
                let agent = &e.parts["agent"];
                meta.citations.insert(name.clone(), agent.pin.clone());
                meta.supplements.insert(name, agent.header.clone());
            }
        }
        if q.output == Output::Brief {
            if q.task == "list" {
                writeln!(
                    body,
                    "\n{} · {} · {} · {} · {}",
                    e.entry.path,
                    title,
                    r[0],
                    hit.revision(),
                    e.entry.pin
                )?;
            } else {
                writeln!(
                    body,
                    "\n## {} · {} · {} · {} · {}\n\n{}\n\n{} · {} [{}..{}) · {} · {}",
                    hit.relation,
                    r[0],
                    r[1],
                    r[2],
                    r[8],
                    r[3],
                    key,
                    r[4],
                    r[5],
                    r[6],
                    r[7],
                    if exact { "exact" } else { "record" }
                )?;
                if q.expand || hit.part != "edition" {
                    writeln!(body, "{}", r[9])?;
                }
                if let Some(f) = fact {
                    writeln!(body, "    {f}")?;
                }
            }
        } else {
            self.structured(q, body, exact, compact, &key, fact)?;
        }
        Ok(())
    }
    fn structured(
        &self,
        q: &Query,
        body: &mut String,
        exact: bool,
        compact: bool,
        key: &str,
        fact: Option<&str>,
    ) -> Result<()> {
        let hit = self;
        let r = hit.row;
        let e = hit.edition;
        let p = &e.parts[hit.part];
        let title = if e.entry.title.is_empty() {
            &p.header[2]
        } else {
            &e.entry.title
        };
        if q.output == Output::Envelope && !body.is_empty() {
            body.push(',');
        }
        let data = if q.task == "list" {
            vec![&e.entry.path, title, &r[0], hit.revision(), &e.entry.pin]
        } else if compact {
            vec![&r[0], &r[3], &r[7], &r[5], &r[6], &r[1], &r[8], &r[4]]
        } else {
            r.iter().collect()
        };
        let mut cells: Vec<&str> = data.into_iter().map(String::as_str).collect();
        if !q.expand
            && cells.len() == 10
            && hit.part == "edition"
            && !matches!(r[1].as_str(), "example" | "field" | "case")
        {
            cells[9] = "";
        }
        if q.task != "list" {
            if !compact {
                cells.insert(0, hit.relation);
            }
            cells.push(if exact { "yes" } else { "no" });
            if !compact {
                cells.push(key);
            }
        }
        let mut line = project(&cells)?;
        if !compact && q.task != "list" {
            line.pop();
            line.push(',');
            line.push_str(fact.unwrap_or("null"));
            line.push(']');
        }
        body.push_str(&line);
        if q.output == Output::Lines {
            body.push('\n');
        }
        Ok(())
    }
}
impl Meta {
    fn new(q: &Query, b: &Brief<'_>, compact: bool) -> Self {
        let columns = if q.task == "list" {
            "path title iri revision pin"
        } else if compact {
            "id text parent start end kind role source exact"
        } else {
            "relation id kind label text source start end parent role links exact citation fact"
        };
        Self {
            status: if !b.status.is_empty() {
                b.status
            } else if b.hits.is_empty() {
                "empty"
            } else {
                "ok"
            }
            .into(),
            context: b.context.clone(),
            citations: BTreeMap::new(),
            supplements: BTreeMap::new(),
            columns: columns.split_whitespace().map(String::from).collect(),
            gaps: b.gaps.iter().cloned().collect(),
            next: b.next.iter().cloned().collect(),
            omitted: b.hits.len(),
            cursor: String::new(),
        }
    }
}
impl Library {
    fn render(&self, q: &Query, brief: &Brief<'_>, stop: &Cancellation) -> Result<String> {
        let compact = !q.expand && matches!(q.task.as_str(), "search" | "implement");
        let mut meta = Meta::new(q, brief, compact);
        let identity = format!(
            "{}:{:?}",
            self.fingerprint,
            Query {
                cursor: String::new(),
                budget: 0,
                ..q.clone()
            }
        );
        let cursor = |at: usize| format!("{at}.{}", digest(format!("{identity}:{at}").as_bytes()));
        let start = if q.cursor.is_empty() {
            0
        } else {
            let i = number(q.cursor.split_once('.').ok_or("invalid cursor")?.0)?;
            if i == 0 || i >= brief.hits.len() || q.cursor != cursor(i) {
                return Err("invalid or stale cursor".into());
            }
            i
        };
        let mut body = String::new();
        let mut last = None;
        let mut asset = None;
        for (i, hit) in brief.hits.iter().enumerate().skip(start) {
            stop.check()?;
            let r = hit.row;
            let edition = hit.edition;
            let mut exact = false;
            if q.task != "list"
                && hit.part == "edition"
                && r[1] != "isotrip-format-spec-1"
                && !r[4].is_empty()
            {
                let id = (&edition.entry.pin, &r[4]);
                if asset.as_ref().is_none_or(|(k, _)| *k != id) {
                    asset = Some((id, self.source(edition, &r[4])?));
                }
                let range = number(&r[5])?..number(&r[6])?;
                exact = asset
                    .as_ref()
                    .is_some_and(|(_, data)| data.get(range) == Some(r[3].as_bytes()));
            }
            hit.write(q, &mut meta, &mut body, exact, compact)?;
            meta.omitted = brief.hits.len() - i - 1;
            meta.cursor = if meta.omitted > 0 {
                cursor(i + 1)
            } else {
                String::new()
            };
            let data = meta.encode(q.output, &body)?;
            if data.len() > q.budget {
                break;
            }
            last = Some(data);
        }
        if let Some(data) = last {
            return Ok(data);
        }
        if !brief.hits.is_empty() {
            meta.status = "exhausted".into();
            meta.cursor.clone_from(&q.cursor);
            meta.omitted = brief.hits.len() - start;
            meta.next.clear();
            meta.gaps
                .push("Increase --budget to include the next complete record.".into());
        }
        let reply = meta.encode(q.output, "")?;
        if reply.len() > q.budget {
            return Err("exhausted: increase --budget for metadata".into());
        }
        Ok(reply)
    }
}
