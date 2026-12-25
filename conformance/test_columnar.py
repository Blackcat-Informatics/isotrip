# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Hold the columnar cross-read to a failure where PyArrow is missing."""

from pathlib import Path
import runpy
import sys
import unittest
from unittest import mock


class MissingReader(unittest.TestCase):
    def test_missing_pyarrow_fails_and_names_the_requirements(self):
        script = Path(__file__).with_name("columnar.py")
        # A `None` module makes its import raise, as an absent package does.
        with mock.patch.dict(sys.modules, {"pyarrow": None}):
            with self.assertRaisesRegex(SystemExit, "conformance/requirements.txt"):
                runpy.run_path(str(script))


if __name__ == "__main__":
    unittest.main()
