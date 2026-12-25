# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the package optimization guide gate on a small checkout."""

from pathlib import Path
import tempfile
import unittest

import check


class ReasonerIsolation(unittest.TestCase):
    def test_ordinary_conversion_admits_no_reasoner(self):
        check.check_reasoner_free("isotrip", "isotrip v0.1.0\npurrdf-core v5.1.3\n")
        for name in ("purrdf-datalog", "purrdf-entail", "entailkit-core"):
            with self.assertRaisesRegex(SystemExit, f"isotrip must not depend on {name}"):
                check.check_reasoner_free("isotrip", f"isotrip v0.1.0\n{name} v5.1.3 (*)\n")


class ModelStandsAlone(unittest.TestCase):
    def test_only_the_helper_packages_of_the_model_remain(self):
        listing = "isotrip-value v0.1.0\nisotrip-derive v0.1.0\n" + "".join(
            f"{name} v5.1.3\n" for name in sorted(check.MODEL_PURRDF_PACKAGES)
        )
        check.check_model_stands_alone(listing)

    def test_a_package_of_the_rdf_model_fails(self):
        for name in ("purrdf-core", "purrdf-iri", "purrdf-cdt", "purrdf-regex"):
            with self.subTest(name=name), self.assertRaisesRegex(SystemExit, f"resolves {name}"):
                check.check_model_stands_alone(f"isotrip-value v0.1.0\npurrdf-hash v5.1.3\n{name} v5.1.3 (*)\n")

    def test_the_package_named_purrdf_fails(self):
        with self.assertRaisesRegex(SystemExit, "resolves purrdf$"):
            check.check_model_stands_alone("isotrip-value v0.1.0\npurrdf v5.1.3\n")

    def test_an_empty_listing_fails(self):
        for listing in ("", "\n"):
            with self.subTest(listing=listing), self.assertRaisesRegex(SystemExit, "does not name it"):
                check.check_model_stands_alone(listing)


class OptimizationGuides(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.summary = self.root / "docs/HOW_TO_OPTIMIZE.md"
        self.summary.parent.mkdir()
        self.table = "| Package | Guide |\n| --- | --- |\n"
        self.content = "".join(
            f"## {section}\n\nDetails.\n\n"
            for section in ("Automatic", "Opt-in", "Maximum throughput", "Minimum memory", "Trade-offs")
        )
        for path in ("crates/a/Cargo.toml", "bindings/b/pyproject.toml"):
            manifest = self.root / path
            manifest.parent.mkdir(parents=True)
            manifest.touch()
            guide = manifest.with_name("OPTIMIZATIONS.md")
            guide.write_text(self.content, encoding="utf-8")
            self.table += f"| {manifest.parent.name} | [Guide](../{guide.relative_to(self.root)}) |\n"
        self.guide = self.root / "bindings/b/OPTIMIZATIONS.md"
        self.row = "| b | [Guide](../bindings/b/OPTIMIZATIONS.md) |\n"
        self.summary.write_text(self.table, encoding="utf-8")

    def test_packages_with_two_manifests_need_one_guide(self):
        (self.root / "bindings/b/Cargo.toml").touch()
        check.check_optimizations(self.root)
        self.guide.unlink()
        with self.assertRaisesRegex(SystemExit, "Missing .*bindings/b/OPTIMIZATIONS.md"):
            check.check_optimizations(self.root)

    def test_table_must_match_packages(self):
        for row, reason in (
            ("", "exactly one row"),
            (self.row * 2, "exactly one row"),
            (self.row.replace("bindings/b", "bindings/other"), "unknown package guide"),
            ("| b | Missing |\n", "one guide link"),
        ):
            with self.subTest(row=row), self.assertRaisesRegex(SystemExit, reason):
                self.summary.write_text(self.table.replace(self.row, row), encoding="utf-8")
                check.check_optimizations(self.root)

    def test_empty_missing_or_duplicate_section(self):
        for section in ("", "## Automatic\n\n", "## Automatic\n\nDetails.\n\n" * 2):
            with self.subTest(section=section), self.assertRaisesRegex(SystemExit, "## Automatic"):
                self.guide.write_text(
                    self.content.replace("## Automatic\n\nDetails.\n\n", section), encoding="utf-8"
                )
                check.check_optimizations(self.root)
