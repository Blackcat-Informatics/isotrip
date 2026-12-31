# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Compare independent whole readers on the pinned GTS locator and closing-index cases."""

import argparse
import hashlib
import importlib.metadata
from datetime import date
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys

REVISION = "37361d137c7f838e7508627f7379b198ef267600"
CASES = (
    ("P1/locator-last-index", 3),
    ("P1/locator-recognised", 3),
    ("P1/locator-short-form", 3),
    ("P5/structural-index-claims-hold", 3),
    ("P5/structural-index-unread-by-version-2", 2),
    ("P5/structural-index-statistics-malformed", 3),
)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def save(path, value):
    path.write_text(json.dumps(value, sort_keys=True, indent=2) + "\n", encoding="utf-8")


def checked(root, files, name):
    data = (root / name).read_bytes()
    if digest(data) != files[name]:
        raise ValueError(f"changed source {name}")
    return data


def select(source, output):
    root = source / "vectors/v2"
    catalog = (root / "SHA256SUMS").read_bytes()
    files = {line[66:]: line[:64] for line in catalog.decode().splitlines()}
    jobs = {}
    for name, registry in CASES:
        entry = name + ".json"
        document = json.loads(checked(root, files, entry))
        for i, case in enumerate(document["cases"]):
            if case.get("read", {}) not in ({}, {"readers": "second_only"}):
                raise ValueError(f"unexpected reader options in {entry}")
            path = entry.split("/")[0] + "/" + case["input_file"]
            data = checked(root, files, path)
            (output / digest(data)).write_bytes(data)
            limits = dict(case["capacity"])
            if limits["access"] != "whole":
                raise ValueError("only whole reads are comparable")
            top = {k: limits.pop(k) for k in (
                "cryptographic_units", "rebuilt_bytes_per_read", "formed_bytes_per_read")}
            declaration = dict(readers=1, registry_version=registry, profiles=[],
                               capacity=limits, holds_reference_encoder=True, **top)
            jobs[f"{entry}#{i}"] = dict(input_sha256=digest(data), suite_sha256=digest(catalog),
                                        declaration=declaration, expected=case["read_result"],
                                        path=path, note=document["note"])
    return jobs


def observe(source, output, jobs):
    sys.path.insert(0, str(source / "python/src"))
    import cbor2
    from gts.v2.access import Access
    from gts.v2.content import ContentCapacity
    from gts.v2.read_result import ReadDeclaration, read_result
    from gts.v2._zstd import reference_encoder_available
    if not reference_encoder_available():
        raise ValueError("the reference encoder must be available for the selected declarations")
    lines = []
    observations = {}
    for key, item in jobs.items():
        decl = item["declaration"].copy()
        path = output / item["input_sha256"]
        lines.append("\t".join([key, item["suite_sha256"], item["input_sha256"], str(path),
                                json.dumps(decl, sort_keys=True), ""]))
        limits = decl.pop("capacity").copy()
        access = Access[limits.pop("access").upper()]
        read = ReadDeclaration(readers=decl.pop("readers"), registry_version=decl.pop("registry_version"),
                               profiles=tuple(decl.pop("profiles")))
        holds = decl.pop("holds_reference_encoder")
        result = read_result(path.read_bytes(), ContentCapacity(access=access, **limits, **decl), read,
                             holds_reference_encoder=holds)
        observations[key] = cbor2.dumps(result, canonical=True).hex()
    save(output / "python.json", observations)
    work = output / "work.tsv"
    work.write_text("\n".join(lines) + "\n", encoding="utf-8")
    subprocess.run(["go", "run", "-tags", "zstdref", "./cmd/observereads", work, output / "go.jsonl"],
                   check=True, cwd=source / "go", env={**os.environ, "CGO_ENABLED": "1"})
    work.unlink()


def compare(folder):
    jobs = json.loads((folder / "jobs.json").read_bytes())
    py = json.loads((folder / "python.json").read_bytes())
    rows = [json.loads(s) for s in (folder / "go.jsonl").read_bytes().splitlines()]
    go = {r["id"]: r for r in rows}
    if len(rows) != len(jobs) or go.keys() != jobs.keys() or py.keys() != jobs.keys():
        raise ValueError("incomplete or duplicate observation batch")
    a, b = [jobs[f"P5/structural-index-{name}.json#0"] for name in
            ("claims-hold", "unread-by-version-2")]
    if (b["declaration"]["registry_version"] != 2 or a["input_sha256"] != b["input_sha256"] or
            a["declaration"] != dict(b["declaration"], registry_version=3)):
        raise ValueError("pair differs in bytes or another declared input")
    results = {}
    for key, job in jobs.items():
        data = (folder / job["input_sha256"]).read_bytes()
        if (digest(data) != job["input_sha256"] or go[key]["input_sha256"] != digest(data)
                or go[key]["suite_sha256"] != job["suite_sha256"]):
            raise ValueError(f"source mismatch for {key}")
        one, two, expected = [bytes.fromhex(x) for x in (py[key], go[key]["read_result"], job["expected"])]
        if not one or not two or not expected:
            raise ValueError("incomplete read")
        first = next((i for i, pair in enumerate(zip(one, two)) if pair[0] != pair[1]), min(len(one), len(two)))
        results[key] = dict(python_matches=one == expected, go_matches=two == expected,
                            readers_agree=one == two, first_different_byte=None if one == two else first)
    return results


def contrasts(folder):
    import cbor2

    def trace(value):
        result = cbor2.loads(bytes.fromhex(value))
        frame = result[-1][1][0][16][4]
        return dict(number=frame[0], offset=frame[1], extent=frame[2], frame_type=frame[3],
                    findings=[record[0] for record in frame[10]])

    py = json.loads((folder / "python.json").read_bytes())
    go = {r["id"]: r["read_result"] for r in
          (json.loads(s) for s in (folder / "go.jsonl").read_bytes().splitlines())}
    contrasts = {}
    for name, batch in (("python", py), ("go", go)):
        old = trace(batch["P5/structural-index-unread-by-version-2.json#0"])
        new = trace(batch["P5/structural-index-claims-hold.json#0"])
        contrasts[name] = dict(registry_2=old, registry_3=new,
                               frame_findings_changed=old["findings"] != new["findings"])
    return contrasts


def package(source, output):
    def version(*args):
        return subprocess.check_output(args, cwd=source, text=True).strip()
    if version("git", "rev-parse", "HEAD") != REVISION or version("git", "status", "--porcelain"):
        raise ValueError(f"require a clean GTS checkout at {REVISION}")
    output.mkdir()
    jobs = select(source, output)
    save(output / "jobs.json", jobs)
    observe(source, output, jobs)
    save(output / "results.json", compare(output))
    save(output / "contrasts.json", contrasts(output))
    save(output / "environment.json", dict(gts=REVISION, python=platform.python_version(),
         go=version("go", "version"), platform=platform.platform(),
         dependencies={name: importlib.metadata.version(name) for name in ("cbor2", "zstandard")},
         zstd=version("pkg-config", "--modversion", "libzstd")))
    for file in ["LICENSING.md", "LICENSE-APACHE", "LICENSE-MIT", "LICENSE-MULAN"]:
        shutil.copyfile(source / file, output / file)
    shutil.copyfile(__file__, output / "study.py")
    shutil.copyfile(Path(__file__).with_name("study.md"), output / "study.md")
    shutil.copytree(source / "LICENSES", output / "LICENSES")
    parts = [{"@type": "File", "@id": p.name, "sha256": digest(p.read_bytes())}
             for p in sorted(output.iterdir()) if p.is_file()]
    parts.extend({"@type": "File", "@id": p.relative_to(output).as_posix(),
                  "sha256": digest(p.read_bytes())} for p in sorted((output / "LICENSES").glob("*.txt")))
    save(output / "ro-crate-metadata.json", {
        "@context": "https://w3id.org/ro/crate/1.2/context",
        "@graph": [
            {"@type": "CreativeWork", "@id": "ro-crate-metadata.json",
             "conformsTo": {"@id": "https://w3id.org/ro/crate/1.2"}, "about": {"@id": "./"}},
            {"@type": "Dataset", "@id": "./", "name": "Closing index interoperability",
             "datePublished": date.today().isoformat(),
             "description": "Independent whole reads with fixed declarations and original inputs.",
             "license": {"@id": "LICENSING.md"}, "hasPart": [{"@id": p["@id"]} for p in parts]},
            *parts]})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--gts", type=Path, help="run both engines in a fresh output directory")
    args = parser.parse_args()
    if args.gts:
        package(args.gts.resolve(), args.output.resolve())
    records = json.loads((args.output / "ro-crate-metadata.json").read_bytes())["@graph"]
    jobs = json.loads((args.output / "jobs.json").read_bytes())
    keys = {name + ".json#0" for name, _ in CASES} | {"P1/locator-last-index.json#1"}
    inputs = {job["input_sha256"] for job in jobs.values()}
    if jobs.keys() != keys or len(inputs) != 6 or any(
            len(i) != 64 or any(c not in "0123456789abcdef" for c in i) for i in inputs):
        raise ValueError("wrong benchmark membership")
    expected = inputs | {"study.md", "study.py", "environment.json", "jobs.json", "go.jsonl",
                         "python.json", "results.json", "contrasts.json", "LICENSE-APACHE",
                         "LICENSE-MIT", "LICENSE-MULAN", "LICENSING.md"} | {
        "LICENSES/" + name + ".txt" for name in ("Apache-2.0", "MIT", "MulanPSL-2.0", "CC-BY-4.0")}
    for parts in (records[2:], records[1]["hasPart"]):
        if len(parts) != len(expected) or {item["@id"] for item in parts} != expected:
            raise ValueError("missing or duplicate crate member")
    for item in records[2:]:
        if digest((args.output / item["@id"]).read_bytes()) != item["sha256"]:
            raise ValueError(f"changed record {item['@id']}")
    result = compare(args.output)
    if result != json.loads((args.output / "results.json").read_bytes()):
        raise ValueError("recomputed results differ")
    if contrasts(args.output) != json.loads((args.output / "contrasts.json").read_bytes()):
        raise ValueError("registry contrast differs")
    print(json.dumps(result, indent=2))
    return int(any(not r["python_matches"] or not r["go_matches"] for r in result.values()))


if __name__ == "__main__":
    sys.exit(main())
