# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Guard the boundary between the operations and the bindings of each adapter package.

`docs/architecture/boundary.toml` lists the files of each part. An operation file names no
isotrip package and no item of its own package outside the operation modules, and it gives
`crate` no second name. A binding file holds no byte literal, byte string, hexadecimal integer,
array of integer literals, left shift of an integer literal or conversion between bytes and
integers. The check reads the source files that the name scan of `formats` reads, without comments
and inline test modules, and it judges no content of a string or character literal.

The check does not see a decimal offset under a constant name, a spelling in a string literal,
or a literal that arrives from the operation.
"""

from pathlib import Path
import re
import tomllib

import formats

ROOT = Path(__file__).resolve().parents[1]
LIST = "docs/architecture/boundary.toml"
PACKAGE_HEADER = re.compile(r"""\s*\[\[\s*(?:package|"package"|'package')\s*\]\]\s*(?:#.*)?""")

# In comment-free Rust code: each string and character literal. A lifetime such as `'a` has no
# closing quote after one character, so it is no match.
LITERAL = re.compile(
    r"""(?<![A-Za-z0-9_])(?P<raw>[bc]?r)(?P<hashes>\#*)"[\s\S]*?"(?P=hashes)"""
    r"""|(?:(?<![A-Za-z0-9_])(?P<prefix>[bc]))?"""
    r"""(?:(?P<string>"(?:\\[\s\S]|[^"\\])*")|'(?:\\[^\n][^'\n]*|[^'\\\n])')"""
)

# What an operation file holds no match of.
ISOTRIP_NAME = re.compile(r"\bisotrip_\w*")
# A path from the crate root: its segments up to a brace or a glob, or the brace itself.
CRATE_PATH = re.compile(r"\bcrate\s*::\s*(\{|\w+(?:\s*::\s*\w+)*)")
# The leading `super` segments of a path, up to its next segment or its second name.
SUPER_CHAIN = re.compile(r"\bsuper\b(?:\s*::\s*super\b)*(?=\s*::|\s+as\b)")
# An import with a group. A `super` inside the group continues the path before the brace.
IMPORT_OR_CLIMB = re.compile(r"\buse\b\s*([^;{]*\{[^;]*\})\s*;|" + SUPER_CHAIN.pattern)
# A second name for the crate root. A path through it does not show `crate::`.
ROOT_ALIAS = re.compile(r"\bcrate\s+as\b|\bextern\s+crate\s+self\b")
BLOCK = re.compile(r"(?P<module>\bmod\s+(?:r#)?\w+\s*\{)|(?P<open>\{)|(?P<close>\})")

# An integer literal that is no tuple field: no single `.` stands before it.
INTEGER = (
    r"(?<![A-Za-z0-9_])(?<!(?<!\.)\.)"
    r"(?:0x[0-9A-Fa-f_]+|0o[0-7_]+|0b[01_]+|[0-9][0-9_]*)"
    r"(?:[iu](?:8|16|32|64|128|size))?(?![A-Za-z0-9_])"
)
# What a binding file holds no match of, beside byte literals and byte strings.
BINDING_RULES = (
    ("a hexadecimal integer", re.compile(r"(?<![A-Za-z0-9_])0x[0-9A-Fa-f_]+")),
    (
        "an array of integer literals",
        re.compile(rf"\[\s*-?\s*{INTEGER}(?:\s*,\s*-?\s*{INTEGER})+\s*,?\s*\]"),
    ),
    # A left shift of a literal builds a flag bit. A right shift is left to review, because
    # `>>` also closes two lists of generic arguments.
    ("a left shift of an integer literal", re.compile(rf"{INTEGER}\s*<<")),
    (
        "a conversion between bytes and integers",
        re.compile(r"\b(?:from|to)_(?:le|be|ne)_bytes\b"),
    ),
)


def blank_literals(code: str) -> str:
    """Return code with the content of each literal blanked. Positions and lines stay."""
    return LITERAL.sub(lambda found: '"' + re.sub(r"[^\n]", " ", found[0][1:-1]) + '"', code)


def module_path(name: str) -> list[str]:
    """Return the module path of a file or a directory, named from the package directory."""
    parts = name.removesuffix("/").removesuffix(".rs").split("/")[1:]
    return parts[:-1] if parts[-1:] == ["mod"] else parts


def inline_depth(code: str, end: int) -> int:
    """Return how many inline modules of blanked code enclose the position `end`."""
    blocks = []
    for found in BLOCK.finditer(code, 0, end):
        if found["close"]:
            if blocks:
                blocks.pop()
        else:
            blocks.append(found["module"] is not None)
    return sum(blocks)


def use_paths(tree: str) -> list[str]:
    """Return each path of a use tree of blanked code, with its groups expanded."""
    head, brace, rest = tree.partition("{")
    if not brace:
        return [tree]
    paths, start, level = [], 0, 0
    body = rest[: rest.rindex("}")] + ","
    for place, mark in enumerate(body):
        if mark == "," and level == 0:
            paths.extend(use_paths(head + body[start:place]))
            start = place + 1
        level += (mark == "{") - (mark == "}")
    return paths


def climbs(blanked: str) -> list[tuple[int, int]]:
    """Count the longest climb in each grouped import and each other path once."""
    chains = []
    for found in IMPORT_OR_CLIMB.finditer(blanked):
        if found[1] is None:
            depth = found[0].count("super")
        else:
            depths = (
                chain[0].count("super")
                for path in use_paths(found[1])
                for chain in SUPER_CHAIN.finditer(path)
            )
            depth = max(depths, default=0)
        if depth:
            chains.append((found.start(), depth))
    return chains


def operation_faults(
    code: str, name: str, entry: str, modules: list[list[str]]
) -> list[tuple[int, str]]:
    """Return the position and the fault of each place where an operation file leaves its part.

    `name` is the file and `entry` the operation entry that covers it, both from the package
    directory. `modules` are the module paths of the operation entries of the package.
    """
    blanked = blank_literals(code)
    faults = [
        (found.start(), f"the operation names the isotrip package `{found[0]}`")
        for found in ISOTRIP_NAME.finditer(blanked)
    ]
    for found in CRATE_PATH.finditer(blanked):
        segments = re.split(r"\s*::\s*", found[1])
        if found[1] == "{":
            faults.append((found.start(), "the operation imports from `crate::{`"))
        elif not any(segments[: len(module)] == module for module in modules):
            faults.append(
                (found.start(), f"the operation reaches `crate::{'::'.join(segments)}`")
            )
    height = len(module_path(name)) - len(module_path(entry))
    faults.extend(
        (start, f"`super` climbs above the operation entry `{entry}`")
        for start, count in climbs(blanked)
        if count > height + inline_depth(blanked, start)
    )
    faults.extend(
        (found.start(), "the operation gives `crate` another name")
        for found in ROOT_ALIAS.finditer(blanked)
    )
    return faults


def binding_faults(code: str) -> list[tuple[int, str]]:
    """Return the position and the fault of each literal or conversion of a format in a binding."""
    faults = []
    for found in LITERAL.finditer(code):
        if (found["prefix"] or found["raw"] or "").startswith("b"):
            is_string = found["raw"] or found["string"]
            kind = "a byte string" if is_string else "a byte literal"
            faults.append((found.start(), f"the binding holds {kind}"))
    blanked = blank_literals(code)
    for kind, pattern in BINDING_RULES:
        faults.extend(
            (found.start(), f"the binding holds {kind}") for found in pattern.finditer(blanked)
        )
    return faults


def covers(entry: str, name: str) -> bool:
    """Tell whether an entry of the list covers a file."""
    return name.startswith(entry) if entry.endswith("/") else name == entry


def check_package(root: Path, scan: dict, package: dict, place: str) -> list[str]:
    """Return every failure of one package. `place` identifies its table in the list."""
    path = package["path"]
    directory = root / path
    if not directory.is_dir():
        return [f"{place}: the package path `{path}` does not exist"]
    found = (
        file.relative_to(directory).as_posix()
        for file in (directory / "src").rglob("*.rs")
        if file.is_file()
    )
    sources = sorted(name for name in found if formats.reads(scan, f"{path}/{name}"))
    operation, binding = package.get("operation", []), package.get("binding", [])
    failures = [
        f"{place}: the entry `{entry}` of {path} covers no source file"
        for entry in operation + binding
        if not any(covers(entry, name) for name in sources)
    ]
    modules = [module_path(entry) for entry in operation]
    for name in sources:
        operated = [entry for entry in operation if covers(entry, name)]
        bound = any(covers(entry, name) for entry in binding)
        if not operated and not bound:
            failures.append(f"{path}/{name}:1: no entry of {LIST} covers the file")
            continue
        if operated and bound:
            failures.append(f"{path}/{name}:1: both lists of {LIST} cover the file")
        code = formats.code_of(directory / name)
        faults = binding_faults(code) if bound else []
        if operated:
            faults += operation_faults(code, name, operated[0], modules)
        for position, fault in sorted(faults):
            line = code.count("\n", 0, position) + 1
            failures.append(f"{path}/{name}:{line}: {fault}")
    return failures


def check(root: Path) -> list[str]:
    """Return every failure of the listed packages of the tree at `root`."""
    scan = formats.read_toml(root / formats.REGISTER / "scope.toml")["scan"]
    source = (root / LIST).read_text(encoding="utf-8")
    packages = tomllib.loads(source).get("package", [])
    # Only the parser determines which packages to check. Header lines locate
    # diagnostics when the list uses one table per package.
    tables = [
        number
        for number, line in enumerate(source.splitlines(), 1)
        if PACKAGE_HEADER.fullmatch(line)
    ]
    failures = []
    for index, package in enumerate(packages):
        if len(tables) == len(packages):
            place = f"{LIST}:{tables[index]}"
        else:
            place = f"{LIST} package {index + 1}"
        failures += check_package(root, scan, package, place)
    return failures


def run_check(root: Path = ROOT) -> None:
    """Print every failure of the boundary and exit with a failing status."""
    if failures := check(root):
        raise SystemExit("\n".join(failures))
