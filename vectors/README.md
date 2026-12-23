<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Portable cases

A case gives independent implementations the same question. Bind its
identity to an immutable corpus revision and list the applicable edition,
role, direction, scope, limits, authorized dependencies and governing
[requirement](../spec/conformance/README.md).

Supply exact inputs or reproducible construction instructions. Record the
operation, expected comparisons, witnesses, final status and any expected
diagnostic location. Require exact output bytes only when the claim fixes
them. For a repack, two files may differ in compression while satisfying
unit equality.

Pair a positive example with a distinguishing failure. For instance, keep
the [CSV matrix](../examples/csv.md) fixed and substitute the shape witness.
The matrix comparison still passes while the promised recovery fails.

Publish expectations separately from [observations](../conformance/README.md).
Changing an expectation requires a new corpus revision and a review of
the affected claim. Keep frozen evidence reproducible.

## Profile U dataset cases

The [dataset manifest](dataset/1.0.0.toml) versions the corpus separately
from the library. Its `schema` selects the reader. Its `revision` identifies
one set of inputs, limits, probes and expectations. Retain old versions
and publish a new revision for a changed contract. Record the SHA-256 of
the manifest bytes alongside the revision when citing a run.

Read the sibling [case table](dataset/v1.tsv) only after verifying its
SHA-256 and row count against `inputs`. Split UTF-8 lines on literal tabs
without interpreting escapes. Each row names a case and supplies its
`equal` expectation (`true` or `false`) and two independent RDF 1.2 TriG
documents. Parse each without a base IRI or network resolution. Compare
the resulting datasets under [Profile U §U.2](../spec/fidelity/isotrip-fidelity-0.3.md).
The direction is symmetric. Each pair gets fresh [comparison limits](../integrations/README.md).

Each `probe` reuses a row named by `input`, replaces only the listed
limits and optionally requests cancellation before comparison. Its
`expect` selects exactly one outcome.

| Outcome | Observation |
| --- | --- |
| `equal`, `unequal` | A completed comparison returns the corresponding boolean. |
| `refusal:E_LIMIT` | A configured resource bound prevents comparison. |
| `error:E_CANCEL` | Cancellation ends the operation without a verdict. |

The `ground_ntriples` list identifies documents that also parse as nonempty
ground N-Triples without triple terms. See the [observer procedure](../conformance/README.md)
for the limits of the independent comparison.

## Physical envelope cases

[Wire corpus 1.0.0](wire/1.0.0.tsv) covers standalone physical framing in
[binary edition 0.3](../spec/protocol/isotrip-specification-0.3.md), §§3–4,
6.1, 7 and 7.2. Each ASCII row has six tab-separated fields.

| Field | Meaning |
| --- | --- |
| Name | Unique case identifier within the revision |
| Mode | A for Archive, S for Stream, C for Compact |
| Result | `ok` for exact decoding and re-encoding, otherwise a §12 code |
| Offset | Zero-based wire byte of the failed field or first missing byte |
| Record | Zero-based R index when applicable |
| Data | Complete input in lowercase hexadecimal |

A dash means no position applies. Use a fresh operation with no prior or
external pin. Allow 16 records, 1,024 wire bytes, 128 raw bytes per record,
256 raw bytes total, a 128-byte window, a 256-byte directory and 1,024
scratch bytes. The cases test physical boundaries only.

Run `python3 -B -m unittest conformance.test_wire` to reconstruct the table
from [independent Python fixtures](../conformance/test_wire.py) using
`struct` and `hashlib`. Run `cargo test --locked --release -p isotrip-wire`
to check the Rust implementation against those bytes and diagnostics.
The fixtures supply independent encodings. They do not implement a second
reader. Preserve this table and assign a new revision to changed expectations.

## Typed interchange cases

[Datatype corpus 1.0.0](gpd/1.0.0.tsv) exercises
[Profile U §U.6](../spec/fidelity/isotrip-fidelity-0.3.md). Split each
UTF-8 line on literal tabs into six fields. Read the case name,
mathematics term suffix, exact schema text, native JSON, expected tree
or error code, and JSON representative. A dash marks an inapplicable
term or representative. Keep number tokens and schema whitespace intact.

For each positive case check both mathematical maps, the pinned
`gpd-values` document and reapplication of the representative. For each
negative case require the indicated refusal. Use fresh allowances of
10,000 item visits and 100,000 bytes per case with the
[default type limits](../spec/datatypes/README.md#rust-mapping).
Run `cargo test --locked --release -p isotrip-gpd -p isotrip-model`
for these cases and the CSV, binding and graph checks.
