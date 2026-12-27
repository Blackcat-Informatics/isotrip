<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Parquet inputs from independent writers

The [exchange checks](../profile_exchange.py) use the stored files.
The writers are needed only to reproduce them. Run each example in a
new directory with the indicated versions.

## Empty metadata list

The file `fastparquet.parquet` has SHA-256
`927a1bb6f13b71f14dd13013310c71bac8c5f08cfc961b225640e26db129a61d`.
Use fastparquet 2026.11.0 and pandas 3.1.2. The empty list of column
metadata carries a zero header. The text field has a converted type
without a logical annotation.

```python
import fastparquet
import pandas as pd

rows = pd.DataFrame({"word": pd.Series(["x", "y"], dtype=object)})
fastparquet.write("fastparquet.parquet", rows, compression=None, object_encoding="utf8")
```

## Level encodings

The file `fastparquet-ms.parquet` has SHA-256
`e3e5740fad83e2bad42deb5d12e8241c60ead41f5f480759724c428504e43a3b`.
Use fastparquet 2026.11.0 and pandas 3.1.2. The chunk lists only
`PLAIN`. The data page declares `BIT_PACKED` for repetition levels.

```python
import fastparquet
import pandas as pd

times = pd.Series(pd.to_datetime(["2020-01-01", None], utc=True)).astype("datetime64[ms, UTC]")
fastparquet.write("fastparquet-ms.parquet", pd.DataFrame({"word": times}), object_encoding="utf8")
```

The file `duckdb-decimal.parquet` has SHA-256
`19cb4689077b151a0cd0ba789802bdb03815eac14c63eb755cbe9a4648f176ba`.
Use DuckDB 2.0.1. The chunk lists only `PLAIN`. The final packed run
holds 32 groups of eight definition levels for two values.

```sql
COPY (SELECT * FROM (SELECT 1.25::DECIMAL(8,2) AS word UNION ALL SELECT NULL))
TO 'duckdb-decimal.parquet' (FORMAT PARQUET, COMPRESSION UNCOMPRESSED)
```

## Embedded schema

The file `polars.parquet` has SHA-256
`2faf53fac07dee24477c392c625d6b4e84b86bbfab8d8824664cca5184b23cc5`.
Use Polars 2.2.0. The embedded schema holds two large string columns.
It declares 153 bytes of metadata after the eight-byte prefix.

```python
import polars as pl

rows = pl.DataFrame({"word": ["x", None], "next": ["y", "z"]})
rows.write_parquet("polars.parquet", compression="uncompressed", statistics=False)
```
