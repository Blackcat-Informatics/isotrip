# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check the reference gates independently of Cargo's registry cache."""

from collections import Counter
from pathlib import Path
import tempfile
import unittest

import census

R = "https://blackcatinformatics.ca/raf/report/1#"
XSD = "http://www.w3.org/2001/XMLSchema#"
LEDGER = Path(__file__).with_name("census-thin-rust.ttl")

# Recorded from `cargo metadata --locked --format-version 1`, keeping the
# family's packages and two members, with the checkout path shortened.
MEMBER = "path+file:///work/crates/"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index#"
METADATA = {
    "packages": [
        {"name": "isotrip-ledger", "id": MEMBER + "isotrip-ledger#0.1.0", "dependencies": [
            {"name": "purrdf-hash", "kind": None},
            {"name": "thin-rust-error", "kind": None},
        ]},
        {"name": "isotrip-mime", "id": MEMBER + "isotrip-mime#0.1.0", "dependencies": [
            {"name": "purrdf-hash", "kind": None},
            {"name": "thin-rust-alloc-probe", "kind": "dev"},
        ]},
        {"name": "thin-rust-alloc-probe", "id": REGISTRY + "thin-rust-alloc-probe@0.1.0",
         "dependencies": []},
        {"name": "thin-rust-error", "id": REGISTRY + "thin-rust-error@0.1.0", "dependencies": [
            {"name": "thin-rust-alloc-probe", "kind": "dev"},
        ]},
    ],
    "workspace_members": [MEMBER + "isotrip-ledger#0.1.0", MEMBER + "isotrip-mime#0.1.0"],
    "resolve": {"nodes": [
        {"id": MEMBER + "isotrip-ledger#0.1.0", "features": []},
        {"id": MEMBER + "isotrip-mime#0.1.0", "features": []},
        {"id": REGISTRY + "thin-rust-alloc-probe@0.1.0", "features": []},
        {"id": REGISTRY + "thin-rust-error@0.1.0", "features": ["default", "std"]},
    ]},
}

# Recorded from the helper ledger.
HELPER = "".join(line + "\n" for line in (
    'VERSION "1.2"',
    "BASE <https://blackcatinformatics.ca/.well-known/genid/raf-report/"
    "02d04ec90fe967a4085a2affbe4c41712dbd57bba7a712bc3cd8c378da6cf766>",
    f"<> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <{R}Ledger> .",
    f'<> <{R}excludeDir> "bindings" .',
    f'<> <{R}minTokens> "1"^^<{XSD}integer> .',
    f'<> <{R}normalForm> "1"^^<{XSD}integer> .',
    f'<> <{R}reportForm> "6"^^<{XSD}integer> .',
    f'<> <{R}root> "." .',
))

# Recorded from the thin-rust-* index of a snapshot with one function that
# returns `anyhow::Result<()>`.
REPORT = ("https://blackcatinformatics.ca/.well-known/genid/raf-report/"
          "a2b87a8a73c049892ef0ba87b2df27be6b0ff0cd9031c73a56bd4eb099051354")
UNIT = f"<{REPORT}#unit/isotrip_ledger::census_probe::denied@crates/isotrip-ledger/src/census_probe.rs:6:55>"
INDEX = "".join(line + "\n" for line in (
    f'<{REPORT}#job/thin-rust-error> <{R}copies> "1"^^<{XSD}integer> .',
    f'<{REPORT}#job/thin-rust-error> <{R}jobId> "thin-rust-error" .',
    f"<{REPORT}#job/thin-rust-error> <{R}match> {UNIT} .",
    f'{UNIT} <{R}file> "crates/isotrip-ledger/src/census_probe.rs" .',
    f'{UNIT} <{R}line> "6"^^<{XSD}integer> .',
    f'{UNIT} <{R}symbol> "isotrip_ledger::census_probe::denied" .',
))


MANIFEST = """[package]
name = "sample"
exclude = ["/examples", "/tests"]

[[test]]
name = "suite"
harness = false

[[test]]
name = "named"
path = "tests/named/main.rs"
"""


class ShippedPackages(unittest.TestCase):
    def test_a_copy_holds_what_the_manifest_packages(self):
        files = {
            "Cargo.toml": MANIFEST,
            "src/lib.rs": "mod tests;\n",
            "src/tests/unit.rs": "fn in_the_package() {}\n",
            "tests/suite.rs": "fn left_out() {}\n",
            "tests/named/main.rs": "fn left_out() {}\n",
            "tests/data/case.txt": "left out\n",
            "examples/tour.rs": "fn main() {}\n",
        }
        with tempfile.TemporaryDirectory() as directory:
            source, dest = Path(directory) / "source", Path(directory) / "copy" / "sample"
            for name, content in files.items():
                (source / name).parent.mkdir(parents=True, exist_ok=True)
                (source / name).write_text(content, encoding="utf-8")
            census.shipped(source, dest)
            found = {file.relative_to(dest).as_posix(): file.read_text(encoding="utf-8")
                     for file in dest.rglob("*") if file.is_file()}
        self.assertEqual(found, {
            "Cargo.toml": MANIFEST,
            "src/lib.rs": "mod tests;\n",
            "src/tests/unit.rs": "fn in_the_package() {}\n",
            "tests/suite.rs": "",
            "tests/named/main.rs": "",
        })

    def test_an_exclusion_is_one_top_level_name(self):
        manifest = Path("crates/sample/Cargo.toml")
        self.assertEqual(census.left_out(manifest, {"exclude": ["/tests"]}), {"tests"})
        self.assertEqual(census.left_out(manifest, {}), set())
        for entry in ("tests", "/tests/data", "/*.md", "/..", "!/tests"):
            with self.assertRaisesRegex(SystemExit, "crates/sample/Cargo.toml: give each"):
                census.left_out(manifest, {"exclude": [entry]})
        with self.assertRaisesRegex(SystemExit, "crates/sample/Cargo.toml: Cargo ignores"):
            census.left_out(manifest, {"include": ["/src", "/tests"], "exclude": ["/tests"]})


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


class ThinRustRules(unittest.TestCase):
    def test_cargo_resolution_sets_sealed_features_and_required_jobs(self):
        self.assertEqual(census.packages(METADATA, "thin-rust-"), {
            "thin-rust-alloc-probe": [], "thin-rust-error": ["default", "std"],
        })
        # The probe is only a development dependency, so it needs no job.
        self.assertEqual(census.production(METADATA, "thin-rust-"), {"thin-rust-error"})

    def test_the_comparison_takes_its_own_size_limit_and_keeps_the_rest(self):
        rules = LEDGER.read_text(encoding="utf-8")
        composed = census.thin_rust_ledger(HELPER, rules)
        kept = [line for line in HELPER.splitlines(keepends=True) if "#minTokens>" not in line]
        self.assertEqual(composed, "".join(kept) + rules)
        self.assertIn("r:minTokens 7 ;", rules)
        for ledger in (HELPER.replace("#minTokens>", "#maxFileBytes>"), HELPER + HELPER):
            with self.assertRaisesRegex(SystemExit, "exactly one minTokens"):
                census.thin_rust_ledger(ledger, rules)

    def test_job_matches_come_from_the_index(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "index.nt"
            path.write_text(INDEX, encoding="utf-8")
            self.assertEqual(census.jobs(path), {"thin-rust-error": (1, [
                "crates/isotrip-ledger/src/census_probe.rs:6 isotrip_ledger::census_probe::denied",
            ])})

    def test_a_copy_count_without_a_readable_match_still_fails(self):
        # The recorded index without its match and unit rows: RAF counts a
        # copy that the index names no place for.
        counted = "".join(line + "\n" for line in INDEX.splitlines()[:2])
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "index.nt"
            path.write_text(counted, encoding="utf-8")
            found = census.jobs(path)
        self.assertEqual(found, {"thin-rust-error": (1, [])})
        with self.assertRaisesRegex(SystemExit, "FORBIDDEN thin-rust-error copies 1"):
            census.check_thin_rust([], found, {"thin-rust-error"})

    def test_no_record_holds_a_copy_or_a_forbidden_construct(self):
        clean = {"thin-rust-error": (0, [])}
        census.check_thin_rust([], clean, {"thin-rust-error"})
        copy = ("crates/isotrip-ledger/src/census_probe.rs\tisotrip_ledger::census_probe::rendered"
                "\tbody/9288a653440d77371728fc3f1659860f33757bc8f80391885038fd8b029656d1"
                "\tthin_rust_error::io::rendered")
        with self.assertRaisesRegex(SystemExit, "REFERENCE-COPY crates/isotrip-ledger"):
            census.check_thin_rust([copy], clean, {"thin-rust-error"})
        found = {"thin-rust-error": (1, ["crates/isotrip-ledger/src/census_probe.rs:6 denied"])}
        with self.assertRaisesRegex(SystemExit, "FORBIDDEN thin-rust-error crates/"):
            census.check_thin_rust([], found, {"thin-rust-error"})
        for required in (set(), {"thin-rust-error", "thin-rust-json"}):
            with self.assertRaisesRegex(SystemExit, "one job"):
                census.check_thin_rust([], clean, required)
