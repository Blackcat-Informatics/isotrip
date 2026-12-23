<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-columnar`

## Automatic

`read` checks profile admission before decoding and passes the decoded rows to
projection. `write` reopens staged bytes, checks exact row identity and
evaluates the target contract before release.

## Opt-in

Use `read_parquet` for the supported self-describing physical types. Use
`read_matrix` and `write_matrix` for the separate uncompressed Arrow text
matrix route. The matrix rejects nulls.

## Maximum throughput

Reuse the compiled profile for successive authorized files. Borrow
`Projection::rows` directly for a compatible writer. The physical writer
already performs its own round trip.

## Minimum memory

Bound input, decoded bytes, rows, cells and scratch in `Amounts`. Allow for
the whole table and the reopened rows on writes. Matrix encoding borrows
strings from each row as it builds the column buffers.

## Trade-offs

Inferred Parquet fields carry no independent semantic authority. A profile
adds checks and a generated dataset. Both routes require supported physical
variants, including uncompressed IPC or PLAIN Parquet pages.
