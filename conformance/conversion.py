# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

# /// script
# requires-python = ">=3.11"
# dependencies = ["pyarrow==27.0.0"]
# ///

"""Grade typed document conversions with the native Arrow C++ implementation."""

import argparse
import csv
from datetime import datetime, timezone
from decimal import Decimal
import gzip
import io
import json
from pathlib import Path
import subprocess
import tempfile

import pyarrow as pa
import pyarrow.parquet as pq

from run import require_pin

require_pin(pa, "pyarrow")

ROOT = Path(__file__).resolve().parents[1]
NAMES = pa.list_(pa.field("element", pa.string()))
WHEN = pa.timestamp("ms", "UTC")
NULL, LIST, SCHEMA = "null-cell-empty", "list-cell-joined", "record-schema-omitted"
SCALE, ASSET = "decimal-spelling-normalized", "source-cover-omitted"
IDENTITY = "record-identity-omitted"

TRIG = """
<urn:r:1> <urn:test:id> "A" .
<urn:r:1> <urn:test:value> "1.5"^^<http://www.w3.org/2001/XMLSchema#decimal> .
<urn:r:1> <urn:test:when> "2026-06-01T12:00:00Z"^^<http://www.w3.org/2001/XMLSchema#dateTime> .
<urn:r:2> <urn:test:id> "B" .
<urn:r:2> <urn:test:when> "2026-06-02T00:00:00Z"^^<http://www.w3.org/2001/XMLSchema#dateTime> .
"""


def events():
    """A null list, an empty list and a list with null, empty and repeated text."""
    schema = pa.schema([
        pa.field("id", pa.string(), nullable=False),
        pa.field("value", pa.decimal128(8, 2), nullable=False),
        pa.field("when", WHEN, nullable=False),
        pa.field("names", NAMES),
    ])
    when = datetime(1969, 12, 31, 23, 59, 59, tzinfo=timezone.utc)
    return pa.Table.from_pydict({
        "id": ["A", "B", "C"],
        "value": [Decimal("-2.01")] * 3,
        "when": [when] * 3,
        "names": [None, [], [None, "", "é", "é"]],
    }, schema=schema)


def mapped():
    """The two records of the TriG source under the flat binding."""
    schema = pa.schema([
        pa.field("id", pa.string(), nullable=False),
        pa.field("value", pa.decimal128(8, 2)),
        pa.field("when", WHEN, nullable=False),
    ])
    return pa.Table.from_pydict({
        "id": ["A", "B"],
        "value": [Decimal("1.50"), None],
        "when": [
            datetime(2026, 6, 1, 12, tzinfo=timezone.utc),
            datetime(2026, 6, 2, tzinfo=timezone.utc),
        ],
    }, schema=schema)


def spell(value):
    """The readable text of one cell."""
    if value is None:
        return ""
    if isinstance(value, list):
        return ", ".join(spell(item) for item in value)
    if isinstance(value, datetime):
        return value.strftime("%Y-%m-%dT%H:%M:%SZ")
    return str(value)


def readable(table):
    """The header, the spelled rows and the one-based null and list cells."""
    rows = table.to_pylist()
    nulls, lists, cell = [], [], 0
    for row in rows:
        for value in row.values():
            cell += 1
            if value is None:
                nulls.append(cell)
            elif isinstance(value, list):
                lists.append(cell)
    spelled = [{k: spell(v) for k, v in row.items()} for row in rows]
    return table.column_names, spelled, nulls, lists


def steps(directory, name):
    return json.loads((directory / f"{name}.ledger.json").read_bytes())["steps"]


def origins(step, code):
    return sorted(
        int(loss["subject"]["identifier"])
        for loss in step["realized"]["losses"]
        if loss["code"] == code
    )


def expect(condition, message):
    if not condition:
        raise ValueError(message)


def produce(directory, table):
    # A batch and a row group per row place later rows after a physical boundary.
    with pa.ipc.new_stream(str(directory / "events.arrow"), table.schema) as out:
        out.write_table(table, max_chunksize=1)
    pq.write_table(
        table, directory / "events.parquet",
        compression="NONE", use_dictionary=False, data_page_version="2.0",
        store_decimal_as_integer=True, row_group_size=1,
    )
    (directory / "events.trig").write_text(TRIG, encoding="utf-8")


def grade_readable(directory, table):
    header, spelled, nulls, lists = readable(table)
    text = gzip.decompress((directory / "events.csv.gz").read_bytes()).decode()
    records = list(csv.reader(io.StringIO(text, newline="")))
    expect(records[0] == header, "CSV header changed")
    expect(records[1:] == [[row[k] for k in header] for row in spelled], "CSV values changed")
    expect((directory / "events.csv.gz.itp").exists(), "sidecar archive missing")
    csv_steps = steps(directory, "events.csv.gz")
    expect([s["operation"] for s in csv_steps] == ["exact", "projection", "exact"],
           "CSV operations changed")
    for code, cells in ((NULL, nulls), (LIST, lists), (SCHEMA, [1])):
        expect(origins(csv_steps[1], code) == cells, f"CSV {code} origins changed")

    restored = (directory / "restored.parquet").read_bytes()
    expect(restored == (directory / "events.parquet").read_bytes(), "original not restored")
    expect(steps(directory, "restored.parquet")[0]["operation"] == "original",
           "restored file is not the original operation")

    records = json.loads((directory / "events.json").read_bytes())
    expect(records == spelled, "JSON records or their order changed")
    json_steps = steps(directory, "events.json")
    for code, cells in ((NULL, nulls), (LIST, lists), (SCHEMA, [1])):
        expect(origins(json_steps[1], code) == cells, f"JSON {code} origins changed")


def grade_typed(directory, table):
    with pa.ipc.open_stream(str(directory / "transfer.arrow")) as stream:
        expect(stream.read_all().equals(table), "Parquet to Arrow IPC changed a value")
    transfer = steps(directory, "transfer.arrow")
    expect([s["operation"] for s in transfer] == ["exact", "typed"], "transfer operations changed")
    expect(origins(transfer[1], ASSET) == [1, 2], "transfer claims a source asset")

    expected = mapped()
    with pa.ipc.open_stream(str(directory / "mapped.arrow")) as stream:
        observed = {"arrow": stream.read_all()}
    observed["parquet"] = pq.read_table(directory / "mapped.parquet", use_threads=False)
    for name, result in observed.items():
        expect(result.equals(expected), f"mapped {name} changed a value {result.schema}")
        step = steps(directory, f"mapped.{name}")[0]
        expect(step["operation"] == "typed", f"mapped {name} operation changed")
        expect(origins(step, SCALE) == [2], f"mapped {name} scale origin changed")
        expect(origins(step, IDENTITY) == [1, 2], f"mapped {name} identity origins changed")


def exchange(directory, executable):
    table = events()
    produce(directory, table)
    subprocess.run([executable, directory], check=True, cwd=ROOT)
    grade_readable(directory, table)
    grade_typed(directory, table)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path, help="compiled typed conversion example")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as path:
        exchange(Path(path), args.executable.resolve(strict=True))
