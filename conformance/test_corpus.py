# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check rejection boundaries with small, isolated changes to the corpus."""

import hashlib
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from corpus import grade, load
from run import MANIFEST, independent, run


class CorpusTests(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.manifest = Path(directory.name) / MANIFEST.name
        self.table = self.manifest.with_name("v1.tsv")
        self.original = MANIFEST.read_text(encoding="utf-8")
        self.manifest.write_text(self.original, encoding="utf-8")

    def test_missing_input_then_wrong_digest(self):
        with self.assertRaises(FileNotFoundError):
            load(self.manifest)
        self.table.write_bytes(b"truncated")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            load(self.manifest)

    def test_unknown_expectation_is_not_a_negative_case(self):
        self.table.write_bytes(MANIFEST.with_name(self.table.name).read_bytes())
        self.manifest.write_text(
            self.original.replace("refusal:E_LIMIT", "refusal:E_UNKNOWN"),
            encoding="utf-8",
        )
        with self.assertRaisesRegex(ValueError, "E_UNKNOWN"):
            load(self.manifest)

    def replace_input(self, before, after):
        original = MANIFEST.with_name(self.table.name).read_bytes()
        changed = original.replace(before, after)
        self.table.write_bytes(changed)
        self.manifest.write_text(
            self.original.replace(
                hashlib.sha256(original).hexdigest(),
                hashlib.sha256(changed).hexdigest(),
            ),
            encoding="utf-8",
        )

    def test_unicode_line_separator_is_literal_data(self):
        self.replace_input(b'"cat"', '"a\u2028b"'.encode())
        _, cases = load(self.manifest)
        self.assertIn('"a\u2028b"', cases["language"].request["left"])

    def test_independent_observer_catches_changed_expectation(self):
        self.replace_input(b"iri\tfalse\t", b"iri\ttrue\t")
        (group,) = run(self.manifest, [independent])["coverage"]
        self.assertEqual(group["counts"]["failed"], 1)
        case = next(c for c in group["cases"] if c["id"] == "iri")
        self.assertEqual((case["expected"], case["observed"]), ("equal", "unequal"))

    def test_missing_or_duplicate_result_cannot_complete_a_batch(self):
        identity, cases = load(MANIFEST)
        result = {"id": "iri", "outcome": "unequal", "detail": ""}
        for rows in ([], [result, result]):
            with self.assertRaises(ValueError):
                grade(identity, cases, {}, {"iri"}, rows)
