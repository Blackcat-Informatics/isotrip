# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

# /// script
# requires-python = ">=3.11"
# dependencies = ["pyarrow==27.0.0"]
# ///

"""Cross-read both climate carriers with the native Arrow C++ implementation."""

import argparse
from datetime import datetime
from decimal import Decimal
import json
from pathlib import Path
import subprocess
import tempfile

import pyarrow as pa
import pyarrow.parquet as pq

ROOT = Path(__file__).resolve().parents[1]
CLIMATE = ROOT / "profiles/climate"


def climate():
    """Map the published field order to PyArrow independently of Rust."""
    definition = json.loads((CLIMATE / "domain.json").read_bytes())
    rows = json.loads((CLIMATE / "rows.json").read_bytes())
    fields, arrays = [], []
    for index, (name, kind, _, _) in enumerate(definition["fields"]):
        nullable = kind[0] == "nullable"
        if nullable:
            kind = kind[1]
        values = [row[index] for row in rows]
        match kind[0]:
            case "utc":
                dtype = pa.timestamp("ms", "UTC")
                values = [datetime.fromisoformat(s) for s in values]
            case "scaled":
                scale = int(kind[1])
                dtype = pa.decimal128(8, scale)
                values = [Decimal(v).scaleb(-scale) if v is not None else None for v in values]
            case "sequence":
                dtype = pa.list_(pa.field("element", pa.string()))
            case "enum" | "text":
                dtype = pa.string()
            case _:
                raise ValueError(kind)
        fields.append(pa.field(name, dtype, nullable=nullable))
        arrays.append(pa.array(values, type=dtype))
    return pa.Table.from_arrays(arrays, schema=pa.schema(fields))


def produce(directory, table, stem):
    # A batch and row group per row expose order and physical boundary errors.
    with pa.ipc.new_stream(str(directory / f"{stem}.arrow"), table.schema) as out:
        out.write_table(table, max_chunksize=1)
    pq.write_table(
        table, directory / f"{stem}.parquet",
        compression="NONE", use_dictionary=False, data_page_version="1.0",
        store_decimal_as_integer=True, row_group_size=1,
    )


def exchange(directory, executable):
    table = climate()
    flags = table.schema.field("flags")
    flagged = table.set_column(
        14, flags, pa.array([None, [None, "fog", "fog"]], type=flags.type)
    )
    cases = {"native": table, "flagged": flagged}
    for stem, case in cases.items():
        produce(directory, case, stem)
    schema = table.schema.set(4, pa.field("temperature", pa.decimal128(9, 3), nullable=False))
    produce(directory, table.cast(schema), "wrong")
    subprocess.run([executable, directory], check=True, cwd=ROOT)
    for stem, case in cases.items():
        with pa.ipc.open_stream(str(directory / f"rust-{stem}.arrow")) as stream:
            arrow = stream.read_all()
        parquet = pq.read_table(directory / f"rust-{stem}.parquet", use_threads=False)
        for observed in (arrow, parquet):
            if not observed.equals(case):
                raise ValueError(
                    f"physical round trip changed climate data {observed.schema}"
                )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path, help="compiled Rust exchange example")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as path:
        exchange(Path(path), args.executable.resolve(strict=True))
