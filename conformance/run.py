# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Compare dataset observations against a pinned, independently versioned corpus."""

import argparse
import json
import platform
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

from corpus import Outcome, grade, load

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "vectors/dataset/1.0.0.toml"


def require_pin(module, name):
    """Refuse an installed package of another version than `requirements.txt` pins."""
    requirements = Path(__file__).with_name("requirements.txt")
    lines = requirements.read_text(encoding="utf-8").splitlines()
    pins = dict(line.split("==") for line in lines if line)
    if module.__version__ != pins[name]:
        raise ValueError(
            f"{name} {module.__version__} is installed, "
            f"and conformance/requirements.txt pins {name}=={pins[name]}"
        )


def rust(cases):
    """Send only data and controls to the Rust public API adapter."""
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    packages = {p["name"]: p for p in lock["package"]}
    observer = {
        "name": "isotrip-model",
        "version": packages["isotrip-model"]["version"],
        "build": "release, default features",
        "revision": subprocess.check_output(
            ["git", "describe", "--always", "--dirty", "--abbrev=40"],
            cwd=ROOT,
            text=True,
        ).strip(),
        "parser": packages["purrdf-rdf"]["source"],
        "labelling": packages["purrdf-core"]["source"],
        "decoder": packages["purrdf-lex"]["source"],
        "limits": "combined across both inputs per case",
    }
    with tempfile.TemporaryDirectory() as directory:
        batch = Path(directory) / "requests.json"
        output = Path(directory) / "observations.json"
        batch.write_text(
            json.dumps([case.request for case in cases.values()]), encoding="utf-8"
        )
        subprocess.run(
            [
                "cargo",
                "run",
                "--release",
                "--locked",
                "-p",
                "isotrip-model",
                "--example",
                "observe",
                "--",
                batch,
                output,
            ],
            check=True,
            cwd=ROOT,
            stdout=sys.stderr,
        )
        return observer, set(cases), json.loads(output.read_bytes())


def independent(cases):
    """Use a separate parser and equality implementation on ground default graphs."""
    try:
        import pyoxigraph as ox
    except ImportError as error:
        raise ValueError(
            "install conformance/requirements.txt for the independent observer"
        ) from error
    require_pin(ox, "pyoxigraph")

    def ground(document):
        quads = set(ox.parse(document, format=ox.RdfFormat.N_TRIPLES))
        if not quads or any(
            not isinstance(q.subject, ox.NamedNode)
            or not isinstance(q.object, (ox.NamedNode, ox.Literal))
            for q in quads
        ):
            raise ValueError("expected nonempty ground N-Triples without triple terms")
        return quads

    results = []
    selected = {name for name, case in cases.items() if case.ground}
    for name in sorted(selected):
        request = cases[name].request
        try:
            same = ground(request["left"]) == ground(request["right"])
        except (SyntaxError, ValueError) as error:
            results.append(
                {"id": name, "outcome": "invalid-input", "detail": str(error)}
            )
        else:
            outcome = Outcome.EQUAL if same else Outcome.UNEQUAL
            results.append({"id": name, "outcome": outcome, "detail": ""})
    observer = {
        "name": "pyoxigraph",
        "version": ox.__version__,
        "parser": "Oxigraph N-Triples",
        "comparison": "ground quad set equality",
        "decoder": "none",
        "limits": "semantic cases only, no Rust resource controls",
    }
    return observer, selected, results


def run(path, observers):
    identity, cases = load(path)
    reports = [grade(identity, cases, *observe(cases)) for observe in observers]
    return {
        "corpus": identity,
        "scope": "dataset equality subset only",
        "shared": ["fixture bytes", "manifest reader", "grader"],
        "shared_generated_logic": [],
        "platform": platform.platform(),
        "python": platform.python_version(),
        "coverage": reports,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, default=MANIFEST)
    parser.add_argument(
        "--observer", choices=["rust", "independent", "both"], default="both"
    )
    args = parser.parse_args()
    observers = {
        "rust": [rust],
        "independent": [independent],
        "both": [rust, independent],
    }
    try:
        report = run(args.manifest, observers[args.observer])
    except (OSError, ValueError, TypeError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    print(json.dumps(report, indent=2, sort_keys=True))
    return int(any(group["counts"]["failed"] for group in report["coverage"]))


if __name__ == "__main__":
    sys.exit(main())
