<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-model`

## Automatic

`Unit::attach` shares the frozen explicit dataset with the expanded view when
there are no generated graph names. `units_equal` checks ordered assets first
and can reject a mismatch before dataset labelling. `datasets_equal` reads
the rows of each input once, through canonical labelling, and builds no
dataset from either input. Its working state is the labelling's: for each
side, the interned constants and lines and the canonical line sequence.

## Opt-in

Call `Unit::validate` to check admission without keeping a combined view. Use
`Unit::lift` when the supplied dataset already includes the generated graphs
and their ownership needs verification. It generates the graphs once, takes
the explicit dataset out of the supplied one and builds the expanded view
again from both. While it verifies, it holds the supplied dataset, the
generated graphs and the explicit dataset; while it builds, it holds the
generated graphs, the explicit dataset and the new expansion. A caller that
keeps the supplied dataset holds it as well. Prefer `Unit::attach` when the
explicit dataset is at hand. For an explicit dataset with reifier or
annotation rows and at least one asset, `Unit::attach` also sorts the
identifiers of its rows once, 16 bytes for each row. `Unit::lift` takes its
explicit dataset as ordinary rows only and sorts nothing.

## Maximum throughput

Retain the admitted unit and borrow `explicit()`, `expanded()`, `assets()` or
`typed()` for repeated queries. Attaching the same sources again repeats
profile generation.

## Minimum memory

Set `ComparisonLimits` for both inputs together. Budget for repeated term
visits, canonical line bytes and labelling work. Validation still produces
temporary facts.

## Trade-offs

Dataset equality alone omits asset ordering and spelling. Use `units_equal`
for complete units. A cancelled or exhausted comparison returns an error and
supplies no equality verdict.
