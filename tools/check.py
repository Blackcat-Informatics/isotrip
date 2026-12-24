# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check the Rust workspace and staged prose from the repository root."""

import argparse
from collections import Counter, defaultdict
from pathlib import Path
import re
import subprocess
import tomllib


def documents() -> None:
    """Check changed prose against the exact staged files."""
    output = subprocess.check_output(
        ["git", "diff", "--cached", "--name-only", "--diff-filter=ACMR", "-z"]
    )
    suffixes = (".md", ".rs", ".py", ".rst", ".txt")
    files = [name for name in output.decode().split("\0") if name.endswith(suffixes)]
    if files:
        subprocess.run(["git", "diff", "--exit-code", "--", *files], check=True)
        subprocess.run(["prose-check", "--", *files], check=True)
    markdown = [name for name in files if name.endswith(".md")]
    if markdown:
        subprocess.run(["text-check", "--", *markdown], check=True)


def check_optimizations(root: Path) -> None:
    """Require one complete, indexed guide per library or binding package."""
    guides = {
        manifest.parent / "OPTIMIZATIONS.md"
        for directory in ("crates", "bindings")
        for name in ("Cargo.toml", "pyproject.toml")
        for manifest in (root / directory).glob(f"*/{name}")
        if manifest.is_file()
    }
    summary = root / "docs/HOW_TO_OPTIMIZE.md"
    if not summary.is_file():
        raise SystemExit(f"Missing {summary}")
    rows = Counter()
    for line in summary.read_text(encoding="utf-8").splitlines():
        row = line.strip()
        if not row.startswith("|") or row.startswith("| Package |") or not row.strip("| -:"):
            continue
        links = re.findall(r"\[[^]]+\]\(([^)]+)\)", row)
        if len(links) != 1:
            raise SystemExit(f"{summary} needs one guide link per package row: {row}")
        rows[links[0]] += 1

    problems = []
    for guide in sorted(guides):
        target = f"../{guide.relative_to(root).as_posix()}"
        if rows.pop(target, 0) != 1:
            problems.append(f"{summary} needs exactly one row linking {target}")
        if not guide.is_file():
            problems.append(f"Missing {guide}")
            continue
        sections = defaultdict(list)
        text = guide.read_text(encoding="utf-8")
        for section in re.split(r"^## ", text, flags=re.MULTILINE)[1:]:
            heading, _, body = section.partition("\n")
            sections[heading.strip()].append(body.strip())
        for name in ("Automatic", "Opt-in", "Maximum throughput", "Minimum memory", "Trade-offs"):
            if len(sections[name]) != 1 or not sections[name][0]:
                problems.append(f"{guide} needs one nonempty '## {name}' section")
    for target in sorted(rows):
        problems.append(f"{summary} links an unknown package guide: {target}")
    if problems:
        raise SystemExit("\n".join(problems))


def check_reasoner_free(package: str, tree: str) -> None:
    """Refuse a reasoner among the packages of one `cargo tree --prefix none` listing."""
    names = {line.split()[0] for line in tree.splitlines() if line.strip()}
    found = sorted(
        name for name in names
        if name in ("purrdf-datalog", "purrdf-entail") or "entailkit" in name
    )
    if found:
        raise SystemExit(f"{package} must not depend on {', '.join(found)}")


def check_codec_free(package: str, tree: str) -> None:
    """Refuse a physical columnar codec among the packages of one `cargo tree --prefix none` listing."""
    names = {line.split()[0] for line in tree.splitlines() if line.strip()}
    found = sorted(name for name in names if name in PHYSICAL_CODECS)
    if found:
        raise SystemExit(f"{package} must not depend on {', '.join(found)}")


# The document engine reaches physical files only through host functions, so a
# build without a host carries none of these packages.
PHYSICAL_CODECS = ("isotrip-columnar", "polars-arrow-format", "parquet-format-safe")


def workspace() -> None:
    """Check package guides, dependency isolation, lint inheritance and source size."""
    check_optimizations(Path("."))
    for package, checks in (
        ("isotrip-convert", (check_reasoner_free, check_codec_free)),
        ("isotrip", (check_reasoner_free,)),
    ):
        tree = subprocess.check_output([
            "cargo", "tree", "--locked", "--package", package, "--edges", "normal",
            "--target", "all", "--prefix", "none",
        ], text=True)
        for check in checks:
            check(package, tree)
    root = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))
    if root["workspace"]["lints"]["rust"].get("unsafe_code") != "forbid":
        raise SystemExit("Library packages must forbid unsafe_code")
    for member in root["workspace"]["members"]:
        manifest = Path(member) / "Cargo.toml"
        package = tomllib.loads(manifest.read_text(encoding="utf-8"))
        if package.get("lints") != {"workspace": True}:
            raise SystemExit(f"{manifest} must inherit workspace lints")
        for source in manifest.parent.rglob("*.rs"):
            if len(source.read_bytes().splitlines()) >= 5000:
                raise SystemExit(f"{source} must contain fewer than 5000 lines")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("check", choices=["documents", "workspace"])
    if parser.parse_args().check == "documents":
        documents()
    else:
        workspace()
