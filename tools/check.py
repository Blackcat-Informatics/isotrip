# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check the workspace, its outside packages, the format register and staged prose from the root.

The check `boundary` holds each file of an adapter package to its part, operation or binding.
"""

import argparse
from collections import Counter, defaultdict
from collections.abc import Iterable
from pathlib import Path
import re
import subprocess
import tomllib
from typing import NamedTuple

import boundary
import formats

# The root workspace, the host bindings and the conformance program. Each has a lockfile.
WORKSPACES = tuple(
    Path(directory) / "Cargo.toml" for directory in (".", "bindings", "conformance/identity")
)
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
# How the package names of PurRDF, EntailKit, isotrip, thin-rust and GMEOW Ontology begin.
OUR_NAMES = re.compile(r"(purrdf|entailkit|isotrip)(-.+)?|(thin-rust|gmeow)-.+")
# The marks of an entry in `deny.toml`. An entry marked `approved` approves a crate for the
# members under its `chosen by`. An entry marked `due for removal` or `inherited` approves nothing.
MARKS = ("approved", "due for removal", "inherited")
# The reason of an entry: a mark, a colon, then the clauses that hold in this order, each with
# package names separated by commas and the clauses separated by a semicolon.
CLAUSES = ("chosen by", "brought by", "through")
CLAUSE = re.compile(r"(chosen by|brought by|through) ([A-Za-z0-9_-]+(?:, [A-Za-z0-9_-]+)*)")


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


# The PurRDF packages that the typed model may still resolve. Each is a
# helper that holds no RDF. `purrdf-hash` gives error inspection and macros.
# `purrdf-lex` gives storage accounting and byte scanning.
# `purrdf-xsd` gives `wide::gcd`, with which a
# layout tests two strided fields for overlap, and `rfc3339::parse`,
# `rfc3339::parse_date` and `rfc3339::parse_time` with `LeapSecond` and
# `Separator`, with which the TOML parser checks a date or time. Every other
# package named `purrdf` or starting with `purrdf-` is a package of the RDF
# model.
MODEL_PURRDF_PACKAGES = frozenset({"purrdf-hash", "purrdf-lex", "purrdf-xsd"})

# Check the model separately from the settings program and its structural codecs.
MODEL_PACKAGE = "isotrip-value"
MODEL_PROGRAM = Path("crates/isotrip-tree/examples/settings.rs")


def check_model_stands_alone(tree: str) -> None:
    """Refuse a package of the RDF model among the normal dependencies of the model.

    `tree` is one `cargo tree --prefix none` listing of the settings program,
    which names the model package itself; a listing without it is refused.
    """
    names = {line.split()[0] for line in tree.splitlines() if line.strip()}
    if MODEL_PACKAGE not in names:
        raise SystemExit(f"the dependency listing of {MODEL_PACKAGE} does not name it")
    found = sorted(
        name for name in names
        if (name == "purrdf" or name.startswith("purrdf-"))
        and name not in MODEL_PURRDF_PACKAGES
    )
    if found:
        raise SystemExit(
            f"{MODEL_PACKAGE} must stand without RDF but resolves {', '.join(found)}"
        )


def check_structural(package: str, tree: str) -> None:
    """Keep the format compiler and table operations independent of semantic interpretations."""
    names = {line.split()[0] for line in tree.splitlines() if line.strip()}
    if package not in names:
        raise SystemExit(f"the dependency listing of {package} does not name it")
    forbidden = {"isotrip-model", "isotrip-profile", "isotrip-rdf", "isotrip-exchange"}
    found = sorted(name for name in names if name in forbidden or (
        (name == "purrdf" or name.startswith("purrdf-")) and name not in MODEL_PURRDF_PACKAGES
    ))
    if found:
        raise SystemExit(f"{package} must stand without RDF but resolves {', '.join(found)}")


def check_codec_free(package: str, tree: str) -> None:
    """Refuse a physical columnar codec among the packages of one `cargo tree --prefix none` listing."""
    names = {line.split()[0] for line in tree.splitlines() if line.strip()}
    found = sorted(name for name in names if name in PHYSICAL_CODECS)
    if found:
        raise SystemExit(f"{package} must not depend on {', '.join(found)}")


# The document engine reaches physical files only through host functions, so a
# build without a host carries no package that decodes them.
PHYSICAL_CODECS = ("isotrip-columnar",)


def workspace() -> None:
    """Check package guides, dependency isolation, lint inheritance and source size."""
    check_optimizations(Path("."))
    if not MODEL_PROGRAM.is_file():
        raise SystemExit(f"Missing {MODEL_PROGRAM}")
    check_model_stands_alone(subprocess.check_output([
        "cargo", "tree", "--locked", "--package", MODEL_PACKAGE, "--edges", "normal",
        "--target", "all", "--prefix", "none",
    ], text=True))
    for package, checks in (
        ("isotrip-format", (check_reasoner_free, check_structural, check_codec_free)),
        ("isotrip-columnar", (check_reasoner_free, check_structural)),
        ("isotrip-outline", (check_reasoner_free, check_structural, check_codec_free)),
        ("isotrip-parts", (check_reasoner_free, check_structural, check_codec_free)),
        ("isotrip-matrix", (check_reasoner_free, check_structural, check_codec_free)),
        ("isotrip-events", (check_reasoner_free, check_structural, check_codec_free)),
        ("isotrip-tree", (check_reasoner_free, check_structural, check_codec_free)),
        ("isotrip-octets", (check_reasoner_free, check_structural, check_codec_free)),
        ("isotrip-exchange", (check_reasoner_free, check_codec_free)),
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


def package_kind(package: dict, members: set[tuple[str, str]]) -> str:
    """Classify a lockfile package as a `member`, one of our `own` published crates, or `outside`.

    A package without a source is a member when one of the three workspaces holds a package of
    its name and version. A lockfile cannot hold two path packages of one name and version.
    A package from crates.io is one of our own when its whole name matches `OUR_NAMES`: a
    package of PurRDF, thin-rust, EntailKit, GMEOW Ontology or isotrip. Every other package is
    outside, whatever its name, so a path or Git package that is named like one of ours is
    outside. crates.io reserves no beginning of a name, so the second rule holds only while
    each project alone publishes under its own. A package of ours whose name begins otherwise
    counts as outside.
    """
    if "source" not in package:
        return "member" if (package["name"], package["version"]) in members else "outside"
    own = package["source"] == CRATES_IO and OUR_NAMES.fullmatch(package["name"]) is not None
    return "own" if own else "outside"


def load(path: Path) -> dict:
    """Read one TOML file."""
    return tomllib.loads(path.read_text(encoding="utf-8"))


def workspace_members(manifest: Path) -> set[tuple[str, str]]:
    """Return the name and version of each package that one workspace manifest holds."""
    root = load(manifest)
    packages = [root] if "package" in root else []
    for member in root["workspace"].get("members", []):
        packages.append(load(manifest.parent / member / "Cargo.toml"))
    shared = root["workspace"].get("package", {}).get("version")
    members = set()
    for package in packages:
        name, version = package["package"]["name"], package["package"]["version"]
        members.add((name, shared if version == {"workspace": True} else version))
    return members


class Entry(NamedTuple):
    """Why an outside package is in a lockfile: its mark and the packages that its clauses name."""

    mark: str
    chosen: frozenset[str]
    brought: frozenset[str]
    through: frozenset[str]


def parse_reason(reason: str) -> Entry:
    """Read the reason of an entry, or raise ValueError that names the fault."""
    mark, colon, rest = reason.partition(": ")
    if mark not in MARKS:
        raise ValueError(f"the mark `{mark}` is none of {', '.join(MARKS)}")
    clauses = [CLAUSE.fullmatch(clause) for clause in rest.split("; ")] if colon else [None]
    order = [clause[1] for clause in clauses if clause]
    if None in clauses or order != sorted(set(order), key=CLAUSES.index):
        raise ValueError(
            "the reason is not `MARK: chosen by NAME, NAME; brought by NAME, NAME; through NAME, "
            "NAME`, with only the clauses that hold, once each and in this order"
        )
    names = {clause[1]: frozenset(clause[2].split(", ")) for clause in clauses}
    entry = Entry(mark, *(names.get(clause, frozenset()) for clause in CLAUSES))
    if mark == "inherited" and entry.chosen:
        raise ValueError("an inherited entry has no `chosen by` clause")
    if mark == "inherited" and not entry.through:
        raise ValueError("an inherited entry needs a `through` clause")
    if mark != "inherited" and not (entry.chosen or entry.brought):
        raise ValueError(f"an entry marked {mark} needs a `chosen by` or a `brought by` clause")
    return entry


def listed_outside(deny: dict) -> dict[str, Entry]:
    """Return the entry of each outside package that `deny.toml` lists."""
    listed = {}
    faults = []
    for item in deny["bans"].get("features", []):
        name = item.get("crate")
        if name is None or name in listed:
            faults.append(f"deny.toml: an outside package needs one entry with a `crate`: {item}")
            continue
        for key in sorted(set(item) - {"crate", "reason"}):
            faults.append(
                f"deny.toml: the entry of {name} has the key `{key}`, and an entry has the keys "
                f"`crate` and `reason` only, so that it restricts no feature. Remove `{key}`."
            )
        try:
            listed[name] = parse_reason(item.get("reason", ""))
        except ValueError as fault:
            faults.append(f"deny.toml: the entry of {name}: {fault}.")
    if faults:
        raise SystemExit("\n".join(faults))
    return listed


Key = tuple[str, str, str]


def package_key(package: dict) -> Key:
    """Identify a lockfile package by its name, its version and its source."""
    return package["name"], package["version"], package.get("source", "")


def dependency_key(dependency: str, keys: Iterable[Key], lockfile: str) -> Key:
    """Return the package of a lockfile that one of its dependency strings names.

    Cargo writes `name`, `name version` or `name version (source)`, with as little as tells
    the package apart, and writes no source for a path package. Where the source is omitted
    and several packages remain, the one without a source is meant.

    Raises `SystemExit` when the string names no one package of the lockfile.
    """
    name, _, rest = dependency.partition(" ")
    version, _, source = rest.partition(" ")
    found = [key for key in keys if key[0] == name and version in ("", key[1])]
    if source:
        bare = source.strip("()").partition("#")[0]
        found = [key for key in found if key[2].partition("#")[0] == bare]
    elif len(found) > 1:
        found = [key for key in found if not key[2]]
    if len(found) != 1:
        raise SystemExit(
            f"{lockfile}: the dependency `{dependency}` names no one package of the lockfile. "
            f"Restore the lockfile with Cargo."
        )
    return found[0]


def names(keys: Iterable[Key]) -> set[str]:
    """Return the names of lockfile packages."""
    return {key[0] for key in keys}


def chain(key: Key, users: dict[Key, set[Key]], roots: set[Key]) -> str:
    """Return the shortest chain of dependencies from a workspace member to one package."""
    paths = [[key]]
    seen = {key}
    for path in paths:
        if path[0] in roots:
            return " -> ".join(step[0] for step in path)
        for user in sorted(users[path[0]] - seen):
            seen.add(user)
            paths.append([user, *path])
    return key[0]


def entering(key: Key, users: dict[Key, set[Key]], kinds: dict[Key, str]) -> set[str]:
    """Return our own published crates that bring a package by a path of outside packages.

    A direct dependency counts. The path ends at the first own crate, and a member does not
    count, because no member is published.
    """
    found = set()
    seen = {key}
    todo = [key]
    while todo:
        for user in users[todo.pop()] - seen:
            seen.add(user)
            if kinds[user] == "own":
                found.add(user[0])
            elif kinds[user] == "outside":
                todo.append(user)
    return found


def check_entry(name: str, entry: Entry, listed: dict[str, Entry], facts: dict) -> list[str]:
    """Return the faults of one entry whose package a lockfile holds."""
    problems = []
    for member in sorted(entry.chosen - facts["chosen"]):
        problems.append(
            f"deny.toml names {member} under `chosen by` in the entry of {name}, but no "
            f"lockfile shows the member {member} depending on {name} directly. Remove "
            f"{member} from `chosen by`."
        )
    for package in sorted(entry.brought):
        other = listed.get(package)
        if other is None or other.mark != entry.mark:
            problems.append(
                f"deny.toml names {package} under `brought by` in the entry of {name}, but "
                f"{package} is not an outside package with an entry marked {entry.mark}. Remove "
                f"{package} from `brought by`."
            )
        elif package not in facts["dependents"]:
            problems.append(
                f"deny.toml names {package} under `brought by` in the entry of {name}, but no "
                f"lockfile shows {package} depending on {name} directly. Remove {package} from "
                f"`brought by`."
            )
    for crate in sorted(entry.through - facts["through"]):
        problems.append(
            f"deny.toml names {crate} under `through` in the entry of {name}, but no lockfile "
            f"shows {crate} bringing {name} by a path of outside packages. Remove {crate} from "
            f"`through`."
        )
    for crate in sorted(facts["through"] - entry.through):
        problems.append(
            f"The entry of {name} in deny.toml does not name {crate} under `through`, and a "
            f"lockfile shows {crate} bringing {name} by a path of outside packages. Add "
            f"{crate} to `through`."
        )
    return problems


def check_outside(
    listed: dict[str, Entry], lockfiles: dict[str, list[dict]], members: set[tuple[str, str]]
) -> None:
    """Refuse an unlisted outside package, a false entry and an unlisted direct dependency.

    A member of a workspace may depend directly on an outside package only where the entry of
    that package names the member under `chosen by`. An entry stays true: each member under
    `chosen by` and each package under `brought by` depends on the package directly in a
    lockfile, `brought by` names only outside packages with the same mark, and `through` names
    exactly the own crates that `entering` finds over the lockfiles together. The dependencies
    join packages, not names, so that a package of ours neither hides nor lends its users to
    an outside package of its name; an entry gathers the facts of the outside packages of
    its name. A package without a source that has the name of a member at another version is
    outside, and its refusal adds that the lockfile may be out of date.
    """
    problems = []
    member_names = {name for name, _ in members}
    facts = defaultdict(lambda: {"dependents": set(), "chosen": set(), "through": set()})
    for lockfile, packages in lockfiles.items():
        kinds = {package_key(package): package_kind(package, members) for package in packages}
        users = defaultdict(set)
        for package in packages:
            for dependency in package.get("dependencies", []):
                users[dependency_key(dependency, kinds, lockfile)].add(package_key(package))
        local = {key for key, kind in kinds.items() if kind == "member"}
        for key, kind in kinds.items():
            if kind != "outside":
                continue
            name = key[0]
            fact = facts[name]
            fact["dependents"] |= names(users[key])
            fact["chosen"] |= names(users[key] & local)
            fact["through"] |= entering(key, users, kinds)
            entry = listed.get(name)
            if entry is None:
                stale = ""
                if not key[2] and name in member_names:
                    stale = (
                        f" Where {name} is the member at another version, the lockfile is out "
                        f"of date: update it with Cargo."
                    )
                problems.append(
                    f"{lockfile} holds the outside package {name} {key[1]}, which deny.toml "
                    f"does not list. It arrives by {chain(key, users, local)}. Remove the "
                    f"dependency that brings it, or name {name} in deny.toml and state its "
                    f"approval in the pull request.{stale}"
                )
                continue
            for member in sorted(names(users[key] & local) - entry.chosen):
                problems.append(
                    f"{lockfile}: {member} depends directly on the outside package {name}, and "
                    f"the entry of {name} in deny.toml does not name {member} under `chosen by`. "
                    f"Remove the dependency, or name {member} there and state the approval of "
                    f"the dependency in the pull request."
                )
    for name, entry in sorted(listed.items()):
        if name in facts:
            problems.extend(check_entry(name, entry, listed, facts[name]))
        else:
            problems.append(
                f"deny.toml lists {name}, which no lockfile holds as an outside package. "
                f"Remove its entry."
            )
    if problems:
        raise SystemExit("\n".join(problems))


def outside() -> None:
    """Check the three lockfiles against the outside packages that `deny.toml` lists."""
    members = set().union(*(workspace_members(manifest) for manifest in WORKSPACES))
    lockfiles = {
        lockfile.as_posix(): load(lockfile)["package"]
        for lockfile in (manifest.with_name("Cargo.lock") for manifest in WORKSPACES)
    }
    check_outside(listed_outside(load(Path("deny.toml"))), lockfiles, members)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    checks = {"documents": documents, "workspace": workspace, "outside": outside,
              "formats": formats.run_check, "boundary": boundary.run_check}
    parser.add_argument("check", choices=checks)
    checks[parser.parse_args().check]()
