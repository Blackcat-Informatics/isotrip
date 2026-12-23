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
