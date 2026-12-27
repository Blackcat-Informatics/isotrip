# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Enforce duplication checks in the Rust libraries."""

import argparse
from collections import Counter
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import tomllib

from pyoxigraph import RdfFormat, Store

CENSUS = "cargo-raf-census"
VERSION = "0.10.1"
PREFIX = "PREFIX r: <https://blackcatinformatics.ca/raf/report/1#> "
DEBT = Path("purrdf-copies.tsv")
LOCAL = Path("census-debt.ttl")
# RAF's Clippy receipt holds the digest of each of these files that exists.
CONFIGURATION = ("clippy.toml", ".clippy.toml", "rust-toolchain", "rust-toolchain.toml",
                 ".cargo/config", ".cargo/config.toml")
# The manifest table of each kind of target that can lie outside `src`, and its directory.
TARGETS = (("test", "tests"), ("bench", "benches"), ("example", "examples"))
EMBEDDED = ("crates/isotrip-core", "crates/isotrip-radio")
REGION_DEBT = Path("tools/census-embedded-debt.ttl")
THIN_RUST = Path("tools/census-thin-rust.ttl")
MIN_TOKENS = re.compile(r"(?m)^<> <https://blackcatinformatics\.ca/raf/report/1#minTokens> .*\n")

# Each invocation has a 256 MiB index budget. New dependencies automatically
# enter the final batch. The exact same policy applies to every batch.
BATCHES = (
    {"purrdf-core", "purrdf-model", "purrdf-model-derive"},
    {"purrdf-sparql-eval", "purrdf-sparql-algebra"},
    {"purrdf-gts", "purrdf-lex"},
    {"purrdf-rdf", "purrdf-entail"},
    {"purrdf-datalog", "purrdf-regex"},
    {"purrdf-geo-kernel", "purrdf-xsd"},
)


def left_out(manifest, package):
    """Name the top-level entries that a manifest leaves out of its package."""
    if "include" in package:
        raise SystemExit(f"{manifest}: Cargo ignores exclude beside include. Remove include")
    entries = package.get("exclude", [])
    for entry in entries:
        if not re.fullmatch(r"/(?!\.{1,2}$)[\w.-]+", entry):
            raise SystemExit(f"{manifest}: give each exclude entry as /name. Check {entry!r}")
    return {entry[1:] for entry in entries}


def shipped(source, dest):
    """Copy one package as its manifest packages it.

    An entry that `exclude` names is absent, and test code inside `src` stays.
    A target that the manifest declares under such an entry is an empty file,
    so the manifest keeps its bytes.
    """
    manifest = tomllib.loads((source / "Cargo.toml").read_text(encoding="utf-8"))
    names = left_out(source / "Cargo.toml", manifest["package"])
    top = str(source)
    shutil.copytree(source, dest, ignore=lambda directory, entries: (
        names.intersection(entries) if directory == top else ()))
    for table, directory in TARGETS:
        for target in manifest.get(table, []):
            file = Path(target.get("path", f"{directory}/{target['name']}.rs"))
            if file.parts[0] in names:
                (dest / file).parent.mkdir(parents=True, exist_ok=True)
                (dest / file).touch()


def shipping(source, dest):
    """Copy a workspace with each member as its manifest packages it."""
    dest.mkdir(parents=True)
    for file in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(source / file, dest / file)
    manifest = tomllib.loads((source / "Cargo.toml").read_text(encoding="utf-8"))
    for member in manifest["workspace"]["members"]:
        shipped(source / member, dest / member)


def local(dest, evidence, shrink):
    """Check what the packages ship against the helper ledger and the local record.

    The copy holds the two workspaces that ship code. RAF accepts the Clippy
    receipt of the workspace for the copy only while the manifests, the
    lockfile, the configuration and every production source keep their bytes.
    """
    shipping(Path(), dest)
    shipping(Path("bindings"), dest / "bindings")
    for file in ("helpers-ledger.ttl", LOCAL, *CONFIGURATION):
        if Path(file).is_file():
            (dest / file).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(file, dest / file)
    strict = "--require-module-paths-in-package"
    if shrink:
        if not LOCAL.is_file():
            raise SystemExit(f"Restore {LOCAL} before shrinking")
        subprocess.run([CENSUS, "--workspace", dest, "debt", "--write", strict], check=True)
        shutil.copyfile(dest / LOCAL, LOCAL)
    subprocess.run(
        [CENSUS, "--workspace", dest, "check", strict, "--lint-evidence", evidence], check=True)


def embedded_workspace(dest):
    """Keep each supported library's original source and workspace edition."""
    dest.mkdir()
    manifest = re.sub(
        r"(?ms)^members = \[.*?\]", "members = " + json.dumps(EMBEDDED),
        Path("Cargo.toml").read_text(), count=1,
    )
    if tomllib.loads(manifest)["workspace"]["members"] != list(EMBEDDED):
        raise SystemExit("Check embedded Census workspace membership")
    (dest / "Cargo.toml").write_text(manifest)
    for member in EMBEDDED:
        root = Path(member)
        shutil.copytree(root / "src", dest / root / "src")
        shutil.copyfile(root / "Cargo.toml", dest / root / "Cargo.toml")


def resolve():
    """Resolve all target features and populate Cargo's archive cache."""
    return json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"]
    ))


def packages(metadata, prefix):
    """Map each package of one family to the features Cargo resolves for it."""
    features = {node["id"]: node["features"] for node in metadata["resolve"]["nodes"]}
    result = {}
    for package in metadata["packages"]:
        name = package["name"]
        if name.startswith(prefix):
            if name in result:
                raise SystemExit(f"Ambiguous {prefix}* package {name}")
            result[name] = sorted(features[package["id"]])
    if not result:
        raise SystemExit(f"No {prefix}* dependencies in the library workspace")
    return result


def production(metadata, prefix):
    """Name the packages of one family that a workspace member's code uses."""
    members = set(metadata["workspace_members"])
    return {
        dependency["name"]
        for package in metadata["packages"] if package["id"] in members
        for dependency in package["dependencies"]
        if dependency["kind"] is None and dependency["name"].startswith(prefix)
    }


def snapshot(dest, providers, prefix):
    """Give RAF direct audit edges to every locked library, including transitive ones.

    Each edge requests exactly the features that Cargo resolves for the library.
    The snapshot holds each member as its manifest packages it.
    """
    shipping(Path(), dest)
    shutil.copyfile("helpers-ledger.ttl", dest / "helpers-ledger.ttl")
    # RAF seals production edges only. The audit package owns all development
    # edges in this static copy. Cargo never builds the copy.
    for manifest in (dest / "crates").glob("*/Cargo.toml"):
        manifest.write_text(re.sub(
            r"(?ms)^\[dev-dependencies\].*?(?=^\[|\Z)", "", manifest.read_text()
        ))
    lock = Path("Cargo.lock").read_text()
    rows = [p for p in tomllib.loads(lock)["package"] if p["name"].startswith(prefix)]
    locked = {p["name"]: (p["version"], p["checksum"]) for p in rows}
    if locked.keys() != providers.keys() or len(locked) != len(rows):
        raise SystemExit(f"{prefix}* resolution and Cargo.lock disagree")
    audit = dest / "audit"
    (audit / "src").mkdir(parents=True)
    (audit / "src/lib.rs").touch()
    owner = 'name = "census-audit"\nversion = "0.0.0"\n'
    (audit / "Cargo.toml").write_text("[package]\n" + owner + "[dependencies]\n" + "".join(
        f'{name} = {{ version = "={version}", default-features = false,'
        f" features = {json.dumps(providers[name])} }}\n"
        for name, (version, _) in sorted(locked.items())
    ))
    (dest / "Cargo.lock").write_text(
        lock + "\n[[package]]\n" + owner + f"dependencies = {json.dumps(sorted(locked))}\n"
    )
    return locked


def reader(path):
    """Return a query over one sealed RAF index that yields rows of plain values."""
    graph = Store()
    graph.bulk_load(path=path, format=RdfFormat.N_TRIPLES)

    def select(query):
        for row in graph.query(PREFIX + query):
            yield tuple(term.value for term in row)

    return select


def witnesses(path, expected, members):
    """Read the sealed RAF index. Preserve physical multiplicity across line moves."""
    select = reader(path)
    actual = list(select("""
        SELECT ?name ?version ?sum WHERE {
          ?source a r:ReferenceSource ; r:sourceKind "registry" ;
              r:package ?name ; r:version ?version ; r:checksum ?sum .
        }"""))
    if sorted(actual) != sorted(expected):
        raise SystemExit(f"RAF registry receipts disagree with the lock for {expected}")
    indexed = {name for (name,) in select("""
        SELECT DISTINCT ?name WHERE {
          ?unit a r:Unit ; r:package ?name ; r:shipping true .
          FILTER NOT EXISTS { ?unit r:referenceSource ?source }
        }""")}
    if members != indexed:
        raise SystemExit(f"Unexpected RAF consumer set. Check {sorted(members ^ indexed)}")
    for file, symbol, key, reference in select("""
        SELECT ?file ?symbol ?key ?reference WHERE {
          { ?match a r:ReferenceWitness ; r:consumer ?consumer ;
                   r:reference ?provider ; r:fingerprint ?key }
          UNION
          { ?match a r:ReferenceConstant ; r:firstPartyMember ?consumer ;
                   r:referenceMember ?provider ; r:value ?key }
          ?consumer r:file ?file ; r:symbol ?symbol .
          ?provider r:symbol ?reference .
        }"""):
        yield "\t".join((file, symbol, key.removeprefix(
            "https://blackcatinformatics.ca/raf/census/nf/1/"
        ), reference))


def jobs(path):
    """Read each job's RAF copy count and the units it matched from the sealed index."""
    select = reader(path)
    found = {job: (int(copies), []) for job, copies in select("""
        SELECT ?job ?copies WHERE { ?node r:jobId ?job ; r:copies ?copies }""")}
    for job, file, line, symbol in select("""
        SELECT ?job ?file ?line ?symbol WHERE {
          ?node r:jobId ?job ; r:match ?unit .
          ?unit r:file ?file ; r:line ?line ; r:symbol ?symbol .
        }"""):
        found.setdefault(job, (0, []))[1].append(f"{file}:{line} {symbol}")
    return found


def members():
    """Name the packages of the root workspace."""
    return {
        tomllib.loads((Path(member) / "Cargo.toml").read_text())["package"]["name"]
        for member in tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["members"]
    }


def index(dest, path, selectors, providers):
    """Index the snapshot against sealed registry packages with their resolved features."""
    args = [CENSUS, "--workspace", dest, "index", "--out", path,
            "--max-index-bytes", "268435456"]
    for selector in selectors:
        args.extend(["--seal-registry", selector])
    for name in sorted(providers):
        args.extend(["--registry-features", name + "=" + ",".join(providers[name])])
    subprocess.run(args, check=True)


def registry(dest, providers):
    locked = snapshot(dest, providers, "purrdf-")
    consumers = members()
    remaining = set(providers)
    for batch in (*BATCHES, remaining):
        names = sorted(batch & remaining)
        if not names:
            continue
        remaining.difference_update(names)
        path = dest.parent / "index.nt"
        print("Checking against", *names, flush=True)
        index(dest, path, names, {name: providers[name] for name in names})
        yield from witnesses(path, [(name, *locked[name]) for name in names], consumers)
        path.unlink()


def thin_rust_ledger(ledger, rules):
    """Put the thin-rust-* rules, with their own minTokens, in place of the helper ledger's."""
    text, found = MIN_TOKENS.subn("", ledger)
    if found != 1:
        raise SystemExit("Give helpers-ledger.ttl exactly one minTokens")
    return text + rules


def thin_rust(dest, metadata):
    """Index a snapshot under the thin-rust-* rules against every locked thin-rust-* library."""
    providers = packages(metadata, "thin-rust-")
    locked = snapshot(dest, providers, "thin-rust-")
    ledger = dest / "helpers-ledger.ttl"
    ledger.write_text(thin_rust_ledger(
        ledger.read_text(encoding="utf-8"), THIN_RUST.read_text(encoding="utf-8")
    ), encoding="utf-8")
    subprocess.run([CENSUS, "--workspace", dest, "reseal", "--in-place"], check=True)
    path = dest.parent / "thin-rust.nt"
    print("Checking against", *sorted(providers), flush=True)
    index(dest, path, ["thin-rust-*"], providers)
    copies = list(witnesses(path, [(name, *locked[name]) for name in sorted(providers)], members()))
    return copies, jobs(path)


def check_thin_rust(copies, found, required):
    """Refuse every copy of a thin-rust-* body and every forbidden construct.

    No record holds either. Each family package that a member's code uses has
    exactly one job of its own name, and no other job exists.
    """
    if found.keys() != required:
        raise SystemExit(
            f"Give each thin-rust-* library that member code uses one job in {THIN_RUST}."
            f" Check {sorted(found.keys() ^ required)}")
    failures = [f"REFERENCE-COPY {row}" for row in sorted(copies)]
    for job, (count, units) in sorted(found.items()):
        failures.extend(f"FORBIDDEN {job} {unit}" for unit in sorted(units))
        if count and not units:
            failures.append(f"FORBIDDEN {job} copies {count}")
    if failures:
        raise SystemExit("\n".join(
            [*failures, "Use the thin-rust-* library instead. No record holds these."]))


def match(row):
    """Return the fingerprint or integer and the provider symbol of one record row."""
    return tuple(row.split("\t")[2:])


def check_copies(present, shrink, debt=DEBT):
    """Refuse a new match. Record removed and relocated matches when shrinking.

    A relocated match keeps its fingerprint or integer and its provider symbol,
    and its earlier file and local symbol hold one occurrence fewer.
    """
    recorded = Counter(debt.read_text(encoding="utf-8").splitlines())
    growth = present - recorded
    vacated = Counter(match(row) for row in (recorded - present).elements())
    new = Counter(match(row) for row in growth.elements()) - vacated
    if new:
        raise SystemExit("\n".join(
            f"REFERENCE-COPY {row}" for row in sorted(growth.elements()) if match(row) in new))
    if recorded != present:
        if not shrink:
            raise SystemExit("PurRDF copies removed or moved. Run make census-shrink.")
        debt.write_text("".join(row + "\n" for row in sorted(present.elements())), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--shrink", action="store_true",
                        help="record removed and relocated copies only")
    args = parser.parse_args()
    if not shutil.which(CENSUS) or subprocess.check_output(
        [CENSUS, "--version"], text=True
    ).strip() != f"{CENSUS} {VERSION}":
        raise SystemExit(f"Install with cargo install {CENSUS} --locked --version '={VERSION}'")
    subprocess.run([CENSUS, "self-test"], check=True)
    with tempfile.TemporaryDirectory(prefix="isotrip-census-") as directory:
        dest = Path(directory)
        evidence = dest / "production.ttl"
        subprocess.run([CENSUS, "lint-capture", "--trust-lints", "--out", evidence], check=True)
        local(dest / "local", evidence, args.shrink)
        embedded = dest / "embedded"
        embedded_workspace(embedded)
        shutil.copyfile(REGION_DEBT, embedded / REGION_DEBT.name)
        subprocess.run([CENSUS, "--workspace", embedded, "embedded", "check"], check=True)
        metadata = resolve()
        check_thin_rust(*thin_rust(dest / "thin-rust", metadata),
                        production(metadata, "thin-rust-"))
        check_copies(Counter(registry(dest / "registry", packages(metadata, "purrdf-"))),
                     args.shrink)


if __name__ == "__main__":
    main()
