# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Publication boundaries. No registry writes or network access."""

import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import release


class Publication(unittest.TestCase):
    def test_reject_untrusted_source(self):
        event = dict(RELEASE_TARGET="all", GITHUB_REPOSITORY=release.REPOSITORY,
                     GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_REF="refs/tags/v1.2.3")
        for key, value in [
            ("RELEASE_TARGET", "rust"),
            ("GITHUB_EVENT_NAME", "push"),
            ("GITHUB_REPOSITORY", "fork/isotrip"),
            ("GITHUB_REF", "refs/heads/main"),
            ("GITHUB_REF", "refs/tags/v1.2.4"),
        ]:
            with self.subTest(key=key, value=value), patch.dict(os.environ, event | {key: value}):
                with self.assertRaisesRegex(SystemExit, "Dispatch publication"):
                    release.check_source("1.2.3", True)

    def test_resume_only_identical_releases(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            archive = directory / "isotrip-1.2.3.crate"
            archive.write_bytes(b"verified")
            bootstrap = {"vers": "0.0.0"}
            current = dict(vers="1.2.3", yanked=False, cksum=release.digest(archive))

            def pending(*entries):
                index = io.BytesIO(b"\n".join(json.dumps(row).encode() for row in entries))
                with patch("urllib.request.urlopen", return_value=index):
                    return list(release.pending(["isotrip"], "1.2.3", directory))

            self.assertEqual(pending(bootstrap), ["isotrip"])
            self.assertEqual(pending(bootstrap, current), [])
            with self.assertRaisesRegex(SystemExit, "Missing bootstrap"):
                pending(current)
            with self.assertRaisesRegex(SystemExit, "yanked"):
                pending(bootstrap, current | {"yanked": True})
            archive.write_bytes(b"different")
            with self.assertRaisesRegex(SystemExit, "differs"):
                pending(bootstrap, current)
