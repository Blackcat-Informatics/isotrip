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
text.

## Opt-in

Select `View::Explicit` for the independent overlay or `View::Expanded` to
include generated graphs. Request capture in `Adapter::import` when original
source spelling must survive. Call `Adapter::freeze` only for an operation
that needs a resident dataset, and keep its result for later uses of the
same view.

## Maximum throughput

Read once and reuse the snapshot for each required syntax. Select TriG when
empty named graphs matter. N-Quads cannot carry them, and Turtle and N-Triples
require the default graph alone.

## Minimum memory

Skip source capture when dataset semantics suffice. Budget separately for
parser memory, model admission, staged bytes and comparison with the reopened
target. The output limit also bounds the verification read.

## Trade-offs

The input and verification datasets can coexist. A write from a view also
holds the serializer's model of the view until serialization ends, then the
labelling state of both comparison sides: their constants and canonical
lines. The serializer reserves table capacity for every term the view
reports, including terms that no row of a selection reaches. This cost protects the
selected dataset. Check `Product::exclusions` for source bytes, assets or an
alternate view outside the comparison.
