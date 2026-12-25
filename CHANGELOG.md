<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Changelog

## Unreleased packages

- `isotrip-ledger` inspects its values through `thin-rust-error`. The loss
  types implement `thin_rust_error::StructuredError` in place of
  `purrdf_hash::error::StructuredError`, and the fields `iri` and `datatype`
  of a loss graph name and a loss term report the kind `Identifier` in place
  of `Iri`. Codes and field names do not change. The other packages keep the
  traits of `purrdf-hash` until isotrip adopts PurRDF version 6, so that each
  published package changes its error traits once. The tests and examples
  that count allocations use `thin-rust-alloc-probe` in place of
  `purrdf-alloc-probe`.
- [Field mappings](docs/capabilities/README.md#field-mappings) resolve exact
  and explicitly bound predicates without a reasoner. `correspond`, `mapped`
  and `recover_mapped` take a `Resolution` in place of a schema dataset.
  RDFS inference is opt-in through the `isotrip-rdfs` package, which closes a
  schema together with the documents that it imports.
- [Borrowed dataset views](docs/capabilities/README.md#borrowed-dataset-views)
  such as pack readers and composites export through `Engine::export_view`
  and `Engine::mapped_view` with a `Carrier`. `Engine::freeze` keeps one
  frozen unit in the carrier for every target that needs it. A native RDF
  target reads the view without a frozen copy until the carrier holds a
  unit, and then reads the unit. `Product` gains `exclusions` and
  `dependencies`, and `Unit::owned_graphs` names the graphs that the assets
  own. `Adapter::write` takes any `FallibleDatasetView`, `Adapter::freeze`
  and `Adapter::export_view` are added, and `isotrip_rdf::Error` gains
  `Read` for a failed view. A direct export builds no dataset of the input,
  and its peak is still above that of a freeze: the serializer's model, the
  output read back and the labelling state of each side of the comparison
  each hold the text for a time. For a pack view of 1,024 rows with
  1,048,576 bytes of literal text, a direct `TriG` export peaks at 8,274,589
  bytes and a freeze of the same view at 1,234,585 bytes.
- `datasets_equal` reads the rows of each input once, through canonical
  labelling, and builds no dataset from either input. For each side it holds
  the labelling state: the interned constants and lines and the canonical
  line sequence. `ComparisonError::InvalidProjection` is removed, and
  `isotrip_model` exports `Budget`.

## Edition 0.3 working draft

- The [binary protocol](spec/protocol/isotrip-specification-0.3.md)
  adds the Radio-1 datagram profile and the `predicate-1` layout. Existing
  valid 0.2 files keep wire revision `00 02` and need no rewriting.
- The [fidelity contract](spec/fidelity/isotrip-fidelity-0.3.md)
  defines recovery requirements and evidence for conversions, including
  direct exchanges between native formats.
- The [reference kit](reference/isotrip-0.3/README.md) includes a C99
  field codec, gateway examples, conversion checks and reproducible studies.
  It preserves the earlier wire laboratory for comparison.
