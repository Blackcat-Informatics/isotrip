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
already performs its own round trip. The Parquet writer writes each page
header into the output in place. It measures the footer without storing it,
grows the output once by exactly that length and its trailer, and writes
the footer in place. It writes the levels of a page into the space that
leads the page body.

## Minimum memory

Bound input, decoded bytes, rows, cells and scratch in `Amounts`. Allow for
the whole table and the reopened rows on writes. Matrix encoding borrows
strings from each row as it builds the column buffers. The Parquet footer
reader borrows names and keys from the input and reserves only the lists of
the footer. It charges their elements, at a constant number of bytes for
each element type, against an allowance of one 8th of scratch before it
reserves them. A page header reserves nothing. The bytes of the file bound
two reservations: a list is reserved only when the bytes that remain can
hold its elements, and the rows of a row group are reserved ahead for no
more than the bytes of the remaining pages. After reading its levels, a
page of its first column makes rows ahead: at most one for each value that
it declares, no more than its values that take no byte and the bytes left
in its body together, and none beyond the rows that the row group
declares. For a repeated column these can include rows that a later page
begins. A value that begins a row not yet made adds that row. The level
vectors of a page are charged to scratch at two bytes for each value; a
column that is neither repeated nor nullable makes none. A page of a
column that is not repeated may hold no more values than rows remain in
its column chunk, and is refused before its
level vectors are made; the levels of a repeated column are bounded by
`Cells`.

## Trade-offs

Inferred Parquet fields carry no independent semantic authority. A profile
adds checks and a generated dataset. Both routes require supported physical
variants, including uncompressed IPC or PLAIN Parquet pages.
