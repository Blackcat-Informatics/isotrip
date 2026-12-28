<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Rust workspace design

[`isotrip-core`](isotrip-core/src/lib.rs) supplies cancellation and shared
input limits. [`isotrip-model`](isotrip-model/src/lib.rs) uses them to
compare RDF datasets and [verify logical units](../integrations/README.md#logical-units).
[`isotrip-gpd`](isotrip-gpd/src/lib.rs) checks the
[typed mapping](../spec/datatypes/README.md) for JSON and CSV.
[`isotrip-wire`](isotrip-wire/src/lib.rs) verifies physical envelopes,
resolves priors and processes [RDF](#rdf-bodies) and [asset](#asset-bodies) records.
[`isotrip-radio`](isotrip-radio/README.md) packs and validates field datagrams.
See the [build instructions](../README.md#build-and-check-the-rust-library).

[`isotrip`](isotrip/src/lib.rs) exposes the
[operation API](../docs/capabilities/README.md). Use
[`isotrip-rdf`](isotrip-rdf/src/lib.rs) for native RDF and
[`isotrip-columnar`](isotrip-columnar/src/lib.rs) for Arrow IPC, Parquet
and delimited operations. [`isotrip-format`](isotrip-format/src/lib.rs)
compiles and pins the structural definitions and mappings. Neither package
depends on the RDF model. [`isotrip-octets`](isotrip-octets/src/lib.rs) runs
the operations of the models of opaque octets and of lines: the whole extent,
a sequence of gzip members and UTF-8 text as ordered lines. It names nothing
of the RDF model either. [`isotrip-matrix`](isotrip-matrix/src/lib.rs)
checks rectangular text, writes named records and restores the original
spelling from a witness. [`isotrip-tree`](isotrip-tree/src/lib.rs) reads,
writes and edits ordered trees without RDF. [`isotrip-json`](isotrip-json/SPEC.md)
binds their occurrences to the RDF byte cover. [`isotrip-parts`](isotrip-parts/src/lib.rs)
reads nested parts and decodes their bodies without RDF. [`isotrip-mime`](isotrip-mime/SPEC.md)
projects and verifies the exact byte cover. [`isotrip-outline`](isotrip-outline/src/lib.rs)
reads block spans and ordered lines, checks typed edits and authors new
lines without RDF. [`isotrip-markdown`](isotrip-markdown/SPEC.md) and
[`isotrip-org`](isotrip-org/SPEC.md) project and verify these readings.
[`isotrip-profile`](isotrip-profile/src/lib.rs)
checks optional interpretations. [`isotrip-exchange`](isotrip-exchange/src/lib.rs)
compares profiled tables and verifies losses using the operations that
the host supplies.

Use [`isotrip-convert`](isotrip-convert/src/lib.rs) for
[document and dataset conversions](../integrations/README.md#document-conversion).
It shares the [loss registry](isotrip-ledger/src/lib.rs) and the
[Rust value model](isotrip-value/src/lib.rs) with its consumers.
The host registers the physical directions of each typed alias. An input
can supply its own structural schema. A profile adds an interpretation
when the caller requests one. The remaining format choices are listed in
the [register](../docs/architecture/format-register/README.md).
The document engine evaluates the
[supplied bindings](../docs/capabilities/README.md#supplied-bindings) of a
mapping with the `PurRDF` SPARQL evaluator, which is not a reasoner.
[`isotrip-rdfs`](isotrip-rdfs/src/lib.rs) adds
[RDFS inference for field mappings](../docs/capabilities/README.md#field-mappings).
Ordinary conversion does not depend on it or on a reasoner.

[`isotrip-value`](isotrip-value/src/lib.rs) defines the typed model and
[`isotrip-derive`](isotrip-derive/src/lib.rs) derives its mappings.
The [event binding](isotrip-tree/src/events.rs) runs declared mappings over
[`isotrip-events`](isotrip-events/src/lib.rs) without the RDF model.
The [document binding](isotrip-tree/src/documents.rs) reads and writes
TOML and YAML application values. [TOML](isotrip-toml/src/lib.rs) and
[YAML](isotrip-yaml/src/lib.rs) project those source occurrences to
datasets and verify exact reconstruction.

Arrows point from each workspace member to its direct dependencies within
the workspace. The radio field codec stands alone.

```mermaid
flowchart TD
    API[isotrip] --> Exchange[isotrip-exchange]
    RDFS[isotrip-rdfs] --> Convert
    API --> Convert[isotrip-convert]
    Convert --> Ledger[isotrip-ledger]
    Convert --> Octets[isotrip-octets]
    Convert --> Wire & RDF & Model & Value & Profile
    Convert --> JSON[isotrip-json]
    Convert --> TOML[isotrip-toml]
    Convert --> YAML[isotrip-yaml]
    Convert --> Markdown[isotrip-markdown]
    Convert --> Org[isotrip-org]
    Convert --> MIME[isotrip-mime]
    API & Convert & MIME --> Parts[isotrip-parts]
    API & Convert & Markdown & Org --> Outline[isotrip-outline]
    Parts & MIME --> Format
    API & Convert & Model & Wire --> Matrix[isotrip-matrix]
    Matrix --> Format
    API & Convert & Model & Wire & JSON & TOML & YAML --> Tree[isotrip-tree]
    Tree --> Core & Format
    JSON & TOML & YAML --> Format
    Tree & Format --> Events[isotrip-events]
    Tree & Events --> Value[isotrip-value]
    Value --> Derive[isotrip-derive]
    API --> Wire[isotrip-wire]
    API --> RDF[isotrip-rdf]
    API --> Columnar[isotrip-columnar]
    API --> Octets
    API --> Profile[isotrip-profile]
    API --> Model[isotrip-model]
    API & Exchange & Convert & Ledger & Profile & Columnar --> Format[isotrip-format]
    Format --> Core & Value
    Octets --> Format & Core
    Exchange --> Profile & RDF & Model & Core
    Columnar --> Core
    RDF --> Model & Value
    Wire --> Model & Core
    Profile --> Model & GPD & Core
    Model --> GPD[isotrip-gpd]
    Model --> Core[isotrip-core]
    GPD --> Core
    Radio[isotrip-radio]
```

## Boundaries

| Component | Owns | Boundary test |
| --- | --- | --- |
| Core | Identifiers, ranges, budgets, cancellation and diagnostics | Reject arithmetic overflow before allocation |
| GPD | Exact domains, constructors, bounds and typed comparisons | Refuse an inexact rescaling |
| Model and profiles | Logical units, views, interpretations, type bindings and ownership | Reject an altered generated graph with a matching source digest |
| Fidelity and ledger | Requests, equalities, recovery obligations and feature accounting | Retain the originating loss across repacking |
| Adapters and mapping | Native syntax and the explicit forward and return functions | Distinguish matrix equality from source equality |
| Wire | Framing, dictionaries, vectors, Archive, Stream and Compact | Withhold commit on a missing terminator |
| Radio | Field encoding under admitted bounds | Check spare codes and leave outputs unchanged on failure |
| Planner | Feasibility and cost under declared permissions | Refuse an unauthorized fallback |
| Verifier | Reopened artifacts and inverse checks | Reject substitution in a new process without converter state |
| Library and CLI | Assembly, discovery and transaction orchestration | Report what the selected build actually supports |

Keep the [RDF integration](../integrations/README.md) free of a dependency
back from the dataset interface to the assembled library. Share validation
logic while keeping verifier inputs explicit. Report any shared code when
claiming independent evidence.

## Error inspection

Each error type that
implements an inspection trait reports a stable code and typed fields
through a borrowed visitor, without a rendered message. `isotrip-ledger`
implements the `StructuredError` trait of `thin-rust-error`. The typed
model, structural readers and source covers use the trait of
`purrdf-hash` because their errors hold PurRDF errors as causes and a
PurRDF 5 error implements only that trait. They move
together, once, when isotrip adopts PurRDF version 6. No package re-exports
an inspection trait of `thin-rust-error` or implements both.

## Binary framing

Use [`Decoder` and `Encoder`](isotrip-wire/src/fields.rs) for
[§3](../spec/protocol/isotrip-specification-0.3.md) octets, shortest
unsigned integers, little-endian words and length-prefixed bytes or text.
Pass the absolute offset of each borrowed range. Finish it to reject surplus
bytes. Discard the decoder on error. A failed encoder withholds staged bytes.
Use `hash` on ordered slices, `Hex` for lowercase bytes and unsigned integer
display for decimal identifiers.

Use [`decode`](isotrip-wire/src/read.rs) on a complete slice or `read` on
a finite transport that signals EOF. Select the mode explicitly. Supply a
trusted root, final chain or Compact commitment when available. Both paths
verify the physical integrity fields before returning. [`encode`](isotrip-wire/src/write.rs)
takes stored bodies and builds the directory, chain or commitment.
A Stream includes its final END record.

Set [`FrameLimits`](isotrip-wire/src/frame.rs) per operation. Count every
record including RESET and END. Charge the complete wire length on input
or output. Bound each raw length and their sum across resets. Limit the
Archive directory and declared Zstandard window separately. Compact also
enforces its fixed payload and raw limits. Charge logical scratch for
buffered transport bytes and record descriptors on read, or the temporary
directory on write. Borrowed input, fixed stack buffers, allocator overhead
and spare capacity are outside that count.

### Compression and priors

[`unpack`](isotrip-wire/src/payload.rs) checks the same physical envelope,
then decompresses each record or Compact body. Supply an empty
`PriorStore` for self-contained processing. For dependent input, authorize
each package by its complete identifier. The reader verifies the exact
bytes, exposes the identifier and term prelude and clears the active
history at RESET. Pass every prelude to the restricted dictionary reader,
including when the compression dictionary is empty.

The per-record limit also applies to each external package. Each use
charges its size to the raw total in addition to the reference record.
Scratch covers both record tables, all retained decompressed bytes and
one active decoder. Budget the raw dictionary copy, three windows
and 2 MiB for block and entropy buffers. The decoder checks its reported
workspace per block. Its window ceiling is 128 MiB or the caller's
smaller limit. Caller-owned packages and wire input remain borrowed.

The [payload cases](isotrip-wire/src/tests.rs) include two frames
produced by libzstd 1.6.0 with content checksums, one using raw history.
They check decompression and dependency handling. Validate record
sequences, term and asset bodies and the logical unit separately before
commit. These checks alone do not qualify a full binary role.

## RDF bodies

Use one [`RdfReader`](isotrip-wire/src/rdf/mod.rs) per unit. Pass each
complete uncompressed body and its starting offset to `append`. It consumes
the previous state. Only `finish` returns a dataset. Use `RdfBody::Prelude`
for the restricted dictionary inside a resolved prior, before any ordinary
body. Append DICT and GRAPH bodies separately or use BATCH for the combined
dictionary, declarations and four vectors. A dictionary always starts with
an empty IRI prefix. Call `reset` at the start of another epoch to clear
wire IDs while retaining quads, graph names and unit blank identities.

For a single Compact Rows body use `decode_rows`. Use
[`encode_rows`](isotrip-wire/src/rdf/write.rs) with `RowLayout::Rows` or
`RowLayout::Batch` for a self-contained body. It selects only terms reachable
from graph declarations and assertions, including annotations and reifiers.
Apply both Compact ceilings at the envelope boundary. Strip or add the
selector outside the body operations. These functions do not validate
record order, decompress data or assemble assets.

Set `BodyLimits` separately from physical limits. Count each field read or
write as in the field API and charge every decoded vector element, including
constants. Bound active wire slots, triple depth and individual vector
lengths. Count explicit graph declarations and rows before deduplication.
Charge each term and its expanded text at every occurrence, including
literal datatypes and repeated references inside quoted triples. Count
blank keys in decimal. Only the active slot count resets between epochs.
The memory ceiling covers native dataset construction and freezing,
wire IDs, reconstructed prefixes, datatype copies and vector buffers.
Caller-owned input, fixed state, short integer formatting, diagnostic
wrappers, allocator overhead and encoded output are separate. The field
byte limit bounds encoded output.

Run `cargo test --locked --release -p isotrip-wire --lib rdf::` for focused
[body checks](isotrip-wire/src/rdf/tests.rs). They compare both layouts with
the [reference Compact fixtures](../reference/isotrip-0.3/wire-00-02/compact/),
including exact one-quad bytes and RDF dataset comparison for nested terms.

## Asset bodies

Pass the entire contiguous asset section of an Archive or Stream to
[`isotrip_wire::assets::decode`](isotrip-wire/src/assets.rs) after
verifying the envelope, decompressing each record and checking its length.
Provide the first record ordinal and a diagnostic byte origin per body.
For raw bodies use the absolute payload offset. A position within a
decompressed body identifies a decoded byte. It cannot locate that byte
in the compressed representation.

The result contains the original [assets](isotrip-model/src/unit.rs)
in key order. ASSET and TABLE each supply one source. A MAP and all its
parts supply one source, even when a CSV mixes PART and TABLEPART. The
decoder checks boundaries, counts and digests and independently reparses
each reconstructed TABLE. Use the returned MAP index for zero-based byte
spans, CSV rows and cells or document lines. Slice text only at verified
UTF-8 boundaries. The index requires complete reconstruction.

Submit the full sequence and explicit dataset to `Unit::attach` before
use. Unit admission checks JSON, bindings and graph ownership. Call
`assets::encode` on each admitted asset to emit a plain ASSET body under
the same key. Compression and record framing remain separate operations.

Set `AssetLimits` for the complete section. Bound body count and bytes,
asset count and combined source and media bytes, total parts and total CSV
cells. Scratch covers retained asset and MAP descriptors and cumulative
part offsets. Each TABLE temporarily adds a cell descriptor per field.
The text matrix visitor uses the remaining scratch for its largest
field that needs unescaping. Input slices, allocator overhead, spare
capacity and a single decimal prediction of at most 275 bytes are outside
that count. Logical unit processing uses its own budget.

## Deployment

A full distribution assembles all qualified adapters. A selected build
omits unused adapters and exposes its resulting capabilities. Features
cannot change the meaning of a retained operation. Keep the field path
usable without a host allocator or operating system. See the
[embedded boundary](../embedded/README.md) for the standalone option.

## Complete binary files

Use [`Reader::open`](isotrip-wire/src/file.rs) on a standalone file or
`Reader::receive` on a finite transport. Select Archive, Stream or Compact
and supply an optional trusted commitment, the authorized prior store
and any required external schema pins. Both operations withhold the unit
until the complete envelope, record order, RDF, sources and bindings pass.
The result includes the checked commitment, used external package IDs and
MAP locations. Diagnostics inside compressed content identify the stored
body origin. A logical check without a record location identifies the
admission boundary.

Set `FileLimits` for the frame, RDF, assets, unit and comparison. Check
`reservation()` against `workspace` before choosing ceilings. The logical
byte reservation combines these budgets with descriptor and staging space.
It excludes caller inputs, stack buffers, allocator overhead and spare
capacity. Use an independent process memory limit for resident memory.

Call [`write_unit`](isotrip-wire/src/file/output.rs) for self-contained
Archive, Stream or Compact Rows. The writer stages and reopens the exact
output and compares complete units. Compact refuses assets. No automatic
mode change occurs. To request the separate Archive `predicate-1` checks,
set `predicate` and bind the [index](isotrip-wire/src/rdf/index.rs) to
the verified root with `at_root`. Keep numeric IDs within that view.

### Binary qualification

Run `cargo test --locked --release -p isotrip-wire --lib` for the bounded
checks. For the larger cases install Node 24 or later and run
`RUSTFLAGS=-Dwarnings cargo run --locked --release -p isotrip-wire --example binary`
from the root. The [qualification runner](isotrip-wire/examples/binary.rs)
defines the exact ceilings, including 32 MiB wire, 64 MiB raw total,
150,000 records and a 6 GiB logical reservation ceiling.

The standalone checks cover the applicable parts of
[binary B01–B11 and B14](../spec/protocol/isotrip-specification-0.3.md).
The runner requires all 137 manifest outcomes, including 46 admissions
and 91 expected refusals. It compares counts on admission and codes on
refusal. The [independent Node reader](../conformance/binary.mjs) compares
13 blank-free outputs with their originals. Three additional large files
exercise page unions and mapped cells. The GMEOW check reads 25,171 rows,
selects 24 failures and compares the five joined and 16 rule IRIs with
the independent expectations. These checks share the frozen kit. They
do not establish a second complete implementation or qualify sequence,
range, HTTP, storage optimization or negotiated conversion roles.

On x86_64 Linux with rustc 1.103.0-nightly and Node 27.0.0-alpha.0.4.0,
all 137 discovered read cases applied and ran. All expected outcomes
matched with no additional resource refusals, failures or skips.
The 13 writes, three large cases and one numeric case all passed.
The write cases reuse manifest sources. Count them separately by role.
