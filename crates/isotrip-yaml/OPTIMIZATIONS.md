<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-yaml`

## Automatic

`analyze` reads the YAML syntax stream and orders scalar and alias spans to
build a byte cover. `Document::cover_spans` borrows the resulting partition.

## Opt-in

Choose `Bounds` for syntax, partition size, statement count, payload bytes,
projection storage and decoding. The profile identity includes these ceilings.

## Maximum throughput

Reuse the analyzed document for span inspection and `project`. Calling
`encode` on the same source repeats the syntax and partition work.

## Minimum memory

Limit both `max_cover_spans` and `max_partition_bytes`. The partition step
holds the sorted raw spans while building the complete cover, including the
gaps.

## Trade-offs

Small tokens can create many spans. RDF projection also charges lexical and
IRI bytes before deduplication. A successful syntax read alone gives no
assurance that projection will fit.
