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

[Revision 1](dataset/v1.tsv) compares the `left` and `right` columns as
separate RDF 1.2 TriG documents without a base IRI. Split each UTF-8 line
on literal tabs. Keep escapes for the TriG parser. The first column names
the case and `equal` gives the expected boolean under Profile U §U.2.

The [Rust checks](../crates/isotrip-model/src/tests.rs) use PurRDF for
both parsing and labelling. They allow 1,024 visits and 16,384 bytes
across the pair. Both sides share 65,536 bytes of canonical line weight
and 1,000,000 units of labelling credit. This is shared
implementation evidence for dataset equality only.
