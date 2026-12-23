<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Interchange architecture

The foundation is a **computable specification**. A publisher should be able
to describe a structured format that the reader has never encountered.
A reader with the required codec and reasoning capabilities should then be
able to identify the values, interpret their meaning, explain which claims
follow and predict what would change in another representation.

The [working drafts](../../spec/README.md) define the contract. The
[reference kit](../../reference/README.md) supplies fixed examples.
Follow the [Rust workspace](../../crates/README.md) from the profile
compiler through [exchange and verification](../capabilities/README.md).

## From a declaration to an exchange

```mermaid
flowchart TD
    P[Published profile and pinned dependencies] --> D[Declared interpretation]
    S[Source bytes] --> A[Adapter]
    A --> V[Logical view]
    D --> V
    D --> L[Contract ledger]
    V --> Q[Plan and projected ledger]
    L --> Q
    R[Request and permissions] --> Q
    Q --> T[Stage target and witnesses]
    T --> C[Check forward and return comparisons]
    C --> E[Commit products, report and realized ledger]
    E --> I[Independent verifier]
    R --> I
    S --> I
```

For a satellite product, a decimal encodes a number. A binding identifies
the quantity, unit, measurement method and frame. An assertion about a
model run needs its own provenance. The [climate case](../../examples/climate.md)
shows why retaining every digit can still leave a question unanswerable.

## Logical and physical identity

[Profile U](../../spec/fidelity/isotrip-fidelity-0.3.md) defines a unit
`(D, A)`. The explicit view is the RDF 1.2 dataset D. A is an ordered
sequence of assets with exact bytes, media and profiles. The expanded view
adds each profile's complete generated named graphs. Recompute those graphs
and check ownership before eliding them. A digest alone cannot reconstruct
the source or validate a supplied expansion.

Allow a validated archive, an asset-backed view and a resident dataset to
serve the same logical reads. Use local integer IDs for joins and resolve
terms when needed. Check equivalence at the declared boundary. Two encodings
can agree under unit equality while differing under wire equality. A direct
native conversion can implement its specified projection without constructing
a graph. The [RDF integration](../../integrations/README.md) defines the
checks for implementations that expose one.

## Repository map

| Responsibility | Where to work | Evidence to look for |
| --- | --- | --- |
| Standard and future design | [Specifications](../../spec/README.md) | Edition, section, role and distinguishing case |
| Domain interpretation | [Published profiles](../../profiles/README.md) | Dependencies, bindings, restrictions and rights to reuse |
| Planning and exchange | [Capabilities](../capabilities/README.md) | Request, stage boundaries and verified result |
| Shared implementation | [Rust](../../crates/README.md), [adapters](../../adapters/README.md), [integrations](../../integrations/README.md) | Public consumer and comparison at each boundary |
| Deployment | [Bindings](../../bindings/README.md), [embedded](../../embedded/README.md) | Observable behavior for each build and host |
| Qualification | [Conformance](../../conformance/README.md), [vectors](../../vectors/README.md), [benchmarks](../../benchmarks/README.md) | Repeatable results with stated scope |
| Interpretation and reproduction | [Examples](../../examples/README.md), [reference](../../reference/README.md) | Expected answers and immutable inputs |
| Input safety | [Threat model](../THREAT-MODEL.md) | Resource limits, trust assumptions and refusal boundaries |
