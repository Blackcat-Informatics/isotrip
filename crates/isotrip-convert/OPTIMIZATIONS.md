<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-convert`

## Automatic

Unencoded input stays borrowed during endpoint decoding. CSV verification
compares each reopened record with the expected row. JSON projection borrows
field names and values for encoding. Verified steps can share the same ledger
entries.

## Opt-in

Use `Engine::dataset` for an existing frozen RDF snapshot. Carry a borrowed
view such as a pack reader in a `Carrier` and call `Engine::export_view`: a
native RDF target reads the view without a frozen copy unless its product
carries a witness. A witnessed product freezes the view first and writes the
text of the frozen unit, so that the text labels each blank node by its key in
the witness. Use `Engine::mapped` with a field correspondence for one row per
subject and graph. A repeated value without an aggregation policy is refused.
Exact and bound predicates resolve without a reasoner. Supply a `Semantics`
only for fields that need inference.

## Maximum throughput

Reuse parsed endpoints and export a checked `Unit` to multiple targets.
`Engine::export` validates the unit for each call. Reuse one `Carrier` for
the targets of a view: JSON, CSV, archive and witness targets share the unit
that the first of them freezes, and a later native RDF target reads that unit
instead of the view. A Parquet projection
rereads the physical source and checks the cached records before use.

## Minimum memory

Choose `Preset::Useful` when declared losses are acceptable and recovery
evidence is unnecessary. An RDF target of a carrier without assets freezes
nothing unless the preset is `Archive`. Inspect `Ledger::steps` without serializing the
report. Each gzip layer needs its own output buffer. A CSV or JSON assertion
export, and a mapped export, of a dataset with reifiers or annotations sorts the
identifiers of every row once, 16 bytes for each row, so that it reads the rows
in the order of the Archive writer.

## Trade-offs

`Strict` refuses realized losses. `Sidecar` adds an archive when information
is lost. `Archive` always carries a witness. These choices affect recovery and
memory while preserving the ledger in each successful product.
