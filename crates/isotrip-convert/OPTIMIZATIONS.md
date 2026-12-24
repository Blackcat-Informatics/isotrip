<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-convert`

## Automatic

Unencoded input stays borrowed during endpoint decoding. CSV verification
compares each reopened record with the expected row. JSON projection borrows
field names and values for encoding. Verified steps can share the same ledger
entries. A conversion between two typed files decodes the input once and
writes the target from its rows without an intermediate CSV or JSON
document. It builds the recovery archive only when the preset includes
one.

## Opt-in

Use `Engine::dataset` for an existing frozen RDF snapshot. Use
`Engine::mapped` with a field correspondence for one row per subject and
graph. A repeated value without an aggregation policy is refused. Exact and
bound predicates resolve without a reasoner. Supply a `Semantics` only for
fields that need inference. Supply `Physical` functions and a binding
for each typed codec a request reads or writes.

## Maximum throughput

Reuse parsed endpoints and export a checked `Unit` to multiple targets.
`Engine::export` validates the unit for each call. A typed projection
rereads the physical source and checks the cached records before use. The
same typed format reopens the source once and returns its bytes. Another
typed format reopens the source, checks the cached records and writes the
new file from its rows.

## Minimum memory

Choose `Preset::Useful` when declared losses are acceptable and recovery
evidence is unnecessary. Inspect `Ledger::steps` without serializing the
report. Each gzip layer needs its own output buffer. A typed unit holds
the source file and its readable CSV. Its rows are released after
admission and decoded again for each export.

## Trade-offs

`Strict` refuses realized losses. `Sidecar` adds an archive when information
is lost. `Archive` always carries a witness. These choices affect recovery and
memory while preserving the ledger in each successful product.

Keeping the rows of a typed unit would avoid one decode for each export.
The unit keeps the source bytes instead, so each export checks the file
that it describes.
