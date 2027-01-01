// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Lossless offline snapshots. The manifest commits to each partition and to
//! the full mapping from logical paths to shared objects.
use super::{
    Cancellation, Library, Model, Part, Path, Result, digest, folder, fs, hash, project, read,
};
use crate::setting;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use thin_rust_sha2::Sha256;

fn columns(version: &str) -> Result<super::Row> {
    setting(version)?
        .split_whitespace()
        .map(String::from)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|fields: Vec<String>| format!("invalid inventory columns {fields:?}").into())
}

#[derive(Model)]
struct File {
    path: String,
    sha256: String,
    bytes: usize,
}

#[derive(Model)]
struct Partition {
    file: File,
    count: usize,
    scope: String,
}

#[derive(Model)]
struct Inventory {
    version: String,
    editions: usize,
    schema: super::Row,
    objects: Partition,
    records: Vec<Partition>,
}

struct Stream {
    writer: BufWriter<fs::File>,
    digest: Sha256,
    file: File,
    count: usize,
}

impl Stream {
    fn create(out: &Path, name: String) -> Result<Self> {
        let writer = BufWriter::new(fs::File::create_new(out.join(&name))?);
        Ok(Self {
            writer,
            digest: Sha256::new(),
            file: File {
                path: name,
                sha256: String::new(),
                bytes: 0,
            },
            count: 0,
        })
    }
    fn push(&mut self, row: &impl isotrip_value::Encode) -> Result<()> {
        let mut line = project(row)?;
        line.push('\n');
        self.writer.write_all(line.as_bytes())?;
        self.digest.update(line.as_bytes());
        self.file.bytes += line.len();
        self.count += 1;
        Ok(())
    }
    fn finish(mut self, scope: &str) -> Result<Partition> {
        self.writer.flush()?;
        self.file.sha256 = thin_rust_hex::encode(&self.digest.finalize());
        Ok(Partition {
            file: self.file,
            count: self.count,
            scope: scope.into(),
        })
    }
}

struct Snapshot<'a> {
    out: &'a Path,
    library: &'a Library,
    stop: &'a Cancellation,
    files: Stream,
    partitions: Vec<Partition>,
}

impl Snapshot<'_> {
    fn blob(&mut self, path: String, data: &[u8]) -> Result<()> {
        let pin = digest(data);
        let blob = self.out.join("objects").join(&pin);
        if !blob.try_exists()? {
            fs::write(blob, data)?;
        }
        self.files.push(&File {
            path,
            sha256: pin,
            bytes: data.len(),
        })
    }

    fn part(&mut self, scope: &str, p: &Part) -> Result<()> {
        let mut stream = Stream::create(
            self.out,
            format!("records-{}{}", self.partitions.len(), setting("partition")?),
        )?;
        let mut keys = std::collections::BTreeSet::new();
        let edition = p.header[1] == "isotrip-format-spec-1";
        let raw = self.library.read(&p.dir.join("directory"), Some(&p.pin))?;
        self.blob(format!("{scope}/directory"), &raw)?;
        self.blob(format!("{scope}/root.sha256"), p.pin.as_bytes())?;
        if edition {
            let expected = isotrip_format::Pin {
                id: p.header[0].clone(),
                revision: p.header[6].clone(),
                digest: Sha256::digest(&raw),
            };
            let file = self.library.read(&p.dir.join("root.pin"), None)?;
            if isotrip_format::canonical(&expected)? != file {
                return Err("invalid canonical pin".into());
            }
            self.blob(format!("{scope}/root.pin"), &file)?;
        }
        if p.header[1] == setting("facts-version")? {
            let bytes = self
                .library
                .read(&p.dir.join(setting("manifest")?), Some(&p.header[3]))?;
            let m: crate::discovery::Manifest =
                isotrip_tree::installed().decode(&bytes, self.stop)?;
            if m.version != p.header[1] || m.edition != p.header[4] {
                return Err("stale manifest".into());
            }
            self.blob(format!("{scope}/{}", setting("manifest")?), &bytes)?;
            for (name, pin) in m.files {
                self.stop.check()?;
                if name != setting("overview")?
                    && !name.strip_suffix(setting("suffix")?).is_some_and(hash)
                {
                    return Err("bad page address".into());
                }
                let data = self.library.read(&p.dir.join(&name), Some(&pin))?;
                self.blob(format!("{scope}/{name}"), &data)?;
            }
        }
        for page in &p.pages {
            keys.insert(&page[4]);
            let graph = &page[if edition { 7 } else { 3 }];
            if !graph.is_empty() {
                keys.insert(graph);
            }
        }
        for row in &p.rows {
            self.stop.check()?;
            if edition && row[1] == "asset" {
                keys.insert(&row[3]);
            }
            stream.push(row)?;
        }
        for key in keys {
            self.stop.check()?;
            let data = self.library.object(&p.dir, key)?;
            self.blob(format!("{scope}/objects/{key}"), &data)?;
        }
        self.partitions.push(stream.finish(scope)?);
        Ok(())
    }

    fn finish(mut self) -> Result<String> {
        let mut entries = Vec::new();
        for e in &self.library.editions {
            let mut entry = e.entry.clone();
            for (key, part) in &e.parts {
                let scope = format!("{}/{key}", entry.pin);
                self.part(&scope, part)?;
                match key.as_str() {
                    "edition" => entry.path = scope,
                    "agent" | "review" | "index" | "search" => {
                        let m = match key.as_str() {
                            "agent" => &mut entry.agent,
                            "review" => &mut entry.review,
                            "index" => &mut entry.index,
                            _ => &mut entry.search,
                        };
                        m.as_mut().ok_or("missing mount")?.path = scope;
                    }
                    _ => {
                        entry
                            .collections
                            .iter_mut()
                            .find(|m| m.pin == part.pin)
                            .ok_or("missing collection")?
                            .path = scope;
                    }
                }
            }
            entries.push(entry);
        }
        self.blob(setting("catalog")?.into(), project(&entries)?.as_bytes())?;
        let version = setting("inventory-version")?;
        let inventory = Inventory {
            version: version.into(),
            editions: entries.len(),
            schema: columns(version)?,
            objects: self.files.finish("files")?,
            records: self.partitions,
        };
        let manifest = project(&inventory)?;
        let pin = digest(manifest.as_bytes());
        fs::write(self.out.join(setting("manifest")?), manifest)?;
        fs::write(self.out.join("manifest.sha256"), &pin)?;
        Ok(pin)
    }
}

impl Library {
    /// Write a fresh offline snapshot and return its manifest digest.
    /// # Errors
    /// Reject existing outputs, missing or damaged objects, I/O errors and cancellation.
    pub fn export(&self, out: &Path, stop: &Cancellation) -> Result<String> {
        if out.try_exists()? {
            return Err("output must be fresh".into());
        }
        let mut attempt = 0_u64;
        let temp = loop {
            stop.check()?;
            let path = out.with_file_name(format!(".knowledge-{}-{attempt}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => break path,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    attempt = attempt.checked_add(1).ok_or("temporary names exhausted")?;
                }
                Err(e) => return Err(e.into()),
            }
        };
        let result = (|| {
            stop.check()?;
            fs::create_dir(temp.join("objects"))?;
            let snapshot = Snapshot {
                library: self,
                out: &temp,
                stop,
                files: Stream::create(&temp, format!("files{}", setting("partition")?))?,
                partitions: vec![],
            };
            let pin = snapshot.finish()?;
            fs::rename(&temp, out)?;
            Ok(pin)
        })();
        if result.is_err() {
            fs::remove_dir_all(temp)?;
        }
        result
    }
}

fn check(
    dir: &Path,
    p: &Partition,
    limit: usize,
    stop: &Cancellation,
    objects: bool,
) -> Result<()> {
    let name = &p.file.path;
    if !name.ends_with(setting("partition")?) || name.contains(['/', '\\']) {
        return Err("invalid partition path".into());
    }
    let path = dir.join(name);
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() != u64::try_from(p.file.bytes)? {
        return Err(format!("invalid size {name}").into());
    }
    let mut input = BufReader::new(fs::File::open(path)?);
    let mut hash_state = Sha256::new();
    let mut paths = std::collections::BTreeSet::new();
    let mut count = 0;
    let mut buf = Vec::new();
    let blobs = folder(dir, "objects")?;
    loop {
        stop.check()?;
        buf.clear();
        if input
            .by_ref()
            .take(u64::try_from(limit)?.saturating_add(1))
            .read_until(b'\n', &mut buf)?
            == 0
        {
            break;
        }
        if buf.len() > limit || buf.last() != Some(&b'\n') {
            return Err("invalid or oversized partition line".into());
        }
        hash_state.update(&buf);
        if objects {
            let f: File = isotrip_tree::installed().decode(&buf, stop)?;
            if f.path.contains(['\\', ':', '\0'])
                || f.path.split('/').any(|s| matches!(s, "" | "." | ".."))
                || !paths.insert(f.path.clone())
            {
                return Err(format!("invalid or repeated object path {}", f.path).into());
            }
            if !hash(&f.sha256) {
                return Err("invalid object digest".into());
            }
            let bytes = read(&blobs.join(&f.sha256), limit)?;
            if bytes.len() != f.bytes || digest(&bytes) != f.sha256 {
                return Err(format!("damaged object {}", f.path).into());
            }
        } else {
            let row: super::Row = isotrip_tree::installed().decode(&buf, stop)?;
            if row[0].is_empty() {
                return Err("missing record identity".into());
            }
        }
        count += 1;
    }
    if count != p.count || thin_rust_hex::encode(&hash_state.finalize()) != p.file.sha256 {
        return Err(format!("damaged partition {name}").into());
    }
    Ok(())
}

/// Check a snapshot against an independent manifest digest and per-object and line limit.
/// # Errors
/// Reject unavailable, damaged, oversized or unsupported snapshots and cancellation.
pub fn verify(dir: &Path, pin: &str, limit: usize, stop: &Cancellation) -> Result<()> {
    stop.check()?;
    let raw = read(&dir.join(setting("manifest")?), limit)?;
    if digest(&raw) != pin {
        return Err("wrong manifest pin".into());
    }
    let m: Inventory = isotrip_tree::installed().decode(&raw, stop)?;
    if m.version != setting("inventory-version")? || m.schema != columns(&m.version)? {
        return Err("unsupported export".into());
    }
    check(dir, &m.objects, limit, stop, true)?;
    for p in &m.records {
        check(dir, p, limit, stop, false)?;
    }
    Ok(())
}
