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
the whole table and the reopened rows on profile writes. Matrix encoding
borrows strings from each row as it builds the column buffers, and its
verification keeps no reopened row. The limits charge the verification for
the rows and cells of the stream all the same. The Parquet footer reader
borrows names and keys from the input. It charges list elements at a
constant number of bytes per element type before reserving space.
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

The figures below are measurements on a loaded host and state no limit.
The outside codecs are the ones that the crate's own metadata codecs
replace.

The Arrow IPC reader verifies the metadata of every record batch before it
reserves a row. Each table and its vtable lie inside the message, each
field lies inside its table, and `Batch::admit` refuses a row count that
the nodes and buffers of the batch do not hold. A hostile stream therefore
reserves no row that its own bytes do not back, and malformed metadata is
refused with a kind and an offset. On the three profile files that the cost
program reads, each with one batch of four or five columns, `Batch::admit`
takes 555 to 720 instructions.

`Matrices::read` builds its strings straight from the stream, and
`Matrices::write` compares the reopened stream with its input cell by cell
and keeps no copy. The comparison refuses a changed, omitted, repeated or
additional cell. For 4,096 rows and 4 columns a write makes 33 allocations,
and a read makes one for each value and one for each row, and 9 more.

The cost program `crates/isotrip/examples/columnar_allocations.rs` has 24
lines. No line makes more allocations than on the outside codecs, and one
requests more bytes: `table-4096 parquet write`, by 1.3 %, with a lower
peak. The table gives retired instructions for one operation on the counted
Arrow lines, with every program run from one path. It compares the whole
crate on each side: the readers and writers differ as well as the codecs.

| Line | Outside codec | This crate | Difference |
| --- | ---: | ---: | ---: |
| `nulls arrow read` | 1,185,838 | 1,186,852 | 1,014, 0.09 % |
| `required arrow read` | 446,469 | 446,966 | 497, 0.11 % |
| `bounds arrow read` | 243,791 | 244,827 | 1,036, 0.42 % |
| `nulls arrow write` | 1,211,962 | 1,211,363 | -599, -0.05 % |
| `required arrow write` | 466,157 | 463,321 | -2,836, -0.61 % |
| `bounds arrow write` | 262,775 | 261,427 | -1,348, -0.51 % |
| `matrix-4096x4 arrow read` | 12,701,681 | 11,228,615 | -1,473,066, -11.6 % |
| `matrix-4096x4 arrow write` | 13,840,533 | 6,032,557 | -7,807,976, -56.4 % |

The matrix lines gain from the cells and the reopened copy that they do not
build. A profile line also includes the source digest, the profile checks
and the projection.

The three profile reads stay above the outside codec. Three parts of this
reader do work that the reader on the outside codec does not do or does in
less, by samples of the retired instructions:

- The admission of the batch takes the 555 to 720 instructions above.
- The format definition is data. The reader finds its compiled plan, admits
  each declared column, compares each field with the plan and checks each
  decimal and label against its declaration. The reader on the outside codec
  compares the type, unit, zone and layout with fixed values. This part takes
  about 800 to 1,100 instructions, all of them counted.
- `read` and `decode`, which carry the plan and the budget, take about 760 to
  1,480 instructions together, against 100 to 180 for `read` on the outside
  codec.

Fewer calls to the allocator and less work for each row return most of this.
The parts are gross and approximate: one sampled run can move a small part by
a tenth or more, so they do not add up to the differences in the table.

Two repetitions in the source stay because their removal costs more than it
saves. `Batch::column` checks again the place of each buffer that
`Batch::admit` has checked. Without the second check each profile line takes
about 110 to 175 instructions less, and the matrix lines take about 15 more
for each cell read and 5 more for each cell written. The children of a list
field are resolved twice, and resolving them once makes each profile line
about 160 to 250 instructions longer.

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
