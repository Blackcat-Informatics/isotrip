# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Publication boundaries. Recorded answers stand for the registries, with no
registry writes or network access."""

import base64
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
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

    def test_a_commit_that_is_not_on_main_is_refused(self):
        event = {"RELEASE_TARGET": "all", "GITHUB_REPOSITORY": release.REPOSITORY,
                 "GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_REF": "refs/tags/v1.2.3",
                 "GITHUB_SHA": "abc"}
        with patch.dict(os.environ, event), patch("subprocess.check_output", return_value="abc\n"):
            with patch("subprocess.run") as ancestry:
                release.check_source("1.2.3", True)
            command = ancestry.call_args.args[0]
            self.assertEqual(command[-3:], ["--is-ancestor", "abc", "origin/main"])
            self.assertIs(ancestry.call_args.kwargs["check"], True)
            with patch("subprocess.run", side_effect=subprocess.CalledProcessError(1, "git")):
                with self.assertRaises(subprocess.CalledProcessError):
                    release.check_source("1.2.3", True)
            with patch.dict(os.environ, {"GITHUB_SHA": "def"}):
                with self.assertRaisesRegex(SystemExit, "Checkout differs"):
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


class Ci(unittest.TestCase):
    COMMIT = "a" * 40

    def run_of(self, **change):
        return {"conclusion": "success", "event": "push", "headBranch": "main",
                "headSha": self.COMMIT} | change

    def check(self, runs):
        with patch("subprocess.check_output", return_value=json.dumps(runs)) as query:
            release.check_ci(self.COMMIT)
        return query.call_args.args[0]

    def test_a_commit_is_published_after_its_push_to_main_passed_ci(self):
        command = self.check([self.run_of()])
        for option, value in (("--workflow", release.CI), ("--commit", self.COMMIT),
                              ("--branch", "main"), ("--event", "push")):
            self.assertEqual(command[command.index(option) + 1], value)

    def test_a_commit_without_a_passed_push_run_is_refused(self):
        for runs in (
            [],
            [self.run_of(conclusion="failure")],
            [self.run_of(conclusion="cancelled")],
            [self.run_of(conclusion="")],
            [self.run_of(event="pull_request", headBranch="topic")],
            [self.run_of(headBranch="topic")],
            [self.run_of(headSha="b" * 40)],
        ):
            with self.subTest(runs=runs), self.assertRaisesRegex(
                    SystemExit, "has not passed in the run for the push of"):
                self.check(runs)

    def test_only_a_publishing_check_reads_ci(self):
        def check(*arguments):
            with patch("sys.argv", ["release.py", *arguments]), patch("os.chdir"), \
                    patch.dict(os.environ, {"GITHUB_SHA": self.COMMIT}), \
                    patch.object(release, "release", return_value=("1.2.3", ["isotrip"])), \
                    patch.object(release, "check_source") as source, \
                    patch.object(release, "check_ci") as ci, patch("builtins.print"):
                release.main()
            return source, ci

        source, ci = check("check")
        source.assert_called_once_with("1.2.3", False)
        ci.assert_not_called()
        source, ci = check("check", "--publish")
        source.assert_called_once_with("1.2.3", True)
        ci.assert_called_once_with(self.COMMIT)


class Uploads(unittest.TestCase):
    PACKAGE = "isotrip-1.2.3.tgz"
    WHEEL = "isotrip-1.2.3-cp311-abi3-linux_x86_64.whl"
    FILES = (PACKAGE, WHEEL, "isotrip-1.2.3-wasm32-wasip1.tar.gz", "SHA256SUMS")

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.built = self.root / "verified"
        self.built.mkdir()
        for name in self.FILES:
            (self.built / name).write_text(name, encoding="utf-8")

    @staticmethod
    def npm(content):
        value = base64.b64encode(hashlib.sha512(content.encode()).digest()).decode()
        return json.dumps({"dist": {"integrity": f"sha512-{value}"}}).encode()

    @staticmethod
    def pypi(*files, yanked=False):
        return json.dumps({"urls": [
            {"filename": name, "digests": {"sha256": hashlib.sha256(content.encode()).hexdigest()},
             "yanked": yanked} for name, content in files]}).encode()

    def lacking(self, registry, answer):
        held = release.served(registry, "1.2.3", lambda url: answer)
        return release.lacking(registry, "1.2.3", self.built, held)

    def test_each_registry_states_its_digest_in_its_own_form(self):
        requested = []

        def get(url):
            requested.append(url)
            return self.npm(self.PACKAGE) if "npm" in url else self.pypi((self.WHEEL, self.WHEEL))

        self.assertEqual(release.served("npm", "1.2.3", get), {
            self.PACKAGE: hashlib.sha512(self.PACKAGE.encode()).hexdigest()})
        self.assertEqual(release.served("pypi", "1.2.3", get), {
            self.WHEEL: hashlib.sha256(self.WHEEL.encode()).hexdigest()})
        self.assertEqual(requested, ["https://registry.npmjs.org/isotrip/1.2.3",
                                     "https://pypi.org/pypi/isotrip/1.2.3/json"])
        sha1 = json.dumps({"dist": {"integrity": "sha1-AAAA"}}).encode()
        with self.assertRaisesRegex(SystemExit, "npm states a sha1 digest"):
            release.served("npm", "1.2.3", lambda url: sha1)

    def test_a_repeated_run_uploads_the_npm_package_only_where_it_is_absent(self):
        self.assertEqual(self.lacking("npm", b""), [self.PACKAGE])
        self.assertEqual(self.lacking("npm", self.npm(self.PACKAGE)), [])
        with self.assertRaisesRegex(SystemExit, f"npm holds a {self.PACKAGE} that this run"):
            self.lacking("npm", self.npm("another package"))

    def test_a_repeated_run_uploads_the_wheel_only_where_it_is_absent(self):
        self.assertEqual(self.lacking("pypi", b""), [self.WHEEL])
        self.assertEqual(self.lacking("pypi", self.pypi((self.WHEEL, self.WHEEL))), [])
        for answer, reason in (
            (self.pypi((self.WHEEL, "another wheel")), f"holds a {self.WHEEL} that this run"),
            (self.pypi(("isotrip-1.2.3.tar.gz", "a source archive")), "holds a isotrip-1.2.3.tar"),
            (self.pypi((self.WHEEL, self.WHEEL), yanked=True), "is yanked"),
        ):
            with self.subTest(reason=reason), self.assertRaisesRegex(SystemExit, reason):
                self.lacking("pypi", answer)

    def test_a_directory_without_the_file_of_a_registry_is_not_an_absent_version(self):
        (self.built / self.PACKAGE).unlink()
        with self.assertRaisesRegex(SystemExit, "Expected one file isotrip-1.2.3.tgz"):
            self.lacking("npm", b"")

    def test_a_repeated_run_uploads_to_the_release_only_the_files_that_it_lacks(self):
        held = self.root / "held"
        held.mkdir()
        everything = sorted(self.FILES)
        self.assertEqual(release.lacking("github", "1.2.3", self.built, release.downloaded(held)),
                         everything)
        for name in everything[:2]:
            (held / name).write_text(name, encoding="utf-8")
        self.assertEqual(release.lacking("github", "1.2.3", self.built, release.downloaded(held)),
                         everything[2:])
        (held / everything[0]).write_text("another file", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, f"github holds a {everything[0]} that this run"):
            release.lacking("github", "1.2.3", self.built, release.downloaded(held))
        (held / everything[0]).write_text(everything[0], encoding="utf-8")
        (held / "stray.txt").write_text("stray", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "github holds a stray.txt"):
            release.lacking("github", "1.2.3", self.built, release.downloaded(held))

    def test_a_registry_that_serves_other_contents_after_the_upload_fails_the_run(self):
        def read(*answers):
            queue = iter(answers)
            return lambda: release.served("pypi", "1.2.3", lambda url: next(queue))

        wheel = self.pypi((self.WHEEL, self.WHEEL))
        with patch("time.sleep") as sleep, patch("builtins.print") as report:
            release.verify("pypi", "1.2.3", self.built, read(wheel), 3, 7)
            sleep.assert_not_called()
            report.assert_called_once_with("pypi holds the built files of 1.2.3")
            release.verify("pypi", "1.2.3", self.built, read(b"", b"", wheel), 3, 7)
            self.assertEqual(sleep.call_count, 2)
            sleep.reset_mock()
            with self.assertRaisesRegex(SystemExit, "pypi holds a .*whl that this run did not"):
                release.verify("pypi", "1.2.3", self.built,
                               read(b"", self.pypi((self.WHEEL, "another wheel"))), 3, 7)
            self.assertEqual(sleep.call_count, 1)
            sleep.reset_mock()
            with self.assertRaisesRegex(SystemExit, "pypi still lacks .*whl"):
                release.verify("pypi", "1.2.3", self.built, read(b"", b""), 2, 7)
            sleep.assert_called_once_with(7)

    def test_the_release_is_compared_once_with_its_downloaded_files(self):
        held = self.root / "held"
        held.mkdir()
        (held / "SHA256SUMS").write_text("SHA256SUMS", encoding="utf-8")
        with patch("time.sleep") as sleep, self.assertRaisesRegex(
                SystemExit, "github still lacks .*tgz"):
            release.verify("github", "1.2.3", self.built, lambda: release.downloaded(held), 1)
        sleep.assert_not_called()

    def test_an_outage_is_not_an_absent_version(self):
        for code in (404, 503):
            error = urllib.error.HTTPError("url", code, "", None, io.BytesIO())
            with self.subTest(code=code), patch("urllib.request.urlopen", side_effect=error):
                if code == 404:
                    self.assertEqual(release.fetch("https://registry.test"), b"")
                else:
                    with self.assertRaisesRegex(SystemExit, "returned 503"):
                        release.fetch("https://registry.test")


class Command(unittest.TestCase):
    """The pending and verify operations as the workflow runs them, from main."""

    FILES = ("SHA256SUMS", "isotrip-1.2.3.tgz", "isotrip-1.2.3-cp311-abi3-linux_x86_64.whl",
             "isotrip-1.2.3-wasm32-wasip1.tar.gz")

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.built = Path(directory.name) / "verified"
        self.held = Path(directory.name) / "held"
        for folder in (self.built, self.held):
            folder.mkdir()
        for name in self.FILES:
            (self.built / name).write_text(name, encoding="utf-8")

    def hold(self, *names):
        for name in names:
            (self.held / name).write_text(name, encoding="utf-8")

    def github(self, operation):
        """Run an operation against the GitHub release files that the test holds."""
        return self.main(operation, "--registry", "github", "--served", str(self.held))

    def main(self, *arguments, served=None):
        """Return what main printed, how it ended and the sleeps between its attempts."""
        output = io.StringIO()
        with patch("sys.argv", ["release.py", *arguments]), patch("os.chdir"), \
                patch("time.sleep") as sleep, patch("sys.stdout", output), \
                patch.object(release, "release", return_value=("1.2.3", ["isotrip"])), \
                patch.object(release, "VERIFIED", self.built), \
                patch.object(release, "served", return_value=served or {}):
            try:
                release.main()
                status = None
            except SystemExit as stop:
                status = str(stop.code)
        return output.getvalue(), status, sleep

    def test_pending_prints_the_names_of_the_missing_files_and_nothing_else(self):
        self.hold("SHA256SUMS")
        output, status, _ = self.github("pending")
        self.assertEqual((output, status), ("isotrip-1.2.3-cp311-abi3-linux_x86_64.whl\n"
                                             "isotrip-1.2.3-wasm32-wasip1.tar.gz\n"
                                             "isotrip-1.2.3.tgz\n", None))
        self.hold(*self.FILES)
        self.assertEqual(self.github("pending")[:2], ("", None))
        self.assertEqual(self.main("pending", "--registry", "npm")[:2],
                         ("isotrip-1.2.3.tgz\n", None))
        self.assertEqual(self.main("pending", "--registry", "pypi")[:2],
                         ("isotrip-1.2.3-cp311-abi3-linux_x86_64.whl\n", None))

    def test_verify_fails_while_a_file_is_missing(self):
        self.hold("SHA256SUMS")
        output, status, sleep = self.github("verify")
        self.assertRegex(status, "github still lacks .*tgz")
        sleep.assert_not_called()
        for registry in ("npm", "pypi"):
            with self.subTest(registry=registry):
                output, status, sleep = self.main("verify", "--registry", registry)
                self.assertRegex(status, f"{registry} still lacks")
                self.assertEqual(sleep.call_count, 39)
                sleep.assert_called_with(15)

    def test_verify_passes_when_every_file_is_held(self):
        self.hold(*self.FILES)
        output, status, sleep = self.github("verify")
        self.assertEqual((output, status), ("v1.2.3 for isotrip, PyPI isotrip and isotrip\n"
                                            "github holds the built files of 1.2.3\n", None))
        sleep.assert_not_called()

    def test_an_operation_and_its_registry_come_together(self):
        for arguments in (("pending",), ("verify",), ("check", "--registry", "npm"),
                          ("pending", "--registry", "github"),
                          ("pending", "--registry", "npm", "--served", str(self.held))):
            with self.subTest(arguments=arguments), patch("sys.stderr", io.StringIO()):
                self.assertEqual(self.main(*arguments)[1], "2")
