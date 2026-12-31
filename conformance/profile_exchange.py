# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Read both carriers and both RDF named graphs outside the converter."""

import argparse
import base64
import csv
import hashlib
import io
import json
import struct
import subprocess
import tempfile
from decimal import Decimal
from pathlib import Path

import pyarrow as pa
import pyarrow.parquet as pq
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
    import rdflib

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
    return {"op": "profile", "action": "convert", "roots": roots, "source": source.hex(),
            "methods": contract["methods"], "contract": payload(contract).hex(),
            "store": [[pin, (CLIMATE / name).read_bytes().hex()] for name, pin in PINS.items()]}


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


def profiled_pages(send, files, contract, expected):
    """Require the authorized page pin on the forward and inverse legs."""
    sink = pa.BufferOutputStream()
    pq.write_table(expected, sink, compression="NONE", use_dictionary=False,
                   data_page_version="2.0", store_decimal_as_integer=True, row_group_size=2)
    source = sink.getvalue().to_pybytes()
    # Unknown field 100 is a compact struct with 65 nested structs. A
    # structural read admits it at depth 96, and so does the profile. The
    # profile refuses it where the caller sets depth 64.
    equal(source[-9], 0)
    extra = b"\x0c\xc8\x01" + b"\x1c" * 65 + b"\0" * 66
    length = int.from_bytes(source[-8:-4], "little") + len(extra)
    deep = source[:-9] + extra + b"\0" + length.to_bytes(4, "little") + source[-4:]
    authority = {"limits": {"Depth": "96"}}
    raw = send({"op": "transcode", "from": "parquet", "to": "arrow",
                "source": deep.hex(), "authority": authority}, "converted")
    observe(bytes.fromhex(raw["primary"]), "arrow", expected)
    profiled = command(dict(contract, input=digest(deep)), deep, [PARQUET[-1], ARROW[-1]])
    send(dict(profiled, authority=authority), "converted")
    shallow = {"limits": {"Depth": "64"}}
    equal(send(dict(profiled, authority=shallow), "error")["error"]["code"], "E_LIMIT")
    for name, revision in (("wide", "1"), ("narrow", "2")):
        pin = (files / f"{name}.pin").read_bytes().hex()
        spec = (files / f"{name}.cbor").read_bytes()
        context = contract["context"] + [["urn:example:pages", revision, digest(spec)]]
        ledger = dict(contract, input=digest(source), context=context)
        cmd = command(ledger, source, [PARQUET[-1], ARROW[-1]])
        cmd["authority"] = {"storage": {"parquet": pin}, "store": {pin: spec.hex()}}
        if name == "narrow":
            error = send(cmd, "error")["error"]
            equal((error["code"], error["record"]), ("E_EXCLUDED", "urn:example:pages"))
            continue
        result, primary, returned = check_exchange(send, cmd)
        observe(primary, "arrow", expected)
        observe(returned, "parquet", expected)
        recovery = replay(cmd, result, "recover")
        del recovery["authority"]
        equal(send(recovery, "error")["error"]["code"], "E_BIND")
    print("Profiled page admission and the independently pinned inverse verified")


def file_limits(send, executable, directory, expected):
    """The file host and profile exchange accept an explicit input account."""
    pages = directory / "large.parquet"
    target = directory / "large.arrow"
    with pq.ParquetWriter(pages, expected.schema, compression="NONE", use_dictionary=False,
                          store_decimal_as_integer=True) as writer:
        writer.add_key_value_metadata({"padding": "x" * (1 << 20)})
        writer.write_table(expected)
    source = pages.read_bytes()
    length = len(source)
    args = [executable, "convert", "parquet", "arrow", pages, target]
    limits = ["--limit", f"Input={length}", "--limit", f"Decoded={length}"]
    for options, reason in [
        (["--limit", f"Input={length - 1}"], b"E_LIMIT"),
        (limits + ["--limit", "Input=1"], b"repeated limit Input"),
        (["--limit", "Unknown=1"], b"E_SCHEMA"),
        (["--limit", "Rows=-1"], b"E_SCHEMA"),
    ]:
        result = subprocess.run(args + options, check=False, capture_output=True, timeout=120)
        if result.returncode != 1 or reason not in result.stderr or target.exists():
            raise ValueError(f"unexpected file limit response {result.stderr!r}")
    subprocess.run(args + limits, check=True, capture_output=True, timeout=120)
    observe(target.read_bytes(), "arrow", expected)

    ledger = {"language": "isotrip-ledger-1", "stage": "stageContract",
              "mapping": "parquet-arrow-1", "scope": "rows", "input": digest(source),
              "context": PARQUET + ARROW, "methods": ["intrinsic"], "allowLoss": [],
              "exclusions": ["Physical", "Lexical"], "control": None,
              "forward": ["isotrip-profile-1"], "recover": "isotrip-profile-1"}
    cmd = command(ledger, source, [PARQUET[-1], ARROW[-1]])
    for ceiling, status in [(length - 1, "error"), (length, "committed")]:
        account = {"Input": str(ceiling), "Decoded": str(length)}
        result = send(dict(cmd, authority={"limits": account}), status)
        if status == "error":
            equal(result["error"]["code"], "E_LIMIT")
        else:
            observe(bytes.fromhex(result["primary"]), "arrow", expected)
    print("File and profile input limits verified across the portable ceiling")


def carrier_contract(src, dst, left, right, data):
    return {"language": "isotrip-ledger-1", "stage": "stageContract",
            "mapping": f"{src}-{dst}-1", "scope": "rows", "input": digest(data),
            "context": left + right, "methods": ["intrinsic"], "allowLoss": [],
            "exclusions": ["Physical", "Lexical"], "control": None,
            "forward": ["isotrip-profile-1"], "recover": "isotrip-profile-1"}


def carriers(send, directory, expected, files):
    produce(directory, expected, "native")
    for src, dst, left, right in (
            ("arrow", "parquet", ARROW, PARQUET),
            ("parquet", "arrow", PARQUET, ARROW)):
        data = (directory / f"native.{src}").read_bytes()
        contract = carrier_contract(src, dst, left, right, data)
        if src == "parquet":
            profiled_pages(send, files, contract, expected)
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


def operand(raw, key, before, after):
    """Change one typed operand while keeping the canonical order of the record."""
    old = typed_cbor(key) + typed_cbor(before)
    equal(raw.count(old), 1)
    return raw.replace(old, typed_cbor(key) + typed_cbor(after))


def revise(plan, artifact, **declarations):
    """Reissue changed storage pins and the mapping that imports them."""
    def repin(pin, old, new):
        before = typed_cbor(list(hashlib.sha256(old).digest()))
        after = typed_cbor(list(hashlib.sha256(new).digest()))
        equal(pin.count(before), 1)
        return pin.replace(before, after)

    store = plan["store"].copy()
    original = bytes.fromhex(store.pop(plan["root"]))
    mapping = original
    for name, raw in declarations.items():
        old = bytes.fromhex(artifact(name, "pin"))
        new = repin(old, bytes.fromhex(store.pop(old.hex())), raw)
        store[new.hex()] = raw.hex()
        equal(mapping.count(old), 1)
        mapping = mapping.replace(old, new)
    root = repin(bytes.fromhex(plan["root"]), original, mapping).hex()
    store[root] = mapping.hex()
    return dict(plan, root=root, store=store)


def spellings(send, exchange, request, artifact, stream, pages, rows):
    """Change numeric and null spellings on both legs of the same exchange."""
    raw = bytes.fromhex(artifact("samples", "cbor"))
    for key, before, after in [("decimal", "Fixed", "Coefficient"),
                               ("null", [], [ord("!")]), ("allow_plus", False, True)]:
        raw = operand(raw, key, before, after)

    encode = request("encode", "samples", "timed")
    render = request("render", "long", "samples")
    record = b"-1,-12345\n0,!\n+1001,+1\n"
    result, actual = exchange(revise(encode, artifact, samples=raw), record)
    equal((result, actual), (stream, rows))
    written, actual = exchange(revise(render, artifact, samples=raw), pages)
    equal((written, actual), (record.replace(b"+", b""), rows))
    strict = dict(encode, action="convert", source={"primary": b"+1,0.001\n".hex()})
    equal(send(strict, "error")["error"]["code"], "E_TYPE")


def timeseries(send, exchange, request, artifact):
    source = b"-1,-12.345\n0,\n1001,0.001\n"
    encode = request("encode", "samples", "timed")
    repack = request("repack", "timed", "long")
    render = request("render", "long", "samples")
    data, rows = exchange(encode, source)
    with pa.ipc.open_stream(data) as stream:
        table = stream.read_all()
    equal(table.column_names, ["instant", "amount"])
    equal(table.column(0).type, pa.timestamp("us", tz="Etc/UTC"))
    equal(table.column(0).cast(pa.int64()).to_pylist(), [-1000, 0, 1001000])
    equal(table.column(1).type, pa.decimal64(8, 3))
    equal(table.column(1).to_pylist(), [Decimal("-12.345"), None, Decimal("0.001")])
    pages, recovered = exchange(repack, data)
    equal(recovered, rows)
    # A physical declaration can narrow a reader, never reinterpret a leaf
    # or assert UTC for a local timestamp.
    layout = bytes.fromhex(artifact("long", "cbor"))
    for key, old, new in [("text", "ByteArray", "I32"), ("instant", "I64", "I32"),
                          ("decimal", "I64", "ByteArray"), ("adjusted_to_utc", True, False)]:
        operand = typed_cbor(key) + typed_cbor(old)
        equal(layout.count(operand), 1)
        changed = layout.replace(operand, typed_cbor(key) + typed_cbor(new))
        declare(send, changed, "urn:example:long", pages, "E_CAPABILITY")
    arrays = bytes.fromhex(artifact("timed", "cbor"))
    zone = typed_cbor("zone") + typed_cbor("EtcUtc")
    equal(arrays.count(zone), 1)
    utc = arrays.replace(zone, typed_cbor("zone") + typed_cbor("Utc"))
    declare(send, utc, "urn:example:timed", data, "E_EXCLUDED")
    spellings(send, exchange, request, artifact, data, pages, rows)
    for plain, content, record in [
        (request("reverse", "stream", "wide"), data, "urn:example:batches"),
        (request("forward", "wide", "stream"), pages, "urn:example:pages"),
    ]:
        failure = send(dict(plain, action="convert", source={"primary": content.hex()}), "error")
        equal(failure["error"]["code"], "E_EXCLUDED")
        equal(failure["error"]["record"], record)
    stored = pq.ParquetFile(pa.BufferReader(pages))
    equal(stored.schema.column(1).physical_type, "INT64")
    observed = stored.read(use_threads=False)
    equal(observed.column(0).type, pa.timestamp("us", tz="UTC"))
    equal(observed.column(1).type, pa.decimal128(8, 3))
    equal(observed.to_pylist(), table.to_pylist())
    returned, recovered = exchange(render, pages)
    equal(recovered, rows)
    equal(returned, source)
    equal(list(csv.reader(io.StringIO(returned.decode()))),
          [["-1", "-12.345"], ["0", ""], ["1001", "0.001"]])
    # A valid stream with a fractional millisecond has no exact inverse.
    with pa.BufferOutputStream() as buff:
        with pa.ipc.new_stream(buff, table.schema) as writer:
            ticks = pa.array([-1, 0, 1001000], type=table.column(0).type)
            writer.write_table(table.set_column(0, table.field(0), ticks))
        finer = buff.getvalue().to_pybytes()
    declare(send, arrays, "urn:example:timed", finer, "E_CAPABILITY")
    declare(send, exclusions(arrays, include=["TimeResolution"]), "urn:example:timed",
            finer, "E_EXCLUDED")
    source = b"9223372036854775807,1.000\n"
    refusal = send(dict(encode, action="convert", source={"primary": source.hex()}), "error")
    equal(refusal["error"]["code"], "E_TYPE")


def describe_request(raw, identity, content):
    """Pin the new declaration independently and request the physical schema."""
    pin = typed_cbor({"id": identity, "revision": "1",
                      "digest": list(hashlib.sha256(raw).digest())}).hex()
    return {"op": "format", "action": "describe", "root": pin, "store": {pin: raw.hex()},
            "source": {"primary": content.hex()}}


def declare(send, raw, identity, content, code):
    cmd = describe_request(raw, identity, content)
    refused = send(cmd, "error")["error"]
    record = identity if code == "E_EXCLUDED" else None
    equal((refused["code"], refused["record"]), (code, record))


def exclusions(raw, remove=(), include=(), append=()):
    """Change the ordered feature set in an example with a short array header."""
    begin, end = typed_cbor("exclusions"), typed_cbor("group_rows")
    prefix, rest = raw.split(begin)
    current, suffix = rest.split(end)
    count = current[0] - 0x80
    body = current[1:]
    for feature in remove:
        encoded = typed_cbor(feature)
        equal(body.count(encoded), 1)
        body = body.replace(encoded, b"")
    count += len(include) + len(append) - len(remove)
    if not 0 <= count < 24:
        raise ValueError("expected a short feature set")
    if include:
        # FieldType, ListChild, TimeResolution and Annotation precede the page and framing
        # exclusions in the declaration language's ordered feature set.
        index = min(body.index(token) for token in map(typed_cbor, ("PageKind", "LegacyFrame"))
                    if token in body)
        body = body[:index] + b"".join(map(typed_cbor, include)) + body[index:]
    body += b"".join(map(typed_cbor, append))
    return prefix + begin + bytes([0x80 + count]) + body + end + suffix


def physical_operands(send, exchange, request, artifact, fixture, expected, rows):
    """Exercise the read and write choices on one binary with independently issued pins."""
    forward = request("forward", "wide", "stream")
    reverse = request("reverse", "stream", "wide")
    stream = bytes.fromhex(artifact("stream", "cbor"))
    pages = bytes.fromhex(artifact("wide", "cbor"))
    stream_id, pages_id = "urn:example:batches", "urn:example:pages"
    child = operand(stream, "element", "element", "entry")
    batch, actual = exchange(revise(forward, artifact, stream=child), fixture)
    equal(actual, rows)
    with pa.ipc.open_stream(batch) as reader:
        equal(reader.schema.field("comment").type.value_field.name, "entry")
        equal(reader.read_all().to_pylist(), expected.to_pylist())
    declare(send, stream, stream_id, batch, "E_EXCLUDED")

    layout = pages
    for key, old, new in [("element", "element", "entry"), ("repeated", "list", "items"),
                          ("root", "schema", "observations"), ("version", 2, 1),
                          ("versions", [1, 2], [1]), ("legacy", "Skip", "Refuse"),
                          ("annotate", True, False)]:
        layout = operand(layout, key, old, new)
    plan = revise(reverse, artifact, stream=child, wide=layout)
    stored, actual = exchange(plan, batch)
    equal(actual, rows)
    file = pq.ParquetFile(pa.BufferReader(stored))
    equal(file.metadata.format_version, "1.0")
    equal(file.schema.column(1).path, "comment.items.entry")
    if " observations {" not in str(file.schema):
        raise ValueError("missing declared root name")
    equal(file.read(use_threads=False).to_pylist(), expected.to_pylist())
    # Each change alone must affect the reader. The legacy form requires
    # annotations on input even when the logical type already identifies a string.
    for key, old, new in [("element", "entry", "element"), ("repeated", "items", "list"),
                          ("versions", [1], [2]), ("legacy", "Refuse", "Read")]:
        declare(send, operand(layout, key, old, new), pages_id, stored, "E_EXCLUDED")
    declare(send, operand(pages, "legacy", "Skip", "Refuse"), pages_id, fixture, "E_EXCLUDED")
    again, actual = exchange(revise(forward, artifact, stream=child, wide=layout), stored)
    equal((again, actual), (batch, rows))

    # A ninth digit fits the coefficient. The next precision needs a wider cell.
    table = pa.table({"amount": pa.array([Decimal("999999.999"), None], pa.decimal128(9, 3))})
    with pa.BufferOutputStream() as output:
        with pa.ipc.new_stream(output, table.schema) as writer:
            writer.write_table(table)
        data = output.getvalue().to_pybytes()
    declare(send, stream, stream_id, data, "E_EXCLUDED")
    declare(send, operand(stream, "precision", 8, 10), stream_id, data, "E_CAPABILITY")
    wider = {"stream": operand(stream, "precision", 8, 9), "wide": operand(pages, "precision", 8, 9)}
    stored, actual = exchange(revise(reverse, artifact, **wider), data)
    observe(stored, "parquet", table)
    declare(send, pages, pages_id, stored, "E_EXCLUDED")
    again, restored = exchange(revise(forward, artifact, **wider), stored)
    observe(again, "arrow", table)
    equal(restored, actual)


def change_footer(data, *changes):
    """Apply unique Compact Thrift edits and repair the footer extent."""
    end = len(data) - 8
    start = end - int.from_bytes(data[end:end + 4], "little")
    footer = data[start:end]
    for old, new in changes:
        equal(footer.count(old), 1)
        footer = footer.replace(old, new)
    return data[:start] + footer + struct.pack("<I", len(footer)) + data[-4:]


def array_faults(send, spec, identity, stream, table, batch, gap, empty, pages):
    """Modify the FlatBuffers fields of messages from the independent writer."""
    def value(data, at, fmt="I"):
        return struct.unpack_from("<" + fmt, data, at)[0]

    def follow(data, at):
        return at + value(data, at)

    def slot(data, obj, index):
        vtable = obj - value(data, obj, "i")
        entry = 4 + 2 * index
        if entry >= value(data, vtable, "H"):
            raise ValueError("fixture lacks the requested field")
        offset = value(data, vtable + entry, "H")
        if not offset:
            raise ValueError("fixture uses a default field")
        return obj + offset

    def header(data, start=0):
        return follow(data, slot(data, follow(data, start + 8), 2))

    def alter(data, at, fmt, replacement):
        changed = bytearray(data)
        struct.pack_into("<" + fmt, changed, at, replacement)
        return bytes(changed)

    def corrupt(data):
        declare(send, spec, identity, data, "E_TYPE")

    # Give the schema explicit byte order and two empty vectors. Keep the
    # writer's fields and omit the batch, whose buffers are little-endian.
    equal(batch[32:52], struct.pack("<I4HII", 12, 8, 8, 0, 4, 8, 4))
    vtable = struct.pack("<6H", 12, 20, 4, 8, 12, 16)
    schema = struct.pack("<Ih2xIII", 12, 1, 20, 12, 4)
    fields = batch[52:8 + value(batch, 4)]
    big = batch[:32] + struct.pack("<I", 16) + vtable + schema + bytes(8) + fields
    big = alter(big, 4, "I", len(big) - 8) + batch[-8:]
    equal(pa.ipc.open_stream(big).schema, table.schema)
    declare(send, spec, identity, big, "E_EXCLUDED")
    for index in (2, 3):
        corrupt(alter(big, slot(big, header(big), index), "I", len(big)))

    # Earlier metadata versions still require a header and a bounded body.
    start = 8 + value(batch, 4)
    message = follow(batch, start + 8)
    prior = alter(batch, slot(batch, message, 0), "h", 3)
    declare(send, spec, identity, prior, "E_EXCLUDED")
    corrupt(alter(prior, slot(prior, message, 1), "B", 0))
    corrupt(alter(prior, slot(prior, message, 3), "q", -8))
    # A batch for an empty schema can have no nodes, buffers or body.
    corrupt(empty[:8 + value(empty, 4)] + batch[start:])
    nodes = follow(gap, slot(gap, header(gap, start), 1))
    corrupt(alter(gap, nodes + 12, "q", -1))
    compressed = stream(table, compression="zstd")
    observe(compressed, "arrow", table)
    declare(send, spec, identity, compressed, "E_EXCLUDED")
    record = header(compressed, 8 + value(compressed, 4))
    nodes = follow(compressed, slot(compressed, record, 1))
    buffers = follow(compressed, slot(compressed, record, 2))
    codec = follow(compressed, slot(compressed, record, 3))
    corrupt(alter(compressed, nodes, "I", 0))
    corrupt(alter(compressed, buffers + 4, "q", len(compressed) * 8))
    corrupt(alter(compressed, slot(compressed, codec, 0), "B", 9))

    # An absent identity cannot excuse a bad type, nullability or metadata.
    decimal = pa.array([Decimal("1.23")], pa.decimal128(8, 2))
    for name in ["", "price"]:
        column = pa.field(name, decimal.type, metadata={b"unit": b"CAD"})
        data = stream(pa.Table.from_arrays([decimal], schema=pa.schema([column])))
        fields = follow(data, slot(data, header(data), 1))
        field = follow(data, fields + 4)
        if name:
            send(describe_request(spec, identity, data), "described")
        else:
            declare(send, spec, identity, data, "E_CAPABILITY")
        corrupt(alter(data, slot(data, field, 2), "B", 0))
        physical = follow(data, slot(data, field, 3))
        corrupt(alter(data, slot(data, physical, 0), "i", 0))
        vtable = field - value(data, field, "i")
        corrupt(alter(data, vtable + 6, "H", 0xffff))
        corrupt(alter(data, slot(data, field, 6), "I", len(data)))

    # An unsupported type still belongs to a bounded field table.
    number = pa.field("n", pa.int32(), metadata={b"unit": b"count"})
    data = stream(pa.Table.from_arrays([pa.array([1], pa.int32())], schema=pa.schema([number])))
    declare(send, spec, identity, data, "E_CAPABILITY")
    fields = follow(data, slot(data, header(data), 1))
    field = follow(data, fields + 4)
    corrupt(alter(data, slot(data, field, 6), "I", len(data)))
    metadata = follow(data, slot(data, field, 6))
    corrupt(alter(data, metadata + 4, "I", len(data)))

    # A dictionary cannot supply a missing type. A list cannot have two children.
    for values, dictionary in [(table.column(0).dictionary_encode(), True),
                               (pa.array([[1]]), False)]:
        data = stream(pa.table({"items": values}))
        declare(send, spec, identity, data, "E_EXCLUDED" if dictionary else "E_CAPABILITY")
        fields = follow(data, slot(data, header(data), 1))
        field = follow(data, fields + 4)
        if dictionary:
            corrupt(alter(data, slot(data, field, 2), "B", 0))
        else:
            corrupt(alter(data, follow(data, slot(data, field, 5)), "I", 2))
            corrupt(alter(data, slot(data, field, 2), "B", 10))

    # A dictionary on the key and one on the list child each select a
    # feature. Damage the dictionary reference or the child's name. Use
    # the same schema in a stream and in a footer under declared columns.
    expected = climate()
    text = pa.dictionary(pa.int32(), pa.string())
    element = pa.field("element", text, metadata={b"unit": b"flag"})
    for name, kind in [("id", text), ("flags", pa.list_(element))]:
        index = expected.schema.get_field_index(name)
        column = expected.schema.field(index).with_type(kind)
        source = expected.set_column(index, column, pa.array(expected[name].to_pylist(), kind))
        data = stream(source)
        schema = data[:8 + value(data, 4)]
        fields = follow(schema, slot(schema, header(schema), 1))
        field = follow(schema, fields + 4 + 4 * index)
        if name == "flags":
            children = follow(schema, slot(schema, field, 5))
            child = follow(schema, children + 4)
            metadata = follow(schema, slot(schema, child, 6))
            corrupt(alter(data, metadata + 4, "I", len(data)))
            reference = slot(schema, child, 0)
        else:
            reference = slot(schema, field, 4)
        damaged = alter(schema, reference, "I", len(schema))
        declare(send, spec, identity, data, "E_EXCLUDED")
        corrupt(damaged + data[len(schema):])
        with pa.BufferOutputStream() as output:
            pq.write_table(source, output, compression="NONE", use_dictionary=False,
                           store_decimal_as_integer=True)
            stored = output.getvalue().to_pybytes()
        encoded = base64.b64encode(schema)
        equal(stored.count(encoded), 1)
        for content, code in [(schema, "E_EXCLUDED"), (damaged, "E_TYPE")]:
            for src, dst, left, right, raw in (
                    ("arrow", "parquet", ARROW, PARQUET, content + data[len(schema):]),
                    ("parquet", "arrow", PARQUET, ARROW,
                     stored.replace(encoded, base64.b64encode(content)))):
                contract = carrier_contract(src, dst, left, right, raw)
                request = command(contract, raw, [left[-1], right[-1]])
                equal(send(request, "error")["error"]["code"], code)

    # The embedded schema must carry a bounded vector of fields even
    # if its own metadata names an unsupported extension.
    extension = b"ARROW:extension:name"
    key = b"x" * len(extension)
    with pa.BufferOutputStream() as output:
        pq.write_table(table.replace_schema_metadata({key: b"test"}), output,
                       compression="NONE", use_dictionary=False)
        stored = output.getvalue().to_pybytes()
    encoded = pq.ParquetFile(pa.BufferReader(stored)).metadata.metadata[b"ARROW:schema"]
    schema = base64.b64decode(encoded)
    equal(schema.count(key), 1)
    changed = schema.replace(key, extension)
    damaged = alter(changed, slot(changed, header(changed), 1), "I", len(changed))
    for content, code in [(changed, "E_EXCLUDED"), (damaged, "E_TYPE")]:
        declare(send, pages, "urn:example:pages", stored.replace(encoded, base64.b64encode(content)),
                code)


def page_faults(send, spec, identity, pages, older, signed):
    """A feature never excuses contradictory members of its own header."""
    def corrupt(data):
        declare(send, spec, identity, data, "E_TYPE")

    def edit(data, at, old, new):
        equal(data[at], old)
        return data[:at] + bytes([new]) + data[at + 1:]

    # A negative file row count with a signed footer. The adjacent metadata
    # list in the chunk must contain structures even when it is skipped.
    counts = b"\x16\x02\x19\x1c\x19\x1c"
    corrupt(change_footer(signed, (counts, b"\x16\x01" + counts[2:])))
    offset = b"\x26\x08\x49\x1c"
    for tag in (0, 5, 12):
        data = change_footer(pages, (offset, bytes([0x19, tag]) + b"\x16\x08\x49\x1c"))
        send(describe_request(spec, identity, data), "described")
    for items, code in [(b"\x1c\x18\x01k\x00", "E_EXCLUDED"), (b"\x15\x00", "E_TYPE"),
                        (b"\x10\x00", "E_TYPE")]:
        data = change_footer(pages, (offset, b"\x19" + items + b"\x16\x08\x49\x1c"))
        declare(send, spec, identity, data, code)
    # The codec is Snappy. A negative count or an unrelated path is corrupt.
    with pa.BufferOutputStream() as output:
        pq.write_table(pa.table({"word": ["x"]}), output, compression="snappy",
                       use_dictionary=False, store_schema=False)
        compressed = output.getvalue().to_pybytes()
    member = b"\x19\x18\x04word\x15\x02\x16\x02"
    declare(send, spec, identity, compressed, "E_EXCLUDED")
    for value in (member[:-1] + b"\x01", member.replace(b"word", b"ward")):
        corrupt(change_footer(compressed, (member, value)))
    # A flat chunk has one value position per row. The file has one row group.
    for count in (0, 4):
        corrupt(change_footer(compressed, (member, member[:-1] + bytes([count]))))
        corrupt(change_footer(compressed, (counts, b"\x16" + bytes([count]) + counts[2:])))
    # A repeated column needs at least one level position for every row.
    source = pa.table({"word": [["x"], None]})
    with pa.BufferOutputStream() as output:
        pq.write_table(source, output, compression="snappy", use_dictionary=False,
                       store_schema=False, write_statistics=False)
        lists = output.getvalue().to_pybytes()
    observe(lists, "parquet", source)
    declare(send, spec, identity, lists, "E_EXCLUDED")
    count = b"\x07element\x15\x02\x16\x04"
    corrupt(change_footer(lists, (count, count[:-1] + b"\x02")))
    # The checksum cannot mask a disagreement between the stored and
    # uncompressed sizes, or a page kind that contradicts the header.
    with pa.BufferOutputStream() as output:
        pq.write_table(pa.table({"word": ["ABCDEFGHIJ"]}), output, compression="NONE",
                       use_dictionary=False, store_schema=False, write_statistics=False,
                       data_page_version="2.0", write_page_checksum=True)
        checked = output.getvalue().to_pybytes()
    declare(send, spec, identity, checked, "E_EXCLUDED")
    corrupt(edit(checked, 7, 32, 30))
    corrupt(edit(checked, 5, 6, 0))
    # The level tag on a first-version header admits the former packed
    # encoding. PLAIN describes values only. A negative count is impossible.
    packed = edit(older, 16, 6, 8)
    declare(send, spec, identity, packed, "E_EXCLUDED")
    corrupt(edit(packed, 12, 2, 1))
    corrupt(edit(older, 16, 6, 0))
    # A flat column omits repetition levels. The required header member
    # still admits RLE and BIT_PACKED alone. Reject DELTA_BINARY_PACKED
    # and unassigned tags (1, -1 and 10 in the compact protocol).
    send(describe_request(spec, identity, older), "described")
    for encoded in (10, 2, 1, 20):
        corrupt(edit(older, 18, 6, encoded))
    # A second-version header with a delta encoding still declares the
    # number of nulls and the extents of the level vectors.
    delta = edit(pages, 18, 0, 14)
    declare(send, spec, identity, delta, "E_EXCLUDED")
    corrupt(edit(delta, 14, 0, 4))
    corrupt(edit(delta, 20, 4, 40))
    corrupt(edit(pages, 18, 0, 6))
    corrupt(edit(pages, 18, 0, 18))
    # A later annotation on a primitive without repetition, a known
    # annotation of the wrong wire type and incompatible legacy metadata.
    leaf = b"\x15\x0c\x25\x02\x18\x04word\x25\x00\x4c\x1c\x00\x00\x00"
    for bad in [b"\x15\x0c\x38\x04word\x6c\x9c\x00\x00\x00",
                leaf[:-4] + b"\x65\x00\x00\x00",
                leaf.replace(b"\x25\x00", b"\x25\x0c")]:
        corrupt(change_footer(pages, (leaf, bad)))


def other_writers(send, spec, identity, arrays, arrays_id, pages, table):
    """Check the physical conventions of several independent writers."""
    directory = ROOT / "conformance/columnar-files"
    older = (directory / "fastparquet.parquet").read_bytes()
    observe(older, "parquet", pa.table({"word": ["x", "y"]}))
    declare(send, spec, identity, older, "E_CAPABILITY")
    stored = (directory / "polars.parquet").read_bytes()
    observe(stored, "parquet", pa.table({"word": pa.array(["x", None], pa.large_string()),
                                        "next": pa.array(["y", "z"], pa.large_string())}))
    encoded = pq.ParquetFile(pa.BufferReader(stored)).metadata.metadata[b"ARROW:schema"]
    embedded = base64.b64decode(encoded)
    equal(len(embedded), 161)
    equal(int.from_bytes(embedded[4:8], "little"), 153)
    declare(send, spec, identity, stored, "E_CAPABILITY")
    # A separate message in a stream still needs its alignment padding.
    declare(send, arrays, arrays_id, embedded + b"\xff" * 4 + bytes(4), "E_TYPE")
    corrupt = embedded[:4] + struct.pack("<I", 154) + embedded[8:]
    declare(send, spec, identity, stored.replace(encoded, base64.b64encode(corrupt)), "E_TYPE")

    # The root has no parent. A leaf has no children even if it carries
    # the optional count. Neither convention changes the table's levels.
    root = b"\x35\x00\x18\x06schema"
    word = b"\x18\x04word\x25\x00"
    for before, after in [(root, b"\x35\x02" + root[2:]), (root, b"\x35\x04" + root[2:]),
                          (word, word[:-2] + b"\x15\x00\x15\x00")]:
        variant = change_footer(pages, (before, after))
        observe(variant, "parquet", table)
        send(describe_request(spec, identity, variant), "described")
    bad = change_footer(pages, (word, word[:-2] + b"\x15\x02\x15\x00"))
    declare(send, spec, identity, bad, "E_TYPE")


def packed_levels(send, exchange, forward, spec, identity, pages, table):
    """Read nullable columns with only the value encoding in the footer."""
    directory = ROOT / "conformance/columnar-files"
    encodings = b"\x19\x25\x06\x00"
    plain = b"\x19\x15\x00"
    reduced = change_footer(pages, (encodings, plain))
    observe(reduced, "parquet", table)
    send(describe_request(spec, identity, reduced), "described")
    declare(send, spec, identity, change_footer(pages, (encodings, b"\x19\x15\x06")), "E_TYPE")

    # This writer declares BIT_PACKED in the page header.
    times = (directory / "fastparquet-ms.parquet").read_bytes()
    instants = pa.array([1577836800000, None], pa.timestamp("ms", "UTC"))
    observe(times, "parquet", pa.table({"word": instants}))
    declare(send, spec, identity, times, "E_EXCLUDED")
    declare(send, exclusions(spec, remove=["LevelEncoding"]), identity, times, "E_CAPABILITY")

    # DuckDB packs 32 groups for two values. The next four bytes hold
    # the only present coefficient. Reopening checks the row boundary.
    data = (directory / "duckdb-decimal.parquet").read_bytes()
    values = pa.array([Decimal("1.25"), None], pa.decimal128(8, 2))
    expected = pa.table({"word": values})
    observe(data, "parquet", expected)
    result, _ = exchange(forward, data)
    observe(result, "arrow", expected)
    run = b"\x41\x01" + bytes(31)
    equal(data.count(run), 1)
    # The packed run must fit and consume the entire remaining stream.
    for header in [0x3f, 0x43]:
        declare(send, spec, identity, data.replace(run, bytes([header]) + run[1:]), "E_TYPE")


def storage_variants(send, spec, identity):
    """Check independent encodings and gaps against a change in feature policy."""
    def write(table, **options):
        with pa.BufferOutputStream() as output:
            pq.write_table(table, output, **options)
            data = output.getvalue().to_pybytes()
        observe(data, "parquet", table)
        return data

    def feature(data, name):
        declare(send, spec, identity, data, "E_EXCLUDED")
        declare(send, exclusions(spec, remove=[name]), identity, data, "E_CAPABILITY")

    instant = pa.array([1], pa.timestamp("ms", tz="UTC"))
    for values in [pa.array(["x"]), instant]:
        empty = pa.table({"word": values}).slice(0, 0)
        plain = write(empty, compression="NONE", use_dictionary=False)
        send(describe_request(spec, identity, plain), "described")
        stored = write(empty)
        column = pq.ParquetFile(pa.BufferReader(stored)).metadata.row_group(0).column(0)
        equal((column.num_values, column.dictionary_page_offset, column.data_page_offset), (0, 4, 0))
        feature(stored, "Dictionary")

    for values in [instant, pa.array([Decimal("1.23")], pa.decimal128(8, 2))]:
        for encoding in ["BYTE_STREAM_SPLIT", "DELTA_BINARY_PACKED"]:
            data = write(pa.table({"value": values}), compression="NONE", use_dictionary=False,
                         store_decimal_as_integer=True, column_encoding=encoding)
            feature(data, "ValueEncoding")

    # Both chunks and the row group move by eight bytes. The uncompressed
    # length of the second column has no bearing on the first stored offset.
    mixed = pa.table({"a": ["x"], "b": ["Z" * 5000]})
    original = write(mixed, compression={"a": "NONE", "b": "ZSTD"}, use_dictionary=False,
                     write_statistics=False, store_schema=False)
    feature(original, "Compression")
    start = len(original) - 8 - int.from_bytes(original[-8:-4], "little")
    footer = original[start:]
    equal((footer.count(b"\x26\x08"), footer.count(b"\x26\x46")), (2, 1))
    shifted = footer.replace(b"\x26\x08", b"\x26\x18").replace(b"\x26\x46", b"\x26\x56")
    padded = original[:4] + bytes(8) + original[4:start] + shifted
    observe(padded, "parquet", mixed)
    feature(padded, "ChunkGap")


def decimal_members(send, exchange, request, artifact, table, scaled, annotation):
    """The logical decimal stands alone. Each old member is independently optional."""
    pages = bytes.fromhex(artifact("wide", "cbor"))
    identity = "urn:example:pages"
    forward = request("forward", "wide", "stream")
    reverse = request("reverse", "stream", "wide")
    require = operand(pages, "legacy", "Skip", "Read")
    refuse = operand(operand(pages, "legacy", "Skip", "Refuse"), "annotate", True, False)
    # The delta to logicalType (field 10) depends on the last member present.
    full = b"\x25\x0a" + annotation
    logical = b"\x6c" + annotation[5:]
    for prefix in [b"\x25\x0a\x4c", b"\x35\x04\x3c", b"\x45\x10\x2c", b"\x6c"]:
        variant = change_footer(scaled, (full, prefix + annotation[5:]))
        observe(variant, "parquet", table)
        data, rows = exchange(forward, variant)
        observe(data, "arrow", table)
        declare(send, require, identity, variant, "E_EXCLUDED")
        if prefix == b"\x6c":
            send(describe_request(refuse, identity, variant), "described")
        else:
            declare(send, refuse, identity, variant, "E_EXCLUDED")
    stored, again = exchange(revise(reverse, artifact, wide=refuse), data)
    equal(again, rows)
    observe(stored, "parquet", table)
    equal(stored.count(b"\x18\x01n" + logical), 1)
    wrong = change_footer(scaled, (annotation, b"\x15\x02" + annotation[2:]))
    for spec in (pages, refuse, require):
        declare(send, spec, identity, wrong, "E_TYPE")
    # On an integer leaf, type_length states the maximum number of bits in a value.
    leaf = b"\x15\x02\x25\x02\x18\x01n"
    for width in (32, -1):
        zigzag = 2 * width if width >= 0 else -2 * width - 1
        variant = change_footer(scaled, (leaf, bytes([0x15, 2, 0x15, zigzag, 0x15]) + leaf[3:]))
        if width < 0:
            declare(send, pages, identity, variant, "E_TYPE")
        else:
            observe(variant, "parquet", table)
            send(describe_request(require, identity, variant), "described")

    with pa.BufferOutputStream() as output:
        pq.write_table(table, output, compression="NONE", use_dictionary=False,
                       store_schema=True, store_decimal_as_integer=True)
        embedded = output.getvalue().to_pybytes()
    send(describe_request(pages, identity, embedded), "described")
    actual = pq.ParquetFile(pa.BufferReader(embedded)).metadata.metadata[b"ARROW:schema"]
    equal(embedded.count(actual), 1)
    changed = exclusions(pages, remove=["NegativeScale"], append=["ExcessScale"])
    for precision, scale in [(8, -2), (8, 9), (8, 3), (7, 2)]:
        schema = pa.schema([pa.field("n", pa.decimal128(precision, scale))])
        altered = base64.b64encode(schema.serialize())
        equal(len(actual), len(altered))
        for spec in (pages, changed):
            declare(send, spec, identity, embedded.replace(actual, altered), "E_TYPE")


def layout_cases(send, exchange, request, artifact):
    """Distinguish unsupported, excluded and corrupt extents on the public command."""
    def reject(plan, data, code, record=None):
        result = send(dict(plan, action="convert", source={"primary": data.hex()}), "error")
        equal((result["error"]["code"], result["error"]["record"]), (code, record))

    def unavailable(plan, raw, identity, feature, content, *corrupt):
        relaxed = exclusions(raw, remove=[feature])
        reject(plan, content, "E_EXCLUDED", identity)
        declare(send, relaxed, identity, content, "E_CAPABILITY")
        for fault in corrupt:
            reject(plan, fault, "E_TYPE")
            declare(send, relaxed, identity, fault, "E_TYPE")

    def stream(table, **options):
        with pa.BufferOutputStream() as output:
            settings = pa.ipc.IpcWriteOptions(**options)
            with pa.ipc.new_stream(output, table.schema, options=settings) as writer:
                writer.write_batch(table.to_batches()[0])
            return output.getvalue().to_pybytes()

    reverse = request("reverse", "stream", "wide")
    forward = request("forward", "wide", "stream")
    arrays_spec = bytes.fromhex(artifact("stream", "cbor"))
    pages_spec = bytes.fromhex(artifact("wide", "cbor"))
    arrays_id, pages_id = "urn:example:batches", "urn:example:pages"
    table = pa.table({"word": ["ABCDEFGHIJ"]})
    batch = stream(table)
    legacy = stream(table, use_legacy_format=True)
    observe(legacy, "arrow", table)
    length, = struct.unpack("<i", legacy[:4])
    bad_length = struct.pack("<i", length - 1) + legacy[4:]
    unavailable(reverse, arrays_spec, arrays_id, "LegacyFrame", legacy, bad_length, legacy[:8])
    negative = pa.table({"amount": pa.array([Decimal(100)], pa.decimal64(8, -2))})
    signed = stream(negative)
    observe(signed, "arrow", negative)
    # An explicit width lets each malformed combination retain the negative scale.
    digits = struct.pack("<iii", 8, -2, 64)
    equal(signed.count(digits), 1)
    malformed = [signed.replace(digits, struct.pack("<iii", precision, -2, bits))
                 for precision, bits in [(0, 64), (19, 64), (8, 12)]]
    unavailable(reverse, arrays_spec, arrays_id, "NegativeScale", signed, *malformed)
    # Even an unsupported list element must have a valid coefficient width and precision.
    kind = pa.list_(pa.field("element", pa.decimal64(8, 2)))
    nested = stream(pa.table({"items": pa.array([[Decimal("0.12")]], kind)}))
    digits = struct.pack("<iii", 8, 2, 64)
    equal(nested.count(digits), 1)
    invalid = nested.replace(digits, struct.pack("<iii", 0, 2, 64))
    for spec, code in [(arrays_spec, "E_CAPABILITY"),
                       (exclusions(arrays_spec, include=["ListChild"]), "E_EXCLUDED")]:
        declare(send, spec, arrays_id, nested, code)
        declare(send, spec, arrays_id, invalid, "E_TYPE")
    # Construct the coefficient directly to avoid any decimal string rescaling.
    for precision, scale in [(2, 4), (8, 9)]:
        kind = pa.decimal128(precision, scale)
        values = pa.Array.from_buffers(kind, 1, [None, pa.py_buffer((12).to_bytes(16, "little"))])
        excess = stream(pa.table({"amount": values}))
        observed = pa.ipc.open_stream(excess).read_all()
        observed.validate(full=True)
        equal(observed.column(0).to_pylist(), [Decimal(12).scaleb(-scale)])
        spec = operand(arrays_spec, "precision", 8, precision)
        declare(send, spec, arrays_id, excess, "E_CAPABILITY")
        declare(send, exclusions(spec, append=["ExcessScale"]), arrays_id, excess, "E_EXCLUDED")
    sample = bytes.fromhex(artifact("samples", "cbor"))
    unavailable(request("encode", "samples", "timed"), sample, "urn:example:samples",
                "FinalRecord", b"1,0.100", b'1,"0.100')
    # One offsets buffer, the ten text bytes, six padding bytes and the end marker.
    equal(batch[-32:-16], struct.pack("<ii", 0, 10) + b"ABCDEFGH")
    descriptor = struct.pack("<qq", 8, 10)
    equal(batch.count(descriptor), 1)
    # Extra body and buffer padding can occupy any whole number of eight-byte units.
    body_length = struct.pack("<q", 24)
    equal(batch.count(body_length), 1)
    for offset, extent in [(8, 32), (8, 40), (8, 64), (16, 32), (32, 64), (64, 128)]:
        prefix = batch[:-32].replace(body_length, struct.pack("<q", extent))
        prefix = prefix.replace(descriptor, struct.pack("<qq", offset, 10))
        padded = (prefix + batch[-32:-24].ljust(offset, b"\0") + batch[-24:-8]).ljust(
            len(prefix) + extent, b"\0") + batch[-8:]
        observe(padded, "arrow", table)
        unavailable(reverse, arrays_spec, arrays_id, "BufferGap", padded)
    reject(reverse, batch.replace(descriptor, struct.pack("<qq", 12, 10)), "E_TYPE")
    moved = batch.replace(descriptor, struct.pack("<qq", 16, 2))
    gap = moved[:-28] + struct.pack("<i", 2) + moved[-24:]
    sliced = batch[:-32] + struct.pack("<i", 1) + batch[-28:]
    for variant, word, feature in [(gap, "IJ", "BufferGap"), (sliced, "BCDEFGHIJ", "OffsetBase")]:
        equal(pa.ipc.open_stream(variant).read_all().to_pylist(), [{"word": word}])
        reject(reverse, variant, "E_EXCLUDED", "urn:example:batches")
        declare(send, exclusions(arrays_spec, remove=[feature]), arrays_id, variant, "E_CAPABILITY")
    implicit = batch[:-8]
    equal(pa.ipc.open_stream(implicit).read_all().to_pylist(), table.to_pylist())
    reject(reverse, implicit, "E_EXCLUDED", arrays_id)
    relaxed = exclusions(arrays_spec, remove=["ImplicitEnd"])
    request_eof = describe_request(relaxed, arrays_id, implicit)
    expected = send(describe_request(arrays_spec, arrays_id, batch), "described")
    equal(send(request_eof, "described"), expected)
    missing = send(dict(request_eof, without=["BoundaryEnd"]), "error")["error"]
    equal((missing["code"], missing["record"]), ("E_CAPABILITY", None))
    declare(send, relaxed, arrays_id, batch[:-1], "E_TYPE")
    # EOF in a marker and a range outside the body are physical faults.
    reject(reverse, batch[:-1], "E_TYPE")
    reject(reverse, batch.replace(descriptor, struct.pack("<qq", 24, 2)), "E_TYPE")
    # The pinned V5 layout has no such union tag.
    unknown = (ROOT / "crates/isotrip-columnar/tests/files/required.arrow").read_bytes()
    equal(unknown[304], 5)
    reject(reverse, unknown[:304] + b"\x63" + unknown[305:], "E_TYPE")
    empty = stream(table.select([]))
    equal(pa.ipc.open_stream(empty).read_all().num_rows, 1)
    array_faults(send, arrays_spec, arrays_id, stream, table, batch, gap, empty, pages_spec)
    reject(reverse, empty, "E_EXCLUDED", "urn:example:batches")
    declare(send, exclusions(arrays_spec, remove=["EmptyBatchSchema"]), arrays_id, empty,
            "E_CAPABILITY")

    def page_file(version, source=table, dictionary=False):
        with pa.BufferOutputStream() as output:
            pq.write_table(source, output, compression="NONE", use_dictionary=dictionary,
                           data_page_version=version, store_schema=False, write_statistics=False)
            return output.getvalue().to_pybytes()

    pages = page_file("2.0")
    storage_variants(send, pages_spec, pages_id)
    packed_levels(send, exchange, forward, pages_spec, pages_id, pages, table)
    other_writers(send, pages_spec, pages_id, arrays_spec, arrays_id, pages, table)
    for names in [[""], ["a", "a"]]:
        unnamed = pa.table([["x"]] * len(names), names=names)
        for raw, identity, data in [(pages_spec, pages_id, page_file("2.0", unnamed)),
                                    (arrays_spec, arrays_id, stream(unnamed))]:
            declare(send, raw, identity, data, "E_CAPABILITY")
            declare(send, exclusions(raw, append=["FieldIdentity"]), identity, data, "E_EXCLUDED")
    empty_pages = page_file("2.0", pa.table({}))
    declare(send, pages_spec, pages_id, empty_pages, "E_CAPABILITY")
    declare(send, exclusions(pages_spec, append=["EmptyPageSchema"]), pages_id, empty_pages,
            "E_EXCLUDED")
    micro = page_file("1.0", pa.table({"time": pa.array([1], pa.timestamp("us", tz="UTC"))}))
    fine = operand(pages_spec, "epoch", "Milliseconds", "Microseconds")
    declare(send, fine, pages_id, micro, "E_CAPABILITY")
    declare(send, exclusions(fine, include=["TimeResolution"]), pages_id, micro, "E_EXCLUDED")

    # A group declares its uncompressed size even if no data is stored locally.
    many = pa.table({"word": ["a" * 64] * 256})
    with pa.BufferOutputStream() as output:
        pq.write_table(many, output, compression="snappy", use_dictionary=False)
        compressed = output.getvalue().to_pybytes()
    observe(compressed, "parquet", many)
    group = pq.ParquetFile(pa.BufferReader(compressed)).metadata.row_group(0)
    if group.total_byte_size <= len(compressed):
        raise ValueError("expected compressed pages smaller than the declared group size")
    unavailable(forward, pages_spec, pages_id, "Compression", compressed)
    metadata = pq.ParquetFile(pa.BufferReader(pages)).metadata
    metadata.set_file_path("part")
    with pa.BufferOutputStream() as output:
        metadata.write_metadata_file(output)
        external = output.getvalue().to_pybytes()
    unavailable(forward, pages_spec, pages_id, "External", external)
    # Protected envelopes and signatures are recognized without reading protected content.
    protected = b"PARE" + pages[4:-4] + b"PARE"
    unavailable(forward, pages_spec, pages_id, "Protected", protected, b"PARE" + pages[4:])
    last = b"\x19\x1c\x1c\x00\x00\x00"
    signed = change_footer(pages, (last, last[:-1] + b"\x1c\x1c\x00\x00\x00" + bytes(28)))
    unavailable(forward, pages_spec, pages_id, "Protected", signed,
                change_footer(pages, (last, last + bytes(28))))
    # Both the legacy and logical decimal annotations in a page file must
    # keep scale within precision, even when a stream accepts the same pair.
    decimal = pa.table({"n": pa.array([Decimal("0.12")], pa.decimal128(8, 2))})
    with pa.BufferOutputStream() as output:
        pq.write_table(decimal, output, compression="NONE", use_dictionary=False,
                       store_schema=False, write_statistics=False, store_decimal_as_integer=True)
        scaled = output.getvalue().to_pybytes()
    annotation = b"\x15\x04\x15\x10\x2c\x5c\x15\x04\x15\x10"
    equal(scaled.count(annotation), 1)
    decimal_members(send, exchange, request, artifact, decimal, scaled, annotation)
    excess = scaled.replace(annotation, annotation.replace(b"\x15\x04", b"\x15\x12"))
    for spec in (pages_spec, exclusions(pages_spec, append=["ExcessScale"])):
        declare(send, spec, pages_id, excess, "E_TYPE")
    # A signed four-byte fixed leaf can hold all nine-digit coefficients.
    # Zero and ten are invalid precisions even without a fixed-leaf reader.
    fixed_table = pa.table({"n": pa.array([Decimal(12)], pa.decimal128(9, 0))})
    fixed = page_file("2.0", fixed_table)
    observe(fixed, "parquet", fixed_table)
    equal(pq.ParquetFile(pa.BufferReader(fixed)).schema.column(0).length, 4)
    annotation = b"\x15\x00\x15\x12\x2c\x5c\x15\x00\x15\x12"
    equal(fixed.count(annotation), 1)
    invalid = [fixed.replace(annotation, annotation.replace(b"\x15\x12", bytes([0x15, p << 1])))
               for p in (0, 10)]
    for spec, code in [(pages_spec, "E_CAPABILITY"),
                       (exclusions(pages_spec, include=["DecimalStorage"]), "E_EXCLUDED")]:
        declare(send, spec, pages_id, fixed, code)
        for fault in invalid:
            declare(send, spec, pages_id, fault, "E_TYPE")

    # An empty file has no levels or values to rewrite. Change the primitive's
    # repetition from OPTIONAL to REPEATED in the Compact Thrift schema.
    blank = page_file("2.0", table.slice(0, 0))
    field = b"\x25\x02\x18\x04word"
    equal(blank.count(field), 1)
    repeated = blank.replace(field, b"\x25\x04" + field[2:])
    column = pq.ParquetFile(pa.BufferReader(repeated)).schema.column(0)
    equal((column.name, column.max_repetition_level), ("word", 1))
    nested = page_file("2.0", pa.table({"word": [["x"]]}))
    outer = b"\x35\x02\x18\x04word"
    equal(nested.count(outer), 1)
    bad_list = nested.replace(outer, b"\x35\x04" + outer[2:])
    # A repeated primitive is a complete legacy list even as the last column.
    middle = b"\x35\x04\x18\x04list\x15\x02\x00"
    item = b"\x15\x0c\x25\x02\x18\x07element\x25\x00\x4c\x1c\x00\x00\x00"
    repeated_item = b"\x15\x0c\x25\x04\x18\x04list" + item[-7:]
    path = b"\x19\x38\x04word\x04list\x07element"
    excluded = exclusions(pages_spec, include=["ListChild"])
    for extra, count in [({}, 4), ({"next": ["y"]}, 5)]:
        source = pa.table({"word": [["x"]], **extra}).slice(0, 0)
        empty_list = page_file("2.0", source)
        arity = (bytes([0x19, count * 16 + 12]), bytes([0x19, (count - 1) * 16 + 12]))
        old = change_footer(empty_list, arity, (middle + item, repeated_item),
                            (path, b"\x19\x28\x04word\x04list"))
        file = pq.ParquetFile(pa.BufferReader(old))
        equal(file.schema.column(0).max_definition_level, 2)
        equal(file.read(use_threads=False).column_names, source.column_names)
        declare(send, pages_spec, pages_id, old, "E_CAPABILITY")
        declare(send, excluded, pages_id, old, "E_EXCLUDED")
        if not extra:
            declare(send, excluded, pages_id, change_footer(empty_list, arity, (item, b"")), "E_TYPE")
            # A repeated child makes the enclosing group the required list
            # element, with or without an explicit inner LIST annotation.
            repeated_child = item[:3] + b"\x04" + item[4:]
            for name, annotation in [(b"\x04list", b""), (b"\x05array", b"\x15\x06\x4c\x3c\x00\x00")]:
                group = middle[:3] + name + b"\x15\x02" + annotation + b"\x00"
                route = path.replace(b"\x04list", name)
                variant = change_footer(empty_list, (middle + item, group + repeated_child),
                                        (path, route))
                physical = pq.ParquetFile(pa.BufferReader(variant))
                equal(physical.schema.column(0).max_repetition_level, 2)
                equal(physical.read(use_threads=False).column_names, source.column_names)
                declare(send, pages_spec, pages_id, variant, "E_CAPABILITY")
                declare(send, excluded, pages_id, variant, "E_EXCLUDED")
    # In a two-level list a repeated MAP can be the element itself.
    maps = pa.array([], pa.list_(pa.map_(pa.string(), pa.string())))
    data = page_file("2.0", pa.table({"word": maps}))
    paths = [(b"\x19\x58\x04word\x04list\x07element\x09key_value" + leaf,
              b"\x19\x48\x04word\x05array\x09key_value" + leaf)
             for leaf in (b"\x03key", b"\x05value")]
    variant = change_footer(data, (b"\x19\x7c", b"\x19\x6c"),
                            (middle + b"\x35\x02\x18\x07element", b"\x35\x04\x18\x05array"), *paths)
    observed = pq.read_table(pa.BufferReader(variant), use_threads=False)
    equal(observed.column(0).type.value_type, maps.type.value_type)
    declare(send, pages_spec, pages_id, variant, "E_CAPABILITY")
    declare(send, excluded, pages_id, variant, "E_EXCLUDED")
    for member, wrong in [(middle, b"\x35\x02"), (item, b"\x15\x02")]:
        declare(send, excluded, pages_id, change_footer(nested, (member, wrong + member[2:])), "E_TYPE")
    text_leaf = b"\x15\x0c\x25\x04\x18\x04word"
    equal(repeated.count(text_leaf), 1)
    wrong_leaf = repeated.replace(text_leaf, b"\x15\x02" + text_leaf[2:])
    stamp = page_file("2.0", pa.table({"time": pa.array([1], pa.timestamp("ms", tz="UTC"))}))
    # Local milliseconds need a time zone operation. An older annotation
    # in microseconds would contradict the same timestamp.
    adjusted = b"\x25\x12\x4c\x8c\x11"
    for legacy_unit, code in [(18, "E_CAPABILITY"), (20, "E_TYPE")]:
        local = change_footer(stamp, (adjusted, bytes([0x25, legacy_unit, 0x4c, 0x8c, 0x12])))
        declare(send, pages_spec, pages_id, local, code)
    time_leaf = b"\x15\x04\x25\x02\x18\x04time"
    equal(stamp.count(time_leaf), 1)
    wrong_time = stamp.replace(time_leaf, b"\x15\x02\x25\x04" + time_leaf[4:])
    unavailable(forward, pages_spec, pages_id, "Repeated", repeated, bad_list, wrong_leaf, wrong_time)

    # Swap two equal chunks and their data offsets. Their schema order stays fixed.
    pair = pa.table({"a": ["A"], "b": ["B"]})
    both = page_file("2.0", pair)
    group = pq.ParquetFile(pa.BufferReader(both)).metadata.row_group(0)
    first, second = (group.column(i).data_page_offset for i in (0, 1))
    end = second + group.column(1).total_compressed_size
    equal(second - first, end - second)

    def offset(start):
        return bytes([0x26, start << 1, 0x49])

    def swap(data, start, middle, stop, a, b):
        meta = data[stop:]
        for encoded in (a, b):
            equal(meta.count(encoded), 1)
        left, right = meta.split(a)
        swapped = left + b + right.replace(b, a)
        result = data[:start] + data[middle:stop] + data[start:middle] + swapped
        observe(result, "parquet", pair)
        return result

    reordered = swap(both, first, second, end, offset(first), offset(second))
    overlap = reordered.replace(offset(second), offset(second - 1))
    outside = reordered.replace(offset(second), offset(second + 1))
    unavailable(forward, pages_spec, pages_id, "ChunkOrder", reordered, overlap, outside)
    # Each 48-byte chunk starts at its dictionary. The data page is 19 bytes
    # later. Swap both Compact Thrift offsets and check the actual file.
    encoded = page_file("2.0", pair, dictionary=True)
    group = pq.ParquetFile(pa.BufferReader(encoded)).metadata.row_group(0)
    for i, start in enumerate((4, 52)):
        col = group.column(i)
        equal((col.dictionary_page_offset, col.data_page_offset, col.total_compressed_size),
              (start, start + 19, 48))
    dictionaries = swap(encoded, 4, 52, 100, b"\x26\x2e\x26\x08\x29", b"\x26\x8e\x01\x26\x68\x29")
    unavailable(forward, pages_spec, pages_id, "Dictionary", dictionaries)
    footer = len(pages) - 8 - int.from_bytes(pages[-8:-4], "little")
    header = pages[footer:]
    for carrier, data, record in [
        ("timed", batch, "urn:example:timed"),
        ("long", pages, "urn:example:long"),
    ]:
        pin = artifact(carrier, "pin")
        narrow = {"op": "format", "action": "describe", "root": pin,
                  "store": {pin: artifact(carrier, "cbor")}, "source": {"primary": data.hex()}}
        refusal = send(narrow, "error")["error"]
        equal((refusal["code"], refusal["record"]), ("E_EXCLUDED", record))
    # Compact Thrift encodes both the data page offset and the row group offset as 4.
    equal(header.count(b"\x26\x08"), 2)
    shifted = header.replace(b"\x26\x08", b"\x26\x10")
    before = pages[:4] + b"PAD!" + pages[4:footer] + shifted
    after = pages[:footer] + b"PAD!" + header
    for variant, feature in [(before, "ChunkGap"), (after, "PagePadding")]:
        equal(pq.ParquetFile(pa.BufferReader(variant)).read(use_threads=False).to_pylist(),
              table.to_pylist())
        reject(forward, variant, "E_EXCLUDED", "urn:example:pages")
        declare(send, exclusions(pages_spec, remove=[feature]), pages_id, variant, "E_CAPABILITY")

    # A V2 page can be counted under the generic data page tag or its specific tag.
    generic = b"\x49\x1c\x15\x00\x15\x00\x15\x02"
    specific = b"\x49\x1c\x15\x06\x15\x00\x15\x02"
    equal(header.count(generic), 1)
    tagged = pages[:footer] + header.replace(generic, specific)
    arrays, _ = exchange(forward, tagged)
    observe(arrays, "arrow", table)
    older = page_file("1.0")
    page_faults(send, pages_spec, pages_id, pages, older, signed)
    equal(older.count(generic), 1)
    reject(forward, older.replace(generic, specific), "E_TYPE")
    # A data tag must agree with its header. A future tag needs an operation.
    equal(pages[4:6], b"\x15\x06")
    mismatches = [pages[:5] + bytes([tag << 1]) + pages[6:] for tag in (0, 1, 2)]
    mismatches.append(pages[:5] + b"\x08" + pages[6:])
    equal(pages[10], 0x5c)
    future = pages[:5] + b"\x08" + pages[6:10] + b"\x6c" + pages[11:]
    unavailable(forward, pages_spec, pages_id, "PageKind", future, *mismatches)
    # A contradictory count is corrupt even with a well-formed page body.
    reject(forward, pages[:footer] + header.replace(generic, specific[:-1] + b"\x04"), "E_TYPE")
    for kind, encoding, feature in [(2, 0, "Dictionary"), (4, 0, "PageKind"), (0, 7, "ValueEncoding")]:
        other = generic[:3] + bytes([kind << 1, 0x15, encoding << 1]) + generic[6:]
        variant = pages[:footer] + header.replace(generic, other)
        reject(forward, variant, "E_TYPE")
        declare(send, exclusions(pages_spec, remove=[feature]), pages_id, variant, "E_TYPE")
        # A second entry with count zero adds no claim about the observed pages.
        entries = b"\x49\x2c" + generic[2:] + b"\x00" + other[2:-1] + b"\x00"
        arrays, _ = exchange(forward, change_footer(pages, (generic, entries)))
        observe(arrays, "arrow", table)

    # Physical choices on a supplied definition are independent of the file schema.
    for variant, feature in [(pa.table({"n": [1]}), "FieldType"),
                             (pa.table({"items": [[1]]}), "ListChild")]:
        raw = stream(variant)
        reject(reverse, raw, "E_CAPABILITY")
        declare(send, exclusions(arrays_spec, include=[feature]), arrays_id, raw, "E_EXCLUDED")
        with pa.BufferOutputStream() as output:
            pq.write_table(variant, output, compression="NONE", use_dictionary=False,
                           store_schema=False)
            raw = output.getvalue().to_pybytes()
            reject(forward, raw, "E_CAPABILITY")
            declare(send, exclusions(pages_spec, include=[feature]), pages_id, raw, "E_EXCLUDED")
    later = (ROOT / "crates/isotrip-columnar/tests/files/required.parquet").read_bytes()
    # Replace the string annotation with a field outside the CompactFooter edition.
    equal(later[186:189], b"\x1c\x00\x00")
    unknown = later[:186] + b"\x9c" + later[187:]
    reject(forward, unknown, "E_CAPABILITY")
    # Publish an explicit exclusion of the same unknown annotation. A still
    # unavailable interpretation now has a policy refusal with its own pin.
    declare(send, exclusions(pages_spec, include=["Annotation"]), pages_id, unknown, "E_EXCLUDED")


def embedded_schema(send, exchange, plan, table, rows, artifact):
    """Check a schema inside the page file independently of an array target."""
    with pa.BufferOutputStream() as buff:
        pq.write_table(table, buff, compression="NONE", use_dictionary=False,
                       data_page_version="2.0", store_schema=True)
        original = buff.getvalue().to_pybytes()
    flat, restored = exchange(plan, original)
    equal(flat, b"AB\n\n~~\n")
    equal(restored, rows)
    unavailable = send(dict(plan, without=["FlatSchema"]), "error")
    equal(unavailable["error"]["code"], "E_CAPABILITY")
    wide = bytes.fromhex(artifact("wide", "cbor"))
    key = typed_cbor("embedded")
    read = key + typed_cbor("Read")
    equal(wide.count(read), 1)
    narrow = wide.replace(read, key + typed_cbor("Refuse"))
    declare(send, narrow, "urn:example:pages", original, "E_EXCLUDED")

    # Replace only the embedded schema with one of the same extent and a different name.
    metadata = pq.ParquetFile(pa.BufferReader(original)).metadata.metadata
    actual = metadata[b"ARROW:schema"]
    altered = base64.b64encode(table.rename_columns(["sector", "comment"]).schema.serialize())
    equal(len(actual), len(altered))
    equal(original.count(actual), 1)
    changed = original.replace(actual, altered)
    refusal = send(dict(plan, action="convert", source={"primary": changed.hex()}), "error")
    equal(refusal["error"]["code"], "E_TYPE")


def definitions(send, files, fixture):
    """Read supplied artifacts after the build and observe each output independently."""
    def artifact(name, suffix):
        return (files / f"{name}.{suffix}").read_bytes().hex()

    def request(mapping, src, dst):
        return {"op": "format", "action": "plan", "root": artifact(mapping, "pin"),
                "store": {artifact(n, "pin"): artifact(n, "cbor") for n in (mapping, src, dst)}}

    def exchange(plan, data):
        send(plan, "planned")
        source = {"primary": data.hex()}
        result = send(dict(plan, action="convert", source=source), "committed")
        equal(result["commitment"], digest(bytes.fromhex(result["report"])))
        replay = {k: result[k] for k in ("product", "report", "witness", "commitment")}
        send(dict(plan, action="verify", source=source, **replay), "verified")
        restored = send(dict(plan, action="recover", **replay), "recovered")
        if not restored["rows"] or not restored["schema"]:
            raise ValueError("recovery returned no structural evidence")
        return bytes.fromhex(result["product"]["primary"]), restored["rows"]

    expected = pq.read_table(pa.BufferReader(fixture), use_threads=False)
    forward = request("forward", "wide", "stream")
    limited = send(dict(forward, without=["Arrays"]), "error")
    equal(limited["error"]["code"], "E_CAPABILITY")
    data, rows = exchange(forward, fixture)
    observe(data, "arrow", expected)
    with pa.ipc.open_stream(pa.BufferReader(data)) as batches:
        equal([batch.num_rows for batch in batches], [1, 1, 1])
    restricted = request("restricted", "narrow", "stream")
    refusal = send(dict(restricted, action="convert", source={"primary": fixture.hex()}), "error")
    equal(refusal["error"]["code"], "E_EXCLUDED")
    equal(refusal["error"]["record"], "urn:example:pages")
    reverse, returned = exchange(request("reverse", "stream", "wide"), data)
    observe(reverse, "parquet", expected)
    equal(pq.ParquetFile(pa.BufferReader(reverse)).num_row_groups, 2)
    equal(returned, rows)

    def read(product):
        return list(csv.reader(io.StringIO(product.decode(), newline=""),
                               delimiter="|", quotechar="~", strict=True))

    project = request("project", "wide", "regions")
    embedded_schema(send, exchange, project, expected, rows, artifact)
    flat, returned = exchange(project, fixture)
    equal(flat, b"AB\n\n~~\n")
    equal(read(flat), [["AB"], [], [""]])
    equal(returned, rows)
    observations = b"'North|~\nJetty';K;-0.05\r\n;C;0.00\r\n'';m;1.23\r\n"
    stations, original = exchange(request("stations", "observations", "regions"), observations)
    equal(read(stations), [["North|~\nJetty", "-0.05"], ["", "0.00"], ["", "1.23"]])
    units, returned = exchange(request("units", "observations", "regions"), observations)
    equal(read(units), [["K", "-0.05"], ["C", "0.00"], ["m", "1.23"]])
    equal(original, returned)
    for name, code in [("strict", "E_CONSTRAINT"), ("conflict", "E_CONFLICT")]:
        equal(send(request(name, "observations", "regions"), "error")["error"]["code"], code)
    timeseries(send, exchange, request, artifact)
    physical_operands(send, exchange, request, artifact, fixture, expected, rows)
    layout_cases(send, exchange, request, artifact)
    print("Supplied page, batch and delimited definitions agree with PyArrow and csv")


def typed_cbor(value):
    """Encode the definite integer, text, array and record subset used below."""
    def head(major, n):
        if n < 24:
            return bytes([32 * major + n])
        for width, extra in [(1, 24), (2, 25), (4, 26)]:
            if n < 1 << (width * 8):
                return bytes([32 * major + extra]) + n.to_bytes(width, "big")
        raise ValueError("test declaration exceeds the supported integer range")

    if isinstance(value, bool):
        return bytes([244 + value])
    if isinstance(value, int):
        return head(0, value) if value >= 0 else head(1, -value - 1)
    if isinstance(value, str):
        text = value.encode()
        return head(3, len(text)) + text
    if isinstance(value, dict):
        entries = sorted((typed_cbor(k), typed_cbor(v)) for k, v in value.items())
        return head(5, len(entries)) + b"".join(k + v for k, v in entries)
    if isinstance(value, list):
        return head(4, len(value)) + b"".join(map(typed_cbor, value))
    raise TypeError(type(value))


def supplied_protocol(send, files, rows):
    """Use one payload for delivery and for a restricted reader of past deliveries."""
    def select(name):
        pin = (files / f"{name}.pin").read_bytes().hex()
        return {"protocol": pin, "store": {pin: (files / f"{name}.cbor").read_bytes().hex()}}

    wide, narrow = select("protocol"), select("protocol-narrow")
    info = send({"op": "discover", "authority": wide}, None)["profile"]
    data = (files / "protocol.cbor").read_bytes()
    equal(info["protocolDefinition"], ["urn:example:exchange-protocol", "1", digest(data)])
    equal(info["actions"], ["plan", "deliver", "verify", "recover"])
    limited = send({"op": "discover", "authority": narrow}, None)["profile"]
    equal(limited["actions"], ["plan", "verify", "recover"])
    contract = json.loads((LEDGERS / "climate.request.json").read_bytes())
    contract["input"] = digest(rows)
    request = command(contract, rows, [PARQUET[-1]])
    installed = send(request, "committed")
    del request["action"]
    request.update(op="carry", perform="deliver", inputBytes=request.pop("source"),
                   authority=wide)
    # The selected protocol names the operation that reaches the exchange.
    equal(info["op"], "carry")
    equal(send(dict(request, op="profile"), "error")["error"]["code"], "E_ROUTE")
    for operation in ("ClosedRecord", "WriteRecord"):
        disabled = dict(wide, without=[operation])
        discovery = send({"op": "discover", "authority": disabled}, None)
        equal(discovery["profile"]["actions"], [])
        equal(discovery["profile"]["directions"], {})
        equal(send(dict(request, authority=disabled), "error")["error"]["code"], "E_CAPABILITY")
    result = send(request, "committed")
    equal(result.pop("product"), installed["primary"])
    equal(result, {k: v for k, v in installed.items() if k != "primary"})
    # The protocol chooses the projection writer. Assign the realization
    # registration to both roles and change that registration's layout.
    def projection_writer(name):
        changed = data.replace(typed_cbor("exchange-projection"), typed_cbor(name))
        pin = typed_cbor({"id": "urn:example:exchange-protocol", "revision": "3",
                          "digest": list(hashlib.sha256(changed).digest())}).hex()
        writer = (files / "exchange-realization.pin").read_bytes().hex()
        layout = (files / "exchange-realization.cbor").read_bytes().hex()
        return dict(request, authority={"protocol": pin, "storage": {"exchange-realization": writer},
                                        "store": {pin: changed.hex(), writer: layout}})

    alternate = send(projection_writer("exchange-realization"), "committed")
    assert alternate["projection"] != result["projection"]
    equal(json.loads(bytes.fromhex(alternate["projection"])), json.loads(bytes.fromhex(result["projection"])))
    for name in ("missing-registration", "record-lines", "csv"):
        equal(send(projection_writer(name), "error")["error"]["code"], "E_BIND")
    request["authority"] = narrow
    equal(send(request, "error")["error"]["code"], "E_SCHEMA")
    equal(send(dict(request, perform="plan"), "planned")["projection"], result["projection"])
    request.update(product=installed["primary"], perform="verify")
    for key in ("projection", "realization", "commitment", "witness"):
        request[key] = result[key]
    send(request, "verified")
    del request["inputBytes"]
    recovered = send(dict(request, perform="recover"), "recovered")
    equal(json.loads(bytes.fromhex(recovered["inputBytes"])), json.loads(rows))
    # A fresh pin cannot assign a payload role to a grant or another member.
    # It cannot take the name of an operation that the host runs itself either.
    for role, name in (("inputBytes", "methods"), ("inputBytes", "product"),
                       ("carry", "rewrite"), ("carry", "discover")):
        bad = data.replace(typed_cbor(role), typed_cbor(name))
        key = typed_cbor({"id": "urn:example:exchange-protocol", "revision": "3",
                          "digest": list(hashlib.sha256(bad).digest())}).hex()
        authority = {"protocol": key, "store": {key: bad.hex()}}
        equal(send({"op": "discover", "authority": authority}, "error")["error"]["code"],
              "E_SCHEMA")


def supplied_contract(send, files, rows):
    """Interpret identical request bytes under independently selected contracts."""
    def select(name):
        pin = (files / f"{name}.pin").read_bytes().hex()
        data = (files / f"{name}.cbor").read_bytes()
        return {"contract": pin, "store": {pin: data.hex()}}

    def issue(data):
        key = typed_cbor({"id": "urn:example:preservation-request", "revision": "3",
                          "digest": list(hashlib.sha256(data).digest())}).hex()
        return {"contract": key, "store": {key: data.hex()}}

    wide, narrow = select("request"), select("request-narrow")
    operations = send({"op": "format", "action": "discover"}, None)["operations"]
    equal([op["refusal"] for op in operations if op["operation"] == "ClosedRecord"], ["E_SCHEMA"])
    available = send({"op": "discover", "authority": wide}, None)
    withdrawn = dict(wide, without=["ClosedRecord"])
    limited = send({"op": "discover", "authority": withdrawn}, None)
    equal(limited["columnar"], available["columnar"])
    equal(limited["profile"]["directions"], {})
    info = available["profile"]
    pin = info["contractDefinition"]
    equal(pin, ["urn:example:preservation-request", "1",
                digest((files / "request.cbor").read_bytes())])
    contract = json.loads((LEDGERS / "climate.request.json").read_bytes())
    contract["sourceDigest"] = digest(rows)
    del contract["input"], contract["allowLoss"]
    contract["methods"] = ["joinByRow"]
    request = command(contract, rows, [PARQUET[-1]])
    request.update(authority=wide, methods=["residual"])
    result, _primary, returned = check_exchange(send, request)
    equal(json.loads(returned), json.loads(rows))
    for field in ("projection", "realization"):
        equal(json.loads(bytes.fromhex(result[field]))["contractDefinition"], pin)
    # A declared waiver is admitted and changes no recovery. The installed
    # contract declares none.
    for loss, status in (("Layout", "committed"), ("Values", "error")):
        waived = command(dict(contract, allowLoss=[loss]), rows, [PARQUET[-1]])
        waived.update(authority=wide, methods=["residual"])
        reply = send(waived, status)
        if status == "error":
            equal(reply["error"]["code"], "E_SCHEMA")
        else:
            equal(reply["primary"], result["primary"])
    plain = json.loads((LEDGERS / "climate.request.json").read_bytes())
    plain.update(input=digest(rows), allowLoss=["Layout"])
    equal(send(command(plain, rows, [PARQUET[-1]]), "error")["error"]["code"], "E_SCHEMA")
    # A name inside the request grants no permission in the local envelope.
    equal(send(dict(request, methods=["archival"]), "refused")["error"], "E_LOSS")
    equal(send(dict(request, methods=["joinByRow"]), "error")["error"]["code"], "E_SCHEMA")
    restricted = send({"op": "discover", "authority": narrow}, None)["profile"]
    equal(restricted["directions"][contract["mapping"]], ["archival"])
    excluded = send(dict(request, authority=narrow), "error")["error"]
    equal((excluded["code"], excluded["record"]), ("E_EXCLUDED", pin[0]))
    for authority, code in (({}, "E_SCHEMA"), ({"without": ["ClosedRecord"]}, "E_CAPABILITY"),
                            (withdrawn, "E_CAPABILITY"),
                            (dict(wide, limits={"Pins": "0"}), "E_LIMIT")):
        equal(send(dict(request, authority=authority), "error")["error"]["code"], code)
    # Identical rules at a distinct revision cannot replay committed evidence.
    data = (files / "request.cbor").read_bytes()
    collision = data.replace(typed_cbor("sourceDigest"), typed_cbor("context"))
    equal(send(dict(request, authority=issue(collision)), "error")["error"]["code"], "E_SCHEMA")
    changed = issue(data)
    for action in ("verify", "recover"):
        replayed = dict(replay(request, result, action), authority=changed)
        equal(send(replayed, "error")["error"]["code"], "E_EVIDENCE")


def supplied_catalog(send, files, pages, rows):
    """Issue new registrations and a reversed, quoted projection after the build."""
    import secrets

    name = "tables-" + secrets.token_hex(5)
    store = {}

    def issue(identity, data):
        key = {"id": identity, "revision": "1", "digest": list(hashlib.sha256(data).digest())}
        store[typed_cbor(key).hex()] = data.hex()
        return key

    # Frame the stream with new literal operands. The inner stream is readable
    # by an independent consumer once it has checked and removed both markers.
    raw = (files / "stream.cbor").read_bytes()
    marker = secrets.token_bytes(8)
    trailer = marker[::-1]
    body = ["FlatSchema", "Batches", "Arrays"]
    equal(raw.count(typed_cbor(body)), 2)
    raw = raw.replace(typed_cbor(body), typed_cbor(["Prefix", "Suffix"] + body))
    old = typed_cbor("literals") + typed_cbor([])
    equal(raw.count(old), 1)
    raw = raw.replace(old, typed_cbor("literals") + typed_cbor([list(marker), list(trailer)]))
    identity = "urn:example:" + name + "-batches"
    raw = raw.replace(typed_cbor("urn:example:batches"), typed_cbor(identity))
    stream = issue(identity, raw)
    layout = (files / "regions.cbor").read_bytes()
    # Use a time separator as a delimiter so all timestamps require quotes.
    old = typed_cbor("delimiter") + typed_cbor(ord("|"))
    new = typed_cbor("delimiter") + typed_cbor(ord(":"))
    equal(layout.count(old), 1)
    layout = layout.replace(old, new)
    old = typed_cbor("utc_seconds") + typed_cbor(False)
    equal(layout.count(old), 1)
    layout = layout.replace(old, typed_cbor("utc_seconds") + typed_cbor(True))
    target = issue("urn:example:regions", layout)

    def field(label, kind):
        return {"column": {"name": label, "kind": kind, "nullable": False},
                "predicate": "https://example.org/climate/" + label}

    decimal = {"Scaled": {"scale": 3, "low": -99999999, "high": 99999999}}
    projection = {"target": target, "fields": [field("temperature", decimal), field("start", "Utc")],
                  "property": "https://example.org/climate/temperatureUnit",
                  "unit": "http://qudt.org/vocab/unit/K", "residual": name + "-context",
                  "archive": name + "-rows"}
    route = {"name": name + "-flat", "roots": ["parquet"], "methods": ["residual"],
             "projection": [projection]}
    carrier = {"name": name, "alternate": [], "token": name + "-1", "time": "Milliseconds",
               "media": "application/" + name, "pin": stream}
    data = typed_cbor({"language": 1, "carriers": [carrier], "imports": [route]})
    root = issue("urn:example:" + name, data)
    authority = {"catalog": typed_cbor(root).hex(), "store": store}
    discovered = send({"op": "discover", "authority": authority}, None)
    equal([d["direction"] for d in discovered["columnar"] if d["format"] == name],
          ["read", "write"])
    equal(discovered["profile"]["directions"][route["name"]], ["residual"])
    info = send(dict(op="format", action="discover", limits={"Rows": "2097152", "Fields": "2"},
                     **authority), None)
    equal(info["limits"]["Fields"], "0")
    equal(info["definitions"][name]["pin"], typed_cbor(stream).hex())
    equal(info["limits"]["Rows"], "2097152")
    expected = pq.read_table(pa.BufferReader(pages), use_threads=False)
    request = {"op": "transcode", "from": "parquet", "to": name,
               "source": pages.hex(), "authority": authority}
    result = send(request, "converted")
    batch = bytes.fromhex(result["primary"])
    equal((batch[:8], batch[-8:]), (marker, trailer))
    observe(batch[8:-8], "arrow", expected)
    equal(result["ledger"]["steps"][-1]["to"], name)
    back = {**request, "from": name, "to": "parquet", "source": batch.hex()}
    restored = send(back, "converted")
    observe(bytes.fromhex(restored["primary"]), "parquet", expected)
    # A supplied catalog and an installed one permit the same kind of override.
    narrow = operand(raw, "nullable", True, False)
    framed = operand(raw, "literals", [list(marker), list(trailer)],
                     [list(marker + b"!"), list(trailer)])
    for changed, code in ((narrow, "E_EXCLUDED"), (framed, "E_BIND")):
        pin = typed_cbor(issue(identity, changed)).hex()
        local = dict(authority, storage={name: pin})
        error = send(dict(back, authority=local), "error")["error"]
        equal(error["code"], code)
        if code == "E_EXCLUDED":
            equal(error["record"], identity)
        del store[pin]
    time = pa.table({"instant": pa.array([-1], type=pa.timestamp("ms", tz="UTC"))})
    with pa.BufferOutputStream() as output:
        with pa.ipc.new_stream(output, time.schema) as writer:
            writer.write_table(time)
        instant = output.getvalue().to_pybytes()
    for token, source, expected_time in [
        (name, marker + instant + trailer, "-1"),
        ("arrow", instant, "1969-12-31T23:59:59.999Z"),
    ]:
        reply = send({**request, "from": token, "to": "json", "source": source.hex()}, "converted")
        equal(json.loads(bytes.fromhex(reply["primary"])), [{"instant": expected_time}])
    equal(send(dict(request, authority=dict(authority, without=["Arrays"])),
               "error")["error"]["code"], "E_CAPABILITY")
    equal(send(dict(request, to=name + "-unknown"), "error")["error"]["code"], "E_ROUTE")
    contract = json.loads((LEDGERS / "climate.request.json").read_bytes())
    contract.update(mapping=route["name"], input=digest(rows), recover=projection["archive"])
    contract["context"].append([root["id"], "1", digest(data)])
    cmd = command(contract, rows, [PARQUET[-1]])
    cmd["authority"] = authority
    result, primary, returned = check_exchange(send, cmd)
    equal(json.loads(returned), json.loads(rows))
    equal(json.loads(bytes.fromhex(result["witness"]))[0], projection["residual"])
    expected = list(csv.reader(io.StringIO((LEDGERS / "climate.csv").read_text())))
    equal(list(csv.reader(io.StringIO(primary.decode()), delimiter=":", quotechar="~",
                          strict=True)), [row[::-1] for row in expected])
    equal(primary.count(b"~"), 2 * len(expected))
    recovery = replay(cmd, result, "recover")
    contract["context"].pop()
    equal(send(dict(recovery, contract=payload(contract).hex()), "error")["error"]["code"],
          "E_BIND")
    changed = dict(store)
    changed[typed_cbor(target).hex()] = (files / "regions.cbor").read_bytes().hex()
    equal(send(dict(recovery, authority=dict(authority, store=changed)), "error")["error"]["code"],
          "E_BIND")
    print("Runtime catalog, discovery, ordinary conversion and quoted climate inverse verified")


def document_layouts(send, files, rows):
    """Change the declared white space of each exchange document and keep its values."""
    contract = json.loads((LEDGERS / "climate.request.json").read_bytes())
    contract["input"] = digest(rows)
    cmd = command(contract, rows, [PARQUET[-1]])
    plain, primary, returned = check_exchange(send, cmd)
    names = [f"exchange-{name}" for name in ("projection", "realization", "rows", "residual")]
    pins = {name: (files / f"{name}.pin").read_bytes().hex() for name in names}
    store = {pin: (files / f"{name}.cbor").read_bytes().hex() for name, pin in pins.items()}
    supplied = dict(cmd, authority={"storage": pins, "store": store})
    spaced, carried, recovered = check_exchange(send, supplied)
    equal(carried, primary)
    bound = {"projection", "witness"}
    for key, before, after in [
        (key, bytes.fromhex(plain[key]), bytes.fromhex(spaced[key]))
        for key in ("projection", "realization", "witness")
    ] + [("source", returned, recovered)]:
        if before.count(b"\n") or not after.count(b"\n"):
            raise ValueError(f"the declared layout must reach the {key}")
        before, after = json.loads(before), json.loads(after)
        if key == "realization":
            # These two members commit to the bytes of the other documents.
            before, after = ({k: v for k, v in ledger.items() if k not in bound}
                             for ledger in (before, after))
        equal(after, before)
    # The ledgers hold under either layout. The witness is bound by its bytes.
    send(replay(cmd, spaced, "verify"), "verified")
    denied = dict(cmd, authority={"without": ["NamedMembers"]})
    equal(send(denied, "error")["error"]["code"], "E_CAPABILITY")
    found = send({"op": "discover", "authority": denied["authority"]}, None)
    equal(found["profile"]["directions"], {})
    print("Declared layouts of the exchange documents verified")


def qualify(executable, directory, files, registered):
    def send(request, status):
        src, dst = directory / "command.json", directory / "reply.json"
        src.write_bytes(payload(request))
        subprocess.run([executable, src, dst], check=True, cwd=ROOT, timeout=120)
        answer = json.loads(dst.read_bytes())
        dst.unlink()
        if answer.get("status") != status:
            raise ValueError(f"expected {status}, received {answer.get('error', answer.get('status'))}")
        return answer

    if registered:
        pages, logical = registered
        definitions(send, files, pages.read_bytes())
        rows = logical.read_bytes()
    else:
        definitions(send, files, (ROOT / "crates/isotrip/tests/list-v2.parquet").read_bytes())
        expected = climate()
        rows = carriers(send, directory, expected, files)
        file_limits(send, executable, directory, expected)
    flatten(send, rows)
    supplied_contract(send, files, rows)
    supplied_protocol(send, files, rows)
    document_layouts(send, files, rows)
    fixture = registered[0] if registered else ROOT / "crates/isotrip/tests/list-v2.parquet"
    supplied_catalog(send, files, fixture.read_bytes(), rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path, help="command and reply file host")
    parser.add_argument("--definitions", type=Path, default=ROOT / "examples/definitions")
    parser.add_argument("--registered", type=Path, nargs=2, metavar=("PAGES", "ROWS"),
                        help="run the table and projection cases on these register fixtures")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as path:
        qualify(args.executable.resolve(strict=True), Path(path), args.definitions, args.registered)
