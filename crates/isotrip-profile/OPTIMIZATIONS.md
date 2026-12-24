<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-profile`

## Automatic

`Profile::compile` resolves the pinned offline declarations, composes their
fields and compiles the checks and fact rules. `Profile::open` verifies the
read capability and source digest before projection.

## Opt-in

Choose registered directions, a vocabulary pin when required and per-quantity
ceilings in `Amounts`. Supply an independent source digest when one is
available. `Source::from_bytes` computes a digest of the given bytes.

## Maximum throughput

Reuse the profile while the selected root, authorized store, bindings,
vocabulary and limits stay fixed. Borrow projection fields, rows and facts
directly. The projected dataset is shared through an `Arc`.
`Projection::into_rows_and_dataset` releases the checked rows and the RDF
snapshot without copying them.

## Minimum memory

Inspect `Profile::charges` and `Projection::charges` separately. Bound cells
as well as rows since nulls and list items count. Bound assertions before RDF
set union. `Field::parse_cell` builds one cell from text without a
table.

## Trade-offs

A retained projection keeps rows, facts, assessments and its RDF snapshot.
`same_authority` checks identity only. Use `view_equal` for the semantic
comparison and evaluate evidence separately.
