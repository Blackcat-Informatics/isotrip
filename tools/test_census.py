# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check the PurRDF reference gate independently of Cargo's registry cache."""

from collections import Counter
from pathlib import Path
import tempfile
import unittest

import census


class ReferenceCopies(unittest.TestCase):
    def test_shrinking_rejects_substitution_and_preserves_multiplicity(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "copies.tsv"
            row = "src/lib.rs\tapp::read\tbody/abc\tpurrdf_lex::read"
            path.write_text((row + "\n") * 2)
            for shrink in (False, True):
                for copies in ([row] * 3, [row, row.replace("abc", "def")]):
                    with self.assertRaisesRegex(SystemExit, "REFERENCE-COPY"):
                        census.check_copies(Counter(copies), shrink, path)
            with self.assertRaisesRegex(SystemExit, "census-shrink"):
                census.check_copies(Counter([row]), False, path)
            census.check_copies(Counter([row]), True, path)
            self.assertEqual(path.read_text(), row + "\n")

    def test_a_match_moves_only_when_its_earlier_place_gives_it_up(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "copies.tsv"
            row = "src/lib.rs\tapp::read\tbody/abc\tpurrdf_lex::read"
            moved = "src/io.rs\tapp::io::read\tbody/abc\tpurrdf_lex::read"
            path.write_text(row + "\n")
            for shrink in (False, True):
                for copies in ([row, moved], [moved.replace("purrdf_lex", "purrdf_xsd")]):
                    with self.assertRaisesRegex(SystemExit, "REFERENCE-COPY"):
                        census.check_copies(Counter(copies), shrink, path)
            with self.assertRaisesRegex(SystemExit, "census-shrink"):
                census.check_copies(Counter([moved]), False, path)
            census.check_copies(Counter([moved]), True, path)
            self.assertEqual(path.read_text(), moved + "\n")

    def test_incomplete_index_cannot_remove_debt(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "index.nt"
            path.touch()
            with self.assertRaisesRegex(SystemExit, "registry receipts"):
                list(census.witnesses(path, [("purrdf-lex", "5.1.3", "abc")], {"isotrip"}))
            with self.assertRaisesRegex(SystemExit, "consumer set"):
                list(census.witnesses(path, [], {"isotrip"}))
