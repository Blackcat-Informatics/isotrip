# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise every offered edition 0.3 pair through independent native readers."""

import argparse
import base64
import csv
from hashlib import sha256
import io
import json
from pathlib import Path
import runpy
import subprocess
import tempfile

from pyoxigraph import Literal, NamedNode, Quad, RdfFormat, parse, serialize

ROOT = Path(__file__).resolve().parents[1]
KIT = ROOT / "reference/isotrip-0.3"
WIRE = KIT / "wire-00-02"
FILES = {"itp-a": "vectors/a-one.itp", "itp-s": "vectors/s-one.itp", "itp-c": "compact/one.itp"}
SYNTAX = {"trig12": RdfFormat.TRIG, "turtle12": RdfFormat.TURTLE,
          "ntriples12": RdfFormat.N_TRIPLES, "nquads12": RdfFormat.N_QUADS}
ROW = Quad(NamedNode("urn:s"), NamedNode("urn:p"), Literal("cat"))
POLICY = {"methods": ["intrinsic", "residual", "archival", "irreversible"], "waivers": ["csv-syntax"]}


def digest(data):
    return "file-sha256:" + sha256(data).hexdigest()


def binary(data):
    program = """
import {decode} from './reference/isotrip-0.3/wire-00-02/verify.mjs'
import {readFileSync} from 'node:fs'
process.stdout.write(JSON.stringify(decode(readFileSync(0))))
"""
    return json.loads(subprocess.check_output(
        ["node", "--input-type=module", "-e", program], cwd=ROOT, input=data))


class Observer:
    def __init__(self, executable):
        self.driver = executable.resolve(strict=True)
        self.pairs = set()
        self.positive = self.negative = 0

    def run(self, op, **fields):
        command = {"op": op, **fields}
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "command"
            target = Path(directory) / "reply"
            source.write_bytes(json.dumps(command).encode())
            subprocess.run([self.driver, source, target], check=True)
            return json.loads(target.read_bytes())

    def exercise(self, route, a, b, scope, equality, source, *, case=None, refuse=False, **options):
        if case:
            control = (KIT / "examples" / f"{case}.request.json").read_bytes()
        else:
            control = json.dumps(dict(revision="0.3", id="consumer", route=route, to=b, scope=scope,
                                      requested=equality, recover=equality, methods=["intrinsic"],
                                      allowLoss=[], input=digest(source), dependencies=[], pins={},
                                      **{"from": a}, **options)).encode()
        call = dict(control=control.hex(), source=source.hex(), **POLICY)
        plan = self.run("plan", **call)
        exchange = self.run("convert", **call)
        assert exchange.pop("status") == ("refused" if refuse else "committed"), (route, a, b, exchange)
        for field in ("contract", "projection"):
            assert plan[field] == exchange[field]
        report = json.loads(bytes.fromhex(exchange["report"]))
        assert report["request"] == digest(control) and report["input"] == digest(source)
        expected = json.loads(control)
        for key in ("id", "route", "from", "to", "scope", "requested", "recover"):
            assert report[key] == expected[key]
        assert report["status"] == ("refused" if refuse else "committed")
        assert self.run("verify", **call, **exchange) == {"status": "verified"}
        if refuse:
            assert exchange["primary"] is None and exchange["witness"] is None and report["error"]
            assert report["commitment"] is None and report["witnesses"] == []
            self.negative += 1
            return None
        self.positive += 1
        self.pairs.add((route, a, b))
        primary = bytes.fromhex(exchange["primary"])
        assert report["commitment"] == digest(primary)
        if report["recovery"] != "irreversible":
            recovered = self.run("recover", control=call["control"], **POLICY,
                                 **{k: exchange[k] for k in ("report", "primary", "witness")})
            assert recovered["status"] == "recovered", (route, a, b, recovered)
            if route == "itp-repack-1":
                assert binary(bytes.fromhex(recovered["source"])) == binary(source)
            if report["recover"] in ("wire", "source"):
                assert bytes.fromhex(recovered["source"]) == (primary if route == "itp-extract-1" else source)
        corrupt = dict(exchange, primary=exchange["primary"] + "20")
        assert self.run("verify", **call, **corrupt)["status"] == "error"
        return primary


def typed_units():
    kit = runpy.run_path(str(WIRE / "build.py"))
    archive = (WIRE / "gpd/spelling.itp").read_bytes()
    records = [kit["asset"](int(key), int(profile), media, base64.b64decode(source))
               for key, profile, media, source in binary(archive)["assetRows"]]
    return {"itp-a": archive, "itp-s": kit["stream"](*records)}


def files(check):
    typed_sources = typed_units()
    for a, path in FILES.items():
        source = (WIRE / path).read_bytes()
        assert check("itp-copy-1", a, a, "file", "wire", source) == source
        check("itp-copy-1", a, a, "file", "wire", source[:-1], refuse=True)
        for b in FILES:
            target = check("itp-repack-1", a, b, "unit", "unit", source)
            assert binary(source) == binary(target)
            assert a == b or source != target
    for fmt in ("itp-a", "itp-s"):
        source = (WIRE / ("vectors/" + fmt[-1] + "-assets.itp")).read_bytes()
        check("itp-repack-1", fmt, "itp-c", "unit", "unit", source, refuse=True)
        for key, profile, media, encoded in binary(source)["assetRows"]:
            payload = base64.b64decode(encoded)
            token = "asset-0" + profile
            assert check("itp-extract-1", fmt, token, "asset/" + key, "source", source) == payload
            lifted = check("itp-lift-1", token, fmt, "asset/1", "source", payload, parameters={"media": media})
            assert binary(lifted)["assetRows"] == [["1", profile, media, encoded]]
        check("itp-extract-1", fmt, "asset-01", "asset/1", "source", source, refuse=True)
        check("itp-lift-1", "asset-01", fmt, "asset/1", "source", b"[", parameters={"media": "application/json"}, refuse=True)
        typed = (WIRE / "gpd/spelling.values.json").read_bytes()
        physical = check("gpd-values", "gpd-values", fmt, "asset/1", "typed", typed)
        rows = binary(physical)["assetRows"]
        assert json.loads(base64.b64decode(rows[0][3])) == json.loads((WIRE / "gpd/spelling.representative.json").read_bytes())
        declared = typed_sources[fmt]
        binding = binary(declared)["assetRows"][1]
        assert check("itp-extract-1", fmt, "asset-04", "asset/2", "source", declared) == base64.b64decode(binding[3])
        assert check("gpd-values", fmt, "gpd-values", "asset/1", "typed", declared) == typed


def native(check):
    for token, fmt in SYNTAX.items():
        document = serialize([ROW], format=fmt)
        for target, syntax in SYNTAX.items():
            answer = check("rdf-dataset-1", token, target, "explicit", "dataset", document)
            assert list(parse(answer, syntax)) == [ROW]
        for file_format in FILES:
            physical = check("rdf-dataset-1", token, file_format, "explicit", "dataset", document)
            independent = (WIRE / FILES[file_format]).read_bytes()
            assert binary(physical) == binary(independent)
            answer = check("rdf-dataset-1", file_format, token, "explicit", "dataset", independent)
            assert list(parse(answer, fmt)) == [ROW]
    check("rdf-dataset-1", "trig12", "turtle12", "explicit", "dataset", b"<urn:g> {}", refuse=True)


def arrow_matrix(check):
    import pyarrow as pa

    for rows in ([], [["01", ""], ["😀", "1.20"]]):
        encoded = json.dumps(rows).encode()
        output = check("matrix-arrow", "json-matrix", "arrow-matrix-1", "document", "view", encoded)
        width = len(rows[0]) if rows else 0
        schema = pa.schema([pa.field(f"c{i}", pa.string(), nullable=False) for i in range(width)])
        with pa.ipc.open_stream(output) as opened:
            assert opened.schema == schema
            assert [list(r.values()) for r in opened.read_all().to_pylist()] == rows
        sink = pa.BufferOutputStream()
        with pa.ipc.new_stream(sink, schema) as writer:
            for row in rows:
                writer.write_batch(pa.record_batch([pa.array([s]) for s in row], schema=schema))
        external = sink.getvalue().to_pybytes()
        returned = check("matrix-arrow", "arrow-matrix-1", "json-matrix", "document", "view", external)
        assert json.loads(returned) == rows
        check("matrix-arrow", "arrow-matrix-1", "json-matrix", "document", "view", external[:-8], refuse=True)
    check("matrix-arrow", "json-matrix", "arrow-matrix-1", "document", "view", b"[[]]", refuse=True)


def matrix(check):
    examples = KIT / "examples"
    for case in ("intrinsic", "residual", "archival", "irreversible", "refuse"):
        data = (examples / ("canonical.csv" if case == "intrinsic" else "input.csv")).read_bytes()
        product = check("csv-matrix-1", "csv-rect", "json-matrix", "document", "view", data,
                        case=case, refuse=case == "refuse")
        if product is not None:
            assert json.loads(product) == list(csv.reader(io.StringIO(data.decode(), newline="")))
    data = (examples / "matrix.json").read_bytes()
    csv_bytes = check("matrix-csv-1", "json-matrix", "csv-rect", "document", "view", data)
    assert list(csv.reader(io.StringIO(csv_bytes.decode(), newline=""))) == json.loads(data)
    check("matrix-csv-1", "json-matrix", "csv-rect", "document", "view", b"[[1]]", refuse=True)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable Python assertions for qualification")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path, help="command and reply file host")
    observer = Observer(parser.parse_args().executable)
    advertised = {tuple(row) for row in observer.run("discover")["routes"]}
    matrix(observer.exercise)
    arrow_matrix(observer.exercise)
    files(observer.exercise)
    native(observer.exercise)
    assert observer.pairs == advertised, observer.pairs ^ advertised
    print(len(advertised), "directed pairs,", observer.positive, "commits,", observer.negative, "expected refusals")
