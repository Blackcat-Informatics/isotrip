# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Judge the runs of a behaviour case without a built command."""

import json
from pathlib import Path
import tempfile
import unittest

import behaviour
from behaviour import Outcome

REPLY = {name: [name] for name in behaviour.MEMBERS}
PASSING = {
    "conversion": Outcome(0, b"", b"parquet -> csv, 2 primary losses\n", behaviour.PRODUCT),
    "discovery": Outcome(0, b"", b"", json.dumps(REPLY).encode()),
    "unknown endpoint": Outcome(1, b"", b"Error: unknown format supplied-definition\n", None),
}


class JudgeTest(unittest.TestCase):
    def test_the_three_required_outcomes_show_an_unmet_case(self):
        self.assertEqual(behaviour.judge("unmet", PASSING), [])

    def test_any_other_outcome_fails(self):
        """Nothing that did not run or that ended otherwise counts as a pass."""
        conversion, discovery, unknown = (PASSING[step] for step in behaviour.STEPS)
        advertised = {**REPLY, "definitions": ["supplied-definition"]}
        named = {**REPLY, "routes": ["supplied-definition"]}
        failing = {
            "a missing binary": ("conversion", Outcome(None, b"", b"not found", None)),
            "a signal": ("conversion", conversion._replace(status=-11)),
            "an invalid fixture": (
                "conversion", Outcome(1, b"", b"Error: invalid Parquet\n", None)
            ),
            "another product": ("conversion", conversion._replace(product=b"region\r\n")),
            "a crash": ("discovery", discovery._replace(status=101)),
            "no reply": ("discovery", discovery._replace(product=None)),
            "a new member": (
                "discovery", discovery._replace(product=json.dumps(advertised).encode())
            ),
            "a listed definition": (
                "discovery", discovery._replace(product=json.dumps(named).encode())
            ),
            "a resolved endpoint": ("unknown endpoint", unknown._replace(status=0)),
            "another exit status": ("unknown endpoint", unknown._replace(status=2)),
            "an unrelated refusal": (
                "unknown endpoint", unknown._replace(stderr=b"Error: unknown format csv\n")
            ),
            "a product beside the refusal": (
                "unknown endpoint", unknown._replace(product=b"x")
            ),
        }
        for name, (step, outcome) in failing.items():
            with self.subTest(name):
                self.assertTrue(behaviour.judge("unmet", {**PASSING, step: outcome}))

    def test_another_fixture_fails_before_any_run(self):
        """A file with other pages would make the case pass without a version 2 page."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / behaviour.CASES).parent.mkdir(parents=True)
            (root / behaviour.CASES).write_text(
                f"[[case]]\nid = '{behaviour.PAGE_VERSIONS}'\nstate = 'unmet'\n"
                "fixture = 'list.parquet'\n",
                encoding="utf-8",
            )
            (root / "list.parquet").write_bytes(b"PAR1")
            failures = behaviour.check(root, root / "no-command")
        self.assertEqual(len(failures), 1)
        self.assertIn("version 2", failures[0])

    def test_a_skipped_step_and_a_met_case_fail(self):
        for step in behaviour.STEPS:
            with self.subTest(step):
                rest = {key: value for key, value in PASSING.items() if key != step}
                self.assertTrue(behaviour.judge("unmet", rest))
        self.assertTrue(behaviour.judge("met", PASSING))


if __name__ == "__main__":
    unittest.main()
