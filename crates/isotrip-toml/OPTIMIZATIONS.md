<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-toml`

## Automatic

`analyze` builds a model borrowing the input. `Document::structure` yields
gaps between scalar spans as an iterator. `Document::digest` returns the
stored source digest.

## Opt-in

Give the `Profile` an `isotrip_tree::assignment::Bounds` for source bytes, node
count, nesting depth and model bytes. A file with many short keys can
consume substantial node storage.

## Maximum throughput

Inspect `nodes`, `keys` and `statements` on the same document. Call `project`
on that document when RDF is needed and share the returned `Arc` among
readers.

## Minimum memory

Consume structure ranges lazily. Keep only the selected scalar data if it
needs to outlive the original source and the parsed model.

## Trade-offs

Decoded keys and paths occupy memory even when the source is borrowed. Deep
dotted keys repeat path prefixes. Budget for the model separately from the
file size.
