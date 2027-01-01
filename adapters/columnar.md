<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Columnar exchange

Use [`isotrip-columnar`](../crates/isotrip-columnar/src/lib.rs) with a
[compiled definition](../examples/format-exchange.md). `describe` returns
the physical schema and rows without a semantic profile. `write_table`
reopens the product with a reader of the same definition and compares
each value. The shipped definitions write one nonempty group or batch.
Set `group_rows` on a supplied definition to bound the rows in each.

For a [language 1 profile](../spec/profiles/README.md), supply the exact codec and
authorize each direction separately from `BINDINGS`. `read` verifies the source commitment
before decoding and returns a checked projection. `write` accepts ordered
rows, reopens the staged file, compares every cell and checks the target
profile before returning bytes. Both operations can require supported
conclusions. Physical identity requires separate evidence.

| Installed registration | Reader | Writer |
| --- | --- | --- |
| `arrow-ipc-1` | One little-endian IPC V5 stream with one schema, uncompressed batches, continuation markers, contiguous buffers padded to eight bytes and an explicit end | Same format, one batch for nonempty input |
| `parquet-1` | One unencrypted file with contiguous column chunks in physical row group order, uncompressed V1 or V2 data pages, PLAIN values and hybrid RLE and packed levels | V1, one data page per column and one group for nonempty input |
| `arrow-matrix-1` | The IPC subset above with the [matrix schema](../spec/fidelity/isotrip-fidelity-0.3.md#n2-other-matrix-and-typed-operations) | One batch or an empty schema with no batches |

## Operations and bindings

The [byte operations](../crates/isotrip-columnar/src/operation/mod.rs)
check framing, extents, physical types and counts. The
[binding](../crates/isotrip-columnar/src/binding.rs) supplies typed
operands from a compiled definition. It interprets the physical fields,
applies exclusions and attaches the definition and location to a refusal.
Structural reads, profile reads and matrix reads use the same array
schema traversal. The operation lends field names from the metadata and
leaves the stream at the first batch or end marker.

The page operation keeps the footer live while the binding checks the
columns. It asks for admission before decoding an embedded schema and
charges scratch before allocating the decoded bytes. The binding passes
those bytes to the array schema operation and compares each field with
the page columns before reading the row groups. Both operations use the
same remaining allowance and cancellation request.

The receiver owns the rows. A reader gives it each cell by row and field,
and lends text for the duration of the call. A list starts with a list
cell followed by its elements, including null elements. An empty list has
no elements. A null list gives the receiver one null cell. The array
reader still checks and charges any child values its offsets span.
Writers borrow the columns and cell values from the source.

## Physical layouts

IPC buffers can retain unused capacity after slicing. Charge all declared
bytes, and read only the slots described by the field nodes and offsets.
Reject trailing bytes outside the stream.

The shipped definitions exclude gaps between aligned buffers and extra
padding at the end of a batch in multiples of eight bytes, a positive
first offset, a stream closed without an end marker and a batch with
zero fields. They exclude gaps before column chunks and bytes between the
last chunk and the footer. Each layout has a separate feature in
`StorageBinding.exclusions`. To accept a clean end after the schema or
any complete batch, omit `ImplicitEnd` and supply the `BoundaryEnd`
operation. The writer always emits the explicit end marker. A cut within
a marker, an overlapping range or a range beyond the declared extent is
corrupt regardless of this choice.

The plain page operation checks the encoding and count of each entry in
the page encoding statistics. The generic data page tag can include either
version. An entry specific to version 2 requires at least that many
version 2 pages in the chunk. A count of zero makes no claim. Once every
page has been read as plain data, a positive count for any other kind or
encoding contradicts those pages and gives `E_TYPE`.

The chunk must list the plain value encoding when it holds plain pages.
It can omit the level encoding. The version 1
[page header](https://github.com/apache/parquet-format/blob/apache-parquet-format-2.10.0/src/main/thrift/parquet.thrift#L576-L588)
requires an encoding for both definition and repetition levels.
[Nested Encoding](https://github.com/apache/parquet-format/blob/apache-parquet-format-2.10.0/README.md#nested-encoding)
permits only `RLE` and `BIT_PACKED`. Any other encoding gives `E_TYPE`,
even when the column omits the corresponding
[level data](https://github.com/apache/parquet-format/blob/apache-parquet-format-2.10.0/README.md#data-pages).
The reader accepts `RLE` and reports `BIT_PACKED` through `LevelEncoding`.
Version 2 fixes both encodings to `RLE`. Read exactly the declared number
of levels. The last packed run can include whole padding groups. Its full
extent must fit in the level stream and no run may follow the last level.
A repeated run has no padding.

The `FlatSchema` operation checks each offset, vtable, vector and string against
its message, requires each value at its alignment and follows tables up to the
caller’s depth ceiling. A field that holds its default can be absent or stored, and a
field that a later format release adds to a table is ignored. A union tag,
byte order, time unit or metadata version that release 20.0.0 does not name is
refused as `Error::Ipc`. The byte offset of that refusal counts from the start
of the metadata of the message being read. The maximum union tags are 5
for a message header and 26 for a field type. They are invariants of
this schema operation. A declaration cannot add a member.

Select the structural types in `StorageBinding.types`. `Scalar::TextList`
admits one list level with a nullable text element. The binding names the
element and the repeated group. `Scalar::Tree` admits a column of
[canonical tree text](../spec/profiles/README.md#3-values-and-registered-storage-bindings)
in the representation of text. It needs the operation `ValueTree`, which
checks each text against the declared type expression. A file holds no
trace of that type, so a reader without a declared schema returns text.
The shipped definitions do not list it. Compare each physical field with the
selected type, including the child of a list. Reject a mismatch even
when both types are admitted separately. With or without a declared
schema, a type outside the declared selection gives `E_EXCLUDED` and an
unavailable operation gives `E_CAPABILITY`. A supported type that
contradicts the required schema gives `E_TYPE`. The installed array definition names the `arrow-ipc-1`
edition. The compiler requires a nonempty edition and checks equality
when a local definition stands in for a registered alias. The selected
`FlatSchema` operation fixes the union tags and enumeration members of
release 20.0.0, including for an embedded schema. A Compact Thrift annotation that no
operation interprets gives `E_CAPABILITY`. The diagnostic identifies its
union, field number and enclosing column when there is one.

Use `Matrices::compile` to bind the registered reader and writer for
ordered text columns. The binding checks the schema and the availability
of both traversals. Pass the caller's ceilings and cancellation token to
`Matrices::read` and `Matrices::write`. The writer reopens the stream and
compares every cell. The ordered tree binding handles the JSON representation. Reject dictionaries, schema
changes, extension types, compression, external chunks, indexes, page
checksums and unsupported metadata. Parquet requires logical annotations.
Any legacy annotation and embedded Arrow schema must agree with them.

The page binding applies `legacy` to the converted type and to each
deprecated decimal member, scale and precision. `Read` requires all
applicable members, `Skip` accepts any subset that agrees with the logical
type and `Refuse` excludes each one. Set `annotate` to write all applicable
members or clear it to omit them. A maximum bit length on a primitive
other than a fixed byte array leaves its physical representation unchanged.

The text list operation requires a repeated group with one nullable text
element. A repeated primitive or a group that represents a required tuple
needs `ListChild`. The repeated names `array` and the outer field name
followed by `_tuple` identify such tuples even with one member. A group
with a single repeated child also represents a required element. This
includes a two-level list nested in another two-level list.

A definition can refuse an embedded schema or require its validation
when present. An isolated schema in a footer need not carry the final
alignment padding of a stream message. Its declared extent must still
hold exactly one schema with an empty body. The readers recognize
`ARROW:schema` in the footer and `ARROW:extension:` as an extension key
prefix in both carriers. These spellings are fixed so that a declaration
cannot hide a contradictory schema or an unsupported extension among
ordinary metadata. The shipped definitions skip ordinary metadata
after checking its extent. A definition can refuse
such metadata. Removing a feature from `exclusions` leaves admission to
the available operations. A missing operation gives `E_CAPABILITY`, a
publisher exclusion gives `E_EXCLUDED`, and corrupt structure gives
`E_TYPE`. An unsupported algorithm cannot be enabled by a declaration.

A structural coefficient has one through nine digits, the largest
precision whose whole range fits a signed 32-bit cell. The shipped
definitions select eight digits. A profile can declare a wider interval
than the selected definition holds, and a value beyond the precision
gives `E_TYPE`. Scales run
from zero through that precision. Page coefficients occupy four or eight
bytes. Array coefficients occupy four, eight or sixteen bytes. Signed
timestamps represent UTC milliseconds or exact multiples of a thousand
UTC microseconds. Read and write operations reject rounding and overflow.
The binding selects the exact array zone spelling, `UTC` or `Etc/UTC`.
In the page layout select `ByteArray` for text and list leaves, `I64`
for instants and `I32` or `I64` for decimal coefficients. A timestamp
requires `adjusted_to_utc`. The UTC operation cannot interpret local
wall time. A layout that needs another representation requires a
different operation.

The shipped definitions select these representations:

| Cell | Pages | Arrays |
| --- | --- | --- |
| Text or enumeration label | `ByteArray` leaf with the string type | UTF-8 text with 32-bit offsets |
| Decimal | `I32` leaf with precision 8 | Sixteen bytes with precision 8 |
| Instant | `I64` leaf in milliseconds, with `adjusted_to_utc` set | Eight bytes in milliseconds, with the zone `UTC` |
| Text list | Three levels: the outer list group, the repeated group `list` and the nullable leaf `element` | List with the nullable text child `element` |

Parquet requires a scale from zero through the coefficient precision.
An Arrow array can also represent a negative scale or a scale above
that precision. The latter requires the `ExcessScale` feature. The
shipped reader reports `E_CAPABILITY` for it. A definition that excludes
the feature reports `E_EXCLUDED`. An impossible precision or coefficient
width is corrupt at any scale. An embedded array schema that contradicts
the page decimal is corrupt even if a standalone stream can hold that scale.

The shipped definitions exclude disjoint column chunks stored out of
schema order, repeated primitives without list annotations, unsupported
page kinds, legacy message framing, negative decimal scales and a last
record without a line ending. The corresponding features are `ChunkOrder`,
`Repeated`, `PageKind`, `LegacyFrame`, `NegativeScale` and `FinalRecord`.
Removing one of these exclusions requires a matching operation to
interpret such input. Overlapping chunks and incomplete markers are corrupt.

## Refusal boundary

Check the wire type and extent of each member visited, the counts and
ranges of the structure being decoded and their agreement with facts
already established. A contradiction gives `E_TYPE` before selecting a
feature of that structure. A feature can end the traversal. A refusal
makes no claim about subsequent structures or the contents of an unsupported
operation.

The page binding supplies `protected_marker` for both ends of a file
with an encrypted footer. The shipped value is `PARE`. Check the length
of that footer. With a plaintext footer, allow 28 signature bytes only
when the footer declares an encryption algorithm. Both layouts need
`Protected`. Check the stored extents of local chunks. A row group's
uncompressed size can exceed its stored size. An external chunk needs
`External` and its offset belongs to the other file. A dictionary can be
the only page of an empty chunk with data offset zero. The row groups
must account for every row of the file. Each nonrepeated column has
one value position per row, including nulls. A summary file that declares
rows without a row group is corrupt. Charge declared row counts before
selecting a chunk feature, so a limit can stop the read first. Compare
the byte count of a group only after reading all its chunks. A compressed
chunk stops the read before that comparison.

The Compact Thrift reader checks the element type of nonempty column
metadata lists and the structure tag of each known logical annotation.
An empty list can omit the element type by setting its header to zero.
Any defined repetition on the schema root has no effect on a column.
A primitive can omit its child count or state zero. For
members recorded by presence, including index and dictionary headers,
column metadata and encryption parameters, it skips the contents by wire
type. It checks the physical types, annotations and value encodings of
the selected leaves and the outer repetition of lists and maps. It does
not interpret other leaf types, the parameters of unsupported logical
types, map entries or the payload of an unsupported encoding.

The array reader checks the header and body extent of a legacy frame.
It stops before interpreting the framed payload. It checks the union
and child count of each supported type. A dictionary table is recognized
by presence. Its contents and the parameters of other field types require
their own operations. A compressed batch must have a recognized compression
tag, the expected nodes and buffers and valid stored ranges. Its payload
requires a decompressor. All supported types have fixed buffer counts,
so a nonempty vector of variadic counts contradicts the schema.

Check the schema's references to the fields, metadata and features
vectors before reporting an unsupported byte order. For each field,
including a list child, check the type, name, nullability, dictionary
reference and metadata vector before reporting a feature of that field.
Checking a metadata vector includes checking every entry, its required
key and its optional value. Charge each entry and its text once, even
when the same field also requires a type or dictionary decision. Without
declared columns, a missing, empty or repeated column name needs
`FieldIdentity`. A page file without columns needs `EmptyPageSchema`.
A valid microsecond instant between model milliseconds needs
`TimeResolution`. The reader never rounds it.

## Limits

Supply `Amounts` when resolving an exchange, compiling a profile or
invoking the matrix operations. The portable preset permits 32 levels of
metadata nesting. The receiver can raise or lower that ceiling.
Encoding and reopening share one physical allowance for rows, cells
including list elements, text bytes and structural work. For example,
writing three rows and verifying them consumes six rows. Limit serialized
output with `Quantity::Product`. Each read, including verification, charges
the file to input and decoded bytes. Bound field count per schema.
The input and decoded ceilings bound the file length. Individual field
and buffer counts must fit their wire widths. A scratch charge can
span several buffers.
The caller sets the cumulative scratch and product ceilings independently.

Physical scratch accounting charges 1,024 bytes per field, 32 per row,
96 per cell and four per copied text byte. Count footer and embedded schema
bytes separately. The footer decoder borrows names and keys from the input
and reserves storage for its lists and for deeply nested skipped fields. Its allowance is one 8th of
remaining scratch, in bytes. Each element of a list takes a constant charge,
the same on every target and at least the size of the element, and a list
whose charge exceeds what remains of the allowance is refused before it is
reserved. A list is reserved for no more elements than the footer has
bytes left, and no Thrift length or list count of a footer may exceed its
allowance. A page header has an allowance of one 128th of remaining
scratch for lengths, counts and skipped fields. In either reader the first
32 open containers need no heap storage. Each additional open container
takes 16 bytes of the remaining allowance. Under the default limits the footer
allowance is 8,388,608 bytes, and each charge made before a decoding
lowers it by one eighth of that charge. Both structural and interpreted
reads decode the footer once before charging for columns. The allowance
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
These logical charges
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

Run the [columnar corpus](../conformance/columnar_corpus.py) against the
same release command as the [exchange checks](../examples/format-exchange.md).
PyArrow writes, reads and validates each input. Each applicable definition
must describe the input or give a feature refusal. A definition must
describe at least one input. The exchange checks also read
[files from two other writers](../conformance/columnar-files/README.md)
and test malformed neighbours separately.

```sh
python3 -B conformance/columnar_corpus.py bindings/target/release/isotrip
```

## Parquet metadata

The footer and the page headers are the compact Thrift structures of the
Apache Parquet format release 2.10.0. Two private modules of
`isotrip-columnar` read and write them from the published specifications
alone: the compact protocol of the Apache Thrift release `v0.22.0`, and the
structures of `parquet.thrift` that the profile uses. They know nothing of
profiles. A fault is a typed refusal, which `Error::Parquet` carries as a
`PageRefusal`. Its `kind` is a `PageFault`, and its offset counts
bytes from the start of the footer, or of the page header, that was being
read.

The reader skips every field that the profile does not use, including a
field that a later release of the format adds to a struct, by its Thrift
type, up to the caller’s depth ceiling. The reader notes by presence, without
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
compared with a profile. `describe` does not infer a column from its
physical type instead.

`describe` returns `Error::Annotation`, which carries a
`PageAnnotation`: `union` is the `PageUnion` that holds the member,
`field` is the field identifier of the member in it, and `column` is the
name of the top-level column of the file, or `None` for the root of the
schema. `read` returns `Error::Profile`; its error source is that
`Error::Annotation`, and its location gives the zero-based field where the
column stands at a field of the profile.

For a known logical type such as `UUID` that the reader cannot carry,
`describe` and `read` report `Code::Capability` unless the declaration
explicitly excludes the type. An explicit exclusion gives `Code::Excluded`.
