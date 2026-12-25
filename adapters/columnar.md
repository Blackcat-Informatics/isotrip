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
bytes separately. Limit each Thrift decoder's length allowance to one
128th of remaining scratch. Each level pair needs two bytes of available
scratch per entry. Reuse scratch after encoding. The scratch ceiling is at most 2,147,483,647 bytes.
These logical charges exclude caller storage, spare capacity, allocator
overhead and library internals. A cancelled operation returns no product.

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
examples. The Rust directions share the profile compiler, the
crate's own FlatBuffers codec and Compact Thrift bindings.
