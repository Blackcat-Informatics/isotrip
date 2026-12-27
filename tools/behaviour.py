# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Run the behaviour cases of the format register on the built command."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[1]
CASES = "docs/architecture/format-register/cases.toml"
PAGE_VERSIONS = "case:parquet:page-version-admission"
# The fixture of the case. Its first page header states page type 3, a version 2 data page.
FIXTURE_SHA256 = "19d185b4c68e62b09b5e3081a9a09caae06b4844936083a1d1329e6f100428af"
# The CSV that the public conversion of the fixture gives.
PRODUCT = b'region,comment\r\nAB,"a, b"\r\n"",""\r\n"","y, "\r\n'
# A name that no build knows as a format. A supplied definition would give it one.
SUPPLIED = "supplied-definition"
# Every member of a discovery reply. None of them lists supplied definitions.
MEMBERS = frozenset({
    "build", "columnar", "dependencies", "ledger", "limits", "methods", "profile", "revision",
    "roles", "routes", "waivers",
})
STEPS = ("conversion", "discovery", "unknown endpoint")


class Outcome(NamedTuple):
    """What one run of the command left: its exit status, its streams and its new file.

    A negative status is the signal that ended the process. `status` is `None` where no process
    ran to an end, and `stderr` then says why.
    """

    status: int | None
    stdout: bytes
    stderr: bytes
    product: bytes | None


def ended(step: str, outcome: Outcome, status: int) -> list[str]:
    """Return why a run did not end with `status`."""
    if outcome.status is None:
        return [f"{step}: the command did not run to an end: {outcome.stderr!r}"]
    if outcome.status < 0:
        return [f"{step}: signal {-outcome.status} ended the command"]
    if outcome.status != status:
        return [f"{step}: exit status {outcome.status}, not {status}: {outcome.stderr!r}"]
    return []


def judge_conversion(outcome: Outcome) -> list[str]:
    """Require the public conversion of the fixture to succeed with its CSV."""
    step = "conversion"
    if faults := ended(step, outcome, 0):
        return faults
    if not outcome.stderr.startswith(b"parquet -> csv, "):
        return [f"{step}: the report is {outcome.stderr!r}"]
    if outcome.product != PRODUCT:
        return [f"{step}: the product is {outcome.product!r}"]
    return []


def strings(value: object) -> set[str]:
    """Return every text of a JSON value, member names included."""
    if isinstance(value, str):
        return {value}
    if isinstance(value, dict):
        return set(value).union(*map(strings, value.values()))
    if isinstance(value, list):
        return set().union(*map(strings, value))
    return set()


def judge_discovery(outcome: Outcome) -> list[str]:
    """Require a discovery reply that lists no capability for a supplied definition."""
    step = "discovery"
    if faults := ended(step, outcome, 0):
        return faults
    try:
        reply = json.loads(outcome.product or b"")
    except ValueError:
        return [f"{step}: the reply is not JSON: {outcome.product!r}"]
    if not isinstance(reply, dict) or set(reply) != MEMBERS:
        found = sorted(reply) if isinstance(reply, dict) else reply
        return [f"{step}: the reply does not hold exactly the known members: {found}"]
    if not reply["routes"] or not reply["columnar"]:
        return [f"{step}: the reply lists no route or no columnar direction"]
    if SUPPLIED in strings(reply):
        return [f"{step}: the reply names {SUPPLIED}"]
    return []


def judge_unknown(outcome: Outcome) -> list[str]:
    """Require the refusal that the command gives for an endpoint it does not know."""
    step = "unknown endpoint"
    if faults := ended(step, outcome, 1):
        return faults
    expected = f"Error: unknown format {SUPPLIED}\n".encode()
    if outcome.stderr != expected or outcome.stdout:
        return [f"{step}: another refusal: {outcome.stderr!r} {outcome.stdout!r}"]
    if outcome.product is not None:
        return [f"{step}: the refused request left a product"]
    return []


JUDGES = dict(zip(STEPS, (judge_conversion, judge_discovery, judge_unknown)))


def judge(state: str, outcomes: dict[str, Outcome]) -> list[str]:
    """Return every reason that the runs do not show the case in `state`."""
    if state != "unmet":
        return [f"the state is `{state}`, and this build holds no run for a met case"]
    faults = []
    for step in STEPS:
        if step not in outcomes:
            faults.append(f"{step}: the step did not run")
        else:
            faults.extend(JUDGES[step](outcomes[step]))
    return faults


def run(command: list[str], product: Path) -> Outcome:
    """Run one command and read the file it was told to write."""
    try:
        done = subprocess.run(command, capture_output=True, timeout=120, check=False)
    except (OSError, subprocess.TimeoutExpired) as fault:
        return Outcome(None, b"", str(fault).encode(), None)
    content = product.read_bytes() if product.is_file() else None
    return Outcome(done.returncode, done.stdout, done.stderr, content)


def observe(binary: str, fixture: Path, work: Path) -> dict[str, Outcome]:
    """Run the three steps of an unmet case on one binary."""
    csv, reply, refused = work / "product.csv", work / "reply.json", work / "refused.csv"
    command = work / "discover.json"
    command.write_bytes(b'{"op":"discover"}')
    return {
        "conversion": run(
            [binary, "convert", "parquet", "csv", str(fixture), str(csv)], csv
        ),
        "discovery": run([binary, str(command), str(reply)], reply),
        "unknown endpoint": run(
            [binary, "convert", SUPPLIED, "csv", str(fixture), str(refused)], refused
        ),
    }


def check(root: Path, binary: Path) -> list[str]:
    """Return every failure of the cases of the register."""
    cases = tomllib.loads((root / CASES).read_text(encoding="utf-8")).get("case", [])
    if [case.get("id") for case in cases] != [PAGE_VERSIONS]:
        return [f"{CASES} must hold the one case {PAGE_VERSIONS}"]
    case = cases[0]
    fixture = root / case["fixture"]
    if not fixture.is_file():
        return [f"{PAGE_VERSIONS}: the fixture {case['fixture']} does not exist"]
    if hashlib.sha256(fixture.read_bytes()).hexdigest() != FIXTURE_SHA256:
        return [
            f"{PAGE_VERSIONS}: the fixture {case['fixture']} is not the file with a version 2 "
            f"data page that the case names"
        ]
    if not binary.is_file():
        return [f"{PAGE_VERSIONS}: the command {binary} is not built"]
    with tempfile.TemporaryDirectory() as work:
        outcomes = observe(str(binary), fixture, Path(work))
    return [f"{PAGE_VERSIONS}: {fault}" for fault in judge(case["state"], outcomes)]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    target = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
    parser.add_argument(
        "--binary", type=Path, default=target / "release" / "isotrip", help="the built command"
    )
    binary = parser.parse_args().binary.resolve()
    if failures := check(ROOT, binary):
        raise SystemExit("\n".join(failures))
    print(f"{PAGE_VERSIONS}: unmet, as the register states")


if __name__ == "__main__":
    main()
