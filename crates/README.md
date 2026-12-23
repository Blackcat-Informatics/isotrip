<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Rust workspace design

[`isotrip-core`](isotrip-core/src/lib.rs) supplies cancellation and shared
input limits. [`isotrip-model`](isotrip-model/src/lib.rs) uses them to
compare RDF datasets and [verify logical units](../integrations/README.md#logical-units).
[`isotrip-gpd`](isotrip-gpd/src/lib.rs) checks the
[typed mapping](../spec/datatypes/README.md) for JSON and CSV.
[`isotrip-wire`](isotrip-wire/src/lib.rs) verifies physical envelopes.
[`isotrip-radio`](isotrip-radio/README.md) packs and validates field datagrams.
See the [build instructions](../README.md#build-and-check-the-rust-library).

The diagram shows the intended library. Arrows point from each consumer
to the component it uses. The remaining components describe planned work.

```mermaid
flowchart TD
    CLI[CLI and host bindings] --> API[isotrip]
    API --> Planner
    API --> Verifier
    API --> Mapping
    API --> Wire
    API --> Radio
    Planner --> Mapping
    Verifier --> Mapping
    Verifier --> Wire
    Mapping --> Profiles
    Mapping --> Ledger
    Mapping --> Adapters
    Wire --> Profiles
    Profiles --> Model
    Profiles --> GPD
    Ledger --> Fidelity
    Fidelity --> Core
    Model --> Core
    Model --> RDF[PurRDF dataset interface]
    GPD --> Core
    Adapters --> Core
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

Framing covers stored bytes, including single Zstandard frame extents and
declared content sizes. A body processor must still resolve priors, decompress,
check decoded lengths and content checksums, validate record sequences and
interpret payloads before committing a unit. No full Binary Reader or Writer
claim follows from these [cases](../vectors/README.md#physical-envelope-cases).

## Deployment

A full distribution assembles all qualified adapters. A selected build
omits unused adapters and exposes its resulting capabilities. Features
cannot change the meaning of a retained operation. Keep the field path
usable without a host allocator or operating system. See the
[embedded boundary](../embedded/README.md) for the standalone option.
