# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Judge the adapter boundary of a small tree."""

from pathlib import Path
import tempfile
import unittest

import boundary
import formats

PACKAGE = "crates/sample"
OPERATION = f"{PACKAGE}/src/operation/scan.rs"
BINDING = f"{PACKAGE}/src/lib.rs"
SCOPE = """
[scan]
source_trees = ['crates/*/src']
host_trees = []
host_suffixes = []
left_out_directories = ['tests']
left_out_files = ['tests.rs']
left_out_prefixes = []
left_out_paths = []
"""


def listing(path=PACKAGE, operation=("src/operation/",), binding=("src/lib.rs",)) -> str:
    return (
        f"# The list.\n\n[[package]]\npath = '{path}'\n"
        f"operation = {list(operation)}\nbinding = {list(binding)}\n"
    )


class Tree(unittest.TestCase):
    """A tree of one package with one operation file and one binding file."""

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.put(f"{formats.REGISTER}/scope.toml", SCOPE)
        self.put(boundary.LIST, listing())
        self.put(OPERATION, "pub fn scan() {}\n")
        self.put(BINDING, "pub fn bind() {}\n")

    def put(self, path: str, text: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")

    def assert_cases(self, file: str, failing: dict, passing: tuple) -> None:
        """Each failing text gives one failure at its line 2, and each passing text none."""
        for text, fault in failing.items():
            with self.subTest(text=text):
                self.put(file, f"// A file.\n{text}\n")
                failures = boundary.check(self.root)
                self.assertEqual(len(failures), 1, failures)
                self.assertTrue(failures[0].startswith(f"{file}:2: "), failures)
                self.assertIn(fault, failures[0])
        for text in passing:
            with self.subTest(text=text):
                self.put(file, f"// A file.\n{text}\n")
                self.assertEqual(boundary.check(self.root), [])


class ListTest(Tree):
    def test_the_list_holds_each_file_once(self):
        cases = {
            "package path": (
                listing(path="crates/none"),
                f"{boundary.LIST}:3: the package path `crates/none` does not exist",
            ),
            "entry of no file": (
                listing(binding=("src/lib.rs", "src/gone.rs")),
                f"{boundary.LIST}:3: the entry `src/gone.rs`",
            ),
            "entry of a test file": (
                listing(binding=("src/lib.rs", "src/tests.rs")),
                f"{boundary.LIST}:3: the entry `src/tests.rs`",
            ),
            "both lists": (
                listing(binding=("src/lib.rs", "src/operation/scan.rs")),
                f"{OPERATION}:1: both lists",
            ),
            "uncovered file": (
                listing(operation=()),
                f"{OPERATION}:1: no entry",
            ),
        }
        self.put(f"{PACKAGE}/src/tests.rs", "const A: u8 = 0x1f;\n")
        self.assertEqual(boundary.check(self.root), [])
        # Comments and whitespace preserve both the checks and the source line.
        missing, location = cases["package path"]
        self.put(boundary.LIST, missing.replace("[[package]]", "[[ package ]] # adapter"))
        self.assertEqual(boundary.check(self.root), [location])
        self.put(boundary.LIST, "package = [{ path = 'crates/none' }]")
        self.assertEqual(boundary.check(self.root), [location.replace(":3:", " package 1:")])
        for case, (text, failure) in cases.items():
            with self.subTest(case=case):
                self.put(boundary.LIST, text)
                failures = boundary.check(self.root)
                self.assertEqual(len(failures), 1, failures)
                self.assertTrue(failures[0].startswith(failure), failures)

    def test_the_command_exits_with_every_failure(self):
        boundary.run_check(self.root)
        self.put(BINDING, "const A: u8 = b'x';\nconst B: u8 = 0x1f;\n")
        with self.assertRaises(SystemExit) as refused:
            boundary.run_check(self.root)
        self.assertEqual(
            str(refused.exception),
            f"{BINDING}:1: the binding holds a byte literal\n"
            f"{BINDING}:2: the binding holds a hexadecimal integer",
        )


class OperationTest(Tree):
    def test_an_operation_stays_in_its_module(self):
        self.assert_cases(
            OPERATION,
            {
                "use isotrip_core::Cancellation;": "`isotrip_core`",
                "use crate::Meter;": "`crate::Meter`",
                "fn f() -> crate::Error {}": "`crate::Error`",
                "use crate::{Error, operation};": "`crate::{`",
                "use super::super::Meter;": "climbs above",
                "mod inner { use super::super::super::Meter; }": "climbs above",
                "use crate as root;\nuse root::Meter;": "another name",
                "extern crate self as root;": "another name",
                "use super::super as above;": "climbs above",
                "use super::{framing, super::Meter};": "climbs above",
                "use super::super::{Meter, Error};": "climbs above",
                "use{super::{super::Meter}};": "climbs above",
                "use super::{super::{self as above}};": "climbs above",
                "use super::{super as above};": "climbs above",
            },
            (
                "use crate::operation::framing;",
                "use std::ops::Range;",
                "pub(crate) fn not_isotrip_core() {}",
                "const A: &str = \"isotrip_core crate::Meter super::super::\";",
                "use super::framing;",
                "mod inner { use super::super::framing; }",
                "mod inner { use super as outer; }",
                "use super::framing as renamed;",
                "use super::{framing, self as above};",
                "#[cfg(test)]\nmod tests { use isotrip_core::Cancellation; }",
            ),
        )

    def test_a_file_entry_has_no_module_above_it(self):
        self.put(boundary.LIST, listing(operation=("src/operation/scan.rs",)))
        self.assert_cases(
            OPERATION,
            {"use super::framing;": "climbs above", "use super as above;": "climbs above"},
            ("use crate::operation::scan::Step;", "mod inner { use super::Step; }"),
        )


class BindingTest(Tree):
    def test_a_binding_holds_nothing_of_the_bytes(self):
        literal, string = "a byte literal", "a byte string"
        array, shift = "an array of integer literals", "a left shift of an integer literal"
        conversion = "a conversion between bytes and integers"
        failing = {
            "const A: u8 = b'x';": literal,
            "const A: u8 = b'\\'';": literal,
            "const A: &[u8] = b\"x\";": string,
            "const A: &[u8] = br#\"x\"#;": string,
            "const A: u32 = 0x1f;": "a hexadecimal integer",
            "const A: [u8; 3] = [31, 139, 8];": array,
            "const A: [i8; 2] = [-1, 1_i8,];": array,
            "const A: u32 = 1 << 3;": shift,
        }
        for direction in ("from", "to"):
            for order in ("le", "be", "ne"):
                failing[f"fn f() {{ u32::{direction}_{order}_bytes; }}"] = conversion
        self.assert_cases(
            BINDING,
            failing,
            (
                "fn f(text: &str) { text.as_bytes(); }",
                "const A: [u8; 16] = [0; 16];",
                "const A: [u8; 1] = [7];",
                "const A: &str = \"0x1f b'x' [1, 2] 1 << 3 to_le_bytes\";",
                "const A: &str = r#\"b\"x\" 0x1f\"#;",
                "const A: char = '\"'; const B: &str = \"0x1f\";",
                "fn f<'a>(x: &'a str, y: char) { let _ = y == 'b'; }",
                "// b\"x\"",
                "fn f(a: u32, b: u32) -> u32 { a << b }",
                "fn f(pair: (u32, u32)) -> u32 { pair.0 << pair.1 }",
                "fn f(a: u32) -> u32 { 256 >> a }",
                "impl From<Outer<Fixed<8>>> for Sample {}",
                "#[cfg(test)]\nmod tests {\n    const A: &[u8] = b\"x\";\n}",
            ),
        )


if __name__ == "__main__":
    unittest.main()
