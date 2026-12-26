# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Cross-read the columnar files with the native Arrow C++ implementation."""

from datetime import datetime
from decimal import Decimal
import json
from pathlib import Path
import subprocess
import tempfile

from run import require_pin

try:
    import pyarrow as pa
    import pyarrow.parquet as pq

    require_pin(pa, "pyarrow")
except (ImportError, ValueError) as error:
    raise SystemExit(
        f"install conformance/requirements.txt for the independent Arrow reader: {error}"
    ) from error

ROOT = Path(__file__).resolve().parents[1]
CLIMATE = ROOT / "profiles/climate"
# The Rust example holds the same two matrices.
MATRICES = {"empty-matrix": [], "matrix": [["01", ""], ["😀", "1.20"]]}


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


def matrix(rows):
    """State the string matrix schema of the fidelity contract in PyArrow."""
    names = [f"c{i}" for i in range(len(rows[0]) if rows else 0)]
    schema = pa.schema([pa.field(name, pa.string(), nullable=False) for name in names])
    arrays = [pa.array([row[i] for row in rows], pa.string()) for i in range(len(names))]
    return pa.Table.from_arrays(arrays, schema=schema)


def read_stream(path):
    with pa.ipc.open_stream(str(path)) as stream:
        return stream.read_all()


def write_stream(path, table):
    # A batch per row exposes order and physical boundary errors.
    with pa.ipc.new_stream(str(path), table.schema) as out:
        out.write_table(table, max_chunksize=1)


def produce(directory, table, stem):
    write_stream(directory / f"{stem}.arrow", table)
    # A row group per row, for the same reason as a batch per row.
    pq.write_table(
        table, directory / f"{stem}.parquet",
        compression="NONE", use_dictionary=False, data_page_version="1.0",
        store_decimal_as_integer=True, row_group_size=1,
    )


def exchange(directory):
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
    matrices = {stem: matrix(rows) for stem, rows in MATRICES.items()}
    for stem, case in matrices.items():
        write_stream(directory / f"{stem}.arrow", case)
    subprocess.run(
        [
            "cargo",
            "run",
            "--release",
            "--locked",
            "-p",
            "isotrip-columnar",
            "--example",
            "exchange",
            "--",
            directory,
        ],
        check=True,
        cwd=ROOT,
    )
    for stem, case in cases.items():
        arrow = read_stream(directory / f"rust-{stem}.arrow")
        parquet = pq.read_table(directory / f"rust-{stem}.parquet", use_threads=False)
        for observed in (arrow, parquet):
            if not observed.equals(case):
                raise ValueError(
                    f"physical round trip changed climate data {observed.schema}"
                )
    for stem, case in matrices.items():
        observed = read_stream(directory / f"rust-{stem}.arrow")
        if not observed.equals(case):
            raise ValueError(f"physical round trip changed {stem} {observed.schema}")
    print(
        f"PyArrow {pa.__version__} agrees on {len(cases)} profile tables as Arrow IPC "
        f"and Parquet and on {len(matrices)} Arrow matrix streams"
    )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as path:
        exchange(Path(path))
