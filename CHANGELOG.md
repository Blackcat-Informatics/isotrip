<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Changelog

## Unreleased packages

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
- [Blank node labels](docs/capabilities/README.md#blank-node-labels-in-rdf-text)
  in RDF text change. `Adapter::write`, and so `Adapter::export`,
  `Adapter::transcode` and every `Engine` export to Turtle, `TriG`,
  N-Triples or N-Quads, writes each blank node as `_:N`, where `N` is the
  key that an Archive of this writer gives the node: its rank among the
  terms of the Archive dictionary. For a unit, under either selection, that
  is the key in the Archive of its explicit dataset, which the witness of a
  product holds. A source label such as `_:b1` no longer reaches the output.
  A unit read from an Archive of this writer holds each node under the label
  of its key and writes that label again, while a unit read from an Archive
  that numbers its nodes otherwise writes the rank of each node. Reifier and
  annotation rows are written as ordinary rows, as an Archive carries them,
  and the assertion and mapped exports to CSV and JSON read every row family
  once, in the order of the Archive writer. A unit read from RDF text and
  the unit read from its Archive write the same bytes, so `Engine::recover`
  and `Engine::recover_mapped` accept a product whose source labelled its
  blank nodes or holds reifiers. Capture the source bytes to keep their
  spelling. When a native RDF product carries a witness,
  `Engine::export_view` freezes the carrier and writes the text of the
  frozen unit. A composite literal that spells a blank label inside its
  lexical form keeps that spelling, so the label no longer names the node.
  `isotrip_model` exports `canonical_integer`, `datatype_is_implied` and
  `unit_blank_label`, which the Archive writer and reader share with the
  text writers.
- An Archive of a dataset with reifiers or annotations holds the set of its
  rows in the order of a frozen dataset, by subject, predicate, object and
  graph identifier, so the unit read back writes the same Archive.
  `Unit::attach` transfers the terms of such a dataset into its expansion in
  the same row order. The earlier writer emitted the ordinary rows, then the
  reifiers, then the annotations, each row once at its first occurrence.
  Where that order differs from the sorted one, as when a reifier row sorts
  before an ordinary row, the Archive has new bytes and a new root;
  elsewhere its bytes are unchanged. An Archive of a dataset without
  reifiers or annotations keeps its bytes, the wire edition stays 0.3 and
  every Archive written before still reads.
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
