# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Replay the two checked instances of isotrip-ledger-1 from independent files."""

import csv
from datetime import datetime
import hashlib
import io
import json
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
FILES = ROOT / "examples/ledgers"
KIT = ROOT / "reference/isotrip-0.3/examples"
PROFILE = ROOT / "profiles/climate"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def check(condition, reason):
    if not condition:
        raise ValueError(reason)


def load_case(name, source):
    request, plan, result = (
        (FILES / f"{name}.{stage}.json").read_bytes()
        for stage in ("request", "projected", "realized")
    )
    contract, forecast, actual = map(json.loads, (request, plan, result))
    for item, stage in zip((contract, forecast, actual), ("Contract", "Projected", "Realized")):
        check(item["language"] == "isotrip-ledger-1" and item["stage"] == "stage" + stage, "stage")
    check(forecast["request"] == actual["request"] == digest(request), "request")
    check(actual["projection"] == digest(plan), "projection")
    check(contract["input"] == digest(source), "source")
    check(contract["methods"] == ["residual"] and contract["allowLoss"] == [], "policy")
    check(forecast["method"] == actual["method"] == "residual", "method")
    check(actual["status"] == "committed" and actual["error"] is None, "commit")
    check(actual["coverage"] == "instance", "coverage")
    return contract, forecast, actual


def reopen(result, primary, witness, fmt):
    check(digest(primary) == result["primary"], "primary digest")
    check(witness is not None and result["witness"] == [fmt, digest(witness)], "witness digest")
    data = json.loads(witness.decode("utf-8"))
    check(isinstance(data, list) and len(data) == 2 and data[0] == fmt, "witness format")
    check(isinstance(data[1], list), "witness rows")
    return data[1]


def matrix(source):
    return list(csv.reader(io.StringIO(source.decode(), newline=""), strict=True))


def recover_csv(cells, shape):
    records = []
    for i, (row, item) in enumerate(zip(cells, shape, strict=True)):
        check(isinstance(item, list) and len(item) == 2, "shape row")
        flags, ending = item
        check(isinstance(flags, str) and len(flags) == len(row), "quote flags")
        check(ending in ("lf", "crlf") or (ending == "none" and i == len(cells) - 1), "ending")
        fields = []
        for cell, flag in zip(row, flags, strict=True):
            check(flag in ("0", "1"), "quote flag")
            if flag == "0":
                check(not re.search('[,"\r\n]', cell), "bare cell")
                fields.append(cell)
            else:
                fields.append('"' + cell.replace('"', '""') + '"')
        records.append(",".join(fields) + {"crlf": "\r\n", "lf": "\n", "none": ""}[ending])
    return "".join(records).encode()


def check_csv(primary, witness, result, source):
    cells = json.loads(primary)
    check(cells == matrix(source), "forward cells")
    shape = reopen(result, primary, witness, "csv-shape-1")
    recovered = recover_csv(cells, shape)
    check(matrix(recovered) == cells and recovered == source, "return spelling")
    losses = []
    for i, (flags, ending) in enumerate(shape):
        losses.extend([str(i), str(j)] for j, flag in enumerate(flags) if flag == "0")
        if ending != "crlf":
            losses.append([str(i), "ending"])
    return losses


def climate_domain(context):
    catalog = dict(json.loads((PROFILE / "catalog.json").read_bytes()))
    loaded = []
    names = ("domain.json", "parquet-carrier.json", "parquet.json")
    for name, expected in zip(names, context, strict=True):
        raw = (PROFILE / name).read_bytes()
        declaration = json.loads(raw)
        pin = [declaration["id"], declaration["revision"], digest(raw)]
        check(pin == catalog[name] == expected, "profile pin")
        imports = context[:2] if name == "parquet.json" else []
        check(declaration["imports"] == imports, "profile imports")
        loaded.append(declaration)
    check(loaded[1]["codec"] == "parquet-1", "codec")
    return dict(loaded[0], bounds=loaded[2]["bounds"])


def flat_rows(raw):
    rows = []
    for start, temperature in matrix(raw):
        check(re.fullmatch(r"[1-9][0-9]{2}\.[0-9]{3}", temperature), "scale")
        rows.append([start, temperature.replace(".", "")])
    return rows


def restore_climate(pairs, context):
    rows = []
    for i, ((start, temperature), item) in enumerate(zip(pairs, context, strict=True)):
        check(isinstance(item, list) and len(item) == 2, "context row")
        ordinal, rest = item
        check(ordinal == str(i) and isinstance(rest, list) and len(rest) == 13, "occurrence")
        rows.append([*rest[:2], start, rest[2], temperature, *rest[3:]])
    return rows


def project_climate(domain, count):
    ordinals = [str(i) for i in range(count)]
    keys = [field[0] for field in domain["fields"]]
    keys.extend(sorted({predicate for _, predicate, _ in domain["facts"]}))
    entries = [[key, "0", "conditional", [] if key in ("start", "temperature") else ordinals, []]
               for key in keys]
    entries.append([domain["rule"][1], "0", "unknown", None, None])
    return entries


def matches(record, guard):
    return guard is None or record[guard[0]] == guard[1]


def instant(text):
    value = datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ")
    check(value.strftime("%Y-%m-%dT%H:%M:%SZ") == text, "UTC spelling")
    return value


def climate_evidence(domain, rows):
    """Recompute keyed facts and support for the two logical climate rows."""
    names = [field[0] for field in domain["fields"]]
    records = [dict(zip(names, row, strict=True)) for row in rows]
    check([row[domain["key"]] for row in records] == ["M", "E"], "row keys")
    check([row["flags"] for row in records] == [None, []], "quality flags")
    index = {row[domain["key"]]: row for row in records}
    facts = {}
    for key, record in index.items():
        for field, low, high in domain["bounds"]:
            coefficient = record[field]
            check(isinstance(coefficient, str) and re.fullmatch(r"[1-9][0-9]*", coefficient)
                  and int(low) <= int(coefficient) <= int(high), "root bounds")
        for operation, *args in domain["checks"]:
            if operation == "before":
                left, right = args
                check(instant(record[left]) < instant(record[right]), "interval")
            else:
                check(operation == "eq", "profile check")
                guard, field, expected = args
                if matches(record, guard):
                    check(record[field] == expected, f"constraint on {field}")
        for guard, predicate, value in domain["facts"]:
            if matches(record, guard):
                check((key, predicate) not in facts, "duplicate fact")
                facts[key, predicate] = value

    (operator, rule, target_guard, reference, source_guard, value, delta, result,
     matched, source_checks, target_checks) = domain["rule"]
    target = index["E"]
    check(operator == "sum" and matches(target, target_guard), "target role")
    check(target[reference] == "M", "premise key")
    source = index[target[reference]]
    check(matches(source, source_guard), "source role")
    check(all(source[field] == target[field] for field in matched)
          and all(matches(source, check_pair) for check_pair in source_checks)
          and all(matches(target, check_pair) for check_pair in target_checks), "premises")
    check(int(source[value]) + int(target[delta]) == int(target[result]), "model conclusion")
    return facts, (rule, target[domain["key"]], source[domain["key"]], "InfoSupported")


def check_climate(primary, witness, result, rows, domain):
    facts, support = climate_evidence(domain, rows)
    pairs = flat_rows(primary)
    expected = "".join(f"{row[2]},{row[4][:-3]}.{row[4][-3:]}\n" for row in rows)
    check(primary == expected.encode(), "forward start and temperature")
    context = reopen(result, primary, witness, "climate-context-1")
    recovered = restore_climate(pairs, context)
    check(recovered == rows, "return rows")
    check(climate_evidence(domain, recovered) == (facts, support), "return evidence")
    ordinals = [str(i) for i in range(len(rows))]
    losses = {name: [] if name in ("start", "temperature") else ordinals
              for name, *_ in domain["fields"]}
    for predicate in sorted({predicate for _, predicate, _ in domain["facts"]}):
        losses[predicate] = [str(i) for i, row in enumerate(rows) if (row[0], predicate) in facts]
    losses[support[0]] = [str(i) for i, row in enumerate(rows) if row[0] == support[1]]
    return losses


class LedgerTests(unittest.TestCase):
    def test_csv_projection_and_recovery(self):
        source = (KIT / "input.csv").read_bytes()
        request, plan, result = load_case("csv", source)
        control = (KIT / "residual.request.json").read_bytes()
        report = (KIT / "residual.report.json").read_bytes()
        self.assertEqual(request["control"], digest(control))
        self.assertEqual(result["report"], digest(report))
        native = json.loads(control)
        for field in ("scope", "methods", "allowLoss", "recover"):
            self.assertEqual(request[field], native[field])
        self.assertEqual(request["mapping"], native["route"])
        self.assertEqual((request["context"], request["scope"], request["forward"],
                          request["recover"], request["exclusions"]),
                         ([], "document", ["cells"], "source", []))
        evidence = json.loads(report)
        self.assertEqual(evidence["request"], "file-sha256:" + digest(control))
        self.assertEqual(evidence["input"], "file-sha256:" + digest(source))
        self.assertEqual(native["input"], evidence["input"])
        self.assertEqual((evidence["status"], evidence["recovery"], evidence["check"]),
                         ("committed", "residual", "inverse"))
        self.assertEqual(evidence["commitment"], "file-sha256:" + result["primary"])
        self.assertEqual(evidence["witnesses"], [{"role": "residual", "format": plan["witness"],
                                                "commitment": "file-sha256:" + result["witness"][1]}])
        self.assertEqual(evidence["losses"], [])
        losses = check_csv((KIT / "matrix.json").read_bytes(), (KIT / "shape.json").read_bytes(),
                           result, source)
        self.assertEqual(len(losses), 3)
        self.assertEqual(plan["coverage"], "instance")
        for ledger, certainty in ((plan, "observed"), (result, "verified")):
            self.assertEqual(ledger["entries"], [
                ["cells", "0", certainty, [], []],
                ["csv-syntax", "0", certainty, losses, []],
            ])

    def test_witness_required_and_bound(self):
        source = (KIT / "input.csv").read_bytes()
        primary = (KIT / "matrix.json").read_bytes()
        result = load_case("csv", source)[2]
        altered = (KIT / "shape.json").read_bytes().replace(b'"lf"', b'"crlf"')
        for witness in (None, altered):
            with self.assertRaisesRegex(ValueError, "witness digest"):
                check_csv(primary, witness, result, source)
        result["witness"][1] = digest(altered)
        with self.assertRaisesRegex(ValueError, "return spelling"):
            check_csv(primary, altered, result, source)

    def test_rehashed_witness_still_requires_shape_grammar(self):
        source = (KIT / "input.csv").read_bytes()
        primary = (KIT / "matrix.json").read_bytes()
        result = load_case("csv", source)[2]
        for item, reason in (([["1", "0"], "crlf"], "quote flags"),
                             (["10", "none"], "ending"), ({"10": "crlf"}, "shape row")):
            tag = "csv-shape-1"
            witness = json.dumps([tag, [item, ["01", "lf"]]]).encode()
            with self.subTest(item=item), self.assertRaisesRegex(ValueError, reason):
                check_csv(primary, witness, dict(result, witness=[tag, digest(witness)]), source)

    def test_intrinsic_refusal(self):
        source = (KIT / "input.csv").read_bytes()
        cells = matrix(source)
        canonical = recover_csv(cells, [["1" * len(row), "crlf"] for row in cells])
        self.assertNotEqual(canonical, source)
        control = (KIT / "refuse.request.json").read_bytes()
        self.assertEqual(json.loads(control)["methods"], ["intrinsic"])
        result = json.loads((KIT / "refuse.report.json").read_bytes())
        self.assertEqual(result["request"], "file-sha256:" + digest(control))
        self.assertEqual(result["input"], "file-sha256:" + digest(source))
        self.assertEqual((result["status"], result["error"]["code"]), ("refused", "E_LOSS"))
        self.assertEqual((result["commitment"], result["witnesses"]), (None, []))

    def set_up_climate(self):
        source = (PROFILE / "rows.json").read_bytes()
        request, plan, result = load_case("climate", source)
        self.assertEqual((request["mapping"], request["scope"], request["forward"], request["recover"]),
                         ("climate-flat-1", "rows", ["start", "temperature"], "climate-rows-1"))
        self.assertEqual(request["exclusions"], ["Physical", "Lexical"])
        self.assertIsNone(request["control"])
        self.assertIsNone(result["report"])
        self.assertEqual((plan["coverage"], plan["witness"]), ("shape", "climate-context-1"))
        return (json.loads(source), climate_domain(request["context"]), plan, result,
                (FILES / "climate.csv").read_bytes(), (FILES / "climate.context.json").read_bytes())

    def test_climate_projection_and_recovery(self):
        rows, domain, plan, result, primary, witness = self.set_up_climate()
        self.assertEqual(plan["entries"], project_climate(domain, len(rows)))
        losses = check_climate(primary, witness, result, rows, domain)
        self.assertEqual(result["entries"], [[k, "0", "verified", v, []] for k, v in losses.items()])

    def test_rehashed_climate_pair_still_requires_profile(self):
        rows, domain, _, result, primary, witness = self.set_up_climate()
        for old, new, reason in (("145.F-r1", "other_model", "constraint on model"),
                                 ("12:05:00", "12:00:00", "interval"),
                                 ("C-applies", "unknown", "premises")):
            source = json.loads(json.dumps(rows).replace(old, new))
            altered = witness.replace(old.encode(), new.encode())
            changed = dict(result, witness=["climate-context-1", digest(altered)])
            with self.subTest(reason=reason), self.assertRaisesRegex(ValueError, reason):
                check_climate(primary, altered, changed, source, domain)

    def test_unexpected_loss_and_wrong_occurrence(self):
        rows, domain, _, result, primary, witness = self.set_up_climate()
        rounded = primary.replace(b"289.125", b"289.120")
        with self.assertRaisesRegex(ValueError, "forward"):
            check_climate(rounded, witness, dict(result, primary=digest(rounded)), rows, domain)
        tag, context = json.loads(witness)
        reordered = json.dumps([tag, context[::-1]]).encode()
        with self.assertRaisesRegex(ValueError, "occurrence"):
            check_climate(primary, reordered, dict(result, witness=[tag, digest(reordered)]), rows, domain)
