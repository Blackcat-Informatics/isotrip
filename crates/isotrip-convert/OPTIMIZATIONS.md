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
the target carries. A conversion between two
typed files decodes the input once and writes the target from its rows without
an intermediate CSV or JSON document. It builds the recovery archive only when
the preset includes one.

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
Supply `Physical` functions and a binding for each typed codec a request reads
or writes.

## Maximum throughput

Prepare a mapping once with `Engine::prepare` or `Engine::prepare_supplied`
and run the plan with `Engine::execute` for each input. Preparation
validates the declaration, resolves the columns, runs a selected inference
and prepares each query once. A run reads the selected dataset twice: once
for the schema that `Prepared::check` compares, and once in Archive order,
through a lookup from each predicate to the columns that read it.
`Engine::mapped` prepares a plan for every call. A supplied plan also
evaluates each binding once, spells every assertion so that it can charge
each one, and validates the whole final match before it groups records. It
holds the whole answer of every binding, with the variables that no template
reads, until the output is written.

Reuse parsed endpoints and export a checked `Unit` to multiple targets.
`Engine::export` validates the unit for each call. Reuse one `Carrier` for
the targets of a view: JSON, CSV, archive and witness targets share the unit
that the first of them freezes, and a later native RDF target reads that unit
instead of the view. A typed projection
rereads the physical source and checks the cached records before use. The
same typed format reopens the source once and returns its bytes. Another
typed format reopens the source, checks the cached records and writes the
new file from its rows.

## Minimum memory

Choose `Preset::Useful` when declared losses are acceptable and recovery
evidence is unnecessary. An RDF target of a carrier without assets freezes
nothing unless the preset is `Archive`. Inspect `Ledger::steps` or `Ledger::counts`
without serializing the report. Each gzip layer needs its own output buffer, bounded by the
`Input`, `Decoded` and `Product` ceilings of the request. A CSV or
JSON assertion export, and a mapped export, of a dataset with reifiers or annotations
sorts the identifiers of every row once, 16 bytes for each row, so that it reads the
rows in the order of the Archive writer. A CSV or JSON export of a typed unit sorts
the rows of an overlay with reifiers or annotations in the same way.
A typed unit holds the source file and its readable CSV. Its rows are released
after admission and decoded again for each export.

## Trade-offs

`Strict` refuses realized losses. `Sidecar` adds an archive when information
is lost. `Archive` always carries a witness. These choices affect recovery and
memory while preserving the ledger in each successful product.

Keeping the rows of a typed unit would avoid one decode for each export.
The unit keeps the source bytes instead, so each export checks the file
that it describes.
