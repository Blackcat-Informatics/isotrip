<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-markdown`

## Automatic

`analyze` builds sections, units and citations over the original text.
`Unit::quote` and the context in `Unit::anchor` borrow their text from that
source.

## Opt-in

Use `analyze_with_limits` for bounded parsing. Set the profile chunk size and
overlap to match the required context. The default maximum is 2048 bytes with
128 bytes of overlap.

## Maximum throughput

Keep the `Document` for repeated queries and call `render` only when claims
are required. For a full scan iterate `units()` once. `unit_at` uses binary
search to find the first unit ending after the requested byte.

## Minimum memory

Scalar offsets take two forward scans with constant auxiliary storage.
Process the `covering` iterator directly. Avoid retaining a vector of claims
alongside the model when the consumer needs only spans or quotes.

## Trade-offs

Overlap repeats text in the projection. `unit_at` returns the earlier unit at
a shared byte and `covering` can return both. Changing the split policy
changes unit identities.
