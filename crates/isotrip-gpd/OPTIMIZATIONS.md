<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-gpd`

## Automatic

Digit checks use the `purrdf-lex` byte classifier. The engine uses exact
integers and rationals and shares one budget across parsing, typed values,
rendering and inverse checks.

## Opt-in

Select `Bounds::digits` per numeric component and `Bounds::depth` for
declarations. The depth includes the root and is capped at 64. Set the item
and byte budget separately.

## Maximum throughput

Keep `Typed` after admission. Borrow `outward()` for the value and
`declaration()` for repeated domain queries. `Declaration::at` follows a field
path without parsing the declaration text again.

## Minimum memory

Pass already validated rectangular CSV records to `Engine::from_records` for
required atomic record fields. It reads each cell in place, so decoded records
need no owned copy of their cells. Include the decoded rows and owned typed
records in the memory estimate.

## Trade-offs

`write_view` includes the declaration and its pin. `representative` emits JSON
and reapplies the mapping to check the inverse. Original source spelling needs
a separate witness.
