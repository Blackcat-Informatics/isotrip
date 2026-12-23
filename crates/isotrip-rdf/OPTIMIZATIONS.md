<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-rdf`

## Automatic

`Adapter::read` accepts a borrowed `Source` and returns a shared frozen
dataset. `Adapter::write` stages output, reads it in the target grammar and
compares datasets before releasing bytes.

## Opt-in

Select `View::Explicit` for the independent overlay or `View::Expanded` to
include generated graphs. Request capture in `Adapter::import` when original
source spelling must survive.

## Maximum throughput

Read once and reuse the snapshot for each required syntax. Select TriG when
empty named graphs matter. N-Quads cannot carry them, and Turtle and N-Triples
require the default graph alone.

## Minimum memory

Skip source capture when dataset semantics suffice. Budget separately for
parser memory, model admission, staged bytes and comparison with the reopened
target. The output limit also bounds the verification read.

## Trade-offs

The input and verification datasets can coexist. This cost protects the
selected dataset. Check `Product::exclusions` for source bytes, assets or an
alternate view outside the comparison.
