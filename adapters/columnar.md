<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Columnar exchange

Use [`isotrip-columnar`](../crates/isotrip-columnar/src/lib.rs) with a compiled
[language 1 profile](../spec/profiles/README.md). Supply the exact codec and
authorize each direction separately from `BINDINGS`. `read` verifies the source commitment
before decoding and returns a checked projection. `write` accepts ordered
rows, reopens the staged file, compares every cell and checks the target
profile before returning bytes. Both operations can require supported
conclusions. Physical identity requires separate evidence.

| Selection | Read | Write |
| --- | --- | --- |
| `arrow-ipc-1` | One little-endian IPC V5 stream with one schema, uncompressed batches, continuation markers, contiguous buffers padded to eight bytes and an explicit end | Same format, one batch for nonempty input |
| `parquet-1` | One unencrypted file with contiguous column chunks in physical row group order, uncompressed V1 or V2 data pages, PLAIN values and hybrid RLE and packed levels | V1, one data page per column and one group for nonempty input |
| `arrow-matrix-1` | The IPC subset above with the [matrix schema](../spec/fidelity/isotrip-fidelity-0.3.md#n2-other-matrix-and-typed-operations) | One batch or an empty schema with no batches |

IPC buffers can retain unused capacity after slicing. Charge all declared
bytes, and read only the slots described by the field nodes and offsets.
Reject trailing bytes outside the stream.

The IPC metadata reader checks each offset, vtable, vector and string against
its message, requires each value at its alignment and follows tables to a
depth of 64. A field that holds its default can be absent or stored, and a
field that a later format release adds to a table is ignored. A union tag,
byte order, time unit or metadata version that release 20.0.0 does not name is
refused as `Error::Ipc`. The byte offset of that refusal counts from the start
of the metadata of the message that was being read, not of the stream.

Use `read_matrix` and `write_matrix` for the ordered string matrix. The
JSON representation is a separate operation. Reject dictionaries, schema
changes, extension types, compression, external chunks, indexes, page
checksums and unsupported metadata. Parquet requires logical annotations.
Any legacy annotation and embedded Arrow schema must agree with them.

## Limits

Supply `Amounts` when compiling a profile or invoking the matrix operations.
Encoding and reopening share one physical allowance for rows, cells
including list elements, text bytes and structural work. For example,
writing three rows and verifying them consumes six rows. Limit serialized
output with `Quantity::Product`. Each read, including verification, charges
the file to input and decoded bytes. Bound field count per schema.
File lengths and per-buffer counts must fit signed 32-bit integers.

Physical scratch accounting charges 1,024 bytes per field, 32 per row,
96 per cell and four per copied text byte. Count footer and embedded schema
bytes separately. The footer decoder borrows names and keys from the input
and reserves storage only for its lists. Its allowance is one 8th of
remaining scratch, in bytes. Each element of a list takes a constant charge,
the same on every target and at least the size of the element, and a list
whose charge exceeds what remains of the allowance is refused before it is
reserved. A list is reserved for no more elements than the footer has
bytes left, and no Thrift length or list count of a footer may exceed its
allowance. A page header reserves nothing, and no Thrift length in it may
exceed one 128th of remaining scratch. Under the default limits the footer
allowance is 8,388,608 bytes, and each charge made before a decoding
lowers it by one 8th of that charge: a profile read charges 1,024 bytes
for each field first, and `read_parquet` decodes the footer a second time
after it has charged the footer's bytes and its fields. The allowance
holds a table of 4,096 scalar columns, the ceiling of `Fields`. In files
of row groups of data pages and of key-value pairs, the default input of
1 MiB binds before it. The share is one 8th so that a footer that fills
most of the default input fits when its elements charge up to eight bytes
of storage for each byte that they occupy, about what a row group of one
empty column chunk charges.
The first column of a row group adds its rows. After reading its levels, a
page makes rows ahead: at most one for each value that it declares, no
more than its values that take no byte and the bytes left in its body
together, and none beyond the rows that the row group declares. For a
repeated column these can include rows that a later page begins. A value
that begins a row not yet made adds that row. Ahead of all pages, the
table reserves no more rows than the remaining pages hold bytes.
The level vectors of a page take two bytes of available scratch per value.
A column that is neither repeated nor nullable makes none, since each of
its levels is 0. A page of a column that is not repeated holds no more
values than rows remain in its column chunk, and is refused before its
level vectors are made; the levels of a repeated column are bounded by
`Cells`. Reuse scratch after encoding.
The scratch ceiling is at most 2,147,483,647 bytes. These logical charges
exclude caller storage, spare capacity, allocator overhead and library
internals. A cancelled operation returns no product.

Profile errors identify the pinned declaration and report the zero-based
field and row when known. A resource refusal names its exhausted quantity.

## Reproduce the checks

Run `cargo test --locked --release -p isotrip-columnar` for null and empty
lists, repeated elements, signed values, incompatible annotations, matrix
boundaries, resource refusal and cancellation.

`make conformance` cross-reads the [climate profiles](../profiles/climate/)
and the string matrix with PyArrow. Install the
[pinned requirements](../conformance/requirements.txt) in a virtual
environment first. A missing PyArrow, or another version than the pin,
fails the run. To run this check alone, use this command.

```sh
python3 -B conformance/columnar.py
```

The [observer](../conformance/columnar.py) builds and runs the Rust
[example](../crates/isotrip-columnar/examples/exchange.rs). PyArrow writes
each climate table as an Arrow IPC stream and as a Parquet file, with two
batches or row groups. The tables include repeated flags and a null
element. It also writes a conflicting decimal schema for each carrier and
two string matrices, one empty, as Arrow IPC streams. The example compares
the decoded values with the published logical rows and matrices, and
requires each bad schema to fail. PyArrow then reads the Rust files and
compares field names, types, nullability and values. The independent
implementation is Arrow C++. Both sides share the declarations and logical
examples. The Rust directions share the profile compiler and the crate's own
FlatBuffers and Compact Thrift codecs.

## Parquet metadata

The footer and the page headers are the compact Thrift structures of the
Apache Parquet format release 2.10.0. Two private modules of
`isotrip-columnar` read and write them from the published specifications
alone: the compact protocol of the Apache Thrift release `v0.22.0`, and the
structures of `parquet.thrift` that the profile uses. They know nothing of
profiles. A fault is a typed refusal, which `Error::Parquet` carries as a
`ParquetRefusal`. Its `kind` is a `ParquetFault`, and its offset counts
bytes from the start of the footer, or of the page header, that was being
read.

The reader skips every field that the profile does not use, including a
field that a later release of the format adds to a struct, by its Thrift
type, to a nesting depth of 64. The reader notes by presence, without
decoding them, the fields that the profile refuses: the column and offset
indexes, a Bloom filter, encryption, a signed footer, the checksum of a
page and the index and dictionary pages. A required field must be present,
and a field that the reader decodes or notes occurs once in a struct. A
field that the reader decodes or notes, and each element of a list that it
decodes, carries the Thrift type of its definition. A field that it skips,
such as the content of a logical type that the profile does not use, is
passed over by the type that it declares.

A union holds exactly one field, and every field of it counts, whether
release 2.10.0 names it or not. A union of the metadata that the reader
decodes and that holds no field or two is refused with `Code::Type`.

The writer measures the footer before it writes it, so the output grows
once by the exact length. It writes PLAIN values and version 1 data pages
without compression.

### Annotations of a later release

A later release adds members to the unions `LogicalType` and `TimeUnit`.
The reader carries no column by such a member: a file that holds one, as a
logical type or as the unit of a `TIME` or a `TIMESTAMP`, is refused with
`Code::Capability` as soon as its footer is decoded, before its schema is
compared with a profile. `read_parquet` does not infer a column from its
physical type instead.

`read_parquet` returns `Error::Annotation`, which carries a
`ParquetAnnotation`: `union` is the `ParquetUnion` that holds the member,
`field` is the field identifier of the member in it, and `column` is the
name of the top-level column of the file, or `None` for the root of the
schema. `read` returns `Error::Profile`; its error source is that
`Error::Annotation`, and its location gives the zero-based field where the
column stands at a field of the profile.

A logical type that release 2.10.0 names and the reader does not carry,
such as `UUID`, is not one of these. `read_parquet` refuses it as
`Error::Unsupported`, and `read` refuses it as a mismatch of schema and
profile with `Code::Type`.
