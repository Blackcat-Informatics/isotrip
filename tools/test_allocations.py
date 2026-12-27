# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the comparison of the allocation probe with stated figures on small texts."""

import os
import unittest
from unittest import mock

import allocations

DOCUMENT = """\
Text before the settings.

```text
compiler: rustc 1.0.0 (abcdef012)
target: x86_64-unknown-linux-gnu
flags: -D warnings
```

| Window | Allocation calls | Requested bytes | Retained bytes | Peak working bytes |
| --- | ---: | ---: | ---: | ---: |
| `rdf-csv export` | 15,446 | 3,248,647 | 1,505,000 | 1,987,776 |
| `view-trig compare` | 35,248 | 15,777,280 | 0 | 5,000,900 |

Text after the table.
"""
OUTPUT = (
    "rdf-csv export Measurement { allocations: 15446, requested_bytes: 3248647, "
    f"retained_bytes: 1505000, peak_working_bytes: 1987776 }} {'d5' * 32}\n"
    "view-trig compare Measurement { allocations: 35248, requested_bytes: 15777280, "
    f"retained_bytes: 0, peak_working_bytes: 5000900 }} {'84' * 32}\n"
)
VERSION = (
    "rustc 1.0.0 (abcdef012 2026-01-01)\n"
    "binary: rustc\n"
    "commit-hash: abcdef0123456789abcdef0123456789abcdef01\n"
    "host: x86_64-unknown-linux-gnu\n"
    "release: 1.0.0\n"
)


class AllocationsTest(unittest.TestCase):
    def test_equal_figures_agree_and_a_moved_figure_is_named(self):
        figures = allocations.stated(DOCUMENT)[1]
        self.assertEqual(allocations.differences(figures, allocations.measured(OUTPUT)), [])
        moved = allocations.measured(OUTPUT.replace("allocations: 15446", "allocations: 15447"))
        self.assertEqual(
            allocations.differences(figures, moved),
            ["rdf-csv export: allocation calls 15,446 stated, 15,447 measured"],
        )

    def test_a_window_on_one_side_only_differs(self):
        figures = allocations.stated(DOCUMENT)[1]
        first, second = OUTPUT.splitlines(keepends=True)
        self.assertEqual(
            allocations.differences(figures, allocations.measured(first)),
            ["view-trig compare: stated, and the probe does not write it"],
        )
        added = allocations.measured(OUTPUT + second.replace("compare", "freeze"))
        self.assertEqual(
            allocations.differences(figures, added),
            ["view-trig freeze: the probe writes it, and it is not stated"],
        )

    def test_another_compiler_or_target_is_refused(self):
        settings = allocations.stated(DOCUMENT)[0]
        allocations.admit(settings, allocations.installed(VERSION))
        for old, new, name in (
            ("release: 1.0.0", "release: 1.0.1", "compiler is rustc 1.0.1 (abcdef012)"),
            ("commit-hash: abcdef012", "commit-hash: 012abcdef", "compiler is rustc 1.0.0 (012abcdef)"),
            ("host: x86_64", "host: aarch64", "target is aarch64-unknown-linux-gnu"),
        ):
            with self.subTest(setting=new):
                present = allocations.installed(VERSION.replace(old, new))
                with self.assertRaisesRegex(allocations.Refused, "Nothing was compared") as raised:
                    allocations.admit(settings, present)
                self.assertIn(name, str(raised.exception))

    def test_inherited_flags_and_compiler_do_not_reach_the_build(self):
        inherited = {
            "CARGO_ENCODED_RUSTFLAGS": "-Ctarget-cpu=native",
            "RUSTFLAGS": "-C opt-level=1",
            "RUSTC": "another-compiler",
            "CARGO_HOME": "/kept",
        }
        with mock.patch.dict(os.environ, inherited):
            environment = allocations.environment("stated-compiler")
        self.assertNotIn("CARGO_ENCODED_RUSTFLAGS", environment)
        self.assertEqual(environment["RUSTFLAGS"], allocations.FLAGS)
        self.assertEqual(environment["RUSTC"], "stated-compiler")
        self.assertEqual(environment["CARGO_HOME"], "/kept")

    def test_a_refresh_writes_what_a_comparison_reads(self):
        present = allocations.installed(VERSION.replace("release: 1.0.0", "release: 1.0.1"))
        figures = {"csv-json ledger": (39, 7278, 1755, 3545), "rdf-csv export": (1, 2, 3, 4)}
        document = allocations.refreshed(DOCUMENT, present, figures)
        self.assertEqual(allocations.stated(document), (present, figures))
        self.assertTrue(document.startswith("Text before the settings.\n\n```text\n"))
        self.assertTrue(document.endswith("| `rdf-csv export` | 1 | 2 | 3 | 4 |\n\nText after the table.\n"))

    def test_a_document_without_one_block_or_one_whole_table_is_refused(self):
        row = "| `rdf-csv export` | 15,446 | 3,248,647 | 1,505,000 | 1,987,776 |\n"
        for name, document in (
            ("no table", DOCUMENT.replace(allocations.HEADER, "| Window |")),
            ("two tables", DOCUMENT + "\n" + allocations.HEADER + "\n"),
            ("no rule", DOCUMENT.replace(allocations.RULE, "| --- |")),
            ("no block", DOCUMENT.replace("```text", "```sh")),
            ("settings out of order", DOCUMENT.replace("target: ", "host: ")),
            ("a row of three figures", DOCUMENT.replace("| 1,987,776 |", "|")),
            ("one window twice", DOCUMENT.replace(row, row + row)),
        ):
            with self.subTest(document=name), self.assertRaises(allocations.Refused):
                allocations.stated(document)
        with self.assertRaises(allocations.Refused):
            allocations.measured(OUTPUT + "warning: unused\n")

    def test_no_hook_gate_or_hosted_job_runs_the_measurement(self):
        root = allocations.ROOT
        named = [
            line
            for line in (root / "Makefile").read_text().splitlines()
            if "allocations" in line
            and not line.startswith(".PHONY:")
            and "--example refusal_allocations" not in line
        ]
        self.assertEqual(
            named,
            [
                "allocations:",
                "\tpython3 -B tools/allocations.py",
                "allocations-refresh:",
                "\tpython3 -B tools/allocations.py --refresh",
            ],
        )
        readers = [
            *sorted((root / ".github" / "workflows").iterdir()),
            *sorted((root / ".githooks").iterdir()),
        ]
        self.assertGreaterEqual(len(readers), 2)
        self.assertEqual([path.name for path in readers if "allocations" in path.read_text()], [])


if __name__ == "__main__":
    unittest.main()
