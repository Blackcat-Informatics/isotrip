# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Compare the conversion allocation probe with the figures that `benchmarks/README.md` states.

The document states the compiler, the target and the compiler flags for which its figures hold.
The comparison builds the probe with those flags, runs it and fails on any difference. Under
another compiler or target it refuses and compares nothing. `--refresh` measures under the
installed compiler and writes the settings and the table into the document.

The compiler is the one that `RUSTC` names, or `rustc` on the path, and the target is its host.
Cargo receives all three settings by name, so no other choice of the environment or of a Cargo
configuration reaches the build.

This is a measurement. No commit hook, merge gate or hosted job runs it.
"""

import argparse
import os
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent.parent
DOCUMENT = ROOT / "benchmarks" / "README.md"
PROBE = ("-p", "isotrip", "--example", "conversion_allocations")
# The flags of `make test`. Without `-C target-cpu` the code is that of the target's default CPU.
FLAGS = "-D warnings"
ENCODED_FLAGS = "CARGO_ENCODED_RUSTFLAGS"
SETTINGS = ("compiler", "target", "flags")
COUNTERS = ("allocation calls", "requested bytes", "retained bytes", "peak working bytes")
HEADER = "| Window | Allocation calls | Requested bytes | Retained bytes | Peak working bytes |"
RULE = "| --- | ---: | ---: | ---: | ---: |"
ROW = re.compile(r"\| `([a-z-]+ [a-z]+)` \| ([0-9,]+) \| ([0-9,]+) \| ([0-9,]+) \| ([0-9,]+) \|")
MEASURED = re.compile(
    r"(\S+ \S+) Measurement \{ allocations: (\d+), requested_bytes: (\d+), "
    r"retained_bytes: (\d+), peak_working_bytes: (\d+) \} [0-9a-f]{64}"
)

Figures = dict[str, tuple[int, ...]]


class Refused(Exception):
    """The comparison cannot be made: nothing was compared."""


def span(lines: list[str], first: str, inside) -> tuple[int, int]:
    """Return the lines after the one line that equals `first` for which `inside` holds."""
    starts = [index for index, line in enumerate(lines) if line == first]
    if len(starts) != 1:
        raise Refused(f"{DOCUMENT.name} holds {len(starts)} lines `{first}`; expected one")
    end = start = starts[0] + 1
    while end < len(lines) and inside(lines[end]):
        end += 1
    return start, end


def settings_span(lines: list[str]) -> tuple[int, int]:
    """Return the lines of the fenced block that states the settings."""
    return span(lines, "```text", lambda line: line != "```")


def table_span(lines: list[str]) -> tuple[int, int]:
    """Return the rows of the table of figures, after its header and its rule."""
    start, end = span(lines, HEADER, lambda line: line.startswith("|"))
    if lines[start : start + 1] != [RULE]:
        raise Refused(f"the table of figures in {DOCUMENT.name} lacks its rule `{RULE}`")
    return start + 1, end


def stated(document: str) -> tuple[dict[str, str], Figures]:
    """Return the settings and the figures that the document states."""
    lines = document.splitlines()
    start, end = settings_span(lines)
    settings = dict(line.split(": ", 1) for line in lines[start:end] if ": " in line)
    if tuple(settings) != SETTINGS or end - start != len(SETTINGS):
        raise Refused(f"the settings in {DOCUMENT.name} are not {', '.join(SETTINGS)} in order")
    start, end = table_span(lines)
    figures: Figures = {}
    for line in lines[start:end]:
        row = ROW.fullmatch(line)
        if row is None or row[1] in figures:
            raise Refused(f"not one row of four figures for one window: {line}")
        figures[row[1]] = tuple(int(cell.replace(",", "")) for cell in row.groups()[1:])
    return settings, figures


def measured(output: str) -> Figures:
    """Return the figures of each line that the probe wrote."""
    figures: Figures = {}
    for line in output.splitlines():
        match = MEASURED.fullmatch(line)
        if match is None or match[1] in figures:
            raise Refused(f"the probe wrote a line that is no single measurement: {line}")
        figures[match[1]] = tuple(int(number) for number in match.groups()[1:])
    return figures


def installed(version: str) -> dict[str, str]:
    """Return the compiler and the target from the output of `rustc -vV`."""
    fields = dict(line.split(": ", 1) for line in version.splitlines() if ": " in line)
    return {
        "compiler": f"rustc {fields['release']} ({fields['commit-hash'][:9]})",
        "target": fields["host"],
        "flags": FLAGS,
    }


def admit(settings: dict[str, str], present: dict[str, str]) -> None:
    """Refuse a comparison under settings other than the stated ones."""
    differs = [name for name in SETTINGS if settings[name] != present[name]]
    if differs:
        raise Refused(
            "the figures hold for "
            + ", ".join(f"{name} {settings[name]}" for name in SETTINGS)
            + "; here "
            + ", ".join(f"{name} is {present[name]}" for name in differs)
            + ". Nothing was compared. `make allocations-refresh` measures under these settings."
        )


def differences(before: Figures, after: Figures) -> list[str]:
    """Return one line for each window or figure that differs between two sets."""
    found = []
    for window in sorted(before.keys() | after.keys()):
        if window not in after:
            found.append(f"{window}: stated, and the probe does not write it")
        elif window not in before:
            found.append(f"{window}: the probe writes it, and it is not stated")
        else:
            found += [
                f"{window}: {name} {old:,} stated, {new:,} measured"
                for name, old, new in zip(COUNTERS, before[window], after[window])
                if old != new
            ]
    return found


def refreshed(document: str, settings: dict[str, str], figures: Figures) -> str:
    """Return the document with these settings and figures in place of the stated ones."""
    lines = document.splitlines()
    start, end = table_span(lines)
    lines[start:end] = [
        f"| `{window}` | " + " | ".join(f"{number:,}" for number in numbers) + " |"
        for window, numbers in figures.items()
    ]
    start, end = settings_span(lines)
    lines[start:end] = [f"{name}: {settings[name]}" for name in SETTINGS]
    return "\n".join(lines) + "\n"


def environment(compiler: str) -> dict[str, str]:
    """Return the environment in which Cargo builds with this compiler and the stated flags.

    Cargo reads `CARGO_ENCODED_RUSTFLAGS` ahead of `RUSTFLAGS`, so an inherited value goes.
    """
    inherited = {name: value for name, value in os.environ.items() if name != ENCODED_FLAGS}
    return inherited | {"RUSTC": compiler, "RUSTFLAGS": FLAGS}


def probe(compiler: str, target: str) -> str:
    """Build the probe with this compiler for this target, run it and return what it wrote."""
    with tempfile.TemporaryDirectory() as scratch:
        path = Path(scratch) / "allocations.txt"
        subprocess.run(
            ["cargo", "run", "--release", "--locked", "--target", target, *PROBE, "--", path],
            cwd=ROOT,
            env=environment(compiler),
            check=True,
        )
        return path.read_text()


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Compare the conversion allocation probe with the stated figures."
    )
    parser.add_argument(
        "--refresh", action="store_true", help="write the measured figures into the document"
    )
    arguments = parser.parse_args()
    document = DOCUMENT.read_text()
    compiler = os.environ.get("RUSTC") or "rustc"
    version = subprocess.check_output([compiler, "-vV"], cwd=ROOT, text=True)
    try:
        settings, figures = stated(document)
        present = installed(version)
        if not arguments.refresh:
            admit(settings, present)
        after = measured(probe(compiler, present["target"]))
    except Refused as refusal:
        raise SystemExit(f"allocations: {refusal}") from None
    found = differences(figures, after)
    name = DOCUMENT.relative_to(ROOT)
    for line in found:
        print(line)
    if arguments.refresh:
        DOCUMENT.write_text(refreshed(document, present, after))
        print(f"allocations: wrote {len(after)} windows into {name}")
    elif found:
        raise SystemExit(f"allocations: the probe differs from {name} as listed")
    else:
        print(f"allocations: {len(after)} windows agree with {name}")


if __name__ == "__main__":
    main()
