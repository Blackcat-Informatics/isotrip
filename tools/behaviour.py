# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise registered definitions and projections through one built command."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
CASES = "docs/architecture/format-register/cases.toml"
PAGE_VERSIONS = "case:parquet:page-version-admission"
# The first page header in this file identifies a version 2 data page.
FIXTURE_SHA256 = "19d185b4c68e62b09b5e3081a9a09caae06b4844936083a1d1329e6f100428af"
TABLES = "case:columnar:table-exchange"
CLIMATE = "case:climate:delimited-inverse"
REQUIRED = (PAGE_VERSIONS, TABLES, CLIMATE)
PRODUCT = {"primary": b"AB\n\n~~\n".hex()}
EXCLUDED = {
    "status": "error",
    "error": {"code": "E_EXCLUDED", "record": "urn:example:pages", "offset": None},
}


def command(root, mapping, pages, fixture):
    """Supply the selected revision, a common target and exactly one mapping."""
    def artifact(name, suffix):
        return (root / "examples/definitions" / f"{name}.{suffix}").read_bytes().hex()

    return {
        "op": "format", "action": "convert", "source": {"primary": fixture.hex()},
        "root": artifact(mapping, "pin"),
        "store": {artifact(n, "pin"): artifact(n, "cbor") for n in (mapping, pages, "regions")},
    }


def invoke(binary, work, request):
    """Read a fresh reply. No abnormal exit or missing file counts as a refusal."""
    path, reply = work / "command.json", work / "reply.json"
    path.write_text(json.dumps(request), encoding="utf-8")
    subprocess.run([binary, path, reply], timeout=120, check=True)
    result = json.loads(reply.read_bytes())
    reply.unlink()
    if not isinstance(result, dict):
        raise ValueError("expected a reply object")
    return result


def check_delivery(reply):
    """Check the null and empty text spellings, residual and report commitment."""
    if reply.get("status") != "committed" or reply.get("product") != PRODUCT:
        raise ValueError(f"unexpected conversion under the wide definition {reply!r}")
    for name in ("report", "witness"):
        value = reply.get(name)
        if not isinstance(value, str) or not value or bytes.fromhex(value).hex() != value:
            raise ValueError(f"invalid {name}")
    if hashlib.sha256(bytes.fromhex(reply["report"])).hexdigest() != reply.get("commitment"):
        raise ValueError("invalid report commitment")


def observe(root, binary, fixture, work):
    wide = command(root, "project", "wide", fixture)
    narrow = command(root, "limited", "narrow", fixture)
    result = invoke(binary, work, wide)
    check_delivery(result)
    refused = invoke(binary, work, narrow)
    if refused != EXCLUDED:
        raise ValueError(f"unexpected result under the narrow definition {refused!r}")
    proof = {k: result[k] for k in ("report", "commitment", "witness", "product")}
    if invoke(binary, work, dict(wide, action="verify", **proof)) != {"status": "verified"}:
        raise ValueError("the product and its inverse did not verify")


def check(root: Path, binary: Path) -> list[str]:
    """Require the registered behaviour on the public command."""
    try:
        cases = tomllib.loads((root / CASES).read_text(encoding="utf-8")).get("case", [])
        fixtures = {case["id"]: root / case["fixture"] for case in cases}
        if (len(cases) != len(REQUIRED) or set(fixtures) != set(REQUIRED)
                or any(case["state"] != "met" for case in cases)):
            return [f"{CASES} must require exactly these met cases {REQUIRED}"]
        pages = fixtures[PAGE_VERSIONS].read_bytes()
        if hashlib.sha256(pages).hexdigest() != FIXTURE_SHA256:
            return [f"{PAGE_VERSIONS} requires the pinned fixture with a version 2 data page"]
        with tempfile.TemporaryDirectory() as work:
            observe(root, binary, pages, Path(work))
        subprocess.run([
            sys.executable, "-B", root / "conformance/profile_exchange.py", binary,
            "--registered", fixtures[TABLES], fixtures[CLIMATE],
        ], check=True)
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as fault:
        return [f"registered behaviour failed with {fault}"]
    return []


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    target = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
    parser.add_argument(
        "--binary", type=Path, default=target / "release" / "isotrip", help="the built command"
    )
    binary = parser.parse_args().binary.resolve()
    if failures := check(ROOT, binary):
        raise SystemExit("\n".join(failures))
    for name in REQUIRED:
        print(f"{name} met on {binary}")


if __name__ == "__main__":
    main()
