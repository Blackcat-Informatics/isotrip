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

## Foundations

Two rules bound every design in this repository. A change that cannot keep
them states the conflict before it is written.

### The typed model stands alone

The typed model and its derive are usable without RDF. A program that reads
its settings from a TOML file into a derived structure needs the model, the
derive and that one format. It needs no RDF and no PurRDF package.

**Reason.** Most programs that read and write structured files hold no
graph. A model that brings a graph library with it is not chosen by them,
and the account of what a conversion loses then reaches only the programs
that already use RDF.

**Test.** Take a program that depends on [`isotrip-value`](../../crates/isotrip-value/src/lib.rs),
[`isotrip-derive`](../../crates/isotrip-derive/src/lib.rs) and one format.
The rule holds when the resolved dependencies of that program name no
PurRDF package and the program reads and writes its file.

**Present state.** The rule is met in part. The typed reading and writing
of TOML is the module `toml` of `isotrip-value`, beside `json` and `yaml`.
The example program [`settings`](../../crates/isotrip-value/examples/settings.rs)
derives a settings structure with nested defaults, reads it from a TOML file
and writes it back. Its resolved dependencies name the three PurRDF packages
of `isotrip-value` and no RDF model. `python3 -B tools/check.py workspace`
lists them and refuses any other PurRDF package, so a new one fails the
check.

| Package | PurRDF packages among its resolved dependencies | What it takes from them |
| --- | --- | --- |
| `isotrip-derive` | `purrdf-hash` | one hexadecimal helper |
| `isotrip-value` | `purrdf-hash`, `purrdf-lex`, `purrdf-xsd` | error inspection, hexadecimal text, BLAKE3 digests with their domains and frames, and macros; storage accounting, byte scanning and the lexical rules of the text formats; one integer helper and the RFC 3339 rules of the TOML dates and times |
| `isotrip-toml`, `isotrip-json`, `isotrip-yaml` | those three and `purrdf-cdt`, `purrdf-core`, `purrdf-deflate`, `purrdf-events`, `purrdf-iri`, `purrdf-regex`, `purrdf-stack` | the RDF model, for the conversion of a document to a dataset |

`isotrip-toml` converts a TOML document to a dataset with the parser and the
syntax nodes of `isotrip_value::toml`. It also keeps the edit path, whose
documents carry a content digest of the RDF model.

The rule is met when both of these hold:

1. The helpers that the model and the derive take from PurRDF come from
   packages that hold no RDF, or are part of the model.
2. The typed reading and writing of each format stands in a package, or
   behind a boundary, that knows nothing of datasets and whose resolved
   dependencies name no PurRDF package. The conversion of a document to a
   dataset builds on it, in a package that depends on the RDF model.

The second condition holds for JSON, YAML and TOML apart from the three
helper packages of the first. The first condition is open: each helper
moves into a package without RDF, or into the model.

### isotrip owns the model, the derive and the account of loss

isotrip owns three things: the typed model, its derive and the account of
what a conversion loses. The basic readers and writers of JSON, TOML and
YAML belong in `thin-rust`, and isotrip uses them from there once they
exist.

**Reason.** A reader of a format is a general part that many programs need
without a model or a ledger. One home for it gives one implementation to
correct and to measure. isotrip then spends its work on what no general
library does: stating what a structure means, and proving what a change of
format kept.

**Present state.** isotrip has its own readers and writers today: the JSON,
YAML, TOML, XML and CBOR modules of `isotrip-value`, and the document
packages `isotrip-json`, `isotrip-toml` and `isotrip-yaml`. isotrip adds no new
general reader or writer of its own, and it moves to the `thin-rust` reader
of a format when that reader is published.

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
