<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-ledger`

## Automatic

`LossProfile::builtin` borrows the shared registry. Runtime `record` appends
in occurrence order. `document_in` sorts references to the entries for
deterministic output. The document borrows each name and note and clones each
site, subject and detail list.

## Opt-in

Use `record_with_memory` to admit vector growth against a caller budget.
`append_with_memory` reserves room for a second ledger and moves its entries.
Account for the entries’ owned fields separately.

## Maximum throughput

Build an extended profile once when custom directions apply to many
conversions. Call `contract` once for each pair, since it copies the
names of the pair. Inspect `entries()` directly for counts and filters. Render the
versioned report once per destination format.

## Minimum memory

Use borrowed static codes, direction names and descriptions in `LossEntry`.
Keep the typed occurrence data until a human-readable line is needed. Each
`presentation()` creates a string.

## Trade-offs

Contract codes must be unique. Repeated runtime codes identify separate
occurrences and can have different sites or subjects. Deduplicating them loses
evidence. Canonical output also needs ordering space and the complete JSON
string.
