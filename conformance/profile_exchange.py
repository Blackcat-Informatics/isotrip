# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

# /// script
# requires-python = ">=3.11"
# dependencies = ["pyarrow==27.0.0", "rdflib==7.2.1"]
# ///

"""Read both carriers and both RDF named graphs outside the converter."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

import pyarrow as pa
import pyarrow.parquet as pq
import rdflib

from columnar import CLIMATE, ROOT, climate, produce

LEDGERS = ROOT / "examples/ledgers"
PINS = dict(json.loads((CLIMATE / "catalog.json").read_bytes()))
PARQUET = [PINS[f"{name}.json"] for name in ("domain", "parquet-carrier", "parquet")]
ARROW = [PINS[f"{name}.json"] for name in ("arrow-carrier", "domain", "arrow")]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def equal(left, right):
    if left != right:
        raise ValueError(f"unexpected evidence {left!r}, expected {right!r}")


def payload(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode()


def dataset(data):
    # Preserve exact decimal and UTC spellings in the independent vocabulary.
    rdflib.NORMALIZE_LITERALS = False
    graph = rdflib.Dataset()
    graph.parse(data=data, format="trig")
    return {g.identifier for g in graph.graphs()}, set(graph.quads())


def observe(data, carrier, expected):
    if carrier == "parquet":
        table = pq.read_table(pa.BufferReader(data), use_threads=False)
    else:
        with pa.ipc.open_stream(pa.BufferReader(data)) as reader:
            table = reader.read_all()
    if not table.equals(expected):
        raise ValueError(f"changed table in {carrier}")


def command(contract, source, roots):
    return dict(op="profile", action="convert", roots=roots, source=source.hex(),
                methods=contract["methods"], contract=payload(contract).hex(),
                store=[[pin, (CLIMATE / name).read_bytes().hex()] for name, pin in PINS.items()])


def replay(cmd, result, action):
    request = dict(cmd, action=action)
    for key in ("projection", "realization", "primary", "witness", "commitment"):
        request[key] = result[key]
    if action == "recover":
        del request["source"]
    else:
        for key in ("rows", "rdf"):
            if key in result:
                request[key] = result[key]
    return request


def check_exchange(send, cmd):
    projected = send(dict(cmd, action="plan"), "planned")
    delivered = send(cmd, "committed")
    equal(projected["projection"], delivered["projection"])
    contract, projection, realization, primary = (
        bytes.fromhex(delivered[name])
        for name in ("contract", "projection", "realization", "primary"))
    equal(contract.hex(), cmd["contract"])
    report = json.loads(realization)
    equal(json.loads(projection)["request"], digest(contract))
    equal(delivered["commitment"], digest(realization))
    equal(report["request"], digest(contract))
    equal(report["projection"], digest(projection))
    equal(report["primary"], digest(primary))
    if delivered["witness"] is not None:
        equal(report["witness"][1], digest(bytes.fromhex(delivered["witness"])))
    verify = replay(cmd, delivered, "verify")
    send(verify, "verified")
    bad = send(dict(verify, primary=primary[:-1].hex()), "error")
    equal(bad["error"]["code"], "E_EVIDENCE")
    inverse = send(replay(cmd, delivered, "recover"), "recovered")
    return delivered, primary, bytes.fromhex(inverse["source"])


def carriers(send, directory, expected):
    produce(directory, expected, "native")
    for src, dst, left, right in (
            ("arrow", "parquet", ARROW, PARQUET),
            ("parquet", "arrow", PARQUET, ARROW)):
        data = (directory / f"native.{src}").read_bytes()
        contract = dict(language="isotrip-ledger-1", stage="stageContract",
                        mapping=f"{src}-{dst}-1", scope="rows", input=digest(data),
                        context=left + right, methods=["intrinsic"], allowLoss=[],
                        exclusions=["Physical", "Lexical"], control=None,
                        forward=["isotrip-profile-1"], recover="isotrip-profile-1")
        cmd = command(contract, data, [left[-1], right[-1]])
        result, primary, returned = check_exchange(send, cmd)
        observe(primary, dst, expected)
        observe(returned, src, expected)
        rdf = bytes.fromhex(result["rdf"])
        equal(dataset(rdf), dataset((CLIMATE / "expected.trig").read_bytes()))
        rows = bytes.fromhex(result["rows"])
        equal(json.loads(rows), json.loads((CLIMATE / "rows.json").read_bytes()))
        report = json.loads(bytes.fromhex(result["realization"]))
        equal(len(report["entries"]), 21)
        for entry in report["entries"]:
            equal(entry[2:], ["verified", [], []])
        print(f"{src} to {dst} and back, both graphs verified, output SHA-256 {digest(primary)}")
    return rows


def flatten(send, rows):
    for method in ("residual", "archival"):
        contract = json.loads((LEDGERS / "climate.request.json").read_bytes())
        contract.update(input=digest(rows), methods=[method])
        cmd = command(contract, rows, [PARQUET[-1]])
        result, primary, recovered = check_exchange(send, cmd)
        equal(primary, (LEDGERS / "climate.csv").read_bytes())
        equal(json.loads(recovered), json.loads(rows))
        if method == "archival":
            equal(recovered, rows)
        for stage, filename in (("projection", "projected"), ("realization", "realized")):
            actual = json.loads(bytes.fromhex(result[stage]))
            expected = json.loads((LEDGERS / f"climate.{filename}.json").read_bytes())
            equal(actual["entries"], expected["entries"])
        verify = replay(cmd, result, "verify")
        equal(send(dict(verify, witness=None), "error")["error"]["code"], "E_EVIDENCE")
        print(f"climate-flat-1 {method}, all field, fact and assessment entries verified")
    contract["forward"].append("https://blackcatinformatics.ca/gmeow/observationMethod")
    refusal = send(command(contract, rows, [PARQUET[-1]]), "refused")
    equal((refusal["error"], refusal["primary"], refusal["witness"]), ("E_LOSS", None, None))


def qualify(executable, directory):
    def send(request, status):
        src, dst = directory / "command.json", directory / "reply.json"
        src.write_bytes(payload(request))
        subprocess.run([executable, src, dst], check=True, cwd=ROOT)
        answer = json.loads(dst.read_bytes())
        dst.unlink()
        if answer["status"] != status:
            raise ValueError(f"expected {status}, received {answer.get('error', answer['status'])}")
        return answer

    rows = carriers(send, directory, climate())
    flatten(send, rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path, help="command and reply file host")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as path:
        qualify(args.executable.resolve(strict=True), Path(path))
