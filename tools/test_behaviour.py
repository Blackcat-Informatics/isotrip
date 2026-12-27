# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check which public command outcomes satisfy the registered behaviour."""

import hashlib
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import behaviour

DELIVERY = {
    "status": "committed", "product": behaviour.PRODUCT, "witness": "80",
    "report": "01", "commitment": hashlib.sha256(b"\x01").hexdigest(),
}


class JudgeTest(unittest.TestCase):
    def observe(self, wide, narrow, verification):
        with patch.object(behaviour, "command", return_value={}), patch.object(
            behaviour, "invoke", side_effect=[wide, narrow, verification]
        ):
            behaviour.observe(None, None, None, None)

    def test_both_revisions_and_inverse_are_required(self):
        verified = {"status": "verified"}
        self.observe(DELIVERY, behaviour.EXCLUDED, verified)
        for bad in [
            dict(DELIVERY, product={"primary": b"AB\n\n\n".hex()}),
            dict(DELIVERY, witness=None), dict(DELIVERY, commitment="00"),
        ]:
            with self.assertRaises(ValueError):
                self.observe(bad, behaviour.EXCLUDED, verified)
        for bad in [
            DELIVERY, {"status": "error"}, dict(behaviour.EXCLUDED, product=behaviour.PRODUCT),
            {"status": "error", "error": dict(behaviour.EXCLUDED["error"], record="other")},
            {"status": "error", "error": dict(behaviour.EXCLUDED["error"], code="E_TYPE")},
        ]:
            with self.assertRaises(ValueError):
                self.observe(DELIVERY, bad, verified)
        with self.assertRaises(ValueError):
            self.observe(DELIVERY, behaviour.EXCLUDED, {"status": "error"})

    def test_another_fixture_fails_before_any_run(self):
        """A different file could pass the case without exercising a version 2 page."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            cases = root / behaviour.CASES
            cases.parent.mkdir(parents=True)
            cases.write_text(
                "".join(
                    f"[[case]]\nid = '{name}'\nstate = 'met'\nfixture = 'list.parquet'\n"
                    for name in behaviour.REQUIRED
                ),
                encoding="utf-8",
            )
            (root / "list.parquet").write_bytes(b"PAR1")
            with patch.object(behaviour, "observe") as observe:
                failures = behaviour.check(root, root / "no-command")
                observe.assert_not_called()
        self.assertEqual(len(failures), 1)
        self.assertIn("version 2", failures[0])

    def test_failure_to_run_is_never_an_exclusion(self):
        with tempfile.TemporaryDirectory() as work:
            for fault in (subprocess.CalledProcessError(-11, "command"), FileNotFoundError()):
                with patch.object(subprocess, "run", side_effect=fault):
                    with self.assertRaises(type(fault)):
                        behaviour.invoke("command", Path(work), {})
