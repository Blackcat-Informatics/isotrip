# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Judge the format register of a small tree."""

from pathlib import Path
import tempfile
import unittest

import formats

ENGINE = "crates/engine/src/lib.rs"
SCOPE = """
tokens = ['csv', 'json', 'nquads', 'ntriples', 'org', 'trig', 'yaml']

[scan]
source_trees = ['crates/*/src']
host_trees = ['bindings']
host_suffixes = ['.js', '.py']
left_out_directories = ['tests']
left_out_files = ['tests.rs', '*_tests.rs']
left_out_prefixes = ['tools/']
left_out_paths = []

[[package]]
prefix = 'crates/json/'
names = ['json']
note = 'It holds the JSON operations.'
"""


class Tree(unittest.TestCase):
    """A tree of one engine file, its register and a baseline of both."""

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.put(f"{formats.REGISTER}/scope.toml", SCOPE)

    def put(self, path: str, text: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")

    def rows(self, *anchors: str) -> None:
        """Declare one bypass selector for each anchor of the engine file."""
        rows = [
            {
                "id": f"selector:engine:{name}", "path": ENGINE, "anchor": f"fn {name}",
                "count": 1, "state": "bypass", "note": "It selects.", "kind": "dispatch",
            }
            for name in anchors
        ]
        self.put(
            f"{formats.REGISTER}/selectors.toml",
            formats.toml_document([], [("selector", rows)]),
        )

    def settle(self, engine: str, *anchors: str) -> None:
        """Write the engine file and a register and baseline that agree with it."""
        self.put(ENGINE, engine)
        self.rows(*anchors)
        for name in ("directions.toml", "limits.toml", "routes.toml", "cases.toml"):
            self.put(f"{formats.REGISTER}/{name}", "")
        formats.write_names(self.root)
        self.digest = formats.write_baseline(self.root, replace=True)

    def failures(self) -> list[str]:
        formats.write_document(self.root)
        return formats.check(self.root, self.digest)

    def assert_fails(self, identity: str) -> None:
        failures = self.failures()
        self.assertTrue(
            any(failure.startswith(f"{identity}:") for failure in failures), failures
        )


class NameTest(Tree):
    def test_a_name_without_a_row_fails(self):
        self.settle("fn read() {}\n")
        self.assertEqual(self.failures(), [])
        self.put(ENGINE, 'fn read() { pick("csv") }\n')
        self.assert_fails(f"name:{ENGINE}:csv")

    def test_a_row_whose_occurrences_are_gone_fails(self):
        self.settle('fn read() { pick("csv") }\n')
        self.assertEqual(self.failures(), [])
        self.put(ENGINE, "fn read() {}\n")
        self.assert_fails(f"name:{ENGINE}:csv")

    def test_a_count_above_the_baseline_fails(self):
        self.settle('fn read() { pick("csv") }\n')
        self.put(ENGINE, 'fn read() { pick("csv"); pick("csv") }\n')
        formats.write_names(self.root)
        names = self.root / formats.REGISTER / "names.toml"
        names.write_text(names.read_text().replace("bypass = 1", "bypass = 2"))
        self.assert_fails(f"name:{ENGINE}:csv")

    def test_comments_test_modules_hosts_and_other_words_are_not_counted(self):
        engine = (
            "// csv\n/* yaml /* json */ org */\n"
            'const A: &str = "https://csv.example.org/yaml#x urn:isotrip:json";\n'
            "fn original(narrow: trigger) {}\n"
            'const B: &str = "/* not a comment */"; type C = NTriples; let n_quads = 0;\n'
            "#[cfg(test)]\nmod tests;\nfn late() { yaml() }\n"
            "#[cfg(test)]\nmod inline {\n    fn case() { org() }\n}\n"
            "#[cfg(test)]\npub(crate) mod more {\n"
            "    const OPEN: char = '{';\n    const TEXT: &str = \"}} csv\";\n"
            '    const RAW: &str = r#"{ "json" "#;\n    fn case<\'a>(text: &\'a str) { org() }\n}\n'
            "mod outer {\n    #[cfg(test)]\n    mod nested {\n        fn case() { csv() }\n    }\n"
            "    fn kept() { trig() }\n}\n"
        )
        self.put(ENGINE, engine)
        self.put("crates/engine/src/tests.rs", "fn case() { csv() }\n")
        self.put("bindings/host/index.py", '# csv\nNAME = "#"  # yaml\n')
        # A slash in a class does not end the literal, and the slashes in it open no comment.
        # White space of any length may stand before the literal, and a name after it counts.
        # A property named `return` is no start of a literal: the slash after it divides.
        self.put(
            "bindings/host/index.js",
            "const cut = /[/]\\/\\/ yaml/; // csv\n"
            'const two =  /a\\/\\//; const b = "json";\n'
            'const tab =\t/a\\/\\//; const c = "json";\n'
            'const line =\n    /a\\/\\//; const d = "json";\n'
            'function f() { return  /a\\/\\//; } const e = "json";\n'
            'const g = it.return  / "a/b//c" + "json";\n',
        )
        self.assertEqual(
            formats.scan_names(self.root),
            {
                ("bindings/host/index.js", "json"): 5,
                ("bindings/host/index.js", "yaml"): 1,
                (ENGINE, "json"): 1,
                (ENGINE, "nquads"): 1,
                (ENGINE, "ntriples"): 1,
                (ENGINE, "trig"): 1,
                (ENGINE, "yaml"): 2,
            },
        )

    def test_code_around_an_inline_test_module_is_counted(self):
        """Only the body of the module is left out, wherever the module stands."""
        module = "#[cfg(test)]\nmod tests {\n    fn case() { org() }\n}\n"
        late = 'pub fn dispatch() { pick("csv") }\n'
        self.settle("fn read() {}\n" + module)
        self.assertEqual(self.failures(), [])
        literal = 'const TEXT: &str = "\n#[cfg(test)]\nmod tests {\n";\n'
        for engine in (module + late, late + module, module + module + late, literal + late):
            with self.subTest(engine):
                self.put(ENGINE, engine)
                self.assert_fails(f"name:{ENGINE}:csv")
                self.assertEqual(formats.scan_names(self.root), {(ENGINE, "csv"): 1})

    def test_a_test_module_that_does_not_close_is_counted(self):
        self.put(ENGINE, "#[cfg(test)]\nmod tests {\n    fn case() { org() }\n")
        self.assertEqual(formats.scan_names(self.root), {(ENGINE, "org"): 1})

    def test_a_tree_in_both_lists_is_read_with_both(self):
        """A source tree that is also a host tree keeps its Rust files in the scan."""
        self.put(ENGINE, 'fn read() { pick("csv") }\n')
        self.put("crates/engine/src/host.py", 'NAME = "yaml"\n')
        both = SCOPE.replace("host_trees = ['bindings']", "host_trees = ['bindings', 'crates/*/src']")
        self.assertNotEqual(both, SCOPE)
        self.put(f"{formats.REGISTER}/scope.toml", both)
        self.assertEqual(
            formats.scan_names(self.root),
            {(ENGINE, "csv"): 1, ("crates/engine/src/host.py", "yaml"): 1},
        )

    def test_a_package_of_operations_uses_its_own_names_and_no_others(self):
        self.put("crates/json/src/lib.rs", "fn json_to_yaml() {}\n")
        self.assertEqual(
            formats.scan_names(self.root), {("crates/json/src/lib.rs", "yaml"): 1}
        )


class RowTest(Tree):
    def test_a_new_bypass_fails_even_when_two_others_went(self):
        engine = "fn one() {}\nfn two() {}\nfn three() {}\n"
        self.settle(engine, "one", "two")
        self.assertEqual(self.failures(), [])
        self.rows("three")
        self.assert_fails("selector:engine:three")

    def test_an_anchor_that_is_gone_or_repeated_fails(self):
        self.settle("fn one() {}\n", "one")
        for engine in ("// fn one\n", "fn one() {}\nmod other { fn one() {} }\n"):
            with self.subTest(engine):
                self.put(ENGINE, engine)
                self.assert_fails("selector:engine:one")

    def test_the_baseline_holds_exactly_the_rows_of_the_register(self):
        self.settle("fn one() {}\nfn two() {}\n", "one", "two")
        self.rows("one")
        self.assert_fails("selector:engine:two")
        self.digest = formats.write_baseline(self.root, replace=True)
        self.assertEqual(self.failures(), [])

    def test_a_second_place_under_one_row_fails_without_a_new_baseline(self):
        """The baseline holds the count and the anchor of a row, not only its id."""
        self.settle("fn one() {}\nfn two() {}\n", "one", "two")
        self.assertEqual(self.failures(), [])
        self.put(ENGINE, "fn one() {}\nfn two() {}\nmod more { fn one() {} }\n")
        selectors = self.root / formats.REGISTER / "selectors.toml"
        text = selectors.read_text(encoding="utf-8")
        self.assertEqual(text.count("count = 1"), 2)
        selectors.write_text(text.replace("count = 1", "count = 2", 1), encoding="utf-8")
        self.assert_fails("selector:engine:one")
        selectors.write_text(
            text.replace("anchor = 'fn two'", "anchor = 'fn two()'"), encoding="utf-8"
        )
        self.put(ENGINE, "fn one() {}\nfn two() {}\n")
        self.assert_fails("selector:engine:two")

    def test_a_later_baseline_only_shrinks(self):
        """A row leaves or comes to run from a definition. No bypass is relabelled."""
        name = {"id": f"name:{ENGINE}:csv", "count": 2, "bypass": 1}
        one = {"id": "direction:engine:one", "state": "bypass"}
        two = {"id": "selector:engine:two", "state": "bypass"}
        kept = {"id": "limit:engine:width", "state": "annotation"}
        old = {"row": [one, two, kept], "name": [name]}
        defined = {
            "row": [{**one, "state": "definition"}, {**two, "state": "definition"}, kept],
            "name": [{**name, "count": 1}],
        }
        self.assertEqual(formats.grown(old, defined), [])
        self.assertEqual(formats.defined(old, defined), [one["id"], two["id"]])
        self.assertEqual(formats.grown(old, {}), [])
        grown = {
            "a new bypass": {"row": [one, {"id": "selector:engine:three", "state": "bypass"}]},
            "a new annotation": {"row": [one, {"id": "limit:engine:depth", "state": "annotation"}]},
            "a bypass kept as an annotation": {"row": [one, {**two, "state": "annotation"}]},
            "an annotation that became a bypass": {"row": [{**kept, "state": "bypass"}]},
            "an annotation marked as defined": {"row": [{**kept, "state": "definition"}]},
            "a new name row": {"name": [name, {**name, "id": f"name:{ENGINE}:json"}]},
            "a higher count": {"name": [{**name, "count": 3}]},
            "more bypasses of a name": {"name": [{**name, "bypass": 2}]},
        }
        for case, new in grown.items():
            with self.subTest(case):
                self.assertEqual(len(formats.grown(old, new)), 1)

    def test_a_row_keeps_its_place_and_its_count(self):
        """A count never rises, and a row leaves or moves only where its earlier place is gone."""
        place = {"path": ENGINE, "anchor": "fn one", "count": 1}
        one = {"id": "direction:engine:one", "state": "bypass", **place}
        two = {
            "id": "selector:engine:two", "state": "bypass",
            "path": ENGINE, "anchor": "fn two", "count": 2,
        }
        old = {"row": [one, two]}
        gone = lambda path, anchor: False
        standing = lambda path, anchor: (path, anchor) == (ENGINE, "fn one")
        elsewhere = {**one, "path": "crates/other/src/lib.rs", "anchor": "fn describe"}
        passing = {
            "a lower count": ({"row": [one, {**two, "count": 1}]}, gone),
            "another anchor after the earlier one went": (
                {"row": [{**one, "anchor": "fn first"}, two]}, gone,
            ),
            "a port to a definition at another place": (
                {"row": [{**elsewhere, "state": "definition"}, two]}, gone,
            ),
            "a row that left with its place": ({"row": [two]}, gone),
        }
        for case, (later, stands) in passing.items():
            with self.subTest(case):
                self.assertEqual(formats.grown(old, later, stands), [])
        failing = {
            "a higher count": ({"row": [one, {**two, "count": 3}]}, gone),
            "another anchor while the earlier one stands": (
                {"row": [{**one, "anchor": "fn first"}, two]}, standing,
            ),
            "another file while the earlier place stands": ({"row": [elsewhere, two]}, standing),
            "another place while a second row takes the earlier one": (
                {"row": [elsewhere, {**two, **place}]}, standing,
            ),
            "a row that left while its place stands": ({"row": [two]}, standing),
            "another place with a higher count": (
                {"row": [{**one, "anchor": "fn first", "count": 2}, two]}, gone,
            ),
        }
        for case, (later, stands) in failing.items():
            with self.subTest(case):
                self.assertEqual(len(formats.grown(old, later, stands)), 1)

    def test_a_count_that_fell_is_reported(self):
        """A lower count passes, and the comparison names it for review."""
        one = {"id": "limit:engine:use", "state": "bypass", "path": ENGINE, "count": 2}
        two = {"id": "limit:engine:kept", "state": "bypass", "path": ENGINE, "count": 1}
        old = {"row": [one, two]}
        new = {"row": [{**one, "count": 1}, two]}
        self.assertEqual(formats.grown(old, new), [])
        self.assertEqual(formats.fallen(old, new), [(one, {**one, "count": 1})])
        self.assertEqual(formats.fallen(old, old), [])
        name = {"id": f"name:{ENGINE}:csv", "count": 3, "bypass": 2}
        gone = {"id": f"name:{ENGINE}:json", "count": 1, "bypass": 1}
        names = {"name": [name, gone]}
        fewer = {"name": [{**name, "bypass": 1}]}
        self.assertEqual(formats.grown(names, fewer), [])
        self.assertEqual(
            formats.fallen_names(names, fewer), [(name, {**name, "bypass": 1}), (gone, None)]
        )
        self.assertEqual(formats.fallen_names(names, names), [])

    def test_a_missed_place_enters_only_where_its_file_did_not_change(self):
        """A new row, a bypass that was an annotation and a higher count need an unchanged file."""
        other = "crates/other/src/lib.rs"
        same = lambda path: path == ENGINE
        name = {"id": f"name:{ENGINE}:csv", "count": 2, "bypass": 1}
        there = {"id": f"name:{other}:csv", "count": 1, "bypass": 0}
        one = {"id": "selector:engine:one", "state": "bypass", "path": ENGINE, "count": 1}
        kept = {"id": "limit:engine:width", "state": "annotation", "path": ENGINE, "count": 1}
        far = {"id": "limit:other:width", "state": "annotation", "path": other, "count": 1}
        old = {"row": [one, kept, far], "name": [name, there]}

        def later(row: dict) -> dict:
            table = "name" if row["id"].startswith("name:") else "row"
            rest = [held for held in old[table] if held["id"] != row["id"]]
            return {**old, table: [*rest, row]}

        cases = {
            "a new bypass": (
                {"id": "selector:engine:two", "state": "bypass", "path": ENGINE},
                {"id": "selector:other:two", "state": "bypass", "path": other},
            ),
            "a new annotation": (
                {"id": "limit:engine:depth", "state": "annotation", "path": ENGINE},
                {"id": "limit:other:depth", "state": "annotation", "path": other},
            ),
            "an annotation that became a bypass": (
                {**kept, "state": "bypass"}, {**far, "state": "bypass"},
            ),
            "a higher count": ({**kept, "count": 2}, {**far, "count": 2}),
            "a new name row": (
                {"id": f"name:{ENGINE}:json", "count": 1, "bypass": 1},
                {"id": f"name:{other}:json", "count": 1, "bypass": 1},
            ),
            "more occurrences and bypasses of a name": (
                {**name, "count": 3, "bypass": 2}, {**there, "count": 2, "bypass": 1},
            ),
        }
        for case, (here, away) in cases.items():
            with self.subTest(case):
                self.assertEqual(formats.grown(old, later(here), same=same), [])
                self.assertEqual(
                    [found[0] for found in formats.added(old, later(here))], [here["id"]]
                )
                self.assertEqual(len(formats.grown(old, later(away), same=same)), 1)
        with self.subTest("a bypass kept as an annotation"):
            relabelled = later({**one, "state": "annotation"})
            self.assertEqual(len(formats.grown(old, relabelled, same=same)), 1)

    def test_a_defined_row_names_a_met_case(self):
        """A row has the state `definition` exactly where it names a case that is met."""
        self.settle("fn one() {}\n", "one")
        case = {"id": "case:engine:one", "state": "met", "fixture": ENGINE, "note": "It runs."}
        row = {
            "id": "selector:engine:one", "path": ENGINE, "anchor": "fn one", "count": 1,
            "state": "definition", "note": "It selects.", "kind": "dispatch",
            "case": "case:engine:one",
        }

        def register(row: dict, case: dict) -> list[str]:
            for name, table, held in (("selectors", "selector", row), ("cases", "case", case)):
                document = formats.toml_document([], [(table, [held])])
                self.put(f"{formats.REGISTER}/{name}.toml", document)
            self.digest = formats.write_baseline(self.root, replace=True)
            return self.failures()

        self.assertEqual(register(row, case), [])
        self.assertEqual(len(register(row, {**case, "state": "unmet"})), 1)
        self.assertEqual(len(register({**row, "case": "case:engine:two"}, case)), 1)
        bare = {field: value for field, value in row.items() if field != "case"}
        link = "selector:engine:one: holds `case` exactly when its `state` is `definition`"
        for held in (bare, {**row, "state": "bypass"}, {**row, "state": "annotation"}):
            with self.subTest(held["state"], case=held.get("case")):
                document = formats.toml_document([], [("selector", [held])])
                self.put(f"{formats.REGISTER}/selectors.toml", document)
                self.assertIn(link, formats.check(self.root, self.digest))

    def test_a_later_scope_reads_no_less(self):
        """Nothing leaves the scan, nothing more is left out, and no old file loses a name."""
        old = formats.tomllib.loads(SCOPE)
        existed = lambda prefix: prefix.startswith("crates/json/") or prefix == "crates/"

        def later(**changes) -> dict:
            scope = formats.tomllib.loads(SCOPE)
            for key, value in changes.items():
                if key in ("tokens", "package"):
                    scope[key] = value
                else:
                    scope["scan"][key] = value
            return scope

        entry = old["package"][0]
        passing = {
            "the same scope": later(),
            "one more name": later(tokens=[*old["tokens"], "toml"]),
            "one more tree": later(source_trees=["crates/*/src", "bindings/*/src"]),
            "less left out": later(left_out_files=["tests.rs"]),
            "an entry that left": later(package=[]),
            "an entry for a new file": later(
                package=[entry, {"prefix": "crates/format/src/shipped.rs", "names": ["csv"]}]
            ),
        }
        for case, scope in passing.items():
            with self.subTest(case):
                self.assertEqual(formats.narrowed(old, scope, existed), [])
        failing = {
            "a name that left": later(tokens=old["tokens"][1:]),
            "a tree that left": later(source_trees=[]),
            "a suffix that left": later(host_suffixes=[".js"]),
            "one more directory left out": later(left_out_directories=["tests", "src"]),
            "one more path left out": later(left_out_paths=[ENGINE]),
            "one more name for an old package": later(
                package=[{**entry, "names": ["json", "yaml"]}]
            ),
            "an entry for every package": later(
                package=[entry, {"prefix": "crates/", "names": ["csv"]}]
            ),
        }
        for case, scope in failing.items():
            with self.subTest(case):
                self.assertEqual(len(formats.narrowed(old, scope, existed)), 1)
        reached = later(package=[entry, {"prefix": "crates/engine/", "names": ["csv"]}])
        unseen = lambda prefix: False
        self.assertEqual(formats.narrowed(old, reached, unseen), [])
        self.assertEqual(formats.narrowed(old, reached, unseen, ["README.md"]), [])
        self.assertEqual(len(formats.narrowed(old, reached, unseen, [ENGINE])), 1)

    def test_a_direction_states_a_known_class_and_no_other_field(self):
        """A document that isotrip defines is a format or part of the invariant."""
        self.settle("fn one() {}\n")
        row = {
            "id": "direction:engine:one", "path": ENGINE, "anchor": "fn one", "count": 1,
            "state": "bypass", "note": "It reads.", "format": "report", "edition": "",
            "direction": "read", "model": "typed records",
        }

        def direction(**fields: str) -> None:
            document = formats.toml_document([], [("direction", [{**row, **fields}])])
            self.put(f"{formats.REGISTER}/directions.toml", document)

        direction(own="format")
        self.digest = formats.write_baseline(self.root, replace=True)
        self.assertEqual(self.failures(), [])
        direction(own="invariant")
        self.assertEqual(self.failures(), [])
        direction(own="sidecar")
        self.assertIn(
            "direction:engine:one: has an `own` that is none of format, invariant",
            formats.check(self.root, self.digest),
        )
        direction(owns="format")
        self.assertIn(
            "direction:engine:one: holds the field `owns`, which its table does not have",
            formats.check(self.root, self.digest),
        )


if __name__ == "__main__":
    unittest.main()
