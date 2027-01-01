// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read pinned publication records and their independent projections.
use super::{BTreeMap, BTreeSet, Path, Result, Row, digest, fs, setting};
use isotrip_format::{Cancellation, unpack};
use isotrip_value::Model;
use std::io::Read;
use std::{
    cell::Cell,
    path::{Component, PathBuf},
};

mod export;
mod query;
pub use export::verify;
pub use query::{Output, Query};
pub(super) fn project(value: &(impl isotrip_value::Encode + ?Sized)) -> Result<String> {
    let mut bytes = Vec::new();
    let codec = isotrip_value::ObjectMapping::default().codec(usize::MAX, u64::MAX);
    isotrip_value::encode(&codec, value, &mut bytes)?;
    Ok(String::from_utf8(bytes)?)
}

#[derive(Model, Clone, Debug)]
struct Mount {
    path: String,
    pin: String,
}

#[derive(Model, Clone, Debug)]
#[model(ignore_unknown_fields)]
struct Entry {
    path: String,
    pin: String,
    #[model(default)]
    title: String,
    #[model(default)]
    index: Option<Mount>,
    #[model(default)]
    review: Option<Mount>,
    #[model(default)]
    search: Option<Mount>,
    #[model(default)]
    agent: Option<Mount>,
    #[model(default)]
    collections: Vec<Mount>,
    #[model(default)]
    report_only: bool,
    #[model(default, skip_if=String::is_empty)]
    report_revision: String,
}

impl Entry {
    fn matches(&self, name: &str) -> bool {
        self.path == name || self.pin == name || self.title == name
    }
}

/// Explicit selection and trust boundary for one local publication catalog.
#[derive(Debug)]
pub struct Selection {
    /// SHA-256 from the host. Absent means the local catalog itself is trusted.
    pub catalog_pin: Option<String>,
    /// Exact paths, titles or pins. Empty selects all listed editions.
    pub editions: Vec<String>,
    /// Only these independent collection digests are authorized.
    pub collections: Vec<String>,
    /// Maximum bytes in one input object.
    pub limit: usize,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            catalog_pin: None,
            editions: vec![],
            collections: vec![],
            limit: 16 << 20,
        }
    }
}

#[derive(Debug)]
struct Part {
    dir: PathBuf,
    pin: String,
    header: Row,
    pages: Vec<Row>,
    rows: Vec<Row>,
}

#[derive(Debug)]
struct Edition {
    entry: Entry,
    parts: BTreeMap<String, Part>,
    ids: BTreeMap<String, usize>,
    facts: BTreeMap<String, usize>,
}

impl Edition {
    fn rows(&self) -> &[Row] {
        self.parts.get("edition").map_or(&[], |p| p.rows.as_slice())
    }
    fn get(&self, id: &str) -> Option<&Row> {
        self.ids.get(id).map(|i| &self.rows()[*i])
    }
    fn fact(&self, id: &str) -> Option<&str> {
        self.facts
            .get(id)
            .map(|i| self.parts["agent"].rows[*i][3].as_str())
    }
}

#[derive(Debug)]
enum Scope {
    Complete,
    Headers,
    Page(String),
}

impl Scope {
    fn reads(&self, main: bool, key: &str) -> bool {
        match self {
            Self::Complete => true,
            Self::Headers => false,
            Self::Page(name) => main && (name == key || key == "assets"),
        }
    }
}

/// A read-only snapshot of the selected records. Source objects are verified on demand.
#[derive(Debug)]
pub struct Library {
    editions: Vec<Edition>,
    limit: usize,
    bytes: Cell<u64>,
    fingerprint: String,
    scope: Scope,
}

fn hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn folder(base: &Path, path: &str) -> Result<PathBuf> {
    let mut dir = base.to_owned();
    if path.is_empty() {
        return Err("empty mount".into());
    }
    for component in Path::new(path).components() {
        let Component::Normal(name) = component else {
            return Err("expected catalog-relative path".into());
        };
        dir.push(name);
        if !dir.symlink_metadata()?.is_dir() {
            return Err(format!("invalid mount {path}").into());
        }
    }
    Ok(dir)
}

fn number(s: &str) -> Result<usize> {
    let n = s.parse::<usize>()?;
    if n.to_string() != s {
        return Err("noncanonical integer".into());
    }
    Ok(n)
}

fn links(r: &Row) -> impl Iterator<Item = (&str, &str)> {
    r[9].lines()
        .filter_map(|l| l.split_once('\t'))
        .chain((!r[7].is_empty()).then_some(("parent", r[7].as_str())))
}

impl Library {
    /// Open the selected editions and their published indexes and reports.
    /// # Errors
    /// Reject missing or ambiguous mounts, invalid commitments, malformed rows,
    /// stale supplements, size overruns and cancellation.
    pub fn open(catalog: &Path, select: &Selection, stop: &Cancellation) -> Result<Self> {
        Self::load(catalog, select, Scope::Complete, stop)
    }

    /// Run one request and return its response and bytes read. Page-specific
    /// search reads just the selected page and source inventory.
    /// # Errors
    /// Propagate catalog, selected object, cancellation and request errors.
    pub fn request(
        catalog: &Path,
        select: &Selection,
        q: &Query,
        stop: &Cancellation,
    ) -> Result<(String, u64)> {
        let scope = if q.task == "list" {
            Scope::Headers
        } else if !q.expand
            && q.task == "search"
            && !q.page.is_empty()
            && q.actor.is_empty()
            && select.collections.is_empty()
        {
            Scope::Page(q.page.clone())
        } else {
            Scope::Complete
        };
        let lib = Self::load(catalog, select, scope, stop)?;
        Ok((lib.query(q, stop)?, lib.bytes_read()))
    }

    fn load(catalog: &Path, select: &Selection, scope: Scope, stop: &Cancellation) -> Result<Self> {
        stop.check()?;
        let mut lib = Self {
            scope,
            editions: vec![],
            limit: select.limit,
            bytes: Cell::new(0),
            fingerprint: String::new(),
        };
        let raw = lib.read(catalog, select.catalog_pin.as_deref())?;
        let mut entries: Vec<Entry> = isotrip_tree::installed().decode(&raw, stop)?;
        let base = catalog.parent().ok_or("missing catalog parent")?;
        for name in &select.editions {
            if name.is_empty() || entries.iter().filter(|e| e.matches(name)).count() != 1 {
                return Err(format!("missing or ambiguous edition {name}").into());
            }
        }
        entries
            .retain(|e| select.editions.is_empty() || select.editions.iter().any(|s| e.matches(s)));
        for pin in &select.collections {
            if !entries
                .iter()
                .any(|e| e.collections.iter().any(|m| m.pin == *pin))
            {
                return Err(format!("unavailable collection {pin}").into());
            }
        }
        let mut paths = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for entry in &mut entries {
            entry
                .collections
                .retain(|m| select.collections.contains(&m.pin));
            if !paths.insert(entry.path.clone())
                || !hash(&entry.pin)
                || !seen.insert(entry.pin.clone())
            {
                return Err("invalid or duplicate edition pin".into());
            }
            lib.editions.push(lib.mount(base, entry.clone(), stop)?);
        }
        lib.fingerprint = digest(project(&entries)?.as_bytes());
        Ok(lib)
    }

    /// Total input bytes fetched by this instance, including on-demand assets.
    pub fn bytes_read(&self) -> u64 {
        self.bytes.get()
    }

    fn read(&self, path: &Path, pin: Option<&str>) -> Result<Vec<u8>> {
        let data = read(path, self.limit)?;
        self.bytes
            .set(self.bytes.get().saturating_add(u64::try_from(data.len())?));
        if pin.is_some_and(|p| digest(&data) != p) {
            return Err(format!("damaged part {}", path.display()).into());
        }
        Ok(data)
    }
    fn object(&self, dir: &Path, pin: &str) -> Result<Vec<u8>> {
        if !hash(pin) {
            return Err("invalid object digest".into());
        }
        self.read(&folder(dir, "objects")?.join(pin), Some(pin))
    }

    fn part(
        &self,
        dir: PathBuf,
        pin: &str,
        version: &str,
        edition: &str,
        stop: &Cancellation,
    ) -> Result<Part> {
        stop.check()?;
        let bytes = self.read(&dir.join("directory"), Some(pin))?;
        let mut root = unpack::<Vec<Row>>(&bytes, self.limit)?.into_iter();
        let header = root.next().ok_or("empty directory")?;
        let main = version == "format-spec";
        let expected = if version == "agent" {
            setting("facts-version")?.to_owned()
        } else {
            format!("isotrip-{version}-1")
        };
        if (version == "agent" && !hash(&header[3]))
            || header[1] != expected
            || number(&header[6])? == 0
            || (!main && header[4] != edition)
        {
            return Err(format!("unsupported or stale {version} directory").into());
        }
        let mut rows = Vec::new();
        let mut ids = BTreeSet::new();
        let mut keys = BTreeSet::new();
        let pages: Vec<_> = root.collect();
        for page in &pages {
            stop.check()?;
            if page[1] != "page"
                || page[0].is_empty()
                || page[0].contains('#')
                || !keys.insert(&page[0])
                || !hash(&page[4])
                || (main && !hash(&page[7]))
                || (version == "claims" && !hash(&page[3]))
            {
                return Err("invalid page descriptor".into());
            }
            if !self.scope.reads(main, &page[0]) {
                continue;
            }
            let data = self.object(&dir, &page[4])?;
            if data.len() != number(&page[6])? {
                return Err("page length mismatch".into());
            }
            let batch: Vec<Row> = unpack(&data, self.limit)?;
            if batch.len() != number(&page[if main { 3 } else { 2 }])? {
                return Err("page count mismatch".into());
            }
            for r in batch {
                if r[0]
                    .split_once('#')
                    .is_none_or(|(key, id)| key != page[0] || id.is_empty())
                    || !ids.insert(r[0].clone())
                    || number(&r[5])? > number(&r[6])?
                    || r[9].lines().any(|l| !l.contains('\t'))
                {
                    return Err(format!("invalid or duplicate record {}", r[0]).into());
                }
                rows.push(r);
            }
        }
        Ok(Part {
            dir,
            pin: pin.into(),
            header,
            pages,
            rows,
        })
    }

    fn mount(&self, base: &Path, entry: Entry, stop: &Cancellation) -> Result<Edition> {
        let mut parts = BTreeMap::new();
        if !entry.report_only {
            let main = self.part(
                folder(base, &entry.path)?,
                &entry.pin,
                "format-spec",
                &entry.pin,
                stop,
            )?;
            parts.insert("edition".into(), main);
        } else if entry.review.is_none() {
            return Err("missing review".into());
        }
        for (name, kind, mount) in [
            ("agent", "agent", &entry.agent),
            ("review", "review", &entry.review),
            ("index", "identifiers", &entry.index),
            ("search", "search", &entry.search),
        ] {
            if let Some(m) = mount {
                parts.insert(
                    name.into(),
                    self.part(folder(base, &m.path)?, &m.pin, kind, &entry.pin, stop)?,
                );
            }
        }
        for m in &entry.collections {
            let p = self.part(folder(base, &m.path)?, &m.pin, "claims", &entry.pin, stop)?;
            if parts.insert(format!("claims-{}", m.pin), p).is_some() {
                return Err("duplicate collection".into());
            }
        }
        let index = |key: &str| {
            parts
                .get(key)
                .into_iter()
                .flat_map(|p| p.rows.iter().enumerate())
                .map(|(i, r)| (r[0].clone(), i))
                .collect()
        };
        let e = Edition {
            ids: index("edition"),
            facts: index("agent"),
            parts,
            entry,
        };
        e.validate(stop, &self.scope)?;
        Ok(e)
    }
}

impl Edition {
    fn validate(&self, stop: &Cancellation, scope: &Scope) -> Result<()> {
        for r in self.rows() {
            stop.check()?;
            if links(r).any(|(_, t)| {
                !self.ids.contains_key(t)
                    && t.split_once('#').is_none_or(|(key, _)| {
                        scope.reads(true, key)
                            || !self.parts["edition"].pages.iter().any(|p| p[0] == key)
                    })
            }) || (r[1] == "asset" && (!hash(&r[3]) || r[0] != format!("assets#{}", r[2])))
                || (!r[4].is_empty()
                    && self
                        .get(&format!("assets#{}", r[4]))
                        .is_none_or(|a| a[1] != "asset" || number(&a[6]).ok() < number(&r[6]).ok()))
            {
                return Err(format!("unbound record {}", r[0]).into());
            }
        }
        if !matches!(scope, Scope::Complete) {
            return Ok(());
        }
        self.validate_parts()
    }
    fn validate_parts(&self) -> Result<()> {
        for part in self.parts.values() {
            match part.header[1].as_str() {
                version if version == setting("facts-version")? => {
                    for r in &part.rows {
                        let original = self.get(&r[0]).ok_or("missing fact target")?;
                        if super::discovery::fact_row(original, &r[3])? != *r {
                            return Err("stale fact".into());
                        }
                        super::corpus::reader(&r[3])?.finish()?;
                    }
                }
                "isotrip-claims-1" => {
                    if part.rows.iter().any(|r| {
                        !self.ids.contains_key(&r[4])
                            || !r[0].starts_with("claims#")
                            || !matches!(
                                r[2].as_str(),
                                "interpretation"
                                    | "dispute"
                                    | "normative"
                                    | "suggestion"
                                    | "hypothesis"
                                    | "translation"
                                    | "observation"
                            )
                    }) {
                        return Err("unbound claim".into());
                    }
                }
                "isotrip-review-1" => {
                    if (!part.header[3].is_empty() && !hash(&part.header[3]))
                        || part.rows.iter().any(|r| {
                            !matches!(r[2].as_str(), "warning" | "error" | "note")
                                || !valid_finding(r, &part.header[3])
                        })
                    {
                        return Err("invalid review".into());
                    }
                }
                "isotrip-identifiers-1" => {
                    if part.rows.len() != self.ids.len()
                        || part.rows.iter().any(|r| {
                            r[1] != "identifier"
                                || r[0]
                                    != format!(
                                        "id-{}#{}",
                                        r[2].bytes().fold(0u8, u8::wrapping_add),
                                        r[3]
                                    )
                                || self.get(&r[3]).is_none_or(|n| {
                                    n[0].split_once('#').is_none_or(|(_, local)| local != r[2])
                                        || n[1] != r[8]
                                })
                        })
                    {
                        return Err("stale identifier index".into());
                    }
                }
                "isotrip-search-1" => {
                    let main = self.parts.get("edition").ok_or("missing indexed edition")?;
                    let keys: BTreeSet<_> = part.rows.iter().map(|r| &r[2]).collect();
                    if part.rows.iter().any(|r| {
                        r[0] != format!("filters#{}", r[2])
                            || r[1] != "trigrams"
                            || r[3].is_empty()
                            || r[3].len() % 2 != 0
                            || !r[3]
                                .bytes()
                                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
                    }) || keys.len() != main.pages.len()
                        || main.pages.iter().any(|p| !keys.contains(&p[0]))
                    {
                        return Err("stale search index".into());
                    }
                }
                _ => (),
            }
        }
        Ok(())
    }
}

fn valid_finding(r: &Row, base: &str) -> bool {
    let mut fields = r[0].split(':');
    let state = fields.next();
    let valid = if base.is_empty() {
        state == Some("findings#current")
    } else {
        matches!(
            state,
            Some("findings#persistent" | "findings#new" | "findings#resolved")
        )
    };
    valid
        && !r[3].is_empty()
        && r[7].is_empty()
        && (0..2).all(|_| fields.next().is_some_and(|s| number(s).is_ok()))
        && fields.next().is_none()
}

/// Read one regular file within the caller's byte ceiling.
/// # Errors
/// Reject symlinks, oversized files and I/O failures.
pub fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let meta = path
        .symlink_metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() || meta.len() > u64::try_from(limit)? {
        return Err(format!("file required within byte limit: {}", path.display()).into());
    }
    let mut data = Vec::with_capacity(usize::try_from(meta.len())?);
    fs::File::open(path)?
        .take(u64::try_from(limit)?.saturating_add(1))
        .read_to_end(&mut data)?;
    if data.len() > limit {
        return Err("file grew beyond byte limit".into());
    }
    Ok(data)
}
