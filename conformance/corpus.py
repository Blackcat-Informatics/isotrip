# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Read the portable dataset manifest and grade observation batches."""

import re
import tomllib
from dataclasses import dataclass
from enum import StrEnum
from hashlib import sha256
from pathlib import Path


class Outcome(StrEnum):
    EQUAL = "equal"
    UNEQUAL = "unequal"
    LIMIT = "refusal:E_LIMIT"
    CANCEL = "error:E_CANCEL"


CLAIM = {
    "schema": "isotrip.dataset/1",
    "edition": "0.3",
    "clause": "U.2",
    "role": "dataset-comparator",
    "direction": "symmetric",
    "operation": "datasets_equal",
    "dependencies": ["RDF 1.2", "application/trig"],
    "network": False,
}
LIMITS = {"items", "bytes", "label_bytes", "credit"}


@dataclass(frozen=True)
class Case:
    request: dict
    expected: Outcome
    ground: bool


def fields(value, names, context):
    if not isinstance(value, dict) or value.keys() != set(names):
        raise ValueError(f"{context} requires exactly {sorted(names)}")


def limits(values):
    fields(values, LIMITS, "comparison limits")
    for key, value in values.items():
        if type(value) is not int or not 0 <= value < 2**64:
            raise ValueError(f"invalid limit {key}={value!r}")
    return values


def table(path, inputs):
    fields(inputs, {"file", "sha256", "rows", "ground_ntriples"}, "inputs")
    if not isinstance(inputs["file"], str) or not re.fullmatch(
        r"[\w-]+\.tsv", inputs["file"]
    ):
        raise ValueError("inputs must name a sibling TSV file")
    data = path.with_name(inputs["file"]).read_bytes()
    if sha256(data).hexdigest() != inputs["sha256"]:
        raise ValueError("input SHA-256 mismatch")
    # Split bytes first. Unicode line separators inside a TriG literal
    # are lexical data, even though str.splitlines treats them as breaks.
    header, *rows = (line.decode("utf-8") for line in data.splitlines())
    if header != "case\tequal\tleft\tright" or not rows:
        raise ValueError("missing dataset cases or invalid header")
    if type(inputs["rows"]) is not int or len(rows) != inputs["rows"]:
        raise ValueError("input row count mismatch")
    for row in rows:
        name, verdict, left, right = row.split("\t")
        if not left or not right or verdict not in {"true", "false"}:
            raise ValueError(
                f"{name}: missing document or unknown equality expectation"
            )
        yield name, left, right, Outcome.EQUAL if verdict == "true" else Outcome.UNEQUAL


def load(path: Path):
    """Verify the manifest and exact input bytes before running either observer."""
    content = path.read_bytes()
    spec = tomllib.loads(content.decode())
    fields(spec, {*CLAIM, "revision", "limits", "inputs", "probe"}, "manifest")
    if (
        any(spec[key] != value for key, value in CLAIM.items())
        or spec["network"] is not False
    ):
        raise ValueError("unsupported dataset claim or dependency policy")
    if not isinstance(spec["revision"], str) or not re.fullmatch(
        r"\d+\.\d+\.\d+", spec["revision"]
    ):
        raise ValueError("invalid corpus revision")
    defaults = limits(spec["limits"])
    rows = list(table(path, spec["inputs"]))
    ground = spec["inputs"]["ground_ntriples"]
    if not isinstance(ground, list) or not all(isinstance(s, str) for s in ground):
        raise ValueError("invalid ground N-Triples selection")
    cases = {}

    def add(name, left, right, budget, cancel, expected, independent=False):
        if (
            not isinstance(name, str)
            or not re.fullmatch("[a-z][a-z0-9-]*", name)
            or name in cases
        ):
            raise ValueError(f"duplicate or invalid case {name!r}")
        request = dict(id=name, left=left, right=right, cancel=cancel, **budget)
        cases[name] = Case(request, expected, independent)

    for name, left, right, expected in rows:
        add(name, left, right, defaults, False, expected, name in ground)
    if len(set(ground)) != len(ground) or not set(ground) <= cases.keys():
        raise ValueError("duplicate or missing ground N-Triples case")
    originals = set(cases)
    if not isinstance(spec["probe"], list):
        raise TypeError("expected a list of probes")
    for probe in spec["probe"]:
        fields(probe, {"id", "input", "cancel", "limits", "expect"}, "probe")
        if type(probe["cancel"]) is not bool or not isinstance(probe["limits"], dict):
            raise ValueError("invalid probe controls")
        if not isinstance(probe["input"], str) or probe["input"] not in originals:
            raise ValueError(f"missing probe input {probe['input']!r}")
        source = cases[probe["input"]].request
        add(
            probe["id"],
            source["left"],
            source["right"],
            limits(defaults | probe["limits"]),
            probe["cancel"],
            Outcome(probe["expect"]),
        )
    identity = spec | {"manifest_sha256": sha256(content).hexdigest()}
    return identity, cases


def grade(identity, cases, observer, selected, results):
    """Grade exactly one observation per selected ID, independent of row order."""
    if not selected or not selected <= cases.keys():
        raise ValueError("observer must select a nonempty subset of the corpus")
    if not isinstance(results, list):
        raise TypeError("expected a list of observations")
    observed = {}
    for row in results:
        fields(row, {"id", "outcome", "detail"}, "observation")
        if not all(isinstance(value, str) for value in row.values()):
            raise ValueError("observation fields must be strings")
        name = row["id"]
        if name in observed or name not in selected:
            raise ValueError(f"unexpected or duplicate observation {name!r}")
        observed[name] = row
    if missing := selected - observed.keys():
        raise ValueError(f"missing observations: {sorted(missing)}")

    counts = {
        "discovered": len(cases),
        "applicable": len(selected),
        "attempted": len(observed),
        "passed": 0,
        "expected_refusals": 0,
        "expected_errors": 0,
        "resource_refusals": 0,
        "failed": 0,
        "skipped": len(cases) - len(selected),
    }
    evidence = []
    for name, case in cases.items():
        entry = {"id": name, "expected": case.expected}
        evidence.append(entry)
        if name not in selected:
            entry.update(status="skipped", reason="outside ground N-Triples subset")
            continue
        actual = observed[name]["outcome"]
        entry.update(observed=actual, detail=observed[name]["detail"])
        if actual == Outcome.LIMIT:
            counts["resource_refusals"] += 1
        if actual != case.expected:
            status = "failed"
        elif actual == Outcome.LIMIT:
            status = "expected_refusals"
        elif actual == Outcome.CANCEL:
            status = "expected_errors"
        else:
            status = "passed"
        counts[status] += 1
        entry["status"] = status
    group = {k: identity[k] for k in ("clause", "role", "direction")}
    return dict(group, observer=observer, counts=counts, cases=evidence)
