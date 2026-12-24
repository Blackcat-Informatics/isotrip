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
EMBEDDED = ("crates/isotrip-core", "crates/isotrip-radio")
REGION_DEBT = Path("tools/census-embedded-debt.ttl")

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


def packages():
    """Resolve all target features and populate Cargo's archive cache."""
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"]
    ))
    features = {node["id"]: node["features"] for node in metadata["resolve"]["nodes"]}
    result = {}
    for package in metadata["packages"]:
        name = package["name"]
        if name.startswith("purrdf-"):
            if name in result:
                raise SystemExit(f"Ambiguous PurRDF package {name}")
            result[name] = sorted(features[package["id"]])
    if not result:
        raise SystemExit("No PurRDF dependencies in the library workspace")
    return result


def snapshot(dest, providers):
    """Give RAF direct audit edges to every locked library, including transitive ones."""
    dest.mkdir()
    for file in ("Cargo.toml", "helpers-ledger.ttl"):
        shutil.copyfile(file, dest / file)
    shutil.copytree("crates", dest / "crates")
    # RAF seals production edges only. The audit package owns all development
    # edges in this static copy. Cargo never builds the copy.
    for manifest in (dest / "crates").glob("*/Cargo.toml"):
        manifest.write_text(re.sub(
            r"(?ms)^\[dev-dependencies\].*?(?=^\[|\Z)", "", manifest.read_text()
        ))
    lock = Path("Cargo.lock").read_text()
    rows = [p for p in tomllib.loads(lock)["package"] if p["name"].startswith("purrdf-")]
    locked = {p["name"]: (p["version"], p["checksum"]) for p in rows}
    if locked.keys() != providers.keys() or len(locked) != len(rows):
        raise SystemExit("PurRDF resolution and Cargo.lock disagree")
    audit = dest / "audit"
    (audit / "src").mkdir(parents=True)
    (audit / "src/lib.rs").touch()
    owner = 'name = "census-audit"\nversion = "0.0.0"\n'
    (audit / "Cargo.toml").write_text("[package]\n" + owner + "[dependencies]\n" + "".join(
        f'{name} = "={version}"\n' for name, (version, _) in sorted(locked.items())
    ))
    (dest / "Cargo.lock").write_text(
        lock + "\n[[package]]\n" + owner + f"dependencies = {json.dumps(sorted(locked))}\n"
    )
    return locked


def witnesses(path, expected, members):
    """Read the sealed RAF index. Preserve physical multiplicity across line moves."""
    graph = Store()
    graph.bulk_load(path=path, format=RdfFormat.N_TRIPLES)

    def select(query):
        for row in graph.query(PREFIX + query):
            yield tuple(term.value for term in row)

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


def registry(dest, providers):
    locked = snapshot(dest, providers)
    members = {
        tomllib.loads((Path(member) / "Cargo.toml").read_text())["package"]["name"]
        for member in tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["members"]
    }
    remaining = set(providers)
    for batch in (*BATCHES, remaining):
        names = sorted(batch & remaining)
        if not names:
            continue
        remaining.difference_update(names)
        path = dest.parent / "index.nt"
        args = [CENSUS, "--workspace", dest, "index", "--out", path,
                "--max-index-bytes", "268435456"]
        print("Checking against", *names, flush=True)
        for name in names:
            args.extend(["--seal-registry", name, "--registry-features",
                         name + "=" + ",".join(providers[name])])
        subprocess.run(args, check=True)
        yield from witnesses(path, [(name, *locked[name]) for name in names], members)
        path.unlink()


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
        strict = "--require-module-paths-in-package"
        if args.shrink:
            if not Path("census-debt.ttl").is_file():
                raise SystemExit("Restore census-debt.ttl before shrinking")
            subprocess.run([CENSUS, "debt", "--write", strict], check=True)
        subprocess.run([CENSUS, "check", strict, "--lint-evidence", evidence], check=True)
        embedded = dest / "embedded"
        embedded_workspace(embedded)
        shutil.copyfile(REGION_DEBT, embedded / REGION_DEBT.name)
        subprocess.run([CENSUS, "--workspace", embedded, "embedded", "check"], check=True)
        check_copies(Counter(registry(dest / "registry", packages())), args.shrink)


if __name__ == "__main__":
    main()
