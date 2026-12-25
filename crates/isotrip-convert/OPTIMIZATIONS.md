<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-convert`

## Automatic

Unencoded input stays borrowed during endpoint decoding. CSV verification
compares each reopened record with the expected row. JSON projection borrows
field names and values for encoding. A projection gathers its occurrences
once while it builds the rows and predicts their counts with one entry for
each code. The writer reopens the table and reads every source cell against
it; the gathered occurrences become the observation only when no cell is
missing. A step without a witness shares its observed entries with what
remains after recovery, and the JSON report writes them once. A `Sidecar` witness relies on the archive writer's
own reopen and comparison and is not read again. A native RDF target is read
back a second time only when its carrier holds assets, to count the assets
the target carries.

The JSON report holds one entry for each observed occurrence and grows with
the occurrences; the
[report size](../../docs/capabilities/README.md#report-size) table gives
measured sizes. The `transcode` host reply holds at most 64 MiB and answers
`E_LIMIT` when the report does not fit. The RDF report holds one entry for each code of each
record, so its size follows the steps and codes, not the occurrences.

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
nothing unless the preset is `Archive`. Inspect `Ledger::steps` or `Ledger::counts`
without serializing the report. Each gzip layer needs its own output buffer. A CSV or
JSON assertion export, and a mapped export, of a dataset with reifiers or annotations
sorts the identifiers of every row once, 16 bytes for each row, so that it reads the
rows in the order of the Archive writer. A CSV or JSON export of a Parquet unit sorts
the rows of an overlay with reifiers or annotations in the same way.

## Trade-offs

`Strict` refuses realized losses. `Sidecar` adds an archive when information
is lost. `Archive` always carries a witness. These choices affect recovery and
memory while preserving the ledger in each successful product.
