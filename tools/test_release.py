# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Publication boundaries. No registry writes or network access."""

import io
import json
import os
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import urllib.error

import release


class Publication(unittest.TestCase):
    def test_release_must_ship_the_current_package_guide(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            archive = directory / "isotrip-1.2.3.crate"
            with tarfile.open(archive, "w") as output:
                for filename in ("LICENSE-APACHE", "LICENSE-MIT", "LICENSE-MULAN"):
                    output.add(release.ROOT / filename, f"{archive.stem}/{filename}")
            with self.assertRaisesRegex(SystemExit, "Missing .*OPTIMIZATIONS.md"):
                release.verify_archives(["isotrip"], "1.2.3", directory)
            with tarfile.open(archive, "a") as output:
                output.addfile(tarfile.TarInfo(f"{archive.stem}/OPTIMIZATIONS.md"))
            with self.assertRaisesRegex(SystemExit, "Check OPTIMIZATIONS.md"):
                release.verify_archives(["isotrip"], "1.2.3", directory)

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

    def test_github_release_uses_the_version_tag(self):
        event = dict(RELEASE_TARGET="github", GITHUB_REPOSITORY=release.REPOSITORY,
                     GITHUB_EVENT_NAME="workflow_dispatch",
                     GITHUB_REF="refs/tags/v1.2.3-rust")
        with patch.dict(os.environ, event):
            with self.assertRaisesRegex(SystemExit, "from the v1.2.3 tag"):
                release.check_source("1.2.3", True)
        with patch.dict(os.environ, event | {"RELEASE_TARGET": "unknown"}):
            with self.assertRaisesRegex(SystemExit, "Unknown release target"):
                release.check_source("1.2.3", True)

    def test_command_archive_needs_the_release_version_and_carries_its_terms(self):
        with tempfile.TemporaryDirectory() as temp:
            program = Path(temp) / "isotrip"
            program.write_bytes(b"program")
            program.chmod(0o755)
            with patch("subprocess.check_output", return_value="isotrip 1.2.2\n"):
                with self.assertRaisesRegex(SystemExit, "not 1.2.3"):
                    release.check_command(program, "1.2.3")
            path = release.archive_command(program, "1.2.3", "wasm32-wasip1", Path(temp) / "out")
            self.assertEqual(path.name, "isotrip-1.2.3-wasm32-wasip1.tar.gz")
            root = "isotrip-1.2.3-wasm32-wasip1"
            with tarfile.open(path) as archive:
                self.assertEqual(set(archive.getnames()), {
                    f"{root}/{name}" for name in (
                        "isotrip", "LICENSE-APACHE", "LICENSE-MIT", "LICENSE-MULAN", "README.md")})
                self.assertEqual(archive.getmember(f"{root}/isotrip").mode & 0o777, 0o755)

    def test_each_target_attests_exactly_its_files(self):
        crates = {"isotrip-1.2.3.crate", "isotrip-core-1.2.3.crate"}
        bindings = {"isotrip-1.2.3.tgz", "isotrip-1.2.3-cp311-abi3-linux_x86_64.whl"}
        commands = {f"isotrip-1.2.3-{target}.tar.gz" for target in (
            "x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl",
            "aarch64-apple-darwin", "x86_64-apple-darwin", "wasm32-wasip1")}
        for target, expected in (("all", crates | bindings | commands), ("github", commands),
                                 ("bindings", bindings), ("rust", crates)):
            expected = expected | {"isotrip.spdx.json"}
            patterns = release.release_files(["isotrip", "isotrip-core"], "1.2.3", target)
            with self.subTest(target=target), tempfile.TemporaryDirectory() as temp:
                incoming, output = Path(temp) / "incoming", Path(temp) / "verified"
                for name in expected:
                    path = incoming / f"job-{name}" / name
                    path.parent.mkdir(parents=True)
                    path.write_text(name)
                with patch("sys.stdout", io.StringIO()):
                    release.collect(patterns, incoming, output)
                sums = (output / "SHA256SUMS").read_text().splitlines()
                self.assertEqual(sums, [f"{release.digest(output / name)}  {name}"
                                        for name in sorted(expected)])
                for name in expected:
                    self.assertEqual((output / name).read_text(), name)
                stray = incoming / "stray.crate"
                stray.touch()
                with self.assertRaisesRegex(SystemExit, "Unexpected release files"):
                    release.collect(patterns, incoming, Path(temp) / "stray")
                stray.unlink()
                path = incoming / "job-isotrip.spdx.json" / "isotrip.spdx.json"
                copy = incoming / "copy" / path.name
                copy.parent.mkdir()
                copy.touch()
                with self.assertRaisesRegex(SystemExit, "Expected one .* found .*, "):
                    release.collect(patterns, incoming, Path(temp) / "repeated")
                copy.unlink()
                path.unlink()
                with self.assertRaisesRegex(SystemExit, r"Expected one .* found \[\]"):
                    release.collect(patterns, incoming, Path(temp) / "missing")

    def test_publish_only_attested_crates(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            archive = directory / "isotrip-1.2.3.crate"
            sums = directory / "SHA256SUMS"
            archive.write_bytes(b"verified")
            sums.write_text(f"{release.digest(archive)}  {archive.name}\n")
            release.check_attested(["isotrip"], "1.2.3", directory, sums)
            with self.assertRaisesRegex(SystemExit, "Missing .*isotrip-core"):
                release.check_attested(["isotrip", "isotrip-core"], "1.2.3", directory, sums)
            archive.write_bytes(b"different")
            with self.assertRaisesRegex(SystemExit, "not an attested file"):
                release.check_attested(["isotrip"], "1.2.3", directory, sums)

    def test_rehearsal_names_every_package_that_the_registry_lacks(self):
        bootstrap = json.dumps({"vers": "0.0.0"}).encode()
        unknown = urllib.error.HTTPError("https://index.crates.io", 404, "Not Found", None, None)

        def index(url, timeout):
            if url.endswith("/isotrip"):
                return io.BytesIO(bootstrap)
            if url.endswith("/isotrip-late"):
                return io.BytesIO(json.dumps({"vers": "0.1.0"}).encode())
            raise unknown

        with patch("urllib.request.urlopen", side_effect=index):
            self.assertEqual(list(release.registered(["isotrip"])), ["isotrip"])
            with self.assertRaisesRegex(
                    SystemExit, "crates.io for isotrip-late, isotrip-new. Register each package"):
                release.registered(["isotrip-new", "isotrip", "isotrip-late"])
        refused = urllib.error.HTTPError("https://index.crates.io", 503, "Unavailable", None, None)
        with patch("urllib.request.urlopen", side_effect=refused):
            with self.assertRaises(urllib.error.HTTPError):
                release.registered(["isotrip"])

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
            with self.assertRaisesRegex(SystemExit, "No 0.0.0 registration"):
                pending(current)
            with self.assertRaisesRegex(SystemExit, "yanked"):
                pending(bootstrap, current | {"yanked": True})
            archive.write_bytes(b"different")
            with self.assertRaisesRegex(SystemExit, "differs"):
                pending(bootstrap, current)
