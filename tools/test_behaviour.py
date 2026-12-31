# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check which public command outcomes satisfy the registered behaviour."""

import hashlib
import json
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

    def test_every_observation_of_the_members_is_required(self):
        def observe(replies):
            with patch.object(behaviour, "layered", return_value={}), patch.object(
                behaviour, "invoke", side_effect=replies
            ):
                behaviour.observe_members(None, None, None, None)

        joined = {"status": "converted", "primary": behaviour.JOINED.hex()}
        stored = {"status": "converted", "primary": (b"<" + behaviour.JOINED + b">").hex()}
        coded = {"status": "converted", "primary": "01"}
        met = [
            joined, behaviour.SINGLE_MEMBER, behaviour.WITHDRAWN, behaviour.OVER_CEILING, joined,
            stored, joined, coded, joined, behaviour.WITHDRAWN,
        ]
        observe(met)
        first = dict(joined, primary=b"first member\n".hex())
        other = dict(
            behaviour.SINGLE_MEMBER,
            error=dict(behaviour.SINGLE_MEMBER["error"], record="other"),
        )
        for index, bad in [
            (0, first), (0, behaviour.SINGLE_MEMBER), (1, joined), (1, other),
            (2, joined), (2, behaviour.OVER_CEILING), (3, joined), (3, behaviour.WITHDRAWN),
            (4, first), (4, behaviour.OVER_CEILING),
            (5, coded), (5, behaviour.WITHDRAWN), (6, first), (7, stored),
            (7, behaviour.WITHDRAWN), (8, first), (9, joined), (9, coded),
        ]:
            with self.subTest(index=index, reply=bad), self.assertRaises(ValueError):
                observe(met[:index] + [bad] + met[index + 1:])

    def test_every_observation_of_the_lines_is_required(self):
        def observe(replies):
            with patch.object(behaviour, "stored", return_value={"authority": {}}), patch.object(
                behaviour, "invoke", side_effect=replies
            ), patch.object(
                behaviour, "LINES_PRODUCT_SHA256", hashlib.sha256(b"\x01").hexdigest()
            ):
                behaviour.observe_lines(None, None, b"\x01", None)

        converted = {"status": "converted", "primary": "01"}
        def refused(error):
            return {"status": "refused", "report": json.dumps({"error": error}).encode().hex()}

        copied = {"status": "committed", "primary": "01"}
        met = [
            converted, behaviour.ENDED_LINES, behaviour.WITHDRAWN, copied,
            refused(behaviour.ENDED_LINES["error"]),
            refused(dict(behaviour.WITHDRAWN["error"], record="0", offset="13")),
            copied, refused(behaviour.WITHDRAWN["error"]), {"routes": []},
        ]
        observe(met)
        error = behaviour.ENDED_LINES["error"]
        for index, bad in [
            (0, dict(converted, primary="02")), (0, behaviour.ENDED_LINES),
            (1, converted), (1, dict(behaviour.ENDED_LINES, error=dict(error, record=None))),
            (1, dict(behaviour.ENDED_LINES, error=dict(error, code="E_ROUTE"))),
            (2, converted), (2, behaviour.ENDED_LINES),
            (3, dict(copied, primary="02")), (4, copied), (5, met[7]),
            (6, converted), (7, copied), (8, {"routes": [["itp-lift-1", "asset-03", "itp-a"]]}),
        ]:
            with self.subTest(index=index, reply=bad), self.assertRaises(ValueError):
                observe(met[:index] + [bad] + met[index + 1:])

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
