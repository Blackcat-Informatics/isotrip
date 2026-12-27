# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Check that the reader never calls a file of PyArrow corrupt.

PyArrow writes one table for each combination of a column type, a slice and
a set of writer options, as a Parquet file and as an Arrow IPC stream. A file
counts when PyArrow also reads it back and validates every value. The command
then describes the file under each supplied page or array definition, and
under each one in the shipped catalog, by the identity and revision that the
definition itself states. Valid input is `described`, or the reader answers
`E_EXCLUDED` or `E_CAPABILITY`. Any other reply is a failure of the reader.

The definitions must leave their columns open, since a declared column makes
a table of another type a legitimate `E_TYPE`. Each definition must describe
at least one file, so that a definition that refuses everything is not
taken for coverage.

Arguments: the command that takes a request file and a reply file, and
optionally the directory of the definitions and the catalog. Run it from the
repository root.

    uv run --no-project --with-requirements conformance/requirements.txt \\
        python -B conformance/columnar_corpus.py target/release/examples/operation

Exit status 0 means that no file failed. Status 1 means that the reader failed
on at least one file. Status 2 means that a request failed before the reader
judged the file, that a definition described nothing, or that the driver
itself failed. Status 2 takes precedence, and failing files are still listed.
"""

import argparse
import hashlib
import json
import logging
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from datetime import date
from decimal import Decimal
from pathlib import Path

try:
    import pyarrow as pa
    import pyarrow.parquet as pq
    from profile_exchange import ROOT, payload, typed_cbor
except (ImportError, SystemExit) as error:
    print(f"install conformance/requirements.txt: {error}", file=sys.stderr)
    raise SystemExit(2) from error

ADMITTED = {"described", "E_EXCLUDED", "E_CAPABILITY"}
# Replies that a reader gives about the content of a file. A code outside
# both sets concerns the request, such as its binding.
FAULTS = {"E_TYPE", "E_LIMIT", "E_CANCEL", "crash", "timeout"}
REFUSED = (pa.ArrowException, ValueError, TypeError, NotImplementedError, OSError)

# These options name the plain form that the definitions read. Each entry of
# PAGE_OPTIONS changes it. None selects the defaults of the library.
PLAIN = {
    "compression": "NONE",
    "use_dictionary": False,
    "data_page_version": "2.0",
    "store_schema": False,
    "write_statistics": False,
}
PAGE_OPTIONS = [
    {},
    None,
    {"compression": "SNAPPY"},
    {"compression": "ZSTD", "data_page_version": "1.0"},
    {"use_dictionary": True},
    {"data_page_version": "1.0"},
    {"store_schema": True},
    {"write_statistics": True},
    {"write_page_index": True, "write_statistics": True},
    {"write_page_checksum": True},
    {"version": "1.0"},
    {"version": "2.4"},
    {"use_deprecated_int96_timestamps": True},
    {"use_compliant_nested_type": False},
    {"store_decimal_as_integer": True},
    {"store_decimal_as_integer": True, "store_schema": True},
    {"row_group_size": 1},
    {"data_page_size": 1, "write_batch_size": 1},
    {"coerce_timestamps": "ms", "allow_truncated_timestamps": True},
    {"use_byte_stream_split": True},
    {"flavor": "spark"},
    {"column_encoding": "PLAIN"},
    {"column_encoding": "BYTE_STREAM_SPLIT"},
    {"column_encoding": "DELTA_BINARY_PACKED"},
    {"column_encoding": "DELTA_LENGTH_BYTE_ARRAY"},
    {"column_encoding": "DELTA_BYTE_ARRAY"},
    {"column_encoding": "RLE"},
    {"column_encoding": "BYTE_STREAM_SPLIT", "store_decimal_as_integer": True},
    {"column_encoding": "DELTA_BINARY_PACKED", "store_decimal_as_integer": True},
]
# IpcWriteOptions offers no alignment, so every stream has that of the library.
STREAM_OPTIONS = [
    {},
    {"compression": "zstd"},
    {"compression": "lz4"},
    {"use_legacy_format": True},
    {"metadata_version": pa.ipc.MetadataVersion.V4},
    {"emit_dictionary_deltas": True},
]


def scalar_columns():
    """Three rows of each type without a child."""
    text = pa.array(["a", None, "ccc"])
    result = {"text": text, "text_full": pa.array(["a", "b", "c"])}
    for precision, scale in [(8, 2), (9, 0), (8, 8), (18, 4), (38, 10), (1, 0)]:
        kind = pa.decimal128(precision, scale)
        result[f"decimal128_{precision}_{scale}"] = pa.array(
            [Decimal(1).scaleb(-scale), None, None], kind)
    for kind in [pa.decimal32(8, 2), pa.decimal64(8, 2), pa.decimal256(8, 2),
                 pa.decimal256(50, 2)]:
        result[str(kind)] = pa.array([Decimal("1.00"), None, None], kind)
    for unit in ["s", "ms", "us", "ns"]:
        for zone in [None, "UTC", "Etc/UTC", "Europe/Paris"]:
            result[f"timestamp_{unit}_{zone}"] = pa.array(
                [0, 1000000, None], pa.timestamp(unit, tz=zone))
    numbers = [
        pa.int8(), pa.int16(), pa.int32(), pa.int64(),
        pa.uint8(), pa.uint16(), pa.uint32(), pa.uint64(),
        pa.time32("s"), pa.time32("ms"), pa.time64("us"), pa.time64("ns"),
        pa.duration("ms"),
    ]
    for kind in numbers:
        result[str(kind)] = pa.array([1, None, 2], kind)
    for kind in [pa.float16(), pa.float32(), pa.float64()]:
        result[str(kind)] = pa.array([1.0, None, 2.0], kind)
    for kind in [pa.date32(), pa.date64()]:
        result[str(kind)] = pa.array([date(2020, 1, 1), None, None], kind)
    result["bool"] = pa.array([True, None, False])
    result["null"] = pa.nulls(3)
    for kind in [pa.large_string(), pa.string_view()]:
        result[str(kind)] = pa.array(["a", None, "b" * 20], kind)
    for kind in [pa.binary(), pa.large_binary(), pa.binary_view()]:
        result[str(kind)] = pa.array([b"a", None, b"b" * 20], kind)
    result["fixed_2"] = pa.array([b"ab", None, b"cd"], pa.binary(2))
    result["fixed_0"] = pa.array([b"", None, b""], pa.binary(0))
    result["interval"] = pa.array([(1, 2, 3), None, None], pa.month_day_nano_interval())
    result["uuid"] = pa.array([b"0" * 16, None, b"1" * 16], pa.uuid())
    result["json"] = pa.array(["1", None, "2"], pa.json_())
    result["dictionary"] = pa.array(["a", None, "a"]).dictionary_encode()
    result["run_end"] = pa.RunEndEncodedArray.from_arrays([3], pa.array(["a"]))
    return result


def nested_columns():
    """Three rows of each type with a child, among them a null and an empty one."""
    text = pa.string()
    pair = pa.struct([("x", text), ("y", pa.int32())])
    cases = {
        "list": (pa.list_(text), [["a", None], None, []]),
        "list_full": (pa.list_(pa.field("element", text, nullable=False)), [["a"], None, []]),
        "list_int32": (pa.list_(pa.int32()), [[1], None, []]),
        "list_list": (pa.list_(pa.list_(text)), [[["a"]], None, []]),
        "list_decimal": (pa.list_(pa.decimal128(8, 2)), [[Decimal("1.00")], None, []]),
        "list_struct": (pa.list_(pair), [[{"x": "a", "y": 1}], None, []]),
        "list_map": (pa.list_(pa.map_(text, text)), [[[("a", "b")]], None, []]),
        "large_list": (pa.large_list(text), [["a"], None, []]),
        "fixed_list": (pa.list_(text, 2), [["a", "b"], None, ["c", "d"]]),
        "list_view": (pa.list_view(text), [["a"], None, []]),
        "struct": (pa.struct([("x", text)]), [{"x": "a"}, None, {"x": None}]),
        "map": (pa.map_(text, pa.int32()), [[("a", 1)], None, []]),
    }
    return {name: pa.array(values, kind) for name, (kind, values) in cases.items()}


def tables():
    """Name each input by its type and slice."""
    columns = scalar_columns() | nested_columns()
    for name, values in columns.items():
        slices = {"full": values, "empty": values.slice(0, 0), "middle": values.slice(1, 1)}
        for part, array in slices.items():
            yield f"{name} ({values.type})", part, pa.record_batch([array], names=["c"])
    text = columns["text"]
    names = ["text", "list", "timestamp_ms_UTC", "decimal128_8_2", "int32"]
    mixed = pa.record_batch([columns[name] for name in names], names=names)
    yield "several columns", "full", mixed
    yield "several columns", "empty", mixed.slice(0, 0)
    yield "no column", "full", mixed.select([])
    yield "no column", "empty", pa.record_batch([], names=[])
    yield "repeated column name", "full", pa.record_batch([text, text], names=["c", "c"])
    yield "empty column name", "full", pa.record_batch([text], names=[""])


def write_pages(batch, options):
    settings = {} if options is None else PLAIN | options
    with pa.BufferOutputStream() as output:
        pq.write_table(pa.Table.from_batches([batch]), output, **settings)
        return output.getvalue().to_pybytes()


def write_stream(batch, options):
    settings = pa.ipc.IpcWriteOptions(**options)
    with pa.BufferOutputStream() as output:
        with pa.ipc.new_stream(output, batch.schema, options=settings) as writer:
            writer.write_batch(batch)
        return output.getvalue().to_pybytes()


def read_pages(data):
    return pq.ParquetFile(pa.BufferReader(data)).read(use_threads=False)


def read_stream(data):
    with pa.ipc.open_stream(pa.BufferReader(data)) as reader:
        return reader.read_all()


CARRIERS = {
    "pages": (write_pages, read_pages, PAGE_OPTIONS),
    "stream": (write_stream, read_stream, STREAM_OPTIONS),
}


def decode_cbor(data, at=0):
    """Decode the definite subset of the definitions. A map becomes its pairs."""
    major, extra = data[at] >> 5, data[at] & 31
    at += 1
    if major == 7:
        return {20: False, 21: True, 22: None}[extra], at
    if extra > 27:
        raise ValueError("indefinite length in a definition")
    if extra > 23:
        width = 1 << (extra - 24)
        extra = int.from_bytes(data[at:at + width], "big")
        at += width
    if major == 0:
        return extra, at
    if major == 1:
        return -1 - extra, at
    if major in (2, 3):
        content = data[at:at + extra]
        return content if major == 2 else content.decode(), at + extra
    if major not in (4, 5):
        raise ValueError("tag in a definition")
    items = []
    for _ in range(extra * (major - 3)):
        item, at = decode_cbor(data, at)
        items.append(item)
    if major == 5:
        return list(zip(items[::2], items[1::2], strict=True)), at
    return items, at


def record(data):
    value, end = decode_cbor(data)
    if end != len(data):
        raise ValueError("trailing data after a definition")
    return dict(value)


def carrier(definition):
    """The carrier that a definition reads, or None for another one."""
    storage = dict(definition.get("storage", []))
    if storage.get("pages"):
        return "pages"
    if "Arrays" in storage.get("read", []):
        return "stream"
    return None


def definitions(directory, catalog):
    """Collect each definition of a carrier under the identity that it states."""
    raws = [path.read_bytes() for path in sorted(directory.glob("*.cbor"))]
    if not raws:
        raise ValueError(f"no definition in {directory}")
    raws += [bytes(raw) for _, raw in record(catalog.read_bytes())["store"]]
    result = {name: [] for name in CARRIERS}
    labels = set()
    for raw in raws:
        definition = record(raw)
        kind = carrier(definition)
        if kind is None:
            continue
        identity, revision = definition["id"], definition["revision"]
        label = f"{identity} revision {revision}"
        if definition["columns"]:
            raise ValueError(f"{label} declares its columns")
        if label in labels:
            raise ValueError(f"{label} occurs twice")
        labels.add(label)
        digest = list(hashlib.sha256(raw).digest())
        pin = typed_cbor({"id": identity, "revision": revision, "digest": digest}).hex()
        request = {"op": "format", "action": "describe", "root": pin, "store": {pin: raw.hex()}}
        result[kind].append((label, request))
    for kind, entries in result.items():
        if not entries:
            raise ValueError(f"no definition for the carrier {kind}")
    return result


def ask(executable, directory, request, data):
    """Return the status or the error code of one reply."""
    command, reply = directory / "command.json", directory / "reply.json"
    command.write_bytes(payload(dict(request, source={"primary": data.hex()})))
    try:
        done = subprocess.run([executable, command, reply], cwd=directory, timeout=120,
                              capture_output=True, check=False)
    except subprocess.TimeoutExpired:
        reply.unlink(missing_ok=True)
        return "timeout"
    # A signal or the exit status of a Rust panic comes from the operation.
    if done.returncode < 0 or done.returncode == 101:
        reply.unlink(missing_ok=True)
        return "crash"
    if done.returncode:
        return f"exit {done.returncode}"
    answer = json.loads(reply.read_bytes())
    reply.unlink()
    return answer["error"]["code"] if "error" in answer else answer["status"]


def spelling(options):
    if options is None:
        return "library defaults"
    return ", ".join(f"{key}={value}" for key, value in options.items()) or "plain"


def reason(error):
    """The type of an error and the first line of its message."""
    lines = str(error).splitlines() or [""]
    return f"{type(error).__name__}: {lines[0][:100]}"


def written_files(refused, unread):
    """Yield each file that PyArrow writes and reads back, and note the others."""
    for column, part, batch in tables():
        for kind, (write, read, choices) in CARRIERS.items():
            for options in choices:
                try:
                    data = write(batch, options)
                except REFUSED as error:
                    refused[kind, reason(error)].append(column)
                    continue
                try:
                    read(data).validate(full=True)
                except REFUSED as error:
                    unread[kind, reason(error)].append(column)
                    continue
                yield f"{column}, {part}, {spelling(options)}, {kind}", kind, data


def report(title, notes):
    print(f"{title}: {sum(map(len, notes.values()))} combinations")
    for (kind, message), columns in sorted(notes.items()):
        print(f"  {len(columns)} {kind}: {message}")
        print(f"    {'; '.join(sorted(set(columns)))}")


def run(executable, supplied, directory):
    counts = {label: Counter() for entries in supplied.values() for label, _ in entries}
    files = Counter()
    refused, unread = defaultdict(list), defaultdict(list)
    failed = 0
    unjudged = 0
    for case, kind, data in written_files(refused, unread):
        files[kind] += 1
        for label, request in supplied[kind]:
            code = ask(executable, directory, request, data)
            counts[label][code] += 1
            if code in ADMITTED:
                continue
            if code in FAULTS:
                failed += 1
                print(f"FAIL {code}: {case}, {label}")
            else:
                unjudged += 1
                print(f"NOT JUDGED {code}: {case}, {label}")
    print("files: " + ", ".join(f"{count} {kind}" for kind, count in files.items()))
    for label, replies in counts.items():
        print(f"{label}: " + ", ".join(f"{n} {code}" for code, n in sorted(replies.items())))
    total = sum(counts.values(), Counter())
    print("all replies: " + ", ".join(f"{n} {code}" for code, n in sorted(total.items())))
    report("refused by the writer", refused)
    report("not read back by PyArrow", unread)
    idle = [label for label, replies in counts.items() if not replies["described"]]
    for label in idle:
        print(f"NO COVERAGE: {label} described no file")
    print(f"{total.total()} requests, {failed} failed, {unjudged} not judged")
    if unjudged or idle:
        return 2
    return 1 if failed else 0


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("executable", type=Path, help="command and reply file host")
    parser.add_argument("--definitions", type=Path, default=ROOT / "examples/definitions")
    parser.add_argument("--catalog", type=Path,
                        default=ROOT / "crates/isotrip-format/tables.cbor")
    args = parser.parse_args()
    try:
        supplied = definitions(args.definitions, args.catalog)
        with tempfile.TemporaryDirectory() as path:
            return run(args.executable.resolve(strict=True), supplied, Path(path))
    except Exception:
        # The default status of an exception is that of a failing file.
        logging.getLogger(__name__).exception("The corpus driver could not complete the run")
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
