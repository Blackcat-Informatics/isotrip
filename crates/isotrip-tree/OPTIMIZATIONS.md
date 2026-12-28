<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-tree`

## Automatic

`Binding::read` borrows the source. Each occurrence keeps its parent,
ordinal and span. The reader checks the cumulative length of the paths
before reserving space for each one. It builds a separate index of member
names only if the definition or the receiver refuses repeated names.

## Opt-in

Compile a `Binding` for the selected definition and the local ceilings.
Use `Tree::item` for decoded text or inspect `Tree::values` for spans and
container sizes. For table assignments and streams, compile a
`documents::Binding`. Its typed table reads skip the statement and
key lists. A stream can borrow an unescaped scalar from the source.
Structural reads need no RDF projection.

## Maximum throughput

Reuse the binding across documents. Send disjoint changes in one edit.
The editor resolves them against one occurrence index, sorts their ranges
and copies each unchanged run once. It reads the complete product before
returning it.

## Minimum memory

Bound the number of occurrences with `Values` and the total path text
with `Scratch`. Keep the original source alive for the lifetime of the
tree. Release that tree before building a second index. The editor does
this before it reopens the product.

## Trade-offs

A path repeats each ancestor name. Deep nesting can exhaust `Scratch`
on a small input. Object selection must check for another member with
the same decoded name. `Work` bounds the visits across the scans and
the selections of one edit.
