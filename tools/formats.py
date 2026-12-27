# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Guard the format register, which records each place where code names or fixes a format."""

import argparse
from collections import Counter
from collections.abc import Iterator
from fnmatch import fnmatchcase
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import tokenize
import tomllib

ROOT = Path(__file__).resolve().parents[1]
REGISTER = "docs/architecture/format-register"
# The generated document of the register.
DOCUMENT = "docs/architecture/format-register/README.md"
# The SHA-256 of `baseline.toml`.
BASELINE_SHA256 = "63acc7c99fc414031d8f5c9185a0e52444d1fe61f7805af31a870112fad1aaf0"

# The files of anchored rows: the file name and the name of its table.
ROW_FILES = {
    "directions.toml": "direction",
    "limits.toml": "limit",
    "selectors.toml": "selector",
    "routes.toml": "route",
}
TABLES = {**ROW_FILES, "names.toml": "name", "cases.toml": "case"}
ANCHOR_FIELDS = ("id", "path", "anchor", "count", "state", "note")
EXTRA_FIELDS = {
    "direction": ("format", "edition", "direction", "model"),
    "limit": ("class", "quantity", "value"),
    "selector": ("kind",),
    "route": (),
}
# A direction of a document that isotrip itself defines states `own`.
OPTIONAL_FIELDS = {
    "direction": ("own", "case"), "limit": ("case",), "selector": ("case",), "route": ("case",),
}
OWN = ("format", "invariant")
CLASSES = ("policy", "invariant", "accounting")
KINDS = ("table", "dispatch", "default", "entry", "refusal", "policy")
ROW_ID = re.compile(r"[a-z]+:[^\s:A-Z]+:[^\sA-Z]+")

# Comments are removed with these; each alternative that is not a comment is a literal to keep.
RUST_LEXEMES = re.compile(
    r"""(?P<line>//[^\n]*)|(?P<block>/\*)"""
    r"""|(?<![A-Za-z0-9_])[bc]?r(?P<hashes>\#*)"[\s\S]*?"(?P=hashes)"""
    r"""|"(?:\\[\s\S]|[^"\\])*"|'(?:\\[^\n][^'\n]*|[^'\\\n])'"""
)
C_LEXEMES = re.compile(
    r"""(?P<line>//[^\n]*)|(?P<block>/\*)|"(?:\\[\s\S]|[^"\\\n])*"|'(?:\\[\s\S]|[^'\\\n])*'"""
)
# A slash starts a regular expression literal only after the word `return` or one of the
# listed characters, with white space of any length between them. A property named `return`
# is not that word. A bracket in such a literal always opens a class, so each text matches
# in one way only.
JS_LEXEMES = re.compile(
    r"""(?P<line>//[^\n]*)|(?P<block>/\*)|"(?:\\[\s\S]|[^"\\\n])*"|'(?:\\[\s\S]|[^'\\\n])*'"""
    r"""|`(?:\\[\s\S]|[^`\\])*`"""
    r"""|(?:[(,=:\[!&|?{};]|(?<![A-Za-z0-9_$.])return(?![A-Za-z0-9_$]))[ \t\r\n]*"""
    r"""/(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\n*\[])(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\n\[])*/"""
)
COMMENT_SYNTAX = {
    ".rs": RUST_LEXEMES,
    ".c": C_LEXEMES,
    ".h": C_LEXEMES,
    ".js": JS_LEXEMES,
    ".mjs": JS_LEXEMES,
    ".ts": JS_LEXEMES,
    ".mts": JS_LEXEMES,
}
TEST_MODULE = re.compile(
    r"^[ \t]*#\[cfg\(test\)\]\n(?:[ \t]*\n)*[ \t]*(?:pub(?:\([^)]*\))? )?mod \w+\s*\{", re.M
)
# In comment-free Rust code: a literal to step over, or a brace.
RUST_BLOCK = re.compile(
    r"""(?<![A-Za-z0-9_])[bc]?r(?P<hashes>\#*)"[\s\S]*?"(?P=hashes)"""
    r"""|"(?:\\[\s\S]|[^"\\])*"|'(?:\\[^\n][^'\n]*|[^'\\\n])'|(?P<brace>[{}])"""
)
# The scheme and the host of a URL are left out, since a host is no format name.
URL = re.compile(r"""(?<![A-Za-z0-9_])https?://[^\s"'`/?#]*""")
WORD = re.compile(r"[A-Z]+(?![a-z])|[A-Z][a-z]+|[a-z]+|[0-9]+")


def strip_comments(text: str, suffix: str) -> str:
    """Return source text without its comments, or a document as it stands.

    String literals stay whole and every line break stays in place.
    """
    if suffix in (".py", ".pyi"):
        return strip_python_comments(text)
    lexemes = COMMENT_SYNTAX.get(suffix)
    if lexemes is None:
        return text
    kept, start, position = [], 0, 0
    while found := lexemes.search(text, position):
        position = found.end()
        if found["line"] is not None:
            kept.append(text[start:found.start()])
            start = position
        elif found["block"] is not None:
            depth = 1
            while depth and position < len(text):
                if text.startswith("*/", position):
                    depth, position = depth - 1, position + 2
                elif suffix == ".rs" and text.startswith("/*", position):
                    depth, position = depth + 1, position + 2
                else:
                    position += 1
            kept.append(text[start:found.start()])
            kept.append(" " + "\n" * text.count("\n", found.start(), position))
            start = position
    kept.append(text[start:])
    return "".join(kept)


def strip_test_modules(code: str) -> str:
    """Return comment-free Rust code without the body of each inline module under `#[cfg(test)]`.

    Code that follows such a module stays, and every line break stays in place. A module whose
    closing brace is not found stays whole, so that its names count. The text of a literal opens
    no module.
    """
    blank = lambda found: found[0] if found["brace"] else re.sub(r"[^\n]", " ", found[0])
    masked = RUST_BLOCK.sub(blank, code)
    kept, start = [], 0
    while module := TEST_MODULE.search(masked, start):
        depth, position = 1, module.end()
        while depth and (found := RUST_BLOCK.search(masked, position)):
            position = found.end()
            if found["brace"]:
                depth += 1 if found["brace"] == "{" else -1
        if depth:
            break
        kept.append(code[start:module.start()])
        kept.append("\n" * code.count("\n", module.start(), position))
        start = position
    kept.append(code[start:])
    return "".join(kept)


def strip_python_comments(text: str) -> str:
    """Return Python text without its comments."""
    lines = io.StringIO(text).readlines()
    for token in tokenize.generate_tokens(io.StringIO(text).readline):
        if token.type == tokenize.COMMENT:
            row, column = token.start
            line = lines[row - 1]
            lines[row - 1] = line[:column] + line[column + len(token.string):]
    return "".join(lines)


def code_of(file: Path) -> str:
    """Return the text of a file in which names and anchors count.

    Comments are left out, and in a Rust file the body of each inline test module as well.
    """
    code = strip_comments(file.read_text(encoding="utf-8"), file.suffix)
    return strip_test_modules(code) if file.suffix == ".rs" else code


def count_names(code: str, names: frozenset[str]) -> Counter:
    """Count each format name among the words of comment-free code.

    A word ends at a character that is neither a letter nor a digit, between letters and digits
    and at a change of case. A name matches one word, or two words that nothing, `_` or `-`
    separates.
    """
    words = list(WORD.finditer(URL.sub(" ", code)))
    found = Counter()
    index = 0
    while index < len(words):
        word = words[index]
        single = word[0].lower()
        index += 1
        if single in names:
            found[single] += 1
        elif index < len(words) and word.string[word.end():words[index].start()] in ("", "_", "-"):
            joined = single + words[index][0].lower()
            if joined in names:
                found[joined] += 1
                index += 1
    return found


def read_toml(path: Path) -> dict:
    """Read one TOML file."""
    return tomllib.loads(path.read_text(encoding="utf-8"))


def reads(scan: dict, path: str) -> bool:
    """Tell whether the name scan reads a file, by its path relative to the root.

    A file is read where it stands below a source tree and is Rust, or below a host tree with a
    host suffix, and nothing leaves it out. A tree in both lists is read with both.
    """
    parts = path.split("/")
    name = parts[-1]
    if (
        any(fnmatchcase(name, out) for out in scan["left_out_files"])
        or path.startswith(tuple(scan["left_out_prefixes"]))
        or path in scan["left_out_paths"]
    ):
        return False
    for patterns, suffixes in (
        (scan["source_trees"], (".rs",)),
        (scan["host_trees"], tuple(scan["host_suffixes"])),
    ):
        if not name.endswith(suffixes):
            continue
        for pattern in patterns:
            tree = pattern.split("/")
            if (
                len(parts) > len(tree)
                and all(fnmatchcase(part, wanted) for part, wanted in zip(parts, tree))
                and not set(parts[len(tree):-1]) & set(scan["left_out_directories"])
            ):
                return True
    return False


def names_read(scope: dict, path: str) -> frozenset[str]:
    """Return the names that the scan counts in a file: none where it does not read the file."""
    if not reads(scope["scan"], path):
        return frozenset()
    own = {
        name
        for package in scope.get("package", [])
        if path.startswith(package["prefix"])
        for name in package["names"]
    }
    return frozenset(scope["tokens"]) - own


def scanned_files(root: Path, scope: dict) -> Iterator[str]:
    """Yield each file that the name scan reads, relative to the root, in order."""
    scan = scope["scan"]
    found = set()
    for pattern in scan["source_trees"] + scan["host_trees"]:
        if "**" in pattern:
            raise SystemExit(f"scope.toml: the tree `{pattern}` holds `**`, which the scan lacks")
        for tree in root.glob(pattern):
            for directory, subdirectories, files in os.walk(tree):
                subdirectories[:] = [
                    name for name in subdirectories if name not in scan["left_out_directories"]
                ]
                for name in files:
                    path = (Path(directory) / name).relative_to(root).as_posix()
                    if reads(scan, path):
                        found.add(path)
    yield from sorted(found)


def scan_names(root: Path) -> dict[tuple[str, str], int]:
    """Return how often each scanned file names each format that it may not use freely."""
    scope = read_toml(root / REGISTER / "scope.toml")
    counts = {}
    for path in scanned_files(root, scope):
        for token, count in count_names(code_of(root / path), names_read(scope, path)).items():
            counts[path, token] = count
    return counts


def name_id(row: dict) -> str:
    return f"name:{row['path']}:{row['token']}"


def load_register(root: Path, failures: list[str]) -> dict[str, list[dict]]:
    """Return the rows of each register file that is present, by its table name."""
    register = {table: [] for table in TABLES.values()}
    directory = root / REGISTER
    for path in sorted(directory.glob("*.toml")):
        if path.name in ("scope.toml", "baseline.toml"):
            continue
        relative = f"{REGISTER}/{path.name}"
        table = TABLES.get(path.name)
        if table is None:
            failures.append(f"{relative}: not a file of the register")
            continue
        try:
            document = read_toml(path)
        except tomllib.TOMLDecodeError as fault:
            failures.append(f"{relative}: {fault}")
            continue
        for key in sorted(set(document) - {table}):
            failures.append(f"{relative}: holds `{key}`, and its rows are `[[{table}]]`")
        register[table] = document.get(table, [])
    return register


def text_field(row: dict, field: str) -> bool:
    return isinstance(row.get(field), str) and row[field] != ""


def check_name_shape(row: dict) -> str | None:
    """Return the fault of one name row, or `None`."""
    if not (text_field(row, "path") and text_field(row, "token")):
        return "needs `path` and `token`"
    count, bypass = row.get("count"), row.get("bypass")
    if type(count) is not int or type(bypass) is not int or not 0 <= bypass <= count or not count:
        return "needs integers with `0 <= bypass <= count` and a positive `count`"
    if bypass < count and not text_field(row, "note"):
        return "has `bypass` below `count` and needs a `note` that says why"
    return None


def check_row_shape(table: str, row: dict) -> list[str]:
    """Return the faults of one row that is not a name row."""
    fields = ("id", "state", "fixture", "note") if table == "case" else ANCHOR_FIELDS
    fields += EXTRA_FIELDS.get(table, ())
    faults = []
    for field in fields:
        if field == "count":
            if type(row.get(field)) is not int or row[field] < 1:
                faults.append("needs a positive integer `count`")
        elif field == "edition":
            if not isinstance(row.get(field), str):
                faults.append("needs the text `edition`, which may be empty")
        elif not text_field(row, field):
            faults.append(f"needs the text `{field}`")
    for field in sorted(set(row) - set(fields) - set(OPTIONAL_FIELDS.get(table, ()))):
        faults.append(f"holds the field `{field}`, which its table does not have")
    if faults:
        return faults
    if not ROW_ID.fullmatch(row["id"]):
        faults.append("needs an `id` of the form `kind:place:short-name` in lower case")
    states = {"direction": ("bypass", "definition"), "case": ("unmet", "met")}.get(
        table, ("bypass", "annotation", "definition")
    )
    if row["state"] not in states:
        faults.append(f"has a `state` that is none of {', '.join(states)}")
    if table != "case":
        if "case" in row and not text_field(row, "case"):
            faults.append("needs the text `case` where it holds the field")
        if ("case" in row) != (row["state"] == "definition"):
            faults.append("holds `case` exactly when its `state` is `definition`")
    if table == "limit":
        if row["class"] not in CLASSES:
            faults.append(f"has a `class` that is none of {', '.join(CLASSES)}")
        elif (row["class"] == "policy") != (row["state"] in ("bypass", "definition")):
            faults.append(
                "has the `state` `bypass` or `definition` exactly when its `class` is `policy`"
            )
    if table == "selector" and row["kind"] not in KINDS:
        faults.append(f"has a `kind` that is none of {', '.join(KINDS)}")
    if "own" in row and row["own"] not in OWN:
        faults.append(f"has an `own` that is none of {', '.join(OWN)}")
    return faults


def shaped_rows(register: dict[str, list[dict]], failures: list[str]) -> dict[str, list[dict]]:
    """Return the rows that have their required shape and a unique id, and report the rest."""
    shaped = {table: [] for table in register}
    seen = set()
    for table, rows in register.items():
        for number, row in enumerate(rows, 1):
            if table == "name":
                fault = check_name_shape(row)
                faults = [fault] if fault else []
                named = text_field(row, "path") and text_field(row, "token")
                identity = name_id(row) if named else None
            else:
                faults = check_row_shape(table, row)
                identity = row.get("id")
            label = identity or f"{REGISTER}: {table} row {number}"
            failures.extend(f"{label}: {fault}" for fault in faults)
            if identity in seen:
                failures.append(f"{identity}: the id occurs more than once")
            elif identity:
                seen.add(identity)
                if not faults:
                    shaped[table].append(row)
    return shaped


def check_cases(register: dict[str, list[dict]], failures: list[str]) -> None:
    """Require each row that names a behaviour case to name one with the state `met`."""
    states = {row["id"]: row["state"] for row in register["case"]}
    for table in ROW_FILES.values():
        for row in register[table]:
            case = row.get("case")
            if case is None:
                continue
            if case not in states:
                failures.append(f"{row['id']}: its case `{case}` is no row of cases.toml")
            elif states[case] != "met":
                failures.append(
                    f"{row['id']}: its case `{case}` has the state `{states[case]}`. A row "
                    f"has the state `definition` only under a case with the state `met`."
                )


def check_names(root: Path, register: dict[str, list[dict]], failures: list[str]) -> None:
    """Require the scan and the name rows to agree exactly."""
    found = scan_names(root)
    rows = {
        (row["path"], row["token"]): row
        for row in register["name"]
        if text_field(row, "path") and text_field(row, "token")
    }
    for key in sorted(found.keys() | rows.keys()):
        identity = f"name:{key[0]}:{key[1]}"
        if key not in rows:
            failures.append(f"{identity}: {found[key]} occurrences and no row")
        elif found.get(key, 0) != rows[key].get("count"):
            failures.append(
                f"{identity}: the row states {rows[key].get('count')} occurrences and the code "
                f"holds {found.get(key, 0)}"
            )


def check_paths(root: Path, register: dict[str, list[dict]], failures: list[str]) -> None:
    """Require each anchor to occur as often as its row states, and each fixture to exist."""
    codes = {}
    for table in ROW_FILES.values():
        for row in register[table]:
            path = row["path"]
            if path not in codes:
                file = root / path
                inside = not PurePosixPath(path).is_absolute() and ".." not in path.split("/")
                codes[path] = code_of(file) if inside and file.is_file() else None
            if codes[path] is None:
                failures.append(f"{row['id']}: the file {path} does not exist")
            elif (found := codes[path].count(row["anchor"])) != row["count"]:
                failures.append(
                    f"{row['id']}: the anchor occurs {found} times in {path}, "
                    f"and the row states {row['count']}"
                )
    for row in register["case"]:
        if not (root / row["fixture"]).is_file():
            failures.append(f"{row['id']}: the fixture {row['fixture']} does not exist")


HELD = ("state", "path", "anchor", "count")


def held_rows(register: dict[str, list[dict]]) -> dict[str, dict]:
    """Return what the baseline holds of each row of the four row files, by its id."""
    return {
        row["id"]: {field: row[field] for field in HELD}
        for table in ROW_FILES.values()
        for row in register[table]
    }


REWRITE = "Write the baseline again with `python3 -B tools/formats.py baseline --replace`."


def check_baseline(
    root: Path, register: dict[str, list[dict]], sha256: str, failures: list[str]
) -> None:
    """Require the baseline to hold exactly the rows and the name rows of the register."""
    path = root / REGISTER / "baseline.toml"
    if not path.is_file():
        failures.append(
            f"{REGISTER}/baseline.toml is missing. Write it with `python3 -B tools/formats.py "
            f"baseline` and set `BASELINE_SHA256` in tools/formats.py to the digest it prints."
        )
        return
    content = path.read_bytes()
    digest = hashlib.sha256(content).hexdigest()
    if digest != sha256:
        failures.append(
            f"{REGISTER}/baseline.toml: its SHA-256 is {digest}, and `BASELINE_SHA256` in "
            f"tools/formats.py is `{sha256}`"
        )
    baseline = tomllib.loads(content.decode("utf-8"))
    held = {
        row["id"]: {field: row.get(field) for field in HELD} for row in baseline.get("row", [])
    }
    found = held_rows(register)
    for identity in sorted(found.keys() - held.keys()):
        failures.append(
            f"{identity}: a row that the baseline does not hold. Only a place that the "
            f"register missed gets a new row. {REWRITE}"
        )
    for identity in sorted(held.keys() - found.keys()):
        failures.append(
            f"{identity}: the baseline holds a row that the register does not. {REWRITE}"
        )
    for identity in sorted(found.keys() & held.keys()):
        for field in HELD:
            if found[identity][field] != held[identity][field]:
                failures.append(
                    f"{identity}: its {field} is `{found[identity][field]}`, and the baseline "
                    f"holds `{held[identity][field]}`. {REWRITE}"
                )
    names = {row["id"]: row for row in baseline.get("name", [])}
    rows = {name_id(row): row for row in register["name"]}
    for identity in sorted(rows.keys() - names.keys()):
        failures.append(f"{identity}: a name row that the baseline does not hold")
    for identity in sorted(names.keys() - rows.keys()):
        failures.append(
            f"{identity}: the baseline holds a name row that the register does not. {REWRITE}"
        )
    for identity in sorted(rows.keys() & names.keys()):
        for field in ("count", "bypass"):
            now, before = rows[identity][field], names[identity][field]
            if now > before:
                failures.append(f"{identity}: `{field}` is {now}, above the baseline {before}")
            elif now < before:
                failures.append(
                    f"{identity}: `{field}` is {now}, below the baseline {before}. {REWRITE}"
                )


def place(row: dict) -> tuple:
    return row.get("path"), row.get("anchor")


def moved(old: dict, new: dict) -> list[tuple[dict, dict]]:
    """Return each row of `new` whose path or anchor differs from `old`, with its earlier row."""
    before = {row["id"]: row for row in old.get("row", [])}
    return [
        (before[row["id"]], row)
        for row in new.get("row", [])
        if row["id"] in before
        and None not in place(before[row["id"]])
        and place(row) != place(before[row["id"]])
    ]


def fallen(old: dict, new: dict) -> list[tuple[dict, dict]]:
    """Return each row of `new` whose count is below its count in `old`, with its earlier row."""
    before = {row["id"]: row for row in old.get("row", [])}
    return [
        (before[row["id"]], row)
        for row in new.get("row", [])
        if row["id"] in before
        and before[row["id"]].get("count") is not None
        and row.get("count", 0) < before[row["id"]]["count"]
    ]


def fallen_names(old: dict, new: dict) -> list[tuple[dict, dict | None]]:
    """Return each name row of `old` that `new` lacks or holds with a lower figure.

    Each comes with its row in `new`, or with None where the row left.
    """
    after = {row["id"]: row for row in new.get("name", [])}
    return [
        (row, after.get(row["id"]))
        for row in old.get("name", [])
        if row["id"] not in after
        or any(after[row["id"]][field] < row[field] for field in ("count", "bypass"))
    ]


def name_path(identity: str) -> str:
    """Return the path of the file whose names a name row counts."""
    return identity.removeprefix("name:").rsplit(":", 1)[0]


def added(old: dict, new: dict) -> list[tuple[str, str | None, str]]:
    """Return each row of `new` that holds more than `old`: its id, its path and what it adds.

    Such a row is new, turns an annotation into a bypass or raises a count.
    """
    found = []
    before = {row["id"]: row for row in old.get("row", [])}
    for row in new.get("row", []):
        earlier = before.get(row["id"])
        if earlier is None:
            what = "a row that the earlier baseline does not hold"
        elif (earlier["state"], row["state"]) == ("annotation", "bypass"):
            what = "its state went from `annotation` to `bypass`"
        elif earlier.get("count") is not None and row.get("count", 0) > earlier["count"]:
            what = f"its count is {row['count']}, above the earlier baseline {earlier['count']}"
        else:
            continue
        found.append((row["id"], row.get("path"), what))
    names = {row["id"]: row for row in old.get("name", [])}
    for row in new.get("name", []):
        earlier = names.get(row["id"])
        if earlier is None:
            what = "a name row that the earlier baseline does not hold"
        else:
            what = " and ".join(
                f"`{field}` is {row[field]}, above the earlier baseline {earlier[field]}"
                for field in ("count", "bypass")
                if row[field] > earlier[field]
            )
        if what:
            found.append((row["id"], name_path(row["id"]), what))
    return found


def defined(old: dict, new: dict) -> list[str]:
    """Return the id of each row of `new` that went from `bypass` to `definition`."""
    before = {row["id"]: row["state"] for row in old.get("row", [])}
    return [
        row["id"]
        for row in new.get("row", [])
        if (before.get(row["id"]), row["state"]) == ("bypass", "definition")
    ]


def grown(
    old: dict,
    new: dict,
    stands=lambda path, anchor: False,
    same=lambda path: False,
) -> list[str]:
    """Return every way in which the baseline `new` exceeds the earlier baseline `old`.

    A bypass comes to run from a definition, and no other state changes but that of a place
    that the register missed. A row is added, an annotation becomes a bypass and a count
    rises only for such a place: `same(path)` says whether the tree holds the file of the row
    byte for byte as the earlier revision does. A row leaves the register, or takes another
    path or anchor, only where its earlier place is gone: `stands(path, anchor)` says whether
    the tree still holds it.
    """
    failures = []
    before = {row["id"]: row for row in old.get("row", [])}
    kept = {row["id"] for row in new.get("row", [])}
    for row in new.get("row", []):
        earlier = before.get(row["id"])
        if earlier is None or row["state"] == earlier["state"]:
            continue
        change = (earlier["state"], row["state"])
        if change not in (("bypass", "definition"), ("annotation", "bypass")):
            failures.append(
                f"{row['id']}: its state went from `{earlier['state']}` to `{row['state']}`. A "
                f"row leaves the register with the place that it names."
            )
    for identity, path, what in added(old, new):
        if not same(path):
            failures.append(
                f"{identity}: {what}. A place that the register missed gets its row only in a "
                f"change that leaves its file as the earlier revision holds it."
            )
    for earlier, row in moved(old, new):
        if stands(*place(earlier)):
            failures.append(
                f"{row['id']}: it names another place, and `{earlier['anchor']}` still stands "
                f"in {earlier['path']}"
            )
    for identity in sorted(before.keys() - kept):
        earlier = before[identity]
        if None not in place(earlier) and stands(*place(earlier)):
            failures.append(
                f"{identity}: it left the register, and `{earlier['anchor']}` still stands in "
                f"{earlier['path']}. A row leaves the register with the place that it names."
            )
    return failures


KEPT = ("source_trees", "host_trees", "host_suffixes")
LEFT_OUT = ("left_out_directories", "left_out_files", "left_out_prefixes", "left_out_paths")


def narrowed(old: dict, new: dict, existed=lambda prefix: True, files=()) -> list[str]:
    """Return every way in which the scope `new` reads less than the earlier scope `old`.

    No name, tree or suffix leaves, and nothing more is left out. A package entry gains a prefix
    or a name only where `existed(prefix)` is false: no file of the earlier revision has a path
    that starts with the prefix. In each of `files`, the paths of the earlier revision, the
    scope `new` counts every name that the scope `old` counts.
    """
    failures = [
        f"scope.toml: the name `{token}` left the scan"
        for token in sorted(set(old.get("tokens", [])) - set(new.get("tokens", [])))
    ]
    before, after = old.get("scan", {}), new.get("scan", {})
    for field in KEPT:
        for member in sorted(set(before.get(field, [])) - set(after.get(field, []))):
            failures.append(f"scope.toml: `{member}` left `{field}`")
    for field in LEFT_OUT:
        for member in sorted(set(after.get(field, [])) - set(before.get(field, []))):
            failures.append(f"scope.toml: `{field}` gained `{member}`")
    held = {
        (package["prefix"], name) for package in old.get("package", []) for name in package["names"]
    }
    for package in new.get("package", []):
        names = sorted(
            name for name in package["names"] if (package["prefix"], name) not in held
        )
        if names and existed(package["prefix"]):
            failures.append(
                f"scope.toml: the entry `{package['prefix']}` gained {', '.join(names)}, and "
                f"the earlier revision holds a file under that prefix"
            )
    lost = {path: names_read(old, path) - names_read(new, path) for path in files}
    lost = {path: names for path, names in lost.items() if names}
    if lost:
        first = min(lost)
        failures.append(
            f"scope.toml: {len(lost)} files of the earlier revision are read with fewer names. "
            f"The first is {first}, which loses {', '.join(sorted(lost[first]))}."
        )
    return failures


def since(root: Path, revision: str) -> list[str]:
    """Return every way in which the baseline exceeds the baseline of a Git revision.

    A revision that holds no baseline constrains nothing.
    """
    path = f"{REGISTER}/baseline.toml"
    git = ["git", "-C", str(root)]
    known = subprocess.run(
        [*git, "rev-parse", "--verify", "--quiet", f"{revision}^{{commit}}"],
        capture_output=True, check=False,
    )
    if known.returncode:
        return [f"Git cannot read the revision {revision}, whose baseline the register is held to"]
    listed = subprocess.run(
        [*git, "ls-tree", "--name-only", revision, "--", path], capture_output=True, check=True
    )
    if not listed.stdout.strip():
        return []
    scope = f"{REGISTER}/scope.toml"
    files = subprocess.run(
        [*git, "ls-tree", "-r", "--name-only", revision], capture_output=True, check=True
    ).stdout.decode("utf-8").splitlines()
    narrower = []
    if scope in files:
        earlier_scope = subprocess.run(
            [*git, "show", f"{revision}:{scope}"], capture_output=True, check=True
        )
        narrower = narrowed(
            tomllib.loads(earlier_scope.stdout.decode("utf-8")),
            read_toml(root / scope),
            lambda prefix: any(file.startswith(prefix) for file in files),
            files,
        )
    shown = subprocess.run([*git, "show", f"{revision}:{path}"], capture_output=True, check=True)
    current = root / path
    if not current.is_file():
        return [f"{path} is missing, and the revision {revision} holds one"]
    codes = {}

    def source(file: str | None) -> Path | None:
        """Return a file of the tree by the path that a row states, where the tree holds it."""
        if file is None or PurePosixPath(file).is_absolute() or ".." in file.split("/"):
            return None
        return root / file if (root / file).is_file() else None

    def stands(file: str, anchor: str) -> bool:
        """Tell whether the code of a file of the tree still holds an anchor."""
        if file not in codes:
            found = source(file)
            codes[file] = code_of(found) if found else ""
        return anchor in codes[file]

    unchanged = {}

    def same(file: str | None) -> bool:
        """Tell whether the tree holds a file byte for byte as the revision does."""
        if file not in unchanged:
            found = source(file)
            blob = found and subprocess.run(
                [*git, "cat-file", "blob", f"{revision}:{file}"], capture_output=True, check=False
            )
            unchanged[file] = bool(
                blob and blob.returncode == 0 and blob.stdout == found.read_bytes()
            )
        return unchanged[file]

    earlier = tomllib.loads(shown.stdout.decode("utf-8"))
    later = tomllib.loads(current.read_text(encoding="utf-8"))
    for before, row in moved(earlier, later):
        print(
            f"{row['id']}: moved from `{before['anchor']}` in {before['path']} to "
            f"`{row['anchor']}` in {row['path']}. Review checks that it names the same place."
        )
    kept = {row["id"] for row in later.get("row", [])}
    for row in earlier.get("row", []):
        if row["id"] not in kept:
            print(
                f"{row['id']}: left the register with `{row.get('anchor')}` in "
                f"{row.get('path')}. Review checks that the change removed the place."
            )
    for before, row in fallen(earlier, later):
        print(
            f"{row['id']}: its count fell from {before['count']} to {row['count']} in "
            f"{row.get('path')}. Review checks that the change removed the occurrence."
        )
    for before, row in fallen_names(earlier, later):
        now = row or {"count": 0, "bypass": 0}
        print(
            f"{before['id']}: went from {before['count']} occurrences and {before['bypass']} "
            f"bypasses to {now['count']} and {now['bypass']}. Review checks that the change "
            f"removed the name and did not spell it another way."
        )
    for identity, file, what in added(earlier, later):
        if same(file):
            print(
                f"{identity}: {what}, and {file} is as the revision {revision} holds it. The "
                f"pull request lists the row as one of a place that the register missed."
            )
    cases = {
        row["id"]: row.get("case")
        for rows in load_register(root, []).values()
        for row in rows
        if isinstance(row, dict) and "id" in row
    }
    for identity in defined(earlier, later):
        print(
            f"{identity}: went from `bypass` to `definition` under the case "
            f"`{cases.get(identity)}`. Review checks that the case shows it."
        )
    return narrower + grown(earlier, later, stands, same)


def cell(value: str) -> str:
    return value.replace("|", "\\|")


def render(register: dict[str, list[dict]]) -> str:
    """Return the generated document of the register."""
    lines = [
        "<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->",
        "<!-- SPDX-License-Identifier: CC-BY-4.0 -->",
        "",
        "# Format register",
        "",
        "A format is a definition, and code names no format. This directory records each place",
        "that breaks the rule as a bypass, and each invariant or reusable operation as an",
        "annotation. `python3 -B tools/check.py formats` lets the set of bypasses only shrink,",
        "apart from the row of a place that the register missed.",
        "`python3 -B tools/formats.py document` writes this document.",
        "",
        "## Figures",
        "",
        "| Kind | Bypass rows | Annotation rows | Definition rows |",
        "| --- | ---: | ---: | ---: |",
    ]
    total = Counter()
    for table in sorted(ROW_FILES.values()):
        states = Counter(row["state"] for row in register[table])
        total += states
        lines.append(
            f"| {table} | {states['bypass']} | {states['annotation']} | {states['definition']} |"
        )
    lines.append(
        f"| total | {total['bypass']} | {total['annotation']} | {total['definition']} |"
    )
    names = register["name"]
    lines += [
        "",
        f"The figure of the register is {total['bypass']} bypass rows. Name rows are counted",
        "apart. Each states how often one source file names one format:",
        "",
        "| Name rows | Count |",
        "| --- | ---: |",
        f"| rows that hold a bypass | {sum(row['bypass'] > 0 for row in names)} |",
        f"| rows that hold none | {sum(row['bypass'] == 0 for row in names)} |",
        f"| occurrences | {sum(row['count'] for row in names)} |",
        f"| occurrences that are bypasses | {sum(row['bypass'] for row in names)} |",
        "",
        "## What the guard does not find",
        "",
        "- The scan reads the files and the names that `scope.toml` lists. Another spelling of a",
        "  format, a file outside the scanned trees, and a file or a directory with a name that",
        "  `scope.toml` leaves out, pass unseen.",
        "- In a Rust file the scan leaves out the body of each inline module under",
        "  `#[cfg(test)]` and reads all other code. It leaves such a module out inside a macro",
        "  call too, where the macro can drop the attribute.",
        "- In a JavaScript or TypeScript file a slash opens a regular expression literal only",
        "  after the word `return` or one of the characters `( , = : [ ! & | ? { } ;`, with or",
        "  without white space between them. After anything else, such as an arrow, a closing",
        "  parenthesis, another word or a comment, the scan reads the slash as a division, and",
        "  two slashes in such a literal then open a comment. A closing brace can end a value,",
        "  and the scan reads a division after one as the start of a literal.",
        "- The scan leaves out the scheme and the host of a URL. A name in the path of a URL or",
        "  in a `urn:` counts.",
        "- A name row counts the occurrences of one name in one file. A change that removes one",
        "  occurrence and adds another in the same file passes.",
        "- A direction, a limit, a selector and a route are found by reading the code. The guard",
        "  checks the anchor of each listed row and does not find a place that has no row. An",
        "  anchor counts where a name counts: outside comments and outside test modules.",
        "- The class of a limit, the kind of a selector and the bypasses among the occurrences of",
        "  a name are judgments. Review checks them.",
        "- A change of `scope.toml` changes what the scan reads. The guard refuses a scope that",
        "  reads less than the scope of the earlier revision, and one under which a file of the",
        "  earlier revision loses a name. An entry for a path that the earlier revision does not",
        "  hold passes, and review checks it.",
        "- A row leaves the register, or moves to another path or anchor, only where the text",
        "  of its anchor no longer occurs in the file that it named. The guard seeks the text in",
        "  that file alone. A change that rewrites the text and keeps what the code does passes,",
        "  and so does one that renames the file or moves the code to another file and drops the",
        "  rows. `python3 -B tools/formats.py since REVISION` prints each row that left or moved",
        "  and each count that fell, name rows included. Review checks that the change removed",
        "  the place or names the same one, and that it did not spell a name another way.",
        "- A place that the register missed gets its row only in a change that leaves the file",
        "  of the place byte for byte as the earlier revision holds it. There a new row, an",
        "  annotation that becomes a bypass and a higher count pass.",
        "  `python3 -B tools/formats.py since REVISION` prints each such row, and the pull",
        "  request lists it. The guard cannot tell a place that the register missed from one",
        "  that an earlier change added without a row.",
        "- A refusal that an outside package raises and the code passes on has no row.",
        "- The hosted check holds a pull request to its base and a push to the head that the",
        "  branch had before it. It reports after the push, and the commit hook refuses before",
        "  it. The guard holds each change to the revision before it and keeps no record of its",
        "  own: a change that lands although its check failed is the revision that the next",
        "  change is held to.",
        "- A row has the state `definition` only where it names a behaviour case in `case` and",
        "  that case has the state `met`. The guard checks that link and prints each row that",
        "  came to the state. Whether the code runs from a definition is shown by the",
        "  behaviour cases and not by the guard. The discovery case holds the names of the",
        "  top-level members of the reply and searches the reply for the name of the supplied",
        "  definition. A capability that the reply states under another name passes as unmet.",
        "",
        "## Documents that isotrip defines",
        "",
        "A document that isotrip itself defines and that another party reads is a format, and",
        "it gets a definition under its own version. The bootstrap is the one exception: the",
        "encoding in which a definition arrives, and the envelope in which the host states",
        "permissions and ceilings. A direction of such a document states its class in `own`. A",
        "row of either class counts as a bypass while its state is `bypass`.",
        "",
        "| Class | Direction rows |",
        "| --- | ---: |",
    ]
    own = Counter(row.get("own") for row in register["direction"])
    lines += [f"| `{name}` | {own[name]} |" for name in OWN]
    lines += [
        "",
        "## Limits",
        "",
        "A limit row records a number that the code states and beyond which it refuses, reports",
        "a problem, cuts or clamps. It also records each use of a preset of limits, which is a",
        "bypass while the code selects it. These have no row: a number by which a grammar tells",
        "one construct from another, which belongs to the reader; the size of a fixed structure,",
        "also where the code charges that size against a ceiling of the caller; a code or an",
        "identifier; a conversion that fails or saturates at the width of an integer type; a",
        "preset used where none of its limits can apply; and storage that the code admits",
        "without a ceiling of its own where a limit of the caller or the size of the input",
        "bounds it.",
        "",
        "| Class | Rows | State |",
        "| --- | ---: | --- |",
    ]
    classes = Counter(row["class"] for row in register["limit"])
    for name in CLASSES:
        found = sorted({row["state"] for row in register["limit"] if row["class"] == name})
        states = found or ["bypass" if name == "policy" else "annotation"]
        lines.append(
            f"| `{name}` | {classes[name]} | {' and '.join(f'`{state}`' for state in states)} |"
        )
    lines += [
        "",
        "## Selectors",
        "",
        "A selector row of the kind `refusal` records a place where a reader refuses input that",
        "the format allows, or a writer refuses a value that the model allows. These have no",
        "row: a check that the grammar of the format requires; a mismatch with a mapping or a",
        "profile that the caller declares; a value that does not fit its target type; the",
        "refusal of a value for which no spelling reads back and no loss code is registered,",
        "such as a member that occurs twice; the refusal of a query whose replay can differ;",
        "and a refusal that an outside package raises.",
        "",
        "| Kind | Bypass rows | Annotation rows | Definition rows |",
        "| --- | ---: | ---: | ---: |",
    ]
    kinds = Counter((row["kind"], row["state"]) for row in register["selector"])
    lines += [
        f"| `{name}` | {kinds[name, 'bypass']} | {kinds[name, 'annotation']} | "
        f"{kinds[name, 'definition']} |"
        for name in KINDS
    ]
    lines += [
        "",
        "## Directions",
        "",
        "A direction row records a function that reads or writes the octets of a format. A",
        "direction with the state `bypass` does not run from a definition. A part of a format",
        "has a row of its own only where the register names the part as a format. A mapping",
        "between a dataset and typed records under a layout that the caller declares reads no",
        "octets and has no row.",
        "",
        "| Row | Format | Edition | Direction | Model | Path | Own | State |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for row in sorted(register["direction"], key=lambda row: row["id"]):
        edition = f"`{cell(row['edition'])}`" if row["edition"] else "not stated"
        own = f"`{row['own']}`" if "own" in row else ""
        lines.append(
            f"| `{cell(row['id'])}` | `{cell(row['format'])}` | {edition} "
            f"| `{cell(row['direction'])}` | {cell(row['model'])} | `{cell(row['path'])}` "
            f"| {own} | `{row['state']}` |"
        )
    return "\n".join(lines) + "\n"


def check(root: Path, baseline_sha256: str | None = None) -> list[str]:
    """Return every failure of the register against the tree at `root`."""
    failures: list[str] = []
    register = load_register(root, failures)
    check_names(root, register, failures)
    shaped = shaped_rows(register, failures)
    check_paths(root, shaped, failures)
    check_cases(shaped, failures)
    check_baseline(
        root,
        shaped,
        BASELINE_SHA256 if baseline_sha256 is None else baseline_sha256,
        failures,
    )
    document = root / DOCUMENT
    if not document.is_file() or document.read_text(encoding="utf-8") != render(shaped):
        failures.append(
            f"{DOCUMENT} differs from the register. Write it with "
            f"`python3 -B tools/formats.py document`."
        )
    return failures


def toml_value(value: str | int) -> str:
    """Return a TOML value, as a literal string where the text allows one."""
    if isinstance(value, int):
        return str(value)
    if "'" not in value and value.isprintable():
        return f"'{value}'"
    return json.dumps(value, ensure_ascii=False).replace("\x7f", "\\u007f")


def toml_document(header: list[str], tables: list[tuple[str, list[dict]]]) -> str:
    """Return a TOML file of commented header lines and arrays of tables, one field per line."""
    blocks = ["".join(f"# {line}\n" if line else "#\n" for line in header)]
    for table, rows in tables:
        for row in rows:
            fields = "".join(f"{key} = {toml_value(value)}\n" for key, value in row.items())
            blocks.append(f"[[{table}]]\n{fields}")
    return "\n".join(blocks)


HEADER = [
    "SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.",
    "SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0",
    "",
]


def write_names(root: Path) -> None:
    """Rewrite `names.toml` from the scan, keeping each judged `bypass` and `note`."""
    path = root / REGISTER / "names.toml"
    old = {}
    if path.is_file():
        old = {(row["path"], row["token"]): row for row in read_toml(path).get("name", [])}
    rows = []
    for (source, token), count in sorted(scan_names(root).items()):
        before = old.get((source, token), {})
        row = {
            "path": source,
            "token": token,
            "count": count,
            "bypass": min(before.get("bypass", count), count),
        }
        if "note" in before:
            row["note"] = before["note"]
        rows.append(row)
    header = HEADER + [
        "Each row states how often one source file names one format, and how many of those",
        "occurrences select, default, sign or tabulate by the format.",
        "`python3 -B tools/formats.py names` rewrites the counts.",
    ]
    path.write_text(toml_document(header, [("name", rows)]), encoding="utf-8")


def write_baseline(root: Path, replace: bool = False) -> str:
    """Write `baseline.toml` from a register that agrees with the tree, and return its SHA-256."""
    path = root / REGISTER / "baseline.toml"
    if path.exists() and not replace:
        raise SystemExit(f"{path} exists. Pass --replace to overwrite it.")
    failures = [
        f"{REGISTER}/{name} is missing"
        for name in TABLES
        if not (root / REGISTER / name).is_file()
    ]
    register = load_register(root, failures)
    check_names(root, register, failures)
    shaped = shaped_rows(register, failures)
    check_paths(root, shaped, failures)
    if failures:
        raise SystemExit("\n".join(failures))
    rows = [{"id": identity, **held} for identity, held in sorted(held_rows(shaped).items())]
    names = sorted(
        (
            {"id": name_id(row), "count": row["count"], "bypass": row["bypass"]}
            for row in shaped["name"]
        ),
        key=lambda row: row["id"],
    )
    header = HEADER + [
        "Every row and every name row of the register. A later baseline holds another row, a",
        "higher count or a bypass that was an annotation only for a file that the change leaves",
        "byte for byte as it was. Another state changes only where a bypass comes to run from a",
        "definition under a behaviour case that is met. A row leaves, or names another place,",
        "only where the text of its earlier anchor is gone from its file.",
    ]
    content = toml_document(header, [("row", rows), ("name", names)]).encode("utf-8")
    path.write_bytes(content)
    return hashlib.sha256(content).hexdigest()


def write_document(root: Path) -> None:
    failures: list[str] = []
    shaped = shaped_rows(load_register(root, failures), failures)
    if failures:
        raise SystemExit("\n".join(failures))
    (root / DOCUMENT).write_text(render(shaped), encoding="utf-8")


def run_check(root: Path = ROOT) -> None:
    """Print every failure of the register and exit with a failing status.

    The register is also held to the baseline of `HEAD`, so a commit adds to it only the row
    of a place that the register missed.
    """
    if failures := check(root) + since(root, "HEAD"):
        raise SystemExit("\n".join(failures))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("names", help="rewrite names.toml from the scan")
    baseline = commands.add_parser("baseline", help="write baseline.toml and print its SHA-256")
    baseline.add_argument("--replace", action="store_true")
    commands.add_parser("document", help="rewrite the generated document of the register")
    earlier = commands.add_parser(
        "since", help="hold the register to the baseline of a Git revision"
    )
    earlier.add_argument("revision")
    arguments = parser.parse_args()
    if arguments.command == "names":
        write_names(ROOT)
    elif arguments.command == "baseline":
        print(write_baseline(ROOT, arguments.replace))
    elif arguments.command == "since":
        if failures := since(ROOT, arguments.revision):
            raise SystemExit("\n".join(failures))
    else:
        write_document(ROOT)


if __name__ == "__main__":
    main()
