# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise the workspace and outside package gates on small recorded inputs."""

from pathlib import Path
import tempfile
import tomllib
import unittest

import check

# A lockfile as Cargo records it: three members, one PurRDF package and what they bring.
LOCKFILE = """
[[package]]
name = "isotrip"
version = "0.1.0"
dependencies = ["purrdf-stack"]

[[package]]
name = "isotrip-cli"
version = "0.1.0"
dependencies = ["isotrip", "tempfile"]

[[package]]
name = "isotrip-python"
version = "0.1.0"
dependencies = ["isotrip", "pyo3"]

[[package]]
name = "purrdf-stack"
version = "5.1.3"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["libc"]

[[package]]
name = "libc"
version = "0.2.192"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "pyo3"
version = "0.30.1"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["libc"]

[[package]]
name = "tempfile"
version = "3.27.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["fastrand 2.5.0"]

[[package]]
name = "fastrand"
version = "2.5.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"""
MEMBERS = {("isotrip", "0.1.0"), ("isotrip-cli", "0.1.0"), ("isotrip-python", "0.1.0")}
REASONS = {
    "libc": "inherited: through purrdf-stack",
    "pyo3": "approved: chosen by isotrip-python",
    "tempfile": "due for removal: chosen by isotrip-cli",
    "fastrand": "due for removal: brought by tempfile",
}


def entries(reasons):
    """Read reasons through the parser that reads `deny.toml`."""
    features = [{"crate": name, "reason": reason} for name, reason in reasons.items()]
    return check.listed_outside({"bans": {"features": features}})


class OutsidePackages(unittest.TestCase):
    def check(self, reasons=REASONS, changed=(), added=()):
        packages = {package["name"]: package for package in tomllib.loads(LOCKFILE)["package"]}
        for name, change in dict(changed).items():
            packages.setdefault(name, {"name": name, "version": "1.0.0"}).update(change)
        lockfiles = {"bindings/Cargo.lock": [*packages.values(), *added]}
        check.check_outside(entries(reasons), lockfiles, MEMBERS)

    def test_outside_package_needs_an_entry(self):
        self.check()
        unlisted = {name: reason for name, reason in REASONS.items() if name != "fastrand"}
        with self.assertRaisesRegex(
            SystemExit,
            "bindings/Cargo.lock holds the outside package fastrand 2.5.0, which deny.toml does "
            "not list. It arrives by isotrip-cli -> tempfile -> fastrand. Remove the dependency "
            "that brings it, or name fastrand in deny.toml and state its approval",
        ):
            self.check(unlisted)

    def test_entry_needs_a_lockfile_that_holds_it(self):
        with self.assertRaisesRegex(SystemExit, "deny.toml lists heck, which no lockfile holds"):
            self.check(REASONS | {"heck": "approved: brought by pyo3"})

    def test_member_depends_directly_only_where_the_entry_names_it(self):
        # isotrip-cli names tempfile and isotrip-python names pyo3, and the check passes.
        self.check()
        for member, package in (("isotrip-cli", "fastrand"), ("isotrip-cli", "pyo3")):
            dependencies = ["isotrip", "tempfile", package]
            with self.subTest(package=package), self.assertRaisesRegex(
                SystemExit,
                f"bindings/Cargo.lock: {member} depends directly on the outside package "
                f"{package}, and the entry of {package} in deny.toml does not name {member} "
                f"under `chosen by`",
            ):
                self.check(changed={member: {"dependencies": dependencies}})
        # A package of ours may depend on a package that a member chose.
        reasons = REASONS | {"pyo3": REASONS["pyo3"] + "; through purrdf-stack"}
        self.check(reasons, {"purrdf-stack": {"dependencies": ["libc", "pyo3"]}})

    def test_chosen_by_names_a_member_that_depends_on_the_package(self):
        with self.assertRaisesRegex(
            SystemExit,
            "names isotrip-python under `chosen by` in the entry of tempfile, but no lockfile "
            "shows the member isotrip-python depending on tempfile directly",
        ):
            self.check(REASONS | {"tempfile": REASONS["tempfile"] + ", isotrip-python"})
        self.check(REASONS | {"tempfile": REASONS["tempfile"]})

    def test_brought_by_names_an_outside_package_that_depends_on_the_package(self):
        self.check()  # fastrand names tempfile, which depends on it
        with self.assertRaisesRegex(
            SystemExit,
            "names fastrand under `brought by` in the entry of tempfile, but no lockfile shows "
            "fastrand depending on tempfile directly",
        ):
            self.check(REASONS | {"tempfile": REASONS["tempfile"] + "; brought by fastrand"})
        for other in ("pyo3", "isotrip", "isotrip-cli"):
            with self.subTest(other=other), self.assertRaisesRegex(
                SystemExit,
                f"names {other} under `brought by` in the entry of fastrand, but {other} is not "
                f"an outside package with an entry marked due for removal",
            ):
                self.check(REASONS | {"fastrand": f"due for removal: brought by {other}"})

    def test_through_names_the_crates_of_ours_that_bring_the_package(self):
        # tempfile and fastrand arrive through purrdf-stack, which depends on tempfile alone.
        arrival = {"purrdf-stack": {"dependencies": ["libc", "tempfile"]}}
        through = REASONS | {
            "tempfile": REASONS["tempfile"] + "; through purrdf-stack",
            "fastrand": REASONS["fastrand"] + "; through purrdf-stack",
        }
        self.check(through, arrival)
        with self.assertRaisesRegex(
            SystemExit,
            "The entry of fastrand in deny.toml does not name purrdf-stack under `through`, "
            "and a lockfile shows purrdf-stack bringing fastrand by a path of outside packages",
        ):
            self.check(through | {"fastrand": REASONS["fastrand"]}, arrival)
        with self.assertRaisesRegex(
            SystemExit,
            "names isotrip under `through` in the entry of pyo3, but no lockfile shows isotrip "
            "bringing pyo3 by a path of outside packages",
        ):
            self.check(REASONS | {"pyo3": REASONS["pyo3"] + "; through isotrip"})

    def test_our_own_package_needs_no_entry(self):
        registry = {"source": check.CRATES_IO}
        ours = ("thin-rust-error", "entailkit", "gmeow-ns")
        self.check(changed={name: registry for name in ours})
        for name, change in (
            ("vendored", {}),
            ("purrdf-fork", {"source": "git+https://example.org/purrdf#0123abc"}),
            ("purrdfs", registry),
        ):
            with self.subTest(name=name), self.assertRaisesRegex(SystemExit, "outside package"):
                self.check(changed={name: change})
        # A path or Git package that has the name of one of ours is outside, whichever of the
        # two packages the lockfile lists last. The refusal names that package alone and the
        # member that takes it, and its entry names that member alone. The passing neighbour
        # holds ours alone.
        own = {"name": "purrdf-core", "version": "5.1.3", "source": check.CRATES_IO}
        uses = {"isotrip": {"dependencies": ["purrdf-stack", "purrdf-core 5.1.3"]}}
        self.check(changed=uses, added=[own])
        uses["isotrip-cli"] = {"dependencies": ["isotrip", "tempfile", "purrdf-core 0.0.1"]}
        entry = REASONS | {"purrdf-core": "due for removal: chosen by isotrip-cli"}
        path = {"name": "purrdf-core", "version": "0.0.1", "dependencies": ["libc"]}
        for foreign in (path, path | {"source": "git+https://x#0"}):
            for added in ([own, foreign], [foreign, own]):
                with self.subTest(added=added), self.assertRaises(SystemExit) as refused:
                    self.check(changed=uses, added=added)
                self.assertRegex(
                    str(refused.exception),
                    r"^bindings/Cargo.lock holds the outside package purrdf-core 0.0.1, which "
                    r"deny.toml does not list. It arrives by isotrip-cli -> purrdf-core\. "
                    r"[^\n]*$",
                )
                self.check(entry, changed=uses, added=added)
        # A package without a source may be the member in a lockfile that is out of date, and
        # the refusal says so. A Git package of that name cannot be, and it gets no such advice.
        for source in ({}, {"source": "git+https://x#0"}):
            member = {"name": "isotrip-cli", "version": "0.0.1"} | source
            with self.subTest(member=member), self.assertRaises(SystemExit) as refused:
                self.check(added=[member])
            message = str(refused.exception)
            self.assertIn("holds the outside package isotrip-cli 0.0.1, which", message)
            stale = "the lockfile is out of date: update it with Cargo." in message
            self.assertEqual(stale, not source)

    def test_dependency_names_one_package(self):
        # Cargo adds the version, then the source, where the name, then the version, is shared,
        # and it writes no source for a path package.
        git = "git+https://example.org/purrdf?rev=1"
        keys = [
            ("purrdf-core", "5.1.3", check.CRATES_IO),
            ("purrdf-core", "5.1.3", ""),
            ("purrdf-core", "5.1.3", git + "#0123abc"),
            ("libc", "0.2.192", check.CRATES_IO),
        ]
        for dependency, key in (
            ("libc", keys[3]),
            ("purrdf-core 5.1.3", keys[1]),
            (f"purrdf-core 5.1.3 ({check.CRATES_IO})", keys[0]),
            (f"purrdf-core 5.1.3 ({git})", keys[2]),
        ):
            self.assertEqual(check.dependency_key(dependency, keys, "Cargo.lock"), key)
        # Without a source, two packages that both have one stay apart.
        for dependency, among in (
            ("purrdf-core 0.0.1", keys),
            ("itoa", keys),
            ("purrdf-core 5.1.3 (git+https://example.org/other)", keys),
            ("purrdf-core 5.1.3", [keys[0], keys[2]]),
        ):
            with self.subTest(dependency=dependency), self.assertRaisesRegex(
                SystemExit, "Cargo.lock: the dependency `[^`]+` names no one package"
            ):
                check.dependency_key(dependency, among, "Cargo.lock")

    def test_reason_has_the_fixed_form(self):
        parsed = check.parse_reason("approved: chosen by a; brought by b, c-d; through e")
        self.assertEqual(
            parsed, check.Entry("approved", {"a"}, {"b", "c-d"}, {"e"})
        )
        for reason in (
            "due for removal: chosen by isotrip-cli",
            "due for removal: brought by tempfile",
            "inherited: through purrdf-stack",
            "inherited: brought by getrandom; through purrdf-stack",
        ):
            self.assertIsNotNone(check.parse_reason(reason))
        for reason, fault in (
            ("binding tool: chosen by a", "the mark `binding tool` is none of"),
            ("approved", "the mark `approved` is none of|is not `MARK"),
            ("approved: ", "is not `MARK"),
            ("approved: brought by a.", "is not `MARK"),
            ("approved: brought by a,b", "is not `MARK"),
            ("approved: brought by a; chosen by b", "is not `MARK"),
            ("approved: chosen by a; chosen by b", "is not `MARK"),
            ("inherited: chosen by a; through b", "an inherited entry has no `chosen by`"),
            ("inherited: brought by a", "an inherited entry needs a `through`"),
            ("approved: through a", "entry marked approved needs a `chosen by` or a `brought"),
            ("due for removal: through a", "marked due for removal needs a `chosen by`"),
        ):
            with self.subTest(reason=reason), self.assertRaisesRegex(ValueError, fault):
                check.parse_reason(reason)

    def test_entry_names_the_package_and_the_fault(self):
        with self.assertRaisesRegex(SystemExit, "the entry of libc: an inherited entry needs"):
            entries({"libc": "inherited: brought by getrandom"})
        reason = "inherited: through purrdf-stack"
        for features in ([{"reason": reason}], [{"crate": "libc", "reason": reason}] * 2):
            with self.subTest(features=features), self.assertRaisesRegex(SystemExit, "one entry"):
                check.listed_outside({"bans": {"features": features}})
        # An entry has the keys `crate` and `reason` only, so that it restricts no feature.
        entry = {"crate": "libc", "reason": reason}
        check.listed_outside({"bans": {"features": [entry]}})
        with self.assertRaisesRegex(
            SystemExit, "the entry of libc has the key `deny`, and an entry has the keys"
        ):
            check.listed_outside({"bans": {"features": [entry | {"deny": ["default"]}]}})


class ReasonerIsolation(unittest.TestCase):
    def test_ordinary_conversion_admits_no_reasoner(self):
        check.check_reasoner_free("isotrip", "isotrip v0.1.0\npurrdf-core v5.1.3\n")
        for name in ("purrdf-datalog", "purrdf-entail", "entailkit-core"):
            with self.assertRaisesRegex(SystemExit, f"isotrip must not depend on {name}"):
                check.check_reasoner_free("isotrip", f"isotrip v0.1.0\n{name} v5.1.3 (*)\n")


class ModelStandsAlone(unittest.TestCase):
    def test_only_the_helper_packages_of_the_model_remain(self):
        listing = "isotrip-value v0.1.0\nisotrip-derive v0.1.0\n" + "".join(
            f"{name} v5.1.3\n" for name in sorted(check.MODEL_PURRDF_PACKAGES)
        )
        check.check_model_stands_alone(listing)

    def test_a_package_of_the_rdf_model_fails(self):
        for name in ("purrdf-core", "purrdf-iri", "purrdf-cdt", "purrdf-regex"):
            with self.subTest(name=name), self.assertRaisesRegex(SystemExit, f"resolves {name}"):
                check.check_model_stands_alone(f"isotrip-value v0.1.0\npurrdf-hash v5.1.3\n{name} v5.1.3 (*)\n")

    def test_the_package_named_purrdf_fails(self):
        with self.assertRaisesRegex(SystemExit, "resolves purrdf$"):
            check.check_model_stands_alone("isotrip-value v0.1.0\npurrdf v5.1.3\n")

    def test_an_empty_listing_fails(self):
        for listing in ("", "\n"):
            with self.subTest(listing=listing), self.assertRaisesRegex(SystemExit, "does not name it"):
                check.check_model_stands_alone(listing)


class CodecIsolation(unittest.TestCase):
    def test_document_engine_admits_no_physical_codec(self):
        check.check_codec_free(
            "isotrip-convert", "isotrip-convert v0.1.0\nisotrip-profile v0.1.0\npurrdf-core v5.1.3\n"
        )
        for name in ("isotrip-columnar", "polars-arrow-format", "parquet-format-safe"):
            with self.assertRaisesRegex(SystemExit, f"isotrip-convert must not depend on {name}"):
                check.check_codec_free("isotrip-convert", f"isotrip-convert v0.1.0\n{name} v0.2.1 (*)\n")


class OptimizationGuides(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.summary = self.root / "docs/HOW_TO_OPTIMIZE.md"
        self.summary.parent.mkdir()
        self.table = "| Package | Guide |\n| --- | --- |\n"
        self.content = "".join(
            f"## {section}\n\nDetails.\n\n"
            for section in ("Automatic", "Opt-in", "Maximum throughput", "Minimum memory", "Trade-offs")
        )
        for path in ("crates/a/Cargo.toml", "bindings/b/pyproject.toml"):
            manifest = self.root / path
            manifest.parent.mkdir(parents=True)
            manifest.touch()
            guide = manifest.with_name("OPTIMIZATIONS.md")
            guide.write_text(self.content, encoding="utf-8")
            self.table += f"| {manifest.parent.name} | [Guide](../{guide.relative_to(self.root)}) |\n"
        self.guide = self.root / "bindings/b/OPTIMIZATIONS.md"
        self.row = "| b | [Guide](../bindings/b/OPTIMIZATIONS.md) |\n"
        self.summary.write_text(self.table, encoding="utf-8")

    def test_packages_with_two_manifests_need_one_guide(self):
        (self.root / "bindings/b/Cargo.toml").touch()
        check.check_optimizations(self.root)
        self.guide.unlink()
        with self.assertRaisesRegex(SystemExit, "Missing .*bindings/b/OPTIMIZATIONS.md"):
            check.check_optimizations(self.root)

    def test_table_must_match_packages(self):
        for row, reason in (
            ("", "exactly one row"),
            (self.row * 2, "exactly one row"),
            (self.row.replace("bindings/b", "bindings/other"), "unknown package guide"),
            ("| b | Missing |\n", "one guide link"),
        ):
            with self.subTest(row=row), self.assertRaisesRegex(SystemExit, reason):
                self.summary.write_text(self.table.replace(self.row, row), encoding="utf-8")
                check.check_optimizations(self.root)

    def test_empty_missing_or_duplicate_section(self):
        for section in ("", "## Automatic\n\n", "## Automatic\n\nDetails.\n\n" * 2):
            with self.subTest(section=section), self.assertRaisesRegex(SystemExit, "## Automatic"):
                self.guide.write_text(
                    self.content.replace("## Automatic\n\nDetails.\n\n", section), encoding="utf-8"
                )
                check.check_optimizations(self.root)
