// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{Result, companion, publish, site};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

const USAGE: &str = "isotrip-format-spec preview [FILE] | init DIRECTORY | build | check | refs EDITION | index EDITION | annotate EDITION NOTES | discover LIST PROVIDER
Options: --out DIRECTORY --project FILE --base EDITION --limit BYTES --standards --strict --reader WASM";
pub(super) fn setting(key: &str) -> Result<&'static str> {
    include_str!("publisher.profile")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find_map(|(name, value)| (name == key).then_some(value))
        .ok_or_else(|| format!("missing publisher profile setting {key}").into())
}

pub(super) struct Options {
    pub out: PathBuf,
    pub project: PathBuf,
    pub base: Option<PathBuf>,
    pub reader: PathBuf,
    pub limit: usize,
    pub standards: bool,
    pub strict: bool,
    pub files: Vec<PathBuf>,
}

fn options(args: &[OsString]) -> Result<Options> {
    let exe = std::env::current_exe()?;
    let mut opt = Options {
        out: "public".into(),
        project: setting("project")?.into(),
        reader: exe.with_file_name("blood").join("dist/reader.wasm"),
        base: None,
        limit: 16 << 20,
        standards: false,
        strict: false,
        files: vec![],
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or("missing option value");
        match arg.to_str().ok_or("expected UTF-8 arguments")? {
            "--out" => opt.out = value()?.into(),
            "--base" => opt.base = Some(value()?.into()),
            "--project" => opt.project = value()?.into(),
            "--reader" => opt.reader = value()?.into(),
            "--standards" => opt.standards = true,
            "--strict" => opt.strict = true,
            "--limit" => opt.limit = value()?.to_str().ok_or("expected decimal limit")?.parse()?,
            flag if flag.starts_with('-') => return Err(USAGE.into()),
            _ => opt.files.push(arg.into()),
        }
    }
    Ok(opt)
}

fn path_text(path: &Path) -> Result<&str> {
    let s = path.to_str().ok_or("expected UTF-8 path")?;
    if s.is_empty()
        || s.contains(['#', '\\', '\t', '\r', '\n'])
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        || s.split('/').any(|x| x.is_empty() || x == ".")
    {
        return Err(format!("unsafe source path {s}").into());
    }
    Ok(s)
}

fn inventory(root: &Path, dir: &Path, paths: &mut Vec<String>) -> Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        if item.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let path = item.path();
        let kind = item.file_type()?;
        if kind.is_dir() {
            inventory(root, &path, paths)?;
        } else if kind.is_file() && path.to_string_lossy().ends_with(setting("suffix")?) {
            paths.push(path_text(path.strip_prefix(root)?)?.to_string());
        }
    }
    Ok(())
}

fn init(dir: &Path) -> Result<()> {
    if !dir.symlink_metadata()?.is_dir() {
        return Err("select a regular directory".into());
    }
    let mut paths = vec![];
    inventory(dir, dir, &mut paths)?;
    paths.sort();
    if paths.is_empty() {
        return Err(format!(
            "no {} sources in the selected directory",
            setting("suffix")?
        )
        .into());
    }
    let mut file = fs::File::create_new(dir.join(setting("project")?))?;
    writeln!(
        file,
        "# Supply a permanent IRI, revision, title, summary, source revision and license path."
    )?;
    writeln!(
        file,
        "edition\t\t1\t\t\t\tLICENSE\nauthoring\t{}\t{}\ndocument\t\tNormative\t*",
        setting("suffix")?,
        setting("dataset")?
    )?;
    file.write_all(include_bytes!("project.template"))?;
    for path in paths {
        writeln!(file, "source\t{path}")?;
    }
    Ok(())
}

fn select(root: &Path, name: &str, input: &Path, limit: usize, pin: Option<&str>) -> Result<()> {
    let relative = Path::new(name);
    path_text(relative)?;
    let mut src = root.to_owned();
    for part in relative {
        src.push(part);
        if src
            .symlink_metadata()
            .map_err(|e| format!("{name}: {e}"))?
            .is_symlink()
        {
            return Err(format!("symlink in selected path {name}").into());
        }
    }
    let data = companion::read(&src, limit)?;
    if pin.is_some_and(|value| companion::hash(&data) != value) {
        return Err(format!("reviewed source changed: {name}").into());
    }
    let dest = input.join(relative);
    fs::create_dir_all(dest.parent().ok_or("invalid source")?)?;
    fs::File::create_new(dest)?.write_all(&data)?;
    Ok(())
}

// Only this explicit command contacts an origin. Projects cannot request network access.
fn discover(list: &Path, provider: &Path, out: &Path, limit: usize) -> Result<()> {
    let records = String::from_utf8(companion::read(list, limit)?)?;
    let name = path_text(provider)?;
    let mut candidates = fs::File::create_new(out.join(setting("candidates")?))?;
    let mut found = false;
    for line in records
        .lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let fields: Vec<_> = line.split('\t').collect();
        let [source, access, url, rights] = fields.as_slice() else {
            return Err("expected provider, access, URL and rights".into());
        };
        if *source != name {
            continue;
        }
        found = true;
        if rights.trim().is_empty()
            || !url.starts_with("https://")
            || url.contains('@')
            || url.chars().any(char::is_whitespace)
        {
            return Err("supply public HTTPS URL and rights".into());
        }
        if *access == "metadata" {
            writeln!(candidates, "metadata\t{name}\t{url}\t{rights}")?;
            continue;
        }
        if *access != "fetch" || limit == 0 {
            return Err("expected metadata or fetch and positive byte limit".into());
        }
        let part = out.join("download");
        let response = std::process::Command::new("curl")
            .args([
                "-q",
                "--silent",
                "--show-error",
                "--fail",
                "--globoff",
                "--proto",
                "=https",
                "--max-time",
                "60",
                "--max-filesize",
                &limit.to_string(),
                "--write-out",
                "%{http_code}",
                "--output",
            ])
            .arg(&part)
            .arg("--url")
            .arg(url)
            .output()?;
        if !response.status.success() || response.stdout != b"200" {
            return Err(format!(
                "cannot retrieve {url}, HTTP {}: {}",
                String::from_utf8_lossy(&response.stdout),
                String::from_utf8_lossy(&response.stderr)
            )
            .into());
        }
        let bytes = companion::read(&part, limit)?;
        let pin = companion::hash(&bytes);
        fs::rename(part, out.join(&pin))?;
        writeln!(candidates, "pinned\t{pin}\t{pin}\t{name}\t{url}\t{rights}")?;
    }
    if !found {
        return Err("provider absent from list".into());
    }
    Ok(())
}

fn generated(input: &Path, stem: &str) -> Result<(String, fs::File)> {
    let mut name = stem.to_owned();
    let mut suffix = 0u64;
    loop {
        let path = input.join(&name);
        if !path.try_exists()? {
            return Ok((name, fs::File::create_new(path)?));
        }
        suffix += 1;
        name = format!("{stem}-{suffix}");
    }
}

fn project(opt: &Options, input: &Path) -> Result<String> {
    let raw = String::from_utf8(companion::read(&opt.project, opt.limit)?)?;
    let root = opt.project.parent().ok_or("invalid project path")?;
    let mut recipe = String::new();
    let mut sources = BTreeSet::new();
    let mut license = None;
    let mut pins = std::collections::BTreeMap::new();
    let mut provenance = String::new();
    for line in raw.lines().filter(|s| !s.starts_with('#') && !s.is_empty()) {
        let fields: Vec<_> = line.split('\t').collect();
        match fields.as_slice() {
            ["edition", iri, _, title, _, rev, path]
                if license.is_none()
                    && !iri.is_empty()
                    && !title.trim().is_empty()
                    && !rev.trim().is_empty() =>
            {
                license = Some(*path);
            }
            ["pinned", path, pin, provider, url, rights]
                if [provider, url, rights].iter().all(|x| !x.trim().is_empty())
                    && sources.insert(*path) =>
            {
                pins.insert(*path, *pin);
                provenance.push_str(line);
                provenance.push('\n');
                continue;
            }
            ["metadata", provider, url, rights]
                if [provider, url, rights].iter().all(|x| !x.trim().is_empty()) =>
            {
                provenance.push_str(line);
                provenance.push('\n');
                continue;
            }
            ["source", path] if sources.insert(*path) => continue,
            ["authoring", _, _]
            | [
                "document" | "node" | "page" | "link" | "classify" | "expect" | "profiles"
                | "inventory" | "definition" | "mapping" | "walk",
                ..,
            ] => (),
            _ => {
                return Err(format!(
                    "missing metadata, duplicate source or unsupported project directive: {line}"
                )
                .into());
            }
        }
        recipe.push_str(line);
        recipe.push('\n');
    }
    if sources.is_empty() {
        return Err("select at least one source".into());
    }
    let license = license.ok_or("supply edition metadata and license")?;
    sources.insert(license);
    for path in sources {
        select(root, path, input, opt.limit, pins.get(path).copied())?;
    }
    if !provenance.is_empty() {
        generated(input, "PROVENANCE")?
            .1
            .write_all(provenance.as_bytes())?;
    }
    if fs::metadata(input.join(license))?.len() == 0 {
        return Err("license file is empty".into());
    }
    Ok(recipe)
}

fn preview(path: &Path, input: &Path, limit: usize) -> Result<String> {
    let bytes = companion::read(path, limit)?;
    let name = path_text(Path::new(path.file_name().ok_or("expected source file")?))?;
    fs::write(input.join(name), &bytes)?;
    let (notice, mut file) = generated(input, "NOTICE")?;
    file.write_all(b"Local preview only. No redistribution rights are implied.")?;
    Ok(format!(
        "edition\turn:preview:{}\t1\t{name}\tPrivate preview\tlocal\t{notice}\nauthoring\t{name}\t{}\ndocument\t\tNormative\t*\n",
        companion::hash(&bytes),
        setting("dataset")?
    ))
}

fn assemble(cmd: &str, opt: &Options, work: &Path, site: &Path) -> Result<()> {
    match (cmd, opt.files.as_slice()) {
        ("discover", [list, name]) => return discover(list, name, site, opt.limit),
        ("refs", [dir]) => {
            let mut out = fs::File::create_new(site.join(setting("references")?))?;
            companion::visit(dir, opt.limit, |r| {
                writeln!(
                    out,
                    "{}\t{}\t{}",
                    r[0],
                    r[1],
                    r[2].replace(['\t', '\r', '\n'], " ")
                )?;
                Ok(())
            })?;
            return Ok(());
        }
        ("index", [edition]) => return companion::compile(edition, None, site, opt.limit),
        ("annotate", [edition, notes]) => {
            return companion::compile(edition, Some(notes), site, opt.limit);
        }
        ("build" | "check" | "preview", []) | ("preview", [_]) => (),
        _ => return Err(USAGE.into()),
    }
    let input = work.join("input");
    fs::create_dir(&input)?;
    let recipe = if cmd == "preview" && !opt.files.is_empty() {
        preview(&opt.files[0], &input, opt.limit)?
    } else {
        project(opt, &input)?
    };
    let file = work.join("recipe");
    fs::write(&file, recipe)?;
    let edition = site.join("edition");
    publish(&file, &input, &edition, opt.limit, None)?;
    site::build(site, opt, cmd)
}

pub(super) fn run(cmd: &str, args: &[OsString]) -> Result<()> {
    let mut opt = options(args)?;
    if matches!(cmd, "check" | "preview") && !args.iter().any(|a| a == "--out") {
        opt.out = cmd.into();
    }
    match (cmd, opt.files.as_slice()) {
        ("init", [dir]) => return init(dir),
        ("init", _) => return Err(USAGE.into()),
        _ => (),
    }
    let parent = opt.out.parent().ok_or("invalid output path")?;
    if opt.out.try_exists()? {
        return Err("output must be fresh".into());
    }
    let work = parent.join(format!(".format-spec-{}", std::process::id()));
    let temp = work.join("site");
    fs::create_dir(&work)?;
    let result = (|| -> Result<()> {
        fs::create_dir(&temp)?;
        assemble(cmd, &opt, &work, &temp)?;
        let failed = temp.join("unresolved.txt").try_exists()?;
        fs::rename(&temp, &opt.out)?;
        if failed {
            return Err(format!(
                "{}editorial check failed, see {}",
                fs::read_to_string(opt.out.join("review.txt"))?,
                opt.out.join(setting("print")?).display()
            )
            .into());
        }
        Ok(())
    })();
    fs::remove_dir_all(work)?;
    result
}
