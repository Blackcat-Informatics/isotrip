# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Exercise registered definitions and projections through one built command."""

import argparse
import csv
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
CASES = "docs/architecture/format-register/cases.toml"
PAGE_VERSIONS = "case:parquet:page-version-admission"
# The first page header in this file identifies a version 2 data page.
FIXTURE_SHA256 = "19d185b4c68e62b09b5e3081a9a09caae06b4844936083a1d1329e6f100428af"
TABLES = "case:columnar:table-exchange"
CLIMATE = "case:climate:delimited-inverse"
MEMBERS = "case:octets:member-admission"
# Two gzip members with no name, comment or extra field and a time of zero.
MEMBERS_SHA256 = "5667653777aeb7b20ded9da12b1bf3c2f5275f903f12243c7e8be331ecdd2c8d"
LINES = "case:lines:final-line-admission"
# An archive with one asset of lines, whose last line has no separator.
LINES_SHA256 = "536e36c533a8c06d4d3e40eb25f55c0eee4a022133c981b6bbd44ceb820fd7be"
# The N-Quads of that asset, divided into its two lines.
LINES_PRODUCT_SHA256 = "e9e96755de6db57bd1a7257e23226200274748e8e9cf603a22b5b36db840680f"
EDIT = "case:tree:edit-admission"
TREE = "case:tree:document-admission"
MATRIX = "case:matrix:spelling-admission"
UNITS = "case:columnar:unit-admission"
MAPPINGS = "case:columnar:mapping-table"
# The list of that case as each supplied definition reads it.
MAPPED_LISTS = {"|": '[Some("a"), None, Some("b/c")]', "/": '[Some("a|-|b"), Some("c")]'}
# The rows of that case as text under the installed and a supplied definition.
TABLE_TEXT = [["region", "comment"], ["AB", "a, b"], ["", ""], ["", "y, "]]
TABLE_SPELLED = [["region", "comment"], ["AB", "a|b"], ["NA", ""], ["", "y|-"]]
EVENT_ROWS = "crates/isotrip/tests/events-row-groups.parquet"
EVENT_FIELDS = [
    ["id", ["text"], "urn:test:id", "Semantic"],
    ["value", ["scaled", "2", "-999", "999"], "urn:test:value", "Datatype"],
    ["when", ["utc"], "urn:test:when", "Contextual"],
    ["names", ["nullable", ["sequence", ["nullable", ["text"]]]], "urn:test:names", "Structural"],
]
INSTANTS = "case:profiles:instant-resolution"
# The instant of every row of that case, and one that is no whole second.
SECOND, SUBSECOND = ((ms).to_bytes(8, "little", signed=True) for ms in (-1000, -750))
VALUES = "case:profiles:value-types"
# Each type of that case but the text of the key has the general kind.
VALUE_FIELDS = [
    ["flag", ["boolean"]], ["count", ["integer"]], ["level", ["range", "0", "9"]],
    ["share", ["rational"]], ["data", ["octets"]],
    ["amount", ["scaled", "6", "-9000000000000", "9000000000000"]],
    ["parts", ["record", ["at", "!", ["instant"]], ["note", "?", ["nullable", ["text"]]],
               ["more", "?", ["text"]]]],
    ["state", ["choice", ["ready", ["boolean"]], ["held", ["text"]]]],
    ["paths", ["sequence", ["sequence", ["range", "0", "9"]]]],
]
# The rows of that case as records: the canonical tree of each value.
VALUE_ROWS = [
    ["a", "true", "-123456789012345678901234567890", "7", "-1/3", "AAH/", "1234567890123",
     '[["2026-01-02T03:04:05.006Z"],[null],[]]', '["ready",false]', '[["1"],[]]'],
    ["b", *[""] * 9],
]
PARTS = "case:parts:transfer-admission"
STATED = "case:losses:target-admission"
UNIT_FILES = "case:units:envelope-admission"
ASSETS = "case:units:asset-admission"
VECTORS = "reference/isotrip-0.3/wire-00-02/"
OUTLINE = "case:outline:heading-admission"
ASSIGNMENTS = "case:documents:assignment-admission"
STREAM = "case:documents:stream-admission"
ELEMENTS = "case:events:element-admission"
ITEMS = "case:events:item-admission"
LOSSES = "case:events:member-layout"
RECORDS = "case:events:record-framing"
IMAGES = "case:images:layout-admission"
# The registered matrix of losses, in the layout of its definition.
LOSS_MATRIX = "crates/isotrip-ledger/tests/loss-matrix.json"
DATASETS = "case:datasets:direction-admission"
CONTRACT = "case:exchange:contract-admission"
PROTOCOL = "case:exchange:protocol-admission"
COMMANDS = "case:host:command-admission"
REQUIRED = (COMMANDS, PROTOCOL, CONTRACT, DATASETS, ELEMENTS, ITEMS, LOSSES, RECORDS, IMAGES, ASSIGNMENTS, STREAM, OUTLINE, PAGE_VERSIONS, TABLES, CLIMATE, MEMBERS, LINES, EDIT, TREE, MATRIX, UNITS, MAPPINGS, INSTANTS, VALUES, PARTS, UNIT_FILES, ASSETS, STATED)
JOINED = b"first member\nsecond member\n"
PRODUCT = {"primary": b"AB\n\n~~\n".hex()}
EXCLUDED = {
    "status": "error",
    "error": {"code": "E_EXCLUDED", "record": "urn:example:pages", "offset": None},
}
SINGLE_MEMBER = {
    "status": "error",
    "error": {"code": "E_EXCLUDED", "record": "urn:example:members", "offset": None},
}
ENDED_LINES = {
    "status": "error",
    # The offset is where the archive states the refused asset.
    "error": {"code": "E_EXCLUDED", "record": "urn:example:lines", "offset": "13"},
}
WITHDRAWN = {
    "status": "error",
    "error": {"code": "E_CAPABILITY", "record": None, "offset": None},
}
OVER_CEILING = {
    "status": "error",
    "error": {"code": "E_LIMIT", "record": None, "offset": None},
}


def artifact(root, name, suffix):
    """One published definition or its pin, in hexadecimal."""
    return (root / "examples/definitions" / f"{name}.{suffix}").read_bytes().hex()


def command(root, mapping, pages, fixture):
    """Supply the selected revision, a common target and exactly one mapping."""
    return {
        "op": "format", "action": "convert", "source": {"primary": fixture.hex()},
        "root": artifact(root, mapping, "pin"),
        "store": {
            artifact(root, n, "pin"): artifact(root, n, "cbor")
            for n in (mapping, pages, "regions")
        },
    }


def layered(root, definition, source, route=("gzip", "bytes"), **authority):
    """Run a gzip layer under one supplied definition and the rest of `authority`.

    The route names the source and the target. It reads the layer unless stated.
    """
    pin = artifact(root, definition, "pin")
    return {
        "op": "transcode", "from": route[0], "to": route[1], "source": source.hex(),
        "authority": dict(
            authority, storage={"gzip": pin},
            store={pin: artifact(root, definition, "cbor")},
        ),
    }


def invoke(binary, work, request):
    """Read a fresh reply. No abnormal exit or missing file counts as a refusal."""
    path, reply = work / "command.json", work / "reply.json"
    path.write_text(json.dumps(request), encoding="utf-8")
    subprocess.run([binary, path, reply], timeout=120, check=True)
    result = json.loads(reply.read_bytes())
    reply.replace(work / "last.json")
    if not isinstance(result, dict):
        raise ValueError("expected a reply object")
    return result


def check_delivery(reply):
    """Check the null and empty text spellings, residual and report commitment."""
    if reply.get("status") != "committed" or reply.get("product") != PRODUCT:
        raise ValueError(f"unexpected conversion under the wide definition {reply!r}")
    for name in ("report", "witness"):
        value = reply.get(name)
        if not isinstance(value, str) or not value or bytes.fromhex(value).hex() != value:
            raise ValueError(f"invalid {name}")
    if hashlib.sha256(bytes.fromhex(reply["report"])).hexdigest() != reply.get("commitment"):
        raise ValueError("invalid report commitment")


def observe(root, binary, fixture, work):
    wide = command(root, "project", "wide", fixture)
    narrow = command(root, "limited", "narrow", fixture)
    result = invoke(binary, work, wide)
    check_delivery(result)
    refused = invoke(binary, work, narrow)
    if refused != EXCLUDED:
        raise ValueError(f"unexpected result under the narrow definition {refused!r}")
    proof = {k: result[k] for k in ("report", "commitment", "witness", "product")}
    if invoke(binary, work, dict(wide, action="verify", **proof)) != {"status": "verified"}:
        raise ValueError("the product and its inverse did not verify")


def observe_members(root, binary, fixture, work):
    write = ("bytes", "bytes.gz")

    def converted(definition, source, route=("gzip", "bytes"), **authority):
        reply = invoke(binary, work, layered(root, definition, source, route, **authority))
        product = reply.get("primary")
        if reply.get("status") != "converted" or not isinstance(product, str):
            raise ValueError(f"unexpected conversion under {definition} {reply!r}")
        return bytes.fromhex(product)

    def joined(**authority):
        if converted("members", fixture, **authority) != JOINED:
            raise ValueError("the conversion did not join both members")

    def refused(expected, definition="members", source=fixture, route=("gzip", "bytes"),
                **authority):
        reply = invoke(binary, work, layered(root, definition, source, route, **authority))
        if reply != expected:
            raise ValueError(f"expected the refusal {expected!r} but read {reply!r}")

    joined()
    refused(SINGLE_MEMBER, "single-member")
    refused(WITHDRAWN, without=["Members"])
    refused(OVER_CEILING, limits={"Decoded": str(len(JOINED) - 1)})
    joined(limits={"Decoded": str(len(JOINED))})
    # Level 0 stores the source octets, and level 6 codes them.
    for definition, verbatim in (("stored-members", True), ("members", False)):
        product = converted(definition, JOINED, write)
        if (JOINED in product) != verbatim:
            raise ValueError(f"the layer of {definition} does not follow its level")
        if converted(definition, product, ("bytes.gz", "bytes")) != JOINED:
            raise ValueError(f"the layer of {definition} did not read back to the source")
    refused(WITHDRAWN, source=JOINED, route=write, without=["Members"])


def stored(root, definition, fixture, **authority):
    """Admit an archive under one supplied definition of lines and the rest of `authority`."""
    pin = artifact(root, definition, "pin")
    return {
        "op": "transcode", "from": "itp", "to": "nq", "source": fixture.hex(),
        "authority": dict(
            authority, storage={"lines": pin},
            store={pin: artifact(root, definition, "cbor")},
        ),
    }


def observe_lines(root, binary, fixture, work):
    def run(definition, **authority):
        return invoke(binary, work, stored(root, definition, fixture, **authority))

    reply = run("text-lines")
    product = reply.get("primary")
    if (reply.get("status") != "converted" or not isinstance(product, str)
            or hashlib.sha256(bytes.fromhex(product)).hexdigest() != LINES_PRODUCT_SHA256):
        raise ValueError(f"unexpected conversion of the archive {reply!r}")
    for expected, reply in [
        (ENDED_LINES, run("ended-lines")),
        (WITHDRAWN, run("text-lines", without=["Lines"])),
    ]:
        if reply != expected:
            raise ValueError(f"expected the refusal {expected!r} but read {reply!r}")

    def explicit(request, definition="text-lines", **authority):
        chosen = (stored(root, definition, fixture, **authority)["authority"]
                  if definition else authority)
        return invoke(binary, work, dict(request, authority=chosen))

    copy = transfer(fixture, "itp-copy-1", "itp-a", "itp-a", scope="file",
                    requested="wire", recover="wire")
    expect(explicit(copy), {"status": "committed", "primary": fixture.hex()})
    refused(explicit(copy, "ended-lines"), ENDED_LINES)
    refused(explicit(copy, None, without=["Lines"]),
            {"error": {"code": "E_CAPABILITY", "record": "0", "offset": "13"}})
    lift = transfer(b"word", "itp-lift-1", "asset-03", "itp-a", scope="asset/1",
                    requested="source", recover="source", parameters={"media": "text/plain"})
    expect(explicit(lift), {"status": "committed"})
    refused(explicit(lift, None, without=["Lines"]), WITHDRAWN)
    routes = explicit({"op": "discover"}, None, without=["Lines"])["routes"]
    if any("asset-03" in route for route in routes):
        raise ValueError("discovery lists line assets without a line reader")


def expect(reply, expected):
    if any(reply.get(key) != value for key, value in expected.items()):
        raise ValueError(f"expected {expected!r} and got {reply!r}")


def refused(reply, failure):
    expect(reply, {"status": "refused", "primary": None})
    expect(json.loads(bytes.fromhex(reply["report"])), {"error": failure["error"]})


def transfer(data, route, start, end, **extra):
    control = dict(revision="0.3", id="transfer", route=route, scope="document", requested="view",
                   recover="view", methods=["intrinsic"], allowLoss=[], input=None,
                   dependencies=[], pins={}, **{"from": start, "to": end})
    control.update(extra)
    return dict(op="convert", source=data.hex(), methods=control["methods"], waivers=[],
                control=json.dumps(control).encode().hex())


def observe_evidence(root, binary, request, work):
    """Change the declared white space of the evidence that a host writes."""
    ledgers = ("contract", "projection", "realization")
    names = [f"host-{name}" for name in (*ledgers, "report", "steps", "inspection", "reply")]
    pins = {name: artifact(root, name, "pin") for name in names}
    supplied = dict(storage=pins,
                    store={pins[name]: artifact(root, name, "cbor") for name in names})

    def run(command, **authority):
        return invoke(binary, work, dict(command, authority=authority))

    def broken(data):
        return data.count(b"\n") > 1

    # Each of these members commits to the bytes of an earlier document.
    links = {"request", "projection", "report", "steps"}

    def compare(plain, spaced, keys):
        for key in keys:
            before, after = bytes.fromhex(plain[key]), bytes.fromhex(spaced[key])
            if broken(before) == broken(after):
                raise ValueError(f"the declared layout must reach the {key}")
            before, after = json.loads(before), json.loads(after)
            if key in ledgers:
                before, after = ({k: v for k, v in data.items() if k not in links}
                                 for data in (before, after))
            if before != after:
                raise ValueError(f"the declared layout must keep the values of the {key}")

    def command(op, **members):
        return dict(op=op, methods=["intrinsic"], waivers=[], **members)

    parts = (*ledgers, "report", "primary", "witness")
    plain, spaced = run(request), run(request, **supplied)
    expect(spaced, {"status": "committed", "primary": plain["primary"]})
    compare(plain, spaced, (*ledgers, "report"))
    verify = command("verify", control=request["control"], source=request["source"],
                     **{k: spaced[k] for k in parts})
    expect(run(verify, **supplied), {"status": "verified"})
    restore = command("recover", control=request["control"],
                      **{k: spaced[k] for k in ("report", "primary", "witness")})
    expect(run(restore, **supplied), {"status": "recovered"})
    for denied in (request, restore):
        denied = run(denied, without=["NamedMembers"])
        expect(denied, {"status": "error"})
        expect(denied["error"], {"code": "E_CAPABILITY"})

    lift = run(transfer(b'{"a":1}', "itp-lift-1", "asset-01", "itp-a", scope="asset/1",
                        requested="source", recover="source",
                        parameters={"media": "application/json"}))
    archive = bytes.fromhex(lift["primary"])
    unit = dict(scope="unit", requested="unit", recover="unit")
    legs = [transfer(archive, "itp-repack-1", "itp-a", "itp-s", id="out", **unit)]
    steps = [dict(run(legs[0]), control=legs[0]["control"])]
    legs.append(transfer(bytes.fromhex(steps[0]["primary"]), "itp-repack-1", "itp-s", "itp-a",
                         id="back", **unit))
    steps.append(dict(run(legs[1]), control=legs[1]["control"]))
    steps = [{k: step[k] for k in ("control", *parts)} for step in steps]
    via = ["file-sha256:" + hashlib.sha256(bytes.fromhex(leg["control"])).hexdigest()
           for leg in legs]
    outer = transfer(archive, "itp-repack-1", "itp-a", "itp-a", id="path",
                     parameters={"via": via}, **unit)
    path = command("compose", control=outer["control"], source=archive.hex(), steps=steps)
    plain, spaced = run(path), run(path, **supplied)
    expect(spaced, {"status": "committed", "primary": plain["primary"]})
    compare(plain, spaced, (*ledgers, "report", "triples"))
    check = command("verifychain", source=archive.hex(), steps=steps, triples=spaced["triples"],
                    outer=dict({k: spaced[k] for k in parts}, control=outer["control"]))
    # A receiver with another layout compares the values and the links.
    for scope in (supplied, {}):
        expect(run(check, **scope), {"status": "verified"})

    look = command("inspect", control=legs[0]["control"], source=archive.hex())
    replies = []
    for scope in ({}, supplied):
        reply = run(look, **scope)
        expect(reply, {"status": "complete", "verified": ["unit"]})
        replies.append((reply, broken((work / "last.json").read_bytes())))
    if replies != [(replies[0][0], False), (replies[0][0], True)]:
        raise ValueError("the declared layout must reach the inspection and keep its values")

    # The declared layout of a reply reaches command and discovery replies.
    for command_, scope in ((request, {}), (dict(op="discover"), {})):
        for layout in ({}, supplied):
            reply = run(command_, **scope, **layout)
            if broken((work / "last.json").read_bytes()) != bool(layout):
                raise ValueError(f"the declared layout must reach the reply {reply!r}")
    # An error reply keeps the installed layout, so the declared one does not reach it.
    denied = run(request, without=["NamedMembers"], **supplied)
    expect(denied, {"status": "error"})
    if broken((work / "last.json").read_bytes()):
        raise ValueError("an error reply must keep the installed layout")


def observe_commands(root, binary, source, work):
    """Read commands and controls as closed records under their definitions."""
    name = "host-control"
    pin = artifact(root, name + "-flat", "pin")
    flat = dict(storage={name: pin}, store={pin: artifact(root, name + "-flat", "cbor")})

    def run(control=None, authority=None, **members):
        extra = dict(dict(scope="explicit", requested="dataset", recover="dataset"), **(control or {}))
        request = transfer(source, "rdf-dataset-1", "trig12", "nquads12", **extra)
        return invoke(binary, work, dict(request, authority=authority or {}, **members))

    def failure(code):
        return {"status": "error", "error": {"code": code, "record": None, "offset": None}}

    expect(run(), {"status": "committed"})
    for control, code in (({"revision": "0.4"}, "E_VERSION"), ({"note": None}, "E_ROUTE")):
        expect(run(control), failure(code))
    # The definition with two levels admits a control without a nested parameter.
    nested = {"parameters": {"base": ["urn:example:base"]}}
    expect(run(authority=flat), {"status": "committed"})
    expect(run(nested, authority=flat), OVER_CEILING)
    # The installed grammar admits the nesting. RDF then requires a string base.
    refused = run(nested)
    expect(refused, {"status": "refused", "primary": None})
    expect(json.loads(bytes.fromhex(refused["report"])), {
        "status": "refused", "error": failure("E_CONTEXT")["error"]})

    # The members of a command stand in any order, and each operation closes its set.
    expect(run(note=None), failure("E_ROUTE"))
    path, reply = work / "command.json", work / "reply.json"
    for text, status in ((b'{"authority":{"without":["NamedMembers"]},"op":"discover"}', None),
                         (b'{"op":"discover","op":"discover"}', "error"),
                         (b'{"op":"discover","n":1e400}', "error"), (b'["discover"]', "error")):
        path.write_bytes(text)
        subprocess.run([binary, path, reply], timeout=120, check=True)
        answer = json.loads(reply.read_bytes())
        reply.unlink()
        if status:
            expect(answer, failure("E_ROUTE"))
        elif "routes" not in answer:
            raise ValueError(f"a command withdrew its own reader {answer!r}")


def observe_datasets(root, binary, source, work):
    """Read and reopen a directional literal inside a triple term."""
    def run(name, command, **authority):
        pin = artifact(root, name, "pin")
        scope = dict(authority, storage={name.split("-")[0]: pin},
                     store={pin: artifact(root, name, "cbor")})
        return invoke(binary, work, dict(command, authority=scope))

    route = "rdf-dataset-1"
    for name in ("trig12", "turtle12", "nquads12", "ntriples12"):
        other = "nquads12" if name == "trig12" else "trig12"
        request = transfer(source, route, name, other, scope="explicit", requested="dataset",
                           recover="dataset")
        reply = run(name, request)
        expect(reply, {"status": "committed"})
        proof = {k: reply[k] for k in ("report", "primary", "witness")}
        common = dict(control=request["control"], methods=request["methods"], waivers=[], **proof)
        ledgers = {k: reply[k] for k in ("contract", "projection", "realization")}
        verify = dict(common, op="verify", source=request["source"], **ledgers)
        expect(run(name, verify), {"status": "verified"})
        expect(run(name, dict(common, op="recover")), {"status": "recovered"})
        narrow = name + "-narrow"
        excluded = {"error": {"code": "E_EXCLUDED", "record": "urn:example:" + narrow, "offset": None}}
        refused(run(narrow, request), excluded)
        reverse = transfer(source, route, other, name, scope="explicit", requested="dataset",
                           recover="dataset")
        refused(run(narrow, reverse), excluded)
        refused(run(name, request, without=["DirectionTag"]), WITHDRAWN)
        expect(run(name, request, without=["DatasetText"]), WITHDRAWN)
        for op in (verify, dict(common, op="recover")):
            expect(run(narrow, op), {"status": "error"})
        plain = dict(request, source=b"<urn:s> <urn:p> <urn:o> .".hex())
        product = run(narrow, plain)
        expect(product, {"status": "committed"})
        expect(run(name, plain), {"status": "committed", "primary": product["primary"]})
        proof = {k: product[k] for k in ("report", "primary", "witness")}
        recover = dict(common, op="recover", **proof)
        expect(run(narrow, recover), {"status": "recovered"})
        expect(run(name, recover), {"status": "error"})
        ledgers = {k: product[k] for k in ("contract", "projection", "realization")}
        expect(run(name, dict(recover, op="verify", source=plain["source"], **ledgers)),
               {"status": "error"})
    original, report = work / "report.csv", work / "report.trig"
    original.write_bytes(b"name\nvalue\n")
    subprocess.run([binary, "convert", "csv", "json", original, work / "report.json", report],
                   timeout=120, check=True, capture_output=True)
    written = report.read_bytes()
    options = dict(scope="explicit", requested="dataset", recover="dataset")
    lines = run("trig12", transfer(written, route, "trig12", "nquads12", **options))
    expect(lines, {"status": "committed"})
    if lines["primary"] == written.hex():
        raise ValueError("the other grammar must spell the report another way")
    back = transfer(bytes.fromhex(lines["primary"]), route, "nquads12", "trig12", **options)
    expect(run("trig12", back), {"status": "committed", "primary": written.hex()})
    observe_evidence(root, binary, transfer(source, route, "trig12", "nquads12", scope="explicit",
                                           requested="dataset", recover="dataset"), work)
    discovery = invoke(binary, work, {"op": "discover", "authority": {"without": ["DatasetText"]}})
    if any(r[0] == route for r in discovery["routes"]):
        raise ValueError("dataset routes require the document traversal")


def observe_tree(root, binary, source, work):
    """Bind one source to two independent publications in the same executable."""
    def run(command, definition="tree", **authority):
        pin = artifact(root, definition, "pin")
        scope = dict(authority, storage={"json": pin},
                     store={pin: artifact(root, definition, "cbor")})
        return invoke(binary, work, dict(command, authority=scope))

    change = {"change": "insert", "at": {"path": []}, "name": "n", "value": {"boolean": True}}
    edit = {"op": "edit", "carrier": "json", "source": source.hex(), "changes": [change]}
    product = b' { "a" : 1, "\\u0062": 2 ,"n":true}\n'
    excluded = {"status": "error", "error": {
        "code": "E_EXCLUDED", "record": "urn:example:tree", "offset": None}}
    for actual, wanted in [
        (run(edit), {"status": "edited", "primary": product.hex()}),
        (run(edit, "tree-narrow"), excluded),
        (run(edit, without=["InsertMember"]), WITHDRAWN),
        (run(edit, limits={"Product": str(len(product) - 1)}), OVER_CEILING),
    ]:
        if actual != wanted:
            raise ValueError(f"tree edit expected {wanted!r} and got {actual!r}")

    def convert(data, start, end, definition="tree", **authority):
        request = {"op": "transcode", "from": start, "to": end, "source": data.hex()}
        return run(request, definition, **authority)

    repeated = b'{"a":1,"\\u0061":2}'
    expect(convert(repeated, "json", "json"), {"status": "converted", "primary": repeated.hex()})
    expect(convert(repeated, "json", "json", "tree-narrow"), excluded)
    expect(convert(source, "json", "csv"), {"status": "converted", "primary": b"a,b\r\n1,2\r\n".hex()})
    records = b'[{"a":"1","b":"2"}]'
    expect(convert(b"a,b\r\n1,2\r\n", "csv", "json"),
           {"status": "converted", "primary": records.hex()})
    expect(convert(source, "json", "csv", without=["OrderedValues"]), WITHDRAWN)

    lift = transfer(repeated, "itp-lift-1", "asset-01", "itp-a", scope="asset/1",
                    requested="source", recover="source", parameters={"media": "application/json"})
    expect(run(lift), {"status": "committed"})
    refused(run(lift, "tree-narrow"), excluded)
    # The cover depth does not restrict the ordered asset of an archive.
    deep = b"[" * 129 + b"0" + b"]" * 129
    archive = run(dict(lift, source=deep.hex()))
    expect(archive, {"status": "committed"})
    extract = transfer(bytes.fromhex(archive["primary"]), "itp-extract-1", "itp-a", "asset-01",
                       scope="asset/1", requested="source", recover="source")
    expect(run(extract), {"status": "committed", "primary": deep.hex()})
    # The wire reader reports a unit ceiling at the end record.
    end_record = str(len(bytes.fromhex(archive["primary"])) - 4)
    refused(run(extract, limits={"Depth": "128"}),
            {"error": dict(OVER_CEILING["error"], offset=end_record)})
    matrix = b'[["a","b"]]'
    forward = transfer(matrix, "matrix-arrow", "json-matrix", "arrow-matrix-1")
    arrow = run(forward)
    expect(arrow, {"status": "committed"})
    backward = transfer(bytes.fromhex(arrow["primary"]), "matrix-arrow", "arrow-matrix-1", "json-matrix")
    expect(run(backward), {"status": "committed", "primary": matrix.hex()})
    for request in (forward, backward):
        expect(run(request, without=["OrderedValues"]), WITHDRAWN)
        limited = dict(request, authority={"limits": {"Values": "2"}})
        refused(invoke(binary, work, limited), OVER_CEILING)


def observe_matrix(root, binary, source, pages, work):
    """Select the dialect and recovery rules after building the command."""
    def run(command, name="matrix", **authority):
        pin = artifact(root, name, "pin")
        scope = dict(authority, storage={"csv": pin}, store={pin: artifact(root, name, "cbor")})
        return invoke(binary, work, dict(command, authority=scope))

    def projection(data, route="csv-matrix-1", methods=("intrinsic", "residual")):
        return transfer(data, route, "csv-rect", "json-matrix", recover="source", methods=methods)

    def roundtrip(command, definition, cells, witness):
        reply = run(command, definition)
        expect(reply, {"status": "committed", "primary": cells.hex()})
        if json.loads(bytes.fromhex(reply["witness"])) != witness:
            raise ValueError("wrong quote flags or record endings")
        evidence = {k: reply[k] for k in ("report", "primary", "witness")}
        common = dict(control=command["control"], methods=command["methods"], waivers=[], **evidence)
        recover = dict(common, op="recover")
        size = len(bytes.fromhex(reply["witness"]))
        expect(run(recover, definition, limits={"Product": str(size - 1)}), OVER_CEILING)
        expect(run(recover, definition, limits={"Product": str(size)}),
               {"status": "recovered", "source": command["source"]})
        ledgers = {k: reply[k] for k in ("contract", "projection", "realization")}
        expect(run(dict(common, op="verify", source=command["source"], **ledgers), definition),
               {"status": "verified"})

    # Cross the smaller default byte ceiling of a structural table.
    text = b"a" * (2 ** 20 + 1)
    wide = transfer(b'[["' + text + b'"]]', "matrix-arrow", "json-matrix", "arrow-matrix-1")
    expect(invoke(binary, work, wide), {"status": "committed"})
    refused(invoke(binary, work, dict(wide, authority={"limits": {"Text": str(len(text))}})),
            OVER_CEILING)
    request = projection(source)
    cells = b'[["a","b,b",""],["1","two\\"x",""]]'
    roundtrip(request, "matrix", cells, ["csv-shape-1", [["010", "lf"], ["010", "none"]]])
    refused(run(request, "matrix-narrow"), {"error": {
        "code": "E_EXCLUDED", "record": "urn:example:matrix", "offset": None}})
    refused(run(request, without=["LastRecord"]), WITHDRAWN)
    expect(run(request, without=["TextRecords"]), WITHDRAWN)
    refused(run(request, limits={"Cells": "5"}), OVER_CEILING)
    reverse = transfer(cells, "matrix-csv-1", "json-matrix", "csv-rect")
    canonical = b'"a","b,b",""\r\n"1","two""x",""\r\n'
    expect(run(reverse), {"status": "committed", "primary": canonical.hex()})
    refused(run(reverse, limits={"Product": str(len(canonical) - 1)}), OVER_CEILING)
    # Typed transfers keep their structural path. Only a unit needs a record companion.
    direct = {"op": "transcode", "from": "parquet", "to": "arrow", "source": pages.hex()}
    batches = invoke(binary, work, dict(direct, authority={"without": ["TextRecords"]}))
    expect(batches, {"status": "converted"})
    for carrier, content in (("parquet", pages.hex()), ("arrow", batches["primary"])):
        cover = {"op": "transcode", "from": carrier, "to": "itp", "source": content}
        expect(run(cover), {"status": "converted"})
        expect(invoke(binary, work, dict(cover, authority={"without": ["TextRecords"]})), WITHDRAWN)
    records = {"op": "transcode", "from": "csv", "to": "json", "source": b"a,b\n1,\n".hex()}
    expect(run(records), {"status": "converted", "primary": b'[{"a":"1","b":""}]'.hex()})
    expect(run(records, "matrix-narrow"), {"status": "error", "error": {
        "code": "E_EXCLUDED", "record": None, "offset": None}})
    expect(run(records, limits={"Cells": "3"}), OVER_CEILING)

    def budget(command, **limits):
        return invoke(binary, work, dict(command, authority=dict(limits=limits)))

    ordered = b'"a","b","c"' + b"\r\n"
    for command, limits in (
        (projection(ordered, methods=["intrinsic"]), {"Work": "5"}),
        (projection(b"x\n", methods=["residual"]), {"Values": "3"}),
        (projection(b"x\n", methods=["residual"]), {"Product": "7"}),
    ):
        expect(budget(dict(command, op="plan"), **limits),
               {"status": "refused", "error": OVER_CEILING["error"]})
        refused(budget(command, **limits), OVER_CEILING)
    archive = projection(ordered, methods=["intrinsic", "archival"])
    expect(budget(dict(archive, op="plan"), Work="5"), {"status": "planned", "method": "archival"})
    expect(budget(archive, Work="5"), {"status": "committed", "witness": ordered.hex()})
    other = b"'a';'b;b';\n"
    table = b'[["a","b;b",""]]'
    roundtrip(projection(other, "table-project"), "matrix-dialect", table,
              ["table-witness", [["110", "lf"]]])
    render = transfer(table, "table-render", "json-matrix", "csv-rect")
    expect(run(render, "matrix-dialect"),
           {"status": "committed", "primary": b"a;'b;b';\n".hex()})
    discovery = run({"op": "discover"}, "matrix-dialect")
    if any("asset-02" in route for route in discovery["routes"]):
        raise ValueError("the alternate dialect cannot interpret a fixed matrix asset")
    if ["table-project", "csv-rect", "json-matrix"] not in discovery["routes"]:
        raise ValueError("the supplied mapping is absent from discovery")
    for operation, route in [("Arrays", "matrix-arrow"), ("TextRecords", "csv-matrix-1")]:
        discovered = invoke(binary, work, {"op": "discover", "authority": {"without": [operation]}})
        if any(r[0] == route for r in discovered["routes"]):
            raise ValueError(f"advertised {route} after withdrawal of {operation}")


def observe_tables(root, binary, pages, rows, work):
    """Hold physical tables under supplied definitions of their unit."""
    def ask(request, name=None, **authority):
        if name:
            pin = artifact(root, name, "pin")
            authority.update(table=pin, store={pin: artifact(root, name, "cbor")})
        return invoke(binary, work, dict(request, authority=authority))

    def run(source, route, name=None, **authority):
        return ask({"op": "transcode", "from": route[0], "to": route[1],
                    "source": source.hex()}, name, **authority)

    def product(reply):
        expect(reply, {"status": "converted"})
        return bytes.fromhex(reply["primary"])

    def excluded(record="urn:example:table-unit"):
        return {"status": "error", "error": {"code": "E_EXCLUDED", "record": record, "offset": None}}

    installed_id = "https://isotrip.dev/unit/table"
    wide, narrow, ordered = "table-unit", "table-unit-narrow", "table-unit-records"
    hold, spell, move = ("parquet", "itp"), ("itp", "csv"), ("parquet", "arrow")
    alone, both, first = (product(run(pages, hold, name)) for name in (wide, None, ordered))
    if len(alone) >= len(both):
        raise ValueError("the unit of the source alone still holds its records")
    # A unit without records needs no writer of text.
    expect(run(pages, hold, wide, without=["TextRecords"]), {"status": "converted"})
    expect(run(pages, hold, without=["TextRecords"]), WITHDRAWN)
    text = product(run(both, spell))
    for unit, name in ((alone, wide), (first, ordered)):
        if product(run(unit, ("itp", "parquet"), name)) != pages:
            raise ValueError("the unit does not return its source file")
        if product(run(unit, spell, name)) != text:
            raise ValueError("two units of one table spell different rows")
        # Another definition refuses the unit and never passes its rows over.
        for target in ("csv", "json", "arrow"):
            expect(run(unit, ("itp", target)), excluded(installed_id))
            expect(run(both, ("itp", target), name), excluded())
    expect(run(pages, move, wide), {"status": "converted"})
    # A direct transfer needs no writer of text. Without it the rows go through
    # a unit that holds their text, and discovery lists what still converts.
    for name, reply in ((None, {"status": "converted"}), ("table-unit-indirect", WITHDRAWN)):
        expect(run(pages, move, name), {"status": "converted"})
        expect(run(pages, move, name, without=["TextRecords"]), reply)
        listed = ask({"op": "discover"}, name, without=["TextRecords"])["columnar"]
        if bool(listed) != (reply is not WITHDRAWN):
            raise ValueError("discovery and conversion disagree on physical tables")
        if not ask({"op": "discover"}, name)["columnar"]:
            raise ValueError("discovery omits the physical tables")
    # A file that no other file can be read from or written to converts nothing.
    for operation in ("Batches", "Prefix"):
        without = ["TextRecords", operation]
        expect(run(pages, move, without=without), {"status": "error"})
        if ask({"op": "discover"}, without=without)["columnar"]:
            raise ValueError("discovery lists a table without a counterpart")
    # A file that is still read to text is no target without a readable source.
    for operation, name in (("Batches", "parquet"), ("Prefix", "arrow")):
        listed = ask({"op": "discover"}, without=[operation])["columnar"]
        if [(route["format"], route["direction"]) for route in listed] != [(name, "read")]:
            raise ValueError("discovery lists a target that no table reaches")
    # The text follows a registration that another receiver does not know.
    names = ("tabbed", "tabbed-catalog", "table-unit-tabbed")
    scope = {"catalog": artifact(root, "tabbed-catalog", "pin"),
             "table": artifact(root, "table-unit-tabbed", "pin"),
             "store": {artifact(root, name, "pin"): artifact(root, name, "cbor") for name in names}}
    tabbed = product(ask({"op": "transcode", "from": "parquet", "to": "itp",
                          "source": pages.hex()}, **scope))
    for target in ("csv", "json", "arrow"):
        expect(run(tabbed, ("itp", target)), excluded(installed_id))
    # Without its catalog the definition names a writer that does not exist.
    lost = {"code": "E_BIND", "record": None, "offset": None}
    expect(ask({"op": "discover"}, "table-unit-tabbed"), {"status": "error", "error": lost})
    for source, route in ((pages, hold), (pages, move), (alone, spell), (alone, ("itp", "arrow"))):
        expect(run(source, route, narrow), excluded())
    # The table holds a null and a list. Its text may omit both or neither.
    for name in ("table-unit-nulls", "table-unit-lists"):
        for route in (hold, ("parquet", "csv")):
            expect(run(pages, route, name), excluded())
        expect(run(pages, move, name), {"status": "converted"})

    # The same cells have the text that each definition states.
    spelled = "table-unit-spelled"
    plain, other = (list(csv.reader(io.StringIO(product(run(pages, ("parquet", "csv"), name)).decode())))
                    for name in (None, spelled))
    if (plain, other) != (TABLE_TEXT, TABLE_SPELLED):
        raise ValueError("the text of a null or a list does not follow its definition")
    held = product(run(pages, hold, spelled))
    if list(csv.reader(io.StringIO(product(run(held, spell, spelled)).decode()))) != other:
        raise ValueError("a unit does not keep the text that its definition states")
    expect(run(held, spell), {"status": "error"})

    # Each step that the definition decides names it, and only it replays them.
    # The installed definition excludes a unit of another form. It holds a unit
    # of the same form with other text, whose evidence names another definition.
    evidence = {"status": "error", "error": {"code": "E_EVIDENCE", "record": None, "offset": None}}
    for name, foreign in ((wide, excluded(installed_id)), (ordered, excluded(installed_id)),
                          (spelled, evidence)):
        for target in ("arrow+sidecar", "csv+sidecar"):
            made = run(pages, ("parquet", target), name)
            pin = artifact(root, name, "pin")
            for step in json.loads(bytes.fromhex(made["report"]))["steps"]:
                if pin not in [entry["pin"] for entry in step["pins"]]:
                    raise ValueError("a step does not name the supplied table definition")
            back = {"op": "recover_transcode", "from": "parquet", "to": target,
                    **{key: made[key] for key in ("primary", "witness", "report")}}
            expect(ask(back, name), {"status": "recovered", "restored": "source",
                                     "source": pages.hex(), "verification": "complete"})
            expect(ask(back), foreign)

    # The source declares eight digits. A narrower interval of the target is
    # refused only where the definition requires the same one.
    def bound(limit):
        fields = [[name, [*kind[:2], f"-{limit}", limit] if kind[0] == "scaled" else kind, *rest]
                  for name, kind, *rest in EVENT_FIELDS]
        declaration = json.dumps({
            "language": "isotrip-profile-1", "id": "urn:example:events", "revision": "1",
            "imports": [], "base": "https://example.org/table/", "key": "id",
            "codec": "arrow-ipc-1", "fields": fields}).encode()
        pin = ["urn:example:events", "1", hashlib.sha256(declaration).hexdigest()]
        return {"op": "transcode", "from": "parquet", "to": "arrow", "source": rows.hex(),
                "roots": [pin], "store": [[pin, declaration.hex()]]}

    for name, limit in ((None, "999"), (None, "99999999"), (ordered, "99999999")):
        expect(ask(bound(limit), name), {"status": "converted"})
    expect(ask(bound("999"), ordered),
           {"status": "error", "error": {"code": "E_ROUTE", "record": None, "offset": None}})


def observe_instants(binary, rows, work):
    """Change the declared type of one field and keep the file and its layout."""
    def run(source, route, kind):
        fields = [[name, [kind] if name == "when" else declared, *rest]
                  for name, declared, *rest in EVENT_FIELDS]
        declaration = json.dumps({
            "language": "isotrip-profile-1", "id": "urn:example:events", "revision": "1",
            "imports": [], "base": "https://example.org/table/", "key": "id",
            "codec": {"arrow": "arrow-ipc-1", "parquet": "parquet-1"}[route[1]],
            "fields": fields}).encode()
        pin = ["urn:example:events", "1", hashlib.sha256(declaration).hexdigest()]
        return invoke(binary, work, {
            "op": "transcode", "from": route[0], "to": route[1], "source": source.hex(),
            "roots": [pin], "store": [[pin, declaration.hex()]]})

    # The pages and their statistics hold the count of milliseconds as it is.
    fraction = rows.replace(SECOND, SUBSECOND)
    if fraction == rows:
        raise ValueError("the fixture holds no whole second to change")
    refusal = {"status": "error", "error": {"code": "E_TYPE", "record": None, "offset": None}}
    forward, back = ("parquet", "arrow"), ("arrow", "parquet")
    def convert(source, kind):
        stream = run(source, forward, kind)
        expect(stream, {"status": "converted"})
        stream = bytes.fromhex(stream["primary"])
        pages = run(stream, back, kind)
        expect(pages, {"status": "converted"})
        return stream, bytes.fromhex(pages["primary"])

    whole = convert(rows, "instant")
    if convert(rows, "utc") != whole:
        raise ValueError("the two instant types wrote different products of one file")
    if any(SECOND not in product for product in whole):
        raise ValueError("a product holds no instant of the fixture")
    # Every stored instant, in each row and statistic, changes with the source.
    stream, pages = convert(fraction, "instant")
    if (stream, pages) != tuple(product.replace(SECOND, SUBSECOND) for product in whole):
        raise ValueError("a conversion changed the instant of an instant field")
    expect(run(fraction, forward, "utc"), refusal)
    expect(run(stream, back, "utc"), refusal)


def observe_values(root, binary, graph, work):
    """Carry every type of the general kind from records through two files and back."""
    held = {"arrow": "value-arrays", "parquet": "value-pages"}
    codecs = {"arrow": "arrow-ipc-1", "parquet": "parquet-1"}
    fields = [["id", ["text"], "urn:test:id", "Semantic"]]
    fields += [[name, ["nullable", declared], f"urn:test:{name}", "Datatype"]
               for name, declared in VALUE_FIELDS]
    store, roots = [], {}
    for carrier, codec in codecs.items():
        declaration = json.dumps({
            "language": "isotrip-profile-1", "id": f"urn:example:values-{carrier}",
            "revision": "1", "imports": [], "base": "https://example.org/values/", "key": "id",
            "codec": codec, "fields": fields}).encode()
        roots[carrier] = [f"urn:example:values-{carrier}", "1",
                          hashlib.sha256(declaration).hexdigest()]
        store.append([roots[carrier], declaration.hex()])
    pins = {carrier: artifact(root, name, "pin") for carrier, name in held.items()}
    data = {carrier: artifact(root, name, "cbor") for carrier, name in held.items()}
    authority = {"storage": pins, "store": {pins[c]: data[c] for c in held}}

    def exchange(source, route, authority=authority):
        """Convert under a contract that names each declaration and definition."""
        context = [roots[carrier] for carrier in route]
        if authority:
            context += [[f"urn:example:{held[c]}", "1",
                         hashlib.sha256(bytes.fromhex(data[c])).hexdigest()] for c in route]
        contract = {
            "language": "isotrip-ledger-1", "stage": "stageContract",
            "mapping": "-".join(route) + "-1", "scope": "rows",
            "input": hashlib.sha256(source).hexdigest(), "context": context,
            "methods": ["intrinsic"], "allowLoss": [], "exclusions": ["Physical", "Lexical"],
            "control": None, "forward": ["isotrip-profile-1"], "recover": "isotrip-profile-1"}
        return invoke(binary, work, {
            "op": "profile", "action": "convert", "roots": [roots[c] for c in route],
            "source": source.hex(), "methods": ["intrinsic"], "store": store,
            "contract": json.dumps(contract, separators=(",", ":")).encode().hex(),
            "authority": authority})

    def convert(mapping, source):
        request = command(root, mapping, "value-typed", source)
        request["store"][artifact(root, "value-records", "pin")] = artifact(
            root, "value-records", "cbor")
        reply = invoke(binary, work, request)
        expect(reply, {"status": "committed"})
        return bytes.fromhex(reply["product"]["primary"])

    def spelled(source):
        """The one spelling of a graph, which also states an empty named graph."""
        reply = invoke(binary, work, {"op": "transcode", "from": "trig", "to": "trig",
                                      "source": source.hex()})
        expect(reply, {"status": "converted"})
        return bytes.fromhex(reply["primary"])

    text = io.StringIO()
    csv.writer(text, lineterminator="\n").writerows(VALUE_ROWS)
    text = text.getvalue().encode()
    stream = convert("value-read", text)
    if convert("value-text", stream) != text:
        raise ValueError("the records do not return through the arrays")
    source, files = stream, {}
    for route in (("arrow", "parquet"), ("parquet", "arrow")):
        reply = exchange(source, route)
        expect(reply, {"status": "committed"})
        if spelled(bytes.fromhex(reply["rdf"])) != spelled(graph):
            raise ValueError(f"the {route[0]} file projects another graph")
        files[route[0]] = source
        source = bytes.fromhex(reply["primary"])
    if convert("value-text", source) != text:
        raise ValueError("the records do not return through the pages")
    for carrier, route in (("arrow", ("arrow", "parquet")), ("parquet", ("parquet", "arrow"))):
        # The shipped definitions exclude the type, and no value passes as text.
        expect_code(exchange(files[carrier], route, {}), "E_EXCLUDED")
        # Every length stays the same, so the text alone is at fault.
        for value, other in ((b"-1/3", b"-2/6"), (b"AAH/", b"AAH="), (b"true", b"True")):
            changed = files[carrier].replace(value, other)
            if changed == files[carrier]:
                raise ValueError("the file does not hold the canonical text")
            expect_code(exchange(changed, route), "E_TYPE")


def expect_code(reply, code):
    """Require a refusal with this code, wherever the command places it."""
    if reply.get("status") != "error" or reply["error"]["code"] != code:
        raise ValueError(f"expected {code} and got {reply!r:.600}")


def observe_mappings(root, binary, source, work):
    """Require a plan that reads a list from text to run under its own table definition alone.

    No command prepares a mapping apart from its run, so an example of the same
    build does. The second definition states another separator.
    """
    name = "table-unit-spelled"
    pin, data = (bytes.fromhex(artifact(root, name, suffix)) for suffix in ("pin", "cbor"))
    member = b"iseparatora"
    other = data.replace(member + b"|", member + b"/")
    if other == data:
        raise ValueError("the definition states no separator to change")
    renamed = pin.replace(b"table-unit", b"table-path")
    # A pin holds its digest as an array of numbers.
    renamed = renamed.replace(numbers(hashlib.sha256(data).digest()),
                              numbers(hashlib.sha256(other).digest()))
    supplied = []
    for index, held in enumerate((pin, data, renamed, other)):
        supplied.append(work / f"mapping-{index}")
        supplied[-1].write_bytes(held)
    outcomes = work / "mappings"
    subprocess.run([binary.parent / "examples" / "prepared_mapping", source, outcomes, *supplied],
                   timeout=120, check=True)
    engines = {"installed": None, "urn:example:table-unit": "|", "urn:example:table-path": "/"}
    expected = []
    for target in ("parquet", "csv"):
        for prepared, stated in engines.items():
            for ran in engines:
                if ran != prepared:
                    outcome = f"another binding of {target}"
                elif stated is None:
                    where = ("column names, record 0" if target == "parquet" else
                             "field names, assertion 2: the declared conversion refuses the value")
                    outcome = f"refused: {where}: a list needs one spelling for each element"
                elif target == "parquet":
                    outcome = f"mapped List({MAPPED_LISTS[stated]})"
                else:
                    outcome = 'mapped "id,names\\r\\nA,a|-|b/c\\r\\n"'
                expected.append("\t".join((target, prepared, ran, outcome)))
    found = outcomes.read_text(encoding="utf-8").splitlines()
    if found != expected:
        differ = [pair for pair in zip(found, expected) if pair[0] != pair[1]]
        raise ValueError(f"a plan ran under another table definition: {differ or found}")


def numbers(digest):
    """The deterministic CBOR items of the octets of `digest`."""
    return b"".join(bytes([n]) if n < 24 else bytes([24, n]) for n in digest)


def observe_stated(root, binary, pages, work):
    """State the losses of a conversion in the terms of a supplied definition."""
    def ask(request, name=None):
        authority = {}
        if name:
            pin = artifact(root, name, "pin")
            authority = {"losses": pin, "store": {pin: artifact(root, name, "cbor")}}
        return invoke(binary, work, dict(request, authority=authority))

    def run(source, route, name=None):
        return ask({"op": "transcode", "from": route[0], "to": route[1],
                    "source": source.hex()}, name)

    def ledgers(made):
        steps = json.loads(bytes.fromhex(made["report"]))["steps"]
        return steps, [
            [(key, entry["code"], entry["note"]) for key in ("contract", "projected", "realized")
             for entry in step[key]["losses"]] for step in steps]

    route = ("parquet", "csv+sidecar")
    plain, other = (run(pages, route, name) for name in (None, "losses-renamed"))
    for made in (plain, other):
        expect(made, {"status": "converted"})
    expect(other, {"primary": plain["primary"]})
    (_, before), (steps, after) = ledgers(plain), ledgers(other)
    if "null-cell-empty" not in {code for step in before for _, code, _ in step}:
        raise ValueError("the table holds a null that its text omits")
    if after != [[(key, f"example-{code}", f"Example: {note}") for key, code, note in step]
                 for step in before]:
        raise ValueError("a report does not state the losses of its definition")
    pin = artifact(root, "losses-renamed", "pin")
    if any(bool(step["contract"]["losses"]) != (pin in [entry["pin"] for entry in step["pins"]])
           for step in steps):
        raise ValueError("the steps that can lose something name their definition")
    # A dataset and a typed file are targets of the same definition.
    for source, target in ((b"a,b\r\n1,2\r\n", ("csv", "nq+sidecar")),
                           (pages, ("parquet", "arrow+sidecar"))):
        made = run(source, target, "losses-renamed")
        expect(made, {"status": "converted"})
        last = json.loads(bytes.fromhex(made["report"]))["steps"][-1]
        if pin not in [entry["pin"] for entry in last["pins"]]:
            raise ValueError("a step does not name the definition of its losses")
    back = {"op": "recover_transcode", "from": route[0], "to": route[1],
            **{key: other[key] for key in ("primary", "witness", "report")}}
    expect(ask(back, "losses-renamed"), {"status": "recovered", "source": pages.hex()})
    expect(ask(back), {"status": "error"})

    # A loss that the definition does not state for a target is refused there.
    # The refusal has its evidence and names the loss, by its code if it has one.
    text = b"a,b\r\n1,2\r\n"
    for source, target, name, lost in (
        (pages, ("parquet", "csv"), "losses-present", "Null"),
        (pages, ("parquet", "csv"), "losses-misnamed", "Null"),
        (pages, ("parquet", "arrow"), "losses-present", None),
        (text, ("csv", "json"), "losses-present", None),
        (text, ("csv", "nq"), "losses-records", "source-cover-omitted"),
        (text, ("csv", "nq"), "losses-present", None),
        (text, ("csv", "json"), "losses-records", None),
    ):
        made = run(source, target, name)
        expect(made, {"status": "refused" if lost else "converted"})
        if lost and (made["error"]["code"], made["error"]["loss"]) != ("E_LOSS", lost):
            raise ValueError("a refusal names the loss that its definition leaves out")


def explicit_envelopes(root, ask, empty):
    """One definition governs discovery, conversion and replay of named endpoints."""
    directory = bytes.fromhex(empty["empty-archive"])
    unit = dict(scope="unit", requested="unit", recover="unit")
    copy = dict(scope="file", requested="wire", recover="wire")
    request = transfer(directory, "itp-repack-1", "itp-a", "itp-s", **unit)
    made = ask(request, "itp")
    expect(made, {"status": "committed", "primary": empty["empty-stream"]})
    excluded = {"error": {"code": "E_EXCLUDED", "record": "urn:example:unit-file", "offset": None}}
    refused(ask(request, "itp-narrow"), excluded)
    refused(ask(request, without=["ChainedRecords"]), WITHDRAWN)
    for name, denied in (("itp-narrow", {"itp-s", "itp-c"}), ("itp-linked", {"itp-s"})):
        routes = ask({"op": "discover"}, name)["routes"]
        if any(denied.intersection(route[1:]) for route in routes):
            raise ValueError(f"{name} exposes a withdrawn endpoint")
        if ["itp-copy-1", "itp-a", "itp-a"] not in routes:
            raise ValueError("narrowing lost the directory reader")
    linked = transfer(directory, "itp-repack-1", "itp-a", "linked", **unit)
    expect(ask(linked, "itp-linked"), {"status": "committed", "primary": made["primary"]})
    dataset = dict(scope="explicit", requested="dataset", recover="dataset")
    to_file = transfer(b"", "rdf-dataset-1", "nquads12", "linked", **dataset)
    from_file = transfer(bytes.fromhex(made["primary"]), "rdf-dataset-1", "linked", "nquads12",
                         **dataset)
    expect(ask(to_file, "itp-linked"), {"status": "committed", "primary": made["primary"]})
    expect(ask(from_file, "itp-linked"), {"status": "committed", "primary": ""})
    refused(ask(to_file, "itp-read"), WITHDRAWN)
    expect(ask(from_file, "itp-read"), {"status": "committed"})
    refused(ask(linked, "itp-read"), WITHDRAWN)
    routes = ask({"op": "discover"}, "itp-read")["routes"]
    if ["itp-copy-1", "linked", "linked"] not in routes or any(
            route[0] == "itp-repack-1" for route in routes):
        raise ValueError("a read-only file admits copying and withdraws repacking")
    chain = bytes.fromhex(made["primary"])
    incoming = transfer(chain, "itp-copy-1", "linked", "linked", **copy)
    expect(ask(incoming, "itp-read"), {"status": "committed", "primary": chain.hex()})
    incoming = transfer(chain, "itp-copy-1", "itp-s", "itp-s", **copy)
    refused(ask(incoming, "itp-narrow"), excluded)
    inspect = dict(incoming, op="inspect")
    expect(ask(inspect, "itp-narrow"), {"status": "error", **excluded})
    recover = dict(op="recover", methods=["intrinsic"], waivers=[], control=request["control"],
                   **{key: made[key] for key in ("report", "primary", "witness")})
    expect(ask(recover, "itp"), {"status": "recovered"})
    verify = dict(request, op="verify", **{key: made[key] for key in
                  ("report", "primary", "witness", "contract", "projection", "realization")})
    expect(ask(verify, "itp"), {"status": "verified"})
    expect(ask(verify), {"status": "error"})
    expect(ask(recover), {"status": "error", "error": {
        "code": "E_EVIDENCE", "record": None, "offset": None}})
    body = (root / VECTORS / "columns/tiny.itp").read_bytes()
    source = transfer(body, "itp-copy-1", "itp-a", "itp-a", **copy)
    refused(ask(source, "itp-simple"), {"error": {
        "code": "E_EXCLUDED", "record": "0", "offset": "13"}})


def observe_unit_files(root, binary, directory, work):
    """Read the three envelopes of a unit and carry each witness by definition."""
    def ask(request, name=None, **authority):
        if name:
            pin = artifact(root, name, "pin")
            authority.update(storage={"itp": pin}, store={pin: artifact(root, name, "cbor")})
        return invoke(binary, work, dict(request, authority=authority))

    def run(source, route, name=None, **authority):
        return ask({"op": "transcode", "from": route[0], "to": route[1],
                    "source": source.hex()}, name, **authority)

    chain = (root / VECTORS / "vectors/s-one.itp").read_bytes()
    single = (root / VECTORS / "compact/unique-1.itp").read_bytes()
    optional = {"ChainedRecords": chain, "SinglePayload": single}
    read, table = ("itp", "nq"), b"name\nvalue\n"
    converted = {"status": "converted"}
    pin = artifact(root, "itp", "pin")
    for source in (directory, chain, single):
        installed, supplied = run(source, read), run(source, read, "itp")
        expect(supplied, {**converted, "primary": installed["primary"]})
        if pin not in [entry["pin"] for entry in supplied["ledger"]["steps"][0]["pins"]]:
            raise ValueError("the step does not name the supplied definition of its source")
        for operation, needs in optional.items():
            expect(run(source, read, without=[operation]),
                   WITHDRAWN if source == needs else converted)
        expect(run(source, read, "itp-narrow"), converted if source == directory else {
            "status": "error", "error": {
                "code": "E_EXCLUDED", "record": "urn:example:unit-file", "offset": None}})
        expect(run(source, read, without=["DirectoryRecords"]), WITHDRAWN)

    # A witness and a target take the same registration. Text needs neither.
    witnessed, plain = ("csv", "json+archive"), ("csv", "json")
    made = run(table, ("csv", "itp+archive"), "itp-narrow")
    expect(made, {**converted, "witness": made["primary"]})
    expect(run(bytes.fromhex(made["primary"]), ("itp", "csv")), {**converted, "primary": table.hex()})
    back = {"op": "recover_transcode", "from": "csv", "to": "itp+archive",
            **{key: made[key] for key in ("primary", "witness", "report")}}
    expect(ask(back, "itp-narrow"), {"status": "recovered", "source": table.hex()})
    if ask(back)["status"] != "error":
        raise ValueError("a recovery passed under another definition of the target")
    for name, authority in ((None, {"without": ["DirectoryRecords"]}), ("itp-edition", {})):
        expect(run(table, witnessed, name, **authority), WITHDRAWN)
        expect(run(table, plain, name, **authority), converted)
        for source, route in ((directory, read), (chain, read), (table, ("csv", "itp"))):
            expect(run(source, route, name, **authority), WITHDRAWN)

    # The definition that writes a witness is a part of its evidence, and the
    # reader of a witness follows its registration.
    made = run(table, witnessed, "itp")
    if pin not in [entry["pin"] for entry in made["ledger"]["steps"][-1]["pins"]]:
        raise ValueError("the step does not name the definition of its witness")
    back = {"op": "recover_transcode", "from": "csv", "to": "json+archive",
            **{key: made[key] for key in ("primary", "witness", "report")}}
    expect(ask(back, "itp"), {"status": "recovered", "source": table.hex()})
    other = {"status": "error", "error": {"code": "E_EVIDENCE", "record": None, "offset": None}}
    for name in (None, "itp-narrow"):
        expect(ask(back, name), other)
    expect(ask(dict(back, witness=chain.hex()), "itp-narrow"), {"status": "error", "error": {
        "code": "E_EXCLUDED", "record": "urn:example:unit-file", "offset": None}})

    # Another registration has its own name and never replaces the first one.
    def named(catalog, *others):
        store = {artifact(root, name, "pin"): artifact(root, name, "cbor")
                 for name in (catalog, catalog + "-catalog", *others)}
        return {"catalog": artifact(root, catalog + "-catalog", "pin"), "store": store}

    # The same empty dataset has three distinct, independently specified encodings.
    vectors = (root / "vectors/wire/1.0.0.tsv").read_text().splitlines()
    empty = {}
    for row in vectors:
        case, _, code, offset, record, source = row.split("\t")
        reply = run(bytes.fromhex(source), read, "itp")
        if code == "ok":
            expect(reply, converted)
            if case.startswith("empty-"):
                empty[case] = source
        else:
            expect(reply, {"status": "error", "error": {
                "code": code, "record": None if record == "-" else record, "offset": offset}})
    explicit_envelopes(root, ask, empty)
    for target, case, operation in (
        ("bundle", "empty-archive", "DirectoryRecords"),
        ("chain", "empty-stream", "ChainedRecords"),
        ("single", "empty-compact", "SinglePayload"),
    ):
        catalog = named(target)
        route = ("nq", target)
        expect(run(b"", route, **catalog), {**converted, "primary": empty[case]})
        expect(run(bytes.fromhex(empty[case]), (target, "nq"), **catalog),
               {**converted, "primary": ""})
        expect(run(b"", route, without=[operation], **catalog), WITHDRAWN)
        triple = b"<urn:a> <urn:b> <urn:c> .\n"
        written = run(triple, route, **catalog)
        expect(written, converted)
        expect(run(bytes.fromhex(written["primary"]), (target, "nq"), **catalog),
               {**converted, "primary": triple.hex()})
        if target != "bundle":
            expect(run(directory, (target, "nq"), **catalog), {"status": "error", "error": {
                "code": "E_EXCLUDED", "record": f"urn:example:{target}", "offset": None}})
    expect(run(table, ("csv", "single"), **named("single")), {"status": "error", "error": {
        "code": "E_SELECTION", "record": None, "offset": "6"}})

    # Body features are resolved on occurrence, including under readers
    # that take a single envelope. Explicit exclusions take precedence.
    for fixture, operation, index, offset in (
        ("chunks/split-2.itp", "AssembleParts", "0", "13"),
        ("columns/tiny.itp", "RestoreColumns", "0", "13"),
        ("compact/one-tag-2.itp", "ExpandFrame", None, "11"),
    ):
        source = (root / VECTORS / fixture).read_bytes()
        expect(run(source, read, "itp"), converted)
        for definition, missing, code in (
            ("itp", [operation], "E_CAPABILITY"),
            ("itp-simple", [], "E_EXCLUDED"),
            ("itp-simple", [operation], "E_EXCLUDED"),
        ):
            expect(run(source, read, definition, without=missing), {"status": "error", "error": {
                "code": code, "record": index, "offset": offset}})
    expect(run(directory, read, "itp-simple"), converted)
    for target, fixture in (("chain", "columns/quoted-stream.itp"),
                            ("single", "compact/one-tag-2.itp")):
        source = (root / VECTORS / fixture).read_bytes()
        expect(run(source, (target, "nq"), without=["DirectoryRecords"], **named(target)), converted)

    bundle = named("bundle")
    made = ask({"op": "transcode", "from": "csv", "to": "bundle", "source": table.hex()}, **bundle)
    expect(made, converted)
    returned = ask({"op": "transcode", "from": "bundle", "to": "csv", "source": made["primary"]},
                   **bundle)
    expect(returned, {**converted, "primary": table.hex()})
    written, admitted = made["ledger"]["steps"][-1], returned["ledger"]["steps"][0]
    if (written["to"], admitted["from"]) != ("bundle", "bundle"):
        raise ValueError("a step does not state the registered name of a unit file")
    # Nothing compares the reading of a unit with its octets.
    if admitted["projected"] is not None or admitted["realized"] is not None:
        raise ValueError("the admission of a unit file states an observation")
    lost = named("bundle", "itp-edition")
    lost["storage"] = {"itp": artifact(root, "itp-edition", "pin")}
    expect(ask({"op": "transcode", "from": "csv", "to": "json+archive", "source": table.hex()},
               **lost), WITHDRAWN)
    # An asset takes the media type of the registration that read it.
    held = ask({"op": "transcode", "from": "opaque", "to": "bytes.gz+archive",
                "source": table.hex()}, **named("opaque"))
    expect(held, converted)
    if b"application/vnd.example.opaque" not in bytes.fromhex(held["witness"]):
        raise ValueError("the archive does not hold the registered media type")


def observe_assets(root, binary, lines, work):
    """Admit and read the assets of a unit by definition."""
    def authority(name):
        if not name:
            return {}
        pin = artifact(root, name, "pin")
        return {"storage": {"itp": pin}, "store": {pin: artifact(root, name, "cbor")}}

    def run(source, route, name=None):
        return invoke(binary, work, {"op": "transcode", "from": route[0], "to": route[1],
                                     "source": source.hex(), "authority": authority(name)})

    table, write, read = b"name\nvalue\n", ("csv", "itp"), ("itp", "csv")
    graph = ("itp", "nq")
    restricted = "itp-markdown"
    # Both registrations must read the same row source and table record.
    record = (root / VECTORS / "columns/tiny.itp").read_bytes()
    standard = run(record, graph)
    expect(standard, {"status": "converted"})
    for name, other in ((None, restricted), (restricted, None)):
        made = run(table, write, name)
        expect(made, {"status": "converted"})
        unit = bytes.fromhex(made["primary"])
        expect(run(unit, read, other), {"status": "converted", "primary": table.hex()})
        expect(run(record, graph, name), {"status": "converted", "primary": standard["primary"]})

        # A witness holds the source under the same registration.
        route = {"from": "csv", "to": "json+archive"}
        made = run(table, tuple(route.values()), name)
        expect(made, {"status": "converted"})
        back = {"op": "recover_transcode", **route, "authority": authority(name),
                **{key: made[key] for key in ("primary", "witness", "report")}}
        expect(invoke(binary, work, back), {"status": "recovered", "source": table.hex()})

    expect(run(lines, graph), {"status": "converted"})
    expect(run(lines, graph, restricted), {"status": "error", "error": {
        "code": "E_PROFILE", "record": "0", "offset": "13"}})
    # The same headers cannot assign a new code or reinterpret an existing one.
    for name in ("itp-assets", "itp-opaque"):
        for source, route in ((table, write), (lines, graph)):
            expect(run(source, route, name), {"status": "error", "error": {
                "code": "E_BIND", "record": None, "offset": None}})


def observe_parts(root, binary, source, work):
    """Exercise part admission, transfer authority and exact export on the same message."""
    request = {"op": "transcode", "from": "eml", "to": "mime+strict", "source": source.hex()}

    def run(name="parts", **authority):
        pin = artifact(root, name, "pin")
        scope = dict(authority, storage={"mime": pin}, store={pin: artifact(root, name, "cbor")})
        return invoke(binary, work, dict(request, authority=scope))

    success = {"status": "converted", "primary": source.hex()}
    expect(run(), success)
    expect(run("parts-narrow"), {"status": "error", "error": {
        "code": "E_EXCLUDED", "record": "urn:example:parts", "offset": None}})
    expect(run(without=["Base64Body"]), WITHDRAWN)
    discover = {"op": "format", "action": "discover"}
    for withdrawn, directions in [([], ["read", "write"]), (["HeaderParts"], [])]:
        reply = invoke(binary, work, dict(discover, without=withdrawn))
        expect(reply["definitions"]["mime"], {"directions": directions})

    def bounded(**limits):
        return invoke(binary, work, dict(request, authority=dict(limits=limits)))

    expect(bounded(Values="3", Depth="1", Decoded="1", Product=str(len(source))), success)
    for limits in (dict(Values="2"), dict(Depth="0"), dict(Decoded="0"),
                   dict(Work=str(len(source))), dict(Product=str(len(source) - 1)), dict(Quads="0")):
        expect(bounded(**limits), OVER_CEILING)


def observe_outline(root, binary, source, work):
    """Exercise registered outlines, typed edits and independent authoring operations."""
    def run(name, request, **authority):
        pin = artifact(root, name, "pin")
        scope = dict(authority, storage={name.split("-")[0]: pin},
                     store={pin: artifact(root, name, "cbor")})
        return invoke(binary, work, dict(request, authority=scope))

    for name, alias, scan in [("markdown", "md", "BlockSpans"), ("org", "org", "HeadingLines")]:
        request = {"op": "transcode", "from": alias, "to": name + "+strict", "source": source.hex()}
        expect(run(name, request), {"status": "converted", "primary": source.hex()})
        expect(run(name + "-narrow", request), {"status": "error", "error": {
            "code": "E_EXCLUDED", "record": "urn:example:" + name, "offset": None}})
        expect(run(name, request, without=[scan]), WITHDRAWN)
        for q in ("Work", "Values", "Depth", "Product", "Quads"):
            expect(invoke(binary, work, dict(request, authority={"limits": {q: "0"}})), OVER_CEILING)
        for without in ([], [scan]):
            discovered = invoke(binary, work, {"op": "format", "action": "discover", "without": without})
            expected = ["read", "write"] + (["edit"] if name == "org" else [])
            expect(discovered["definitions"][name], {"directions": [] if without else expected})

    request = {"op": "outline", "carrier": "md", "source": source.hex()}
    heading, = run("markdown", request)["headings"]
    expect(heading, {"text": "Meeting", "level": "2", "start": "0"})
    expect(run("markdown", request, without=["AuthorBlocks"]), WITHDRAWN)
    for occurrence in (b"<!--x-->\n", b'<a href="x">\n', b"[ref]: target\n"):
        expect(run("markdown", dict(request, source=occurrence.hex()),
                   limits={"Values": "0"}), OVER_CEILING)
    scalar = {"op": "mask", "carrier": "md", "text": "a`hidden`b`unfinished"}
    expect(run("markdown", scalar), {"status": "masked", "text": "a b`unfinished"})
    expect(run("markdown", scalar, without=["MaskCode"]), WITHDRAWN)
    expect(run("markdown", scalar, limits={"Product": "0"}), OVER_CEILING)
    expect(run("markdown", scalar, limits={"Product": str(len("a b`unfinished"))}), {"status": "masked"})

    request["carrier"] = "org"
    doc = run("org", request)
    alternative = run("org-tasks", request)

    def select(model, kind):
        (index, node), = [(i, n) for i, n in enumerate(model["nodes"]) if n["kind"] == kind]
        return {"occurrence": str(index), "kind": kind}, source[int(node["start"]):int(node["end"])]

    title, text = select(doc, "Title")
    level, _ = select(doc, "Level")
    title_parent = doc["nodes"][int(title["occurrence"])]["parent"]
    if text != b"Take note" or select(alternative, "Title")[1] != b"TODO Take note":
        raise ValueError("task vocabulary did not select the title")
    draft = {"op": "author", "carrier": "org", "lines": [
        {"kind": "Heading", "text": "** NEXT Plan"}, {"kind": "Text", "text": "Notes"}]}
    expect(run("org-tasks", draft), {"status": "authored", "primary": b"** NEXT Plan\nNotes\n".hex()})
    expect(run("org-tasks", draft, without=["DraftLines"]), WITHDRAWN)
    change = {"change": "set", "at": title, "value": {"text": "Revised"}}
    edit = dict(request, op="edit", changes=[change], base=doc["base"])
    expect(run("org", edit), {"status": "edited", "primary": source.replace(text, b"Revised").hex()})
    expect(run("org", edit, without=["ChangeLines"]), WITHDRAWN)
    size = len(source.replace(text, b"Revised"))
    expect(run("org", edit, limits={"Product": str(size)}), {"status": "edited"})
    expect(run("org", edit, limits={"Product": str(size - 1)}), OVER_CEILING)
    body, last = [str(i) for i, n in enumerate(doc["nodes"]) if n["kind"] == "Text" and n["parent"] == title_parent]
    insert = {"change": "insert", "at": {"occurrence": body, "under": title_parent},
              "value": {"lines": [{"kind": "Text", "text": "Start"}]}}
    remove = {"change": "remove", "at": {"occurrence": last, "kind": "Text"}}
    expect(run("org", dict(edit, changes=[change, insert, remove])), {
        "status": "edited", "primary": source.replace(text, b"Revised").replace(
            b"Body\r\nLast", b"Start\nBody\r\n").hex()})
    for invalid in (dict(edit, base=alternative["base"]), dict(edit, changes=[change, change]),
                    dict(edit, changes=[dict(change, at=level), change])):
        expect(run("org", invalid), {"status": "error", "error": {
            "code": "E_SELECTION", "record": None, "offset": None}})


def observe_documents(root, binary, source, work, name, scan, feature, insert):
    """Admit unchanged bytes under supplied declarations, then map and edit them."""
    alias = "yml" if name == "yaml" else name

    def run(request, suffix="", **authority):
        key = name + suffix
        pin = artifact(root, key, "pin")
        scope = dict(authority, storage={name: pin}, store={pin: artifact(root, key, "cbor")})
        return invoke(binary, work, dict(request, authority=scope))

    exact = {"op": "transcode", "from": alias, "to": name + "+strict", "source": source.hex()}
    rewrite = {"op": "rewrite", "carrier": alias, "source": source.hex()}
    change = {"change": "set", "at": {"path": [{"key": "title"}]}, "value": {"text": "two"}}
    edit = {"op": "edit", "carrier": alias, "source": source.hex(), "changes": [change]}
    excluded = {"status": "error", "error": {
        "code": "E_EXCLUDED", "record": "urn:example:" + name, "offset": None}}
    expect(run(exact), {"status": "converted", "primary": source.hex()})
    sidecar = run(dict(exact, to="trig+sidecar"))
    expect(sidecar, {"status": "converted", "documentReader": {
        "carrier": name, "pin": artifact(root, name, "pin")}})
    if not sidecar.get("witness"):
        raise ValueError("missing document witness")
    for request in (exact, rewrite, edit):
        expect(run(request, "-narrow"), excluded)
        expect(run(request, without=[scan]), WITHDRAWN)
        expect(run(request, without=[feature]), WITHDRAWN)
    for q in ("Scratch", "Work", "Depth", "Values", "Product", "Quads"):
        expect(invoke(binary, work, dict(exact, authority={"limits": {q: "0"}})), OVER_CEILING)
    for withdrawn in ([], [scan]):
        info = invoke(binary, work, {"op": "format", "action": "discover", "without": withdrawn})
        expect(info["definitions"][name], {"directions": [] if withdrawn else ["read", "write", "edit"]})

    expect(run(edit), {"status": "edited", "primary": source.replace(b'"one"', b'"two"').hex()})
    expect(run(dict(edit, changes=[]), limits={"Product": str(len(source) - 1)}), OVER_CEILING)
    expect(run(dict(edit, changes=[change, change])), {"status": "error", "error": {
        "code": "E_SELECTION", "record": None, "offset": None}})
    fresh = run(rewrite)
    expect(fresh, {"status": "rewritten"})
    expect(run(dict(rewrite, source=fresh["primary"])), fresh)
    if name == "toml":
        if b'1979-05-27' not in bytes.fromhex(fresh["primary"]):
            raise ValueError("lost the date in a typed document")
        path, before, after = [{"key": "a"}], b"a.b = 1\n", b'a."n" = true\na.b = 1\n'
        observe_wide_integers(run, excluded)
    else:
        if b'&original' in bytes.fromhex(fresh["primary"]):
            raise ValueError("a typed rewrite left the anchor in place")
        keyed = run(dict(rewrite, source=b"1: {true: yes}\n".hex()))
        expect(keyed, {"status": "rewritten"})
        expect(run(dict(rewrite, source=keyed["primary"])), keyed)
        multiple = dict(rewrite, source=(source + b"---\ntrue\n").hex())
        expect(run(multiple), {"status": "error", "error": {
            "code": "E_TYPE", "record": None, "offset": None}})
        both = dict(multiple, stream=True)
        expect(run(both), {"status": "rewritten", "primary": fresh["primary"] + b"---\ntrue\n".hex()})
        expect(run(both, without=["NextDocument"]), WITHDRAWN)
        path, before, after = [{"index": "0"}], b"[a: 1]\n", b'[{"n": true, a: 1}]\n'
    add = {"change": "insert", "at": {"path": path}, "name": "n", "value": {"boolean": True}}
    insertion = dict(edit, source=before.hex(), changes=[add])
    expect(run(insertion), {"status": "edited", "primary": after.hex()})
    expect(run(insertion, without=[insert]), WITHDRAWN)


def observe_wide_integers(run, excluded):
    """Admit the unsigned 64-bit range only under the definition that declares it."""
    source, widest = b"n = 1\n", 2**64 - 1
    wide = {"op": "rewrite", "carrier": "toml", "source": (b"n = %d\n" % widest).hex()}
    value = {"change": "set", "at": {"path": [{"key": "n"}]}, "value": {"integer": str(widest)}}
    edit = {"op": "edit", "carrier": "toml", "source": source.hex(), "changes": [value]}
    written = {"status": "rewritten", "primary": (b'"n" = %d\n' % widest).hex()}
    expect(run(wide, "-wide"), written)
    expect(run(edit, "-wide"), {"status": "edited", "primary": wide["source"]})
    for request in (wide, edit):
        expect(run(request), excluded)
        expect(run(request, "-wide", without=["WideAssignment"]), WITHDRAWN)
    beyond = dict(wide, source=(b"n = %d\n" % (widest + 1)).hex())
    expect(run(beyond, "-wide"), {"status": "error", "error": {
        "code": "E_TYPE", "record": None, "offset": None}})


def observe_events(root, binary, source, work, name, traversal, extension, product):
    """Change one feature of a pinned traversal on an unchanged structural root."""
    def run(data, suffix="", **authority):
        key = name + suffix
        pin = artifact(root, key, "pin")
        scope = dict(authority, storage={name: pin}, store={pin: artifact(root, key, "cbor")})
        return invoke(binary, work, dict(op="rewrite", carrier=name, source=data.hex(), authority=scope))

    fresh = {"status": "rewritten", "primary": product.hex()}
    expect(run(source), fresh)
    expect(run(product), fresh)
    excluded = {"status": "error", "error": {
        "code": "E_EXCLUDED", "record": "urn:example:" + name, "offset": None}}
    expect(run(source, "-narrow"), excluded)
    expect(run(source, "-narrow", without=[extension]), excluded)
    for missing in (extension, traversal):
        expect(run(source, without=[missing]), WITHDRAWN)
    expect(run(source, limits={"Product": str(len(product) - 1)}), OVER_CEILING)
    for withdrawn in ([], [traversal]):
        info = invoke(binary, work, {"op": "format", "action": "discover", "without": withdrawn})
        expect(info["definitions"][name], {"directions": [] if withdrawn else ["read", "write"]})


def observe_losses(root, binary, source, matrix, work):
    """Change the declared white space of one ledger and keep its records."""
    name, traversal = "loss-ledger", "NamedMembers"
    pin = artifact(root, name, "pin")
    supplied = {"storage": {name: pin}, "store": {pin: artifact(root, name, "cbor")}}

    def run(carrier, data, **authority):
        return invoke(binary, work, dict(
            op="rewrite", carrier=carrier, source=data.hex(), authority=authority))

    def fresh(product):
        return {"status": "rewritten", "primary": product.hex()}

    compact = json.dumps(json.loads(source), ensure_ascii=False, separators=(",", ":")).encode()
    expect(run(name, source), fresh(source))
    expect(run(name, source, **supplied), fresh(compact))
    expect(run(name, compact), fresh(source))
    expect(run("loss-matrix", matrix), fresh(matrix))
    reply = invoke(binary, work, {
        "op": "transcode", "from": "csv", "to": "json", "source": b"name\nvalue\n".hex()})
    report = json.dumps(reply["ledger"], ensure_ascii=False, separators=(",", ":")).encode()
    expect(run("conversion-report", report), fresh(report))
    observe_reports(root, binary, work)
    for carrier, data in ((name, source), ("loss-matrix", matrix), ("conversion-report", report)):
        expect(run(carrier, data, without=[traversal]), WITHDRAWN)
        expect(run(carrier, data, limits={"Product": str(len(data) - 1)}), OVER_CEILING)
        for withdrawn in ([], [traversal]):
            info = invoke(binary, work, {"op": "format", "action": "discover", "without": withdrawn})
            expect(info["definitions"][carrier],
                   {"directions": [] if withdrawn else ["read", "write"]})


def observe_reports(root, binary, work):
    """Write and recover the report of a conversion under a supplied definition."""
    name = "conversion-report"
    pin = artifact(root, name, "pin")
    supplied = {"storage": {name: pin}, "store": {pin: artifact(root, name, "cbor")}}
    source = b"name\nvalue\n"

    def ask(request, **authority):
        return invoke(binary, work, dict(request, authority=authority))

    request = {"op": "transcode", "from": "csv", "to": "json+archive", "source": source.hex()}
    compact, broken = ask(request), ask(request, **supplied)
    for made in (compact, broken):
        expect(made, {"status": "converted", "ledger": compact["ledger"]})
    texts = [bytes.fromhex(made["report"]) for made in (compact, broken)]
    if [text.count(b"\n") > 1 for text in texts] != [False, True]:
        raise ValueError("the supplied definition did not write the report")
    if json.loads(texts[0]) != json.loads(texts[1]):
        raise ValueError("the supplied definition changed the values of the report")
    evidence = {"status": "error", "error": {"code": "E_EVIDENCE", "record": None, "offset": None}}
    for made, own, other in ((compact, {}, supplied), (broken, supplied, {})):
        back = {"op": "recover_transcode", "from": "csv", "to": "json+archive",
                **{key: made[key] for key in ("primary", "witness", "report")}}
        expect(ask(back, **own), {"status": "recovered", "restored": "source",
                                  "source": source.hex()})
        expect(ask(back, **other), evidence)
        expect(ask(back, without=["NamedMembers"]), WITHDRAWN)
    # A receiver that cannot state its evidence converts and lists nothing.
    expect(ask(request, without=["NamedMembers"]), WITHDRAWN)
    found = ask({"op": "discover"})
    if not found["routes"] or not found["columnar"]:
        raise ValueError("discovery lists no route of the installed receiver")
    expect(ask({"op": "discover"}, without=["NamedMembers"]), {"routes": [], "columnar": []})


def observe_forms(binary, work):
    """Write a report under each registered extension and refuse an unknown one."""
    source = work / "form.csv"
    source.write_bytes(b"name\nvalue\n")
    for extension, start in (("json", b'{"version":'), ("trig", b""), ("form", None)):
        product, ledger = work / f"form-{extension}.json", work / f"form.{extension}"
        done = subprocess.run([binary, "convert", "csv", "json", source, product, ledger],
                              timeout=120, capture_output=True, check=False)
        if (done.returncode == 0) != (start is not None) or ledger.exists() != (start is not None):
            raise ValueError(f"unexpected report under .{extension} {done.stderr!r}")
        data = ledger.read_bytes() if start is not None else b""
        if start is not None and (not data.startswith(start) or (extension == "trig")
                                  != (b"ExchangeReport" in data)):
            raise ValueError(f"the extension .{extension} did not name its form")
        if start is None and product.exists():
            raise ValueError("a refused ledger path delivered a product")


def observe_records(root, binary, source, work):
    """Change the boundaries of one stream and keep the operations of its records."""
    name = "record-lines"
    pin = artifact(root, name, "pin")
    supplied = {"storage": {name: pin}, "store": {pin: artifact(root, name, "cbor")}}

    def run(data, carrier=name, **authority):
        return invoke(binary, work, dict(
            op="rewrite", carrier=carrier, source=data.hex(), authority=authority))

    def fresh(product):
        return {"status": "rewritten", "primary": product.hex()}

    records = [json.dumps(json.loads(line), separators=(",", ":")).encode()
               for line in source.splitlines()]
    lines = b"".join(record + b"\n" for record in records)
    expect(run(source), fresh(lines))
    expect(run(source.rstrip(b"\n").replace(b"\n", b"\r\n")), fresh(lines))

    def framed(parts):
        return b"".join(len(part).to_bytes(8, "little") + part for part in parts)

    expect(run(framed(source.splitlines()), **supplied), fresh(framed(records)))
    items = framed([bytes.fromhex("a1616101"), bytes.fromhex("82f5f6")])
    expect(run(items, "record-frames"), fresh(items))
    truncated = {"status": "error", "error": {"code": "E_TYPE", "record": None, "offset": None}}
    expect(run(items[:-1], "record-frames"), truncated)
    for carrier, data, traversal in (
            (name, lines, "NamedMembers"), ("record-frames", items, "TypedItems")):
        for missing in ("FramedRecords", traversal):
            expect(run(data, carrier, without=[missing]), WITHDRAWN)
        expect(run(data, carrier, limits={"Product": str(len(data) - 1)}), OVER_CEILING)
        for withdrawn in ([], ["FramedRecords"]):
            info = invoke(binary, work, {"op": "format", "action": "discover", "without": withdrawn})
            expect(info["definitions"][carrier],
                   {"directions": [] if withdrawn else ["read", "write"]})


def observe_images(root, binary, request, work):
    """Change the layout and the term rules of an image and keep its command."""
    defined = ("reading", "reading-wide", "reading-value", "reading-required",
               "reading-unnamed", "layouts-catalog")
    supplied = {
        "catalog": artifact(root, "layouts-catalog", "pin"),
        "store": {artifact(root, name, "pin"): artifact(root, name, "cbor") for name in defined},
    }

    def run(command, override=None, **authority):
        scope = dict(supplied, **authority)
        if override:
            scope["storage"] = {"reading": artifact(root, override, "pin")}
        return invoke(binary, work, dict(command, authority=scope))

    def terms(temperatures, level, load):
        def literal(text, datatype):
            return {"datatype": "http://www.w3.org/2001/XMLSchema#" + datatype, "literal": text}

        values = [("temperature", index, None if text is None else literal(text, "short"))
                  for index, text in enumerate(temperatures)]
        values.append(("level", 0, {"reference": "urn:example:level:" + level}))
        values.append(("load", 0, literal(load, "decimal")))
        return [{"field": field, "index": str(index), "term": term}
                for field, index, term in values]

    command = json.loads(request)
    written = bytes.fromhex("d8ff000055f8").hex()
    stored = terms(["-40", None], "high", "-12.3")
    expect(run(command), {"status": "image", "primary": written, "fields": stored})
    read = dict(command, source=written, set=[])
    expect(run(read), {"status": "image", "primary": written, "fields": stored})

    plus = dict(read, set=[{"field": "temperature", "index": "1", "term": {
        "datatype": "http://www.w3.org/2001/XMLSchema#short", "literal": "+2"}}])
    wrong = {"status": "error", "error": {"code": "E_TYPE", "record": None, "offset": None}}
    expect(run(plus), wrong)
    expect(run(plus, "reading-value"),
           {"status": "image", "fields": terms(["-40", "2"], "high", "-12.3")})
    # The exclusion holds for a field with a term and for one without.
    for name in ("reading-required", "reading-unnamed"):
        expect(run(read, name), {"status": "error", "error": {
            "code": "E_EXCLUDED", "record": "urn:example:" + name, "offset": None}})
    # A change can supply the absent element before the definition is applied.
    supplied_term = terms(["-40"], "high", "-12.3")[0]["term"]
    filled = dict(read, set=[{"field": "temperature", "index": "1", "term": supplied_term}])
    expect(run(filled, "reading-required"), {"status": "image"})
    padded = dict(read, set=[{"field": "temperature", "index": "+1", "term": None}])
    expect(run(padded), {"status": "error", "error": {
        "code": "E_ROUTE", "record": None, "offset": None}})

    wider = run(dict(read, to="reading-wide"))
    expect(wider, {"status": "image", "fields": terms(["-40", None, None], "high", "-12.3"),
                   "relayout": {"carried": ["1", "3", "4"], "dropped": [], "initialized": [],
                                "truncated": []}})
    back = dict(read, carrier="reading-wide", source=wider["primary"], to="reading")
    expect(run(back, "reading-unnamed"), {"status": "error", "error": {
        "code": "E_EXCLUDED", "record": "urn:example:reading-unnamed", "offset": None}})
    narrow = run(back)
    expect(narrow, {"status": "image", "primary": written, "relayout": {
        "carried": ["1", "3", "4"], "dropped": [], "initialized": [],
        "truncated": [{"elements": "1", "field": "1"}]}})

    for operation in ("PlacedFields", "FieldTerms"):
        expect(run(command, without=[operation]), WITHDRAWN)
    for quantity, ceiling in (("Input", "5"), ("Product", "5"), ("Values", "3"), ("Text", "99")):
        expect(run(read, limits={quantity: ceiling}), OVER_CEILING)


def check(root: Path, binary: Path) -> list[str]:
    """Require the registered behaviour on the public command."""
    try:
        cases = tomllib.loads((root / CASES).read_text(encoding="utf-8")).get("case", [])
        fixtures = {case["id"]: root / case["fixture"] for case in cases}
        if (len(cases) != len(REQUIRED) or set(fixtures) != set(REQUIRED)
                or any(case["state"] != "met" for case in cases)):
            return [f"{CASES} must require exactly these met cases {REQUIRED}"]
        pages = fixtures[PAGE_VERSIONS].read_bytes()
        if hashlib.sha256(pages).hexdigest() != FIXTURE_SHA256:
            return [f"{PAGE_VERSIONS} requires the pinned fixture with a version 2 data page"]
        members = fixtures[MEMBERS].read_bytes()
        if hashlib.sha256(members).hexdigest() != MEMBERS_SHA256:
            return [f"{MEMBERS} requires the pinned fixture of two gzip members"]
        lines = fixtures[LINES].read_bytes()
        if hashlib.sha256(lines).hexdigest() != LINES_SHA256:
            return [f"{LINES} requires the pinned archive with an unterminated line"]
        with tempfile.TemporaryDirectory() as work:
            observe(root, binary, pages, Path(work))
            observe_members(root, binary, members, Path(work))
            observe_lines(root, binary, lines, Path(work))
            if fixtures[EDIT] != fixtures[TREE]:
                return ["the ordered tree cases require one shared source"]
            observe_datasets(root, binary, fixtures[DATASETS].read_bytes(), Path(work))
            observe_commands(root, binary, fixtures[COMMANDS].read_bytes(), Path(work))
            observe_tree(root, binary, fixtures[TREE].read_bytes(), Path(work))
            observe_matrix(root, binary, fixtures[MATRIX].read_bytes(), pages, Path(work))
            observe_tables(root, binary, fixtures[UNITS].read_bytes(),
                           (root / EVENT_ROWS).read_bytes(), Path(work))
            observe_mappings(root, binary, fixtures[MAPPINGS], Path(work))
            observe_instants(binary, fixtures[INSTANTS].read_bytes(), Path(work))
            observe_values(root, binary, fixtures[VALUES].read_bytes(), Path(work))
            observe_stated(root, binary, fixtures[STATED].read_bytes(), Path(work))
            observe_parts(root, binary, fixtures[PARTS].read_bytes(), Path(work))
            observe_unit_files(root, binary, fixtures[UNIT_FILES].read_bytes(), Path(work))
            observe_assets(root, binary, fixtures[ASSETS].read_bytes(), Path(work))
            observe_outline(root, binary, fixtures[OUTLINE].read_bytes(), Path(work))
            observe_events(root, binary, fixtures[ITEMS].read_bytes(), Path(work),
                           "cbor", "TypedItems", "BinaryScalar", bytes.fromhex("a2014200ff616182f6f5"))
            observe_events(root, binary, fixtures[ELEMENTS].read_bytes(), Path(work),
                           "xml", "NamedElements", "OrderedText",
                           b'<e:note xmlns:e="urn:example:notes" id="x">before<item>1</item>after</e:note>')
            observe_losses(root, binary, fixtures[LOSSES].read_bytes(),
                           (root / LOSS_MATRIX).read_bytes(), Path(work))
            observe_forms(binary, Path(work))
            observe_records(root, binary, fixtures[RECORDS].read_bytes(), Path(work))
            observe_images(root, binary, fixtures[IMAGES].read_bytes(), Path(work))
            observe_documents(root, binary, fixtures[ASSIGNMENTS].read_bytes(), Path(work),
                              "toml", "TableAssignments", "TemporalAssignment", "InsertAssignment")
            observe_documents(root, binary, fixtures[STREAM].read_bytes(), Path(work),
                              "yaml", "DocumentStream", "AliasReference", "InsertEntry")
        if not fixtures[PROTOCOL] == fixtures[CONTRACT] == fixtures[CLIMATE]:
            return ["the protocol, contract and climate cases require the same logical source"]
        subprocess.run([
            sys.executable, "-B", root / "conformance/profile_exchange.py", binary,
            "--registered", fixtures[TABLES], fixtures[CLIMATE],
        ], check=True)
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as fault:
        return [f"registered behaviour failed with {fault}"]
    return []


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    target = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
    parser.add_argument(
        "--binary", type=Path, default=target / "release" / "isotrip", help="the built command"
    )
    binary = parser.parse_args().binary.resolve()
    if failures := check(ROOT, binary):
        raise SystemExit("\n".join(failures))
    for name in REQUIRED:
        print(f"{name} met on {binary}")


if __name__ == "__main__":
    main()
