<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Rust workspace design

[`isotrip-core`](isotrip-core/src/lib.rs) supplies cancellation and shared
input limits. [`isotrip-model`](isotrip-model/src/lib.rs) uses them to
compare RDF datasets and [verify logical units](../integrations/README.md#logical-units).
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
    Radio --> Core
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

## Deployment

A full distribution assembles all qualified adapters. A selected build
omits unused adapters and exposes its resulting capabilities. Features
cannot change the meaning of a retained operation. Keep the field path
usable without a host allocator or operating system. See the
[embedded boundary](../embedded/README.md) for the standalone option.
