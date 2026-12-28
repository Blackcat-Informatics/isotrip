<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-columnar`

## Automatic

`read` checks profile admission before decoding and passes the decoded rows to
projection. `write` reopens staged bytes, checks exact row identity and
evaluates the target contract before release.

## Opt-in

Use `describe` with a compiled reader for structural types and values. Use
`Matrices::read` and `Matrices::write` for the separate uncompressed Arrow text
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
reader borrows names and keys from the input. It charges list elements
at a constant number of bytes per element type before reserving space.
The footer can use one 8th of remaining scratch and a page header can use
one 128th. When skipping a field, both readers keep the first 32 open
containers on the stack. Additional containers use heap storage within
the corresponding allowance.

The reader reserves a list only when the remaining bytes can hold its
elements. It reserves the rows of a row group ahead for no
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

The figures below compare the crate's own metadata codecs with the same
reader and writer on the outside codecs that they replace. They are
measurements on a loaded host and state no limit.

The Arrow IPC reader verifies the metadata of every record batch before it
reserves a row. Each table and its vtable lie inside the message, each
field lies inside its table, and `Batch::admit` refuses a row count that
the nodes and buffers of the batch do not hold. A hostile stream therefore
reserves no row that its own bytes do not back, and malformed metadata is
refused with a kind and an offset. A batch of one column costs about 300
more instructions to read: 15.5 % on batches of one row, 0.19 % on batches
of 200 rows and 0.02 % on batches of 2,000 rows.

The loops that read and write one text value have the source that they had
on the outside codec, and the compiler builds them with more saves of
registers. The writer takes up to 3 more instructions for each text value,
which is 1 % to 3 % of the write of a text column. A read of a matrix of 4,096
rows and 4 columns of text takes about 4 more instructions for each value,
0.54 %, and its write about 3 more, 0.32 %. This part of the cost buys
nothing.

The cost program `crates/isotrip/examples/columnar_allocations.rs` has 24
lines. No line allocates more. By retired instructions for one operation,
with both programs run from one path, 19 lines are at or below the outside
codecs and five are above them:

| Line | More instructions | Reason |
| --- | ---: | --- |
| `nulls arrow read` | 366, 0.03 % | verification of each batch |
| `required arrow read` | 277, 0.06 % | verification of each batch |
| `bounds arrow read` | 606, 0.25 % | verification of each batch |
| `matrix-4096x4 arrow read` | 67,814, 0.54 % | the loop over a text value |
| `matrix-4096x4 arrow write` | 43,986, 0.32 % | the loop over a text value |

A second count gives 290 for `required arrow read` and 968 for
`bounds arrow read`. Between the two counts the figure of the outside
codec moves by 352 instructions on `bounds arrow read`, and the figure of
this crate by 10.

The Parquet reader retires fewer instructions on every measured input, and
allocates no more. It can still take longer when a program makes many
reads in one process with the default settings of glibc. glibc returns the
heap to the system when the table of a read is freed, and maps it again
for the next read. The reader on the outside codec keeps more of its
heap, because a small freed block that the per-thread cache of glibc holds
lies near the top of it. Where that block comes from is inferred from the
order of the reads and is not traced. With the per-thread cache off, both
readers fault alike. With fixed thresholds (`MALLOC_TRIM_THRESHOLD_`,
`MALLOC_MMAP_THRESHOLD_` and `MALLOC_TOP_PAD_`) this reader is the faster
one on each of six shapes of integer columns, by 4 % to 55 %.

A program that reads many Parquet files in one process can be up to 23 %
slower on files of one kind, and up to 46 % slower when it reads files of
different shapes in turn. Such a host can fix the thresholds above.

Each row is the median of 40 interleaved pairs at a host load of 57 to 64,
outside codec against this crate. Faults are page faults for each read.

| Input | Reads in one process | Faults | Time, microseconds | Difference |
| --- | --- | ---: | ---: | ---: |
| One integer column, 100 row groups of 2,000 rows | six shapes in turn, 16 of each | 255 / 3,074 | 7,187 / 10,482 | +46 % |
| One integer column, 1,000 row groups of 200 rows | six shapes in turn, 16 of each | 0 / 3,264 | 9,215 / 11,704 | +27 % |
| One text column, 100 row groups of 800 rows | 16 of this file | 329 / 1,856 | 8,736 / 10,748 | +23 % |
| One nullable list of texts, 100 row groups of 200 rows | 16 of this file | 64 / 495 | 4,290 / 4,692 | +9 % |
| One integer column of nulls, one row group of 80,000 rows | 16 of this file | 1,006 / 1,378 | 3,528 / 3,747 | +6 % |
| One list of texts, 100 row groups of 200 rows | 16 of this file | 357 / 519 | 5,991 / 5,965 | 0 % |

This crate is faster in 16 of the 40 pairs of the last row. The four
other shapes that are read in turn are 6 % to 49 % faster with this crate.
Two earlier measurements of the first two rows, at other loads, gave
4,814 / 7,296 and 6,496 / 9,097 microseconds, and 4,513 / 6,214 and
5,870 / 7,991.
