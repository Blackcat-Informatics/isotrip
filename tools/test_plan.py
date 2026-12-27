# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the plan of the hosted jobs on recorded paths, trees and job results."""

import ast
import contextlib
import os
from pathlib import Path
import posixpath
import re
import subprocess
import tempfile
import unittest
from unittest import mock

import formats
import plan

ROOT = Path(__file__).resolve().parents[1]
# A Markdown file that Rust source includes at compile time.
INCLUDED = re.compile(r'include_(?:str|bytes)!\(\s*"([^"]+\.md)"')
DOCUMENTS = ["README.md", "docs/releases.md", "bindings/README.md", "reference/README.md"]


def needs(planning: str, code: str | None, check: str, minimum: str) -> dict[str, dict]:
    """Return the `needs` context of the summary job as GitHub renders it."""
    outputs = {} if code is None else {"code": code}
    return {
        "plan": {"result": planning, "outputs": outputs},
        "check": {"result": check, "outputs": {}},
        "minimum": {"result": minimum, "outputs": {}},
    }


class PlanTest(unittest.TestCase):
    def test_only_documents_alone_plan_no_build(self):
        self.assertEqual(plan.plan(DOCUMENTS), {"code": False})
        self.assertEqual(plan.plan([]), {"code": False})
        self.assertEqual(plan.plan(None), {"code": True})
        for path in (
            "crates/isotrip/src/lib.rs",
            ".github/workflows/rust.yml",
            "LICENSE-MIT",
            "crates/isotrip/OPTIMIZATIONS.md",
            "docs/HOW_TO_OPTIMIZE.md",
            "examples/climate.md",
            "bindings/cli/README.md",
        ):
            with self.subTest(path=path):
                self.assertEqual(plan.plan([*DOCUMENTS, path]), {"code": True})

    def test_markdown_that_a_source_names_is_no_document(self):
        def tracked(pattern):
            names = subprocess.check_output(["git", "ls-files", "-z", pattern], cwd=ROOT)
            return [name for name in os.fsdecode(names).split("\0") if name]

        named = set()
        for source in tracked("*.rs"):
            text = (ROOT / source).read_text(encoding="utf-8")
            named.update(
                posixpath.normpath(posixpath.join(posixpath.dirname(source), target))
                for target in INCLUDED.findall(text)
            )
        # A program names a file from the repository root, or by its last part in any directory.
        # The plan itself is no reader, and no job runs the allocation measurement.
        for source in tracked("*.py"):
            if source.startswith("reference/") or posixpath.basename(source).startswith("test_"):
                continue
            if source in ("tools/plan.py", "tools/allocations.py"):
                continue
            tree = ast.parse((ROOT / source).read_text(encoding="utf-8"))
            for node in ast.walk(tree):
                if isinstance(node, ast.Constant) and isinstance(node.value, str):
                    if node.value.endswith(".md") and node.value != ".md":
                        name = posixpath.normpath(node.value)
                        named.add(name)
                        if "/" not in name:
                            named.add(f"directory/{name}")
        self.assertLessEqual({"examples/climate.md", "bindings/cli/README.md"}, named)
        self.assertEqual([path for path in sorted(named) if plan.document(path)], [])

    def test_markdown_that_the_format_register_reads_is_no_document(self):
        rows = formats.load_register(ROOT, [])
        read = {row["path"] for table in formats.ROW_FILES.values() for row in rows[table]}
        self.assertIn("spec/fidelity/isotrip-fidelity-0.3.md", read)
        self.assertEqual(
            [path for path in sorted({*read, formats.DOCUMENT}) if plan.document(path)], []
        )

    def test_a_guide_renamed_to_a_document_plans_a_build(self):
        environment = {
            name: value for name, value in os.environ.items() if not name.startswith("GIT_")
        }
        with (
            tempfile.TemporaryDirectory() as directory,
            contextlib.chdir(directory),
            mock.patch.dict(os.environ, environment, clear=True),
        ):

            def git(*arguments: str) -> str:
                return subprocess.check_output(["git", *arguments], text=True).strip()

            git("init", "--quiet")
            Path("OPTIMIZATIONS.md").write_text("# Optimize\n\nOne table of measures.\n")
            git("add", "OPTIMIZATIONS.md")
            before = git("write-tree")
            git("mv", "OPTIMIZATIONS.md", "README.md")
            after = git("write-tree")
            paths = plan.changed(before, after)
        self.assertEqual(sorted(paths), ["OPTIMIZATIONS.md", "README.md"])
        self.assertEqual(plan.plan(paths), {"code": True})

    def test_a_job_passes_only_as_its_group_was_planned(self):
        gates = {"check": "code", "minimum": "code"}
        for case in (
            needs("success", "true", "success", "success"),
            needs("success", "false", "skipped", "skipped"),
        ):
            with self.subTest(case=case):
                self.assertEqual(plan.verdict(case, gates), [])
        for case, stops in (
            (needs("success", "true", "skipped", "success"), ["check: skipped with code=true"]),
            (needs("success", "true", "failure", "success"), ["check: failure with code=true"]),
            (
                needs("success", "true", "success", "cancelled"),
                ["minimum: cancelled with code=true"],
            ),
            (needs("success", "false", "success", "skipped"), ["check: success with code=false"]),
            (
                needs("failure", None, "skipped", "skipped"),
                [
                    "plan: failure",
                    "check: skipped with code=None",
                    "minimum: skipped with code=None",
                ],
            ),
        ):
            with self.subTest(case=case):
                self.assertEqual(plan.verdict(case, gates), stops)

    def test_the_needed_jobs_and_the_gated_jobs_are_the_same(self):
        passed = needs("success", "true", "success", "success")
        difference = ": the needed jobs and the gated jobs differ"
        self.assertEqual(plan.verdict(passed, {"check": "code"}), ["minimum" + difference])
        self.assertEqual(
            plan.verdict(passed, {"check": "code", "minimum": "code", "pages": "code"}),
            ["pages" + difference],
        )


if __name__ == "__main__":
    unittest.main()
