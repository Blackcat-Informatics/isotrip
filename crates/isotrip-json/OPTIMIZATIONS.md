<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-json`

## Automatic

`analyze` retains one entry per occurrence in preorder and borrows the input.
Each `Value` records its span, parent and ordinal. Equal member names can
share a pointer while keeping distinct occurrences.

## Opt-in

Select `Bounds` with explicit ceilings for input bytes, values, depth and
aggregate pointer bytes. These settings contribute to the profile identity.

## Maximum throughput

Traverse `Document::values` once and use `Value::size` for container counts.
Pass the analyzed document to `project` if RDF is also needed. `encode` starts
from the source again.

## Minimum memory

Read scalar spellings from the source with `Value::span`. Inspect gaps through
`Document::structure` without building a second JSON tree.

## Trade-offs

Each stored path includes its ancestors. Deep documents with long keys can
exhaust `max_pointer_bytes` before hitting the input ceiling. Index by
occurrence when duplicate names matter.
