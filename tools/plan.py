# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Plan the hosted jobs from the changed paths and judge their results."""

import argparse
from collections.abc import Iterable, Mapping
import json
import os
from pathlib import PurePosixPath
import subprocess
from typing import Any

# Markdown that a job reads. The workspace gate reads every optimization guide and their summary,
# the identity test includes the climate example, a release test packs the README of the
# command, and the Markdown tests include the specification of their crate and two fixtures.
# A format test includes the formats specification, which states the portable preset.
# The format guard compares the generated document of the format register and counts the
# anchor of each route row in the document that defines the route.
GUIDE = "OPTIMIZATIONS.md"
INPUT_NAMES = {GUIDE, "LICENSING.md", "THIRD-PARTY-NOTICES.md", "publisher.md", "study.md"}
READ = frozenset({
    "adapters/README.md",
    "adapters/columnar.md",
    "bindings/cli/README.md",
    "crates/README.md",
    "crates/isotrip-markdown/SPEC.md",
    "crates/isotrip-markdown/tests/fixtures/README.md",
    "crates/isotrip-markdown/tests/fixtures/field-guide.md",
    "crates/isotrip-radio/README.md",
    "docs/HOW_TO_OPTIMIZE.md",
    "docs/architecture/README.md",
    "docs/architecture/format-register/README.md",
    "docs/capabilities/README.md",
    "examples/climate.md",
    "examples/format-spec/README.md",
    "integrations/README.md",
    "spec/README.md",
    "spec/fidelity/isotrip-fidelity-0.3.md",
    "spec/formats/README.md",
    "spec/loss-ledger/README.md",
    "spec/profiles/README.md",
    "spec/protocol/isotrip-specification-0.3.md",
})


def document(path: str) -> bool:
    """Return whether `path` is Markdown that no job builds or reads."""
    name = PurePosixPath(path)
    return name.suffix == ".md" and name.name not in INPUT_NAMES and path not in READ


def changed(base: str, head: str = "HEAD") -> list[str]:
    """Return every path that differs between two trees, with both names of a rename."""
    output = subprocess.check_output(
        ["git", "diff", "--name-only", "--no-renames", "-z", base, head]
    )
    return [os.fsdecode(name) for name in output.split(b"\0") if name]


def plan(paths: Iterable[str] | None) -> dict[str, bool]:
    """Return each group of paths with whether its jobs run. `None` plans every group.

    A group is one output of the planning job. `code` holds every path but a document.
    """
    return {"code": paths is None or not all(document(path) for path in paths)}


def verdict(needs: Mapping[str, Mapping[str, Any]], gates: Mapping[str, str]) -> list[str]:
    """Return what stops the run, given each needed job and the group that gates it.

    The planning job must succeed. Every other job passes when it succeeded and its group was
    planned, or when it was skipped and its group was not planned.
    """
    planning = needs.get("plan", {})
    stops = [] if planning.get("result") == "success" else [f"plan: {planning.get('result')}"]
    outputs = planning.get("outputs") or {}
    for job in sorted((needs.keys() | gates.keys()) - {"plan"}):
        if job not in needs or job not in gates:
            stops.append(f"{job}: the needed jobs and the gated jobs differ")
            continue
        result, planned = needs[job].get("result"), outputs.get(gates[job])
        if (result, planned) not in (("success", "true"), ("skipped", "false")):
            stops.append(f"{job}: {result} with {gates[job]}={planned}")
    return stops


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("all", help="plan every group")
    paths = commands.add_parser("paths", help="plan the groups from the paths changed since BASE")
    paths.add_argument("base")
    result = commands.add_parser(
        "result", help="judge the needed jobs in the environment variable NEEDS"
    )
    result.add_argument("gates", nargs="+", metavar="JOB=GROUP")
    arguments = parser.parse_args()
    if arguments.command == "result":
        gates = dict(gate.split("=", 1) for gate in arguments.gates)
        if stops := verdict(json.loads(os.environ["NEEDS"]), gates):
            raise SystemExit("\n".join(stops))
        return
    groups = plan(None if arguments.command == "all" else changed(arguments.base))
    for group, runs in groups.items():
        print(f"{group}={'true' if runs else 'false'}")


if __name__ == "__main__":
    main()
