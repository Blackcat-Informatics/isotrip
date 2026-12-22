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
