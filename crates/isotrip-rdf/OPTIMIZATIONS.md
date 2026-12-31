<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-rdf`

## Automatic

`Adapter::read` accepts a borrowed `Source` and returns a shared frozen
dataset. `Adapter::write` stages output, reads it in the target grammar and
compares datasets before releasing bytes. It takes any `FallibleDatasetView`,
so a pack reader or a composite is written without a frozen copy.

Admission walks the rows once and resolves each distinct term the first time
a row reaches it. It keeps one map entry for each reached term and no term
text. When admission meets a blank node, `Adapter::write` walks the view once
more to number its blank nodes as an Archive would, and the serializer reads
the view through those keys. `Adapter::export` of an expanded selection
numbers the explicit dataset of the unit instead and finds each node there by
its label and scope. A view with reifier or annotation rows is read once more
to list those that no ordinary row repeats, and the serializer reads them as
ordinary rows. A view with neither reaches the serializer unchanged.

## Opt-in

Select `View::Explicit` for the independent overlay or `View::Expanded` to
include generated graphs. Request capture in `Adapter::import` when original
source spelling must survive. Call `Adapter::freeze` only for an operation
that needs a resident dataset, and keep its result for later uses of the
same view.

Enable the feature `definition` only in a program that publishes stored
definitions from graphs. It adds no dependency. A program that reads portable
definitions leaves it off.

## Maximum throughput

Read once and reuse the snapshot for each required syntax. Select TriG when
empty named graphs matter. N-Quads cannot carry them, and Turtle and N-Triples
require the default graph alone.

## Minimum memory

Skip source capture when dataset semantics suffice. Budget separately for
parser memory, model admission, staged bytes and comparison with the reopened
target. The output limit also bounds the verification read. The numbering
walk holds one table entry for each term that an Archive dictionary holds:
for a four-byte identifier, at most 31 bytes for each term while the table
doubles. It then keeps 16 bytes for each blank node until the serializer
ends. The list of reifier and annotation rows takes 16 bytes for each such row,
at most 48 bytes while it doubles.

## Trade-offs

The input and verification datasets can coexist. A write from a view also
holds the serializer's model of the view until serialization ends, then the
labelling state of both comparison sides: their constants and canonical
lines. The serializer reserves table capacity for every term the view
reports, including terms that no row of a selection reaches. This cost protects the
selected dataset. Check `Product::exclusions` for source bytes, assets or an
alternate view outside the comparison. Blank nodes are written under their
Archive keys, so a source label does not reach the output. Capture the source
with `Adapter::import` when its spelling must survive.
