# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Compare complete byte replies on the five actual host surfaces."""

from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

import isotrip

KIT = Path(__file__).resolve().parents[1] / "reference/isotrip-0.3"
PRODUCTS = ("report", "contract", "projection", "realization", "primary", "witness")


def encode(doc):
    return json.dumps(doc, separators=(",", ":")).encode()


def control(route, source, target, scope, comparison, pins=None):
    return encode({
        "revision": "0.3", "id": "parity", "route": route, "from": source, "to": target,
        "scope": scope, "requested": comparison, "recover": comparison,
        "methods": ["intrinsic"], "allowLoss": [], "input": None,
        "dependencies": [], "pins": pins or {},
    }).hex()


def profiled(compare):
    """Exercise the pinned offline specialization through the public host command."""
    root = KIT.parents[1]
    climate = root / "profiles/climate"
    ledgers = root / "examples/ledgers"
    pins = dict(json.loads((climate / "catalog.json").read_bytes()))
    names = ["domain.json", "parquet-carrier.json", "parquet.json"]
    policy = dict(
        op="profile", methods=["residual"], roots=[pins["parquet.json"]],
        store=[[pins[name], (climate / name).read_bytes().hex()] for name in names],
        contract=(ledgers / "climate.request.json").read_bytes().hex(),
    )
    rows = (climate / "rows.json").read_bytes()
    issued = compare("climate", dict(policy, action="convert", source=rows.hex()), "committed")
    assert bytes.fromhex(issued["primary"]) == (ledgers / "climate.csv").read_bytes()
    for key, stage in (("projection", "projected"), ("realization", "realized")):
        ledger = json.loads(bytes.fromhex(issued[key]))
        expected = json.loads((ledgers / f"climate.{stage}.json").read_bytes())
        assert ledger["entries"] == expected["entries"]
    artifacts = {k: issued[k] for k in ("projection", "realization", "primary", "witness", "commitment")}
    recovered = compare("climate-recovery", dict(policy, action="recover", **artifacts), "recovered")
    assert json.loads(bytes.fromhex(recovered["source"])) == json.loads(rows)

    matrix = (KIT / "examples/matrix.json").read_bytes()
    common = dict(methods=["intrinsic"], waivers=[], control=control(
        "matrix-arrow", "json-matrix", "arrow-matrix-1", "document", "view"
    ))
    ipc = compare("matrix-arrow", dict(common, op="convert", source=matrix.hex()), "committed")
    recovered = compare("matrix-recovery", dict(
        common, op="recover", report=ipc["report"], primary=ipc["primary"], witness=None,
    ), "recovered")
    assert json.loads(bytes.fromhex(recovered["source"])) == json.loads(matrix)


def run(native: Path, work: Path):
    observations = []
    cli = native / "isotrip"
    command = work / "command.json"
    reply = work / "reply.json"

    def compare(case, request, status, *, cancel=False, js=()):
        payload = encode(request)
        flags = ["--cancel"] if cancel else []
        direct = subprocess.check_output([native / "examples/direct", *flags], input=payload)
        command.write_bytes(payload)
        subprocess.run([cli, *flags, command, reply], check=True)
        cli_bytes = reply.read_bytes()
        reply.unlink()
        token = isotrip.Cancellation()
        if cancel:
            token.cancel()
        results = {
            "cli": cli_bytes,
            "python": isotrip.execute(payload, token),
            "c": subprocess.check_output([work / "consumer", *flags], input=payload),
            "wasm": subprocess.check_output(
                ["node", work / "consumer.mjs", *flags, *js], input=payload
            ),
        }
        for host, observed in results.items():
            if observed != direct:
                raise ValueError(f"{case} via {host} returned {observed!r}, Rust returned {direct!r}")
        doc = json.loads(direct)
        if doc.get("status") != status:
            raise ValueError(f"{case} expected {status}, received {doc}")
        observations.append({"case": case, "status": status, "sha256": sha256(direct).hexdigest()})
        return doc

    discovery = compare("capabilities", {"op": "discover"}, None)
    assert discovery["routes"] and discovery["ledger"] == "isotrip-ledger-1"
    aborted = compare("cancel", {"op": "discover"}, "error", cancel=True)
    assert aborted["error"]["code"] == "E_CANCEL" and "primary" not in aborted

    authority = {"methods": ["intrinsic"], "waivers": []}
    wire = KIT / "wire-00-02/vectors/a-one.itp"
    archive = bytearray(wire.read_bytes())
    inspect = dict(authority, op="inspect", control=control(
        "itp-copy-1", "itp-a", "itp-a", "file", "wire"
    ))
    good = compare("archive", dict(inspect, source=archive.hex()), "complete")
    assert good["verified"] == ["unit"] and good["omitted"] == []
    # The first leaf digest begins at byte 55 of this archive.
    archive[10] = 255
    bad = compare("record-position", dict(inspect, source=archive.hex()), "error")
    assert bad["error"] == {"code": "E_HASH", "record": "0", "offset": "55"}, bad

    csv = (KIT / "examples/input.csv").read_bytes()
    residual = (KIT / "examples/residual.request.json").read_bytes()
    inputs = dict(methods=["residual"], waivers=[], control=residual.hex(), source=csv.hex())
    plan = compare("loss-plan", dict(inputs, op="plan"), "planned")
    exchange = compare("residual", dict(inputs, op="convert"), "committed", js=("--sinks",))
    assert bytes.fromhex(exchange["report"]) == (KIT / "examples/residual.report.json").read_bytes()
    assert all(plan[k] == exchange[k] for k in ("contract", "projection"))
    assert all(exchange[k] for k in PRODUCTS)
    verify = dict(inputs, op="verify", **{k: exchange[k] for k in PRODUCTS})
    compare("verify", verify, "verified")
    altered = compare("changed-witness", dict(verify, witness="5b5d"), "error")
    assert altered["error"]["code"] == "E_EVIDENCE"
    refusal = compare("refusal", dict(
        authority, op="convert", source=csv.hex(),
        control=(KIT / "examples/refuse.request.json").read_bytes().hex(),
    ), "refused")
    assert refusal["primary"] is None and refusal["witness"] is None

    schema = '["integer"]'
    pin = sha256(schema.encode()).hexdigest()
    typed = encode(["gpd-2007-v1", pin, schema, "9007199254740993"])
    description = control("gpd-values", "gpd-values", "itp-a", "asset/1", "typed", {"1": pin})
    delivered = compare("typed-integer", dict(
        authority, op="convert", control=description, source=typed.hex(),
    ), "committed")
    recovered = compare("integer-recovery", dict(
        authority, op="recover", control=description, report=delivered["report"],
        primary=delivered["primary"], witness=delivered["witness"],
    ), "recovered", js=("--integer",))
    assert bytes.fromhex(recovered["source"]) == typed

    profiled(compare)
    reply.write_bytes(b"existing")
    before = set(work.iterdir())
    failed = subprocess.run([cli, command, reply], capture_output=True, check=False)
    assert failed.returncode and failed.stderr and not failed.stdout
    assert reply.read_bytes() == b"existing" and set(work.iterdir()) == before
    statuses = [item["status"] for item in observations]
    return {
        "hosts": ["Rust", "CLI", "Python", "C", "WebAssembly"],
        "per_host": {
            "discovered": len(statuses), "applicable": len(statuses), "attempted": len(statuses),
            "passed": sum(s not in {"error", "refused"} for s in statuses),
            "expected_refusals": statuses.count("refused"), "expected_errors": statuses.count("error"),
            "resource_refusals": 0, "failed": 0, "skipped": 0,
        },
        "engine": discovery["build"], "limits": discovery["limits"], "observations": observations,
    }


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("parity checks require enabled assertions")
    print(json.dumps(run(Path(sys.argv[1]), Path(sys.argv[2])), indent=2))
