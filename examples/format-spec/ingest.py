# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Reconstruct a pinned library offline, reusing verified files from a prior import."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import tempfile


COLUMNS = "id kind label body source start end parent role links".split()


def check(path, item):
    if path.is_symlink() or not path.is_file() or path.stat().st_size != item["bytes"]:
        raise ValueError(f"Missing or wrong size: {path}")
    with path.open("rb") as source:
        if hashlib.file_digest(source, "sha256").hexdigest() != item["sha256"]:
            raise ValueError(f"Changed bytes: {path}")


def records(source, partition):
    item = partition["file"]
    if not re.fullmatch(r"(files|records-[0-9]+)\.jsonl", item["path"]):
        raise ValueError("Invalid partition")
    path = source / item["path"]
    check(path, item)
    count = 0
    with path.open("rb") as stream:
        for line in stream:
            if not line.endswith(b"\n"):
                raise ValueError(f"Unterminated line in {path}")
            yield json.loads(line.decode("utf-8"))
            count += 1
    if count != partition["count"]:
        raise ValueError(f"Wrong count: {path}")


def ingest(source, pin, output, prior=None):
    raw = (source / "manifest.json").read_bytes()
    if hashlib.sha256(raw).hexdigest() != pin:
        raise ValueError("Wrong manifest digest")
    manifest = json.loads(raw)
    if manifest["version"] != "isotrip-knowledge-1" or output.exists():
        raise ValueError("Expected a new output directory and a supported export")
    if manifest["schema"] != COLUMNS:
        raise ValueError("Unknown record schema")
    available = {}
    if prior is not None:
        available = {p.name: p for p in prior.glob("*/*/objects/*")
                     if p.is_file() and not p.is_symlink()}
    with tempfile.TemporaryDirectory(dir=output.parent) as scratch:
        root = Path(scratch) / "library"
        root.mkdir()
        for item in records(source, manifest["objects"]):
            name = item["path"]
            path = Path(name)
            key = item["sha256"]
            if (any(c in name for c in ("\\", ":", "\0"))
                    or any(part in ("", ".", "..") for part in name.split("/"))
                    or not re.fullmatch("[a-f0-9]{64}", key)):
                raise ValueError("Invalid object address")
            destination = root / path
            destination.parent.mkdir(exist_ok=True, parents=True)
            if destination.exists():
                raise ValueError(f"Duplicate path: {path}")
            if prior is not None:
                previous = available.get(key, prior / path)
            if prior is not None and previous.is_file() and not previous.is_symlink():
                with previous.open("rb") as old:
                    if hashlib.file_digest(old, "sha256").hexdigest() == key:
                        os.link(previous, destination)
            if not destination.exists():
                shutil.copyfile(source / "objects" / key, destination)
            check(destination, item)
        # A consumer can index each record by (scope, id) and keep its ordinal.
        for part in manifest["records"]:
            for ordinal, row in enumerate(records(source, part)):
                if (not isinstance(row, list) or len(row) != len(COLUMNS)
                        or not all(isinstance(cell, str) for cell in row)):
                    raise ValueError(f"Invalid row in {part['scope']} at {ordinal}")
                record = dict(zip(COLUMNS, row, strict=True))
                if not record["id"]:
                    raise ValueError(f"Empty identity in {part['scope']} at {ordinal}")
        root.rename(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("pin")
    parser.add_argument("output", type=Path)
    parser.add_argument("--prior", type=Path)
    args = parser.parse_args()
    ingest(args.source, args.pin, args.output, args.prior)
