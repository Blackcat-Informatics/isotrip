<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-parts`

## Automatic

The reader borrows the source. Parts hold absolute ranges and indices
into flat collections. Nested messages share the original bytes.

## Opt-in

Use `Binding::read` for the part tree. Use `Binding::scan` to visit
physical lines during admission. Discard the visits if admission fails.

## Maximum throughput

Reuse the binding across messages. Use `Document::visit` to hash a
decoded body without allocating an attachment. Commit the digest only
after the visit succeeds.

## Minimum memory

Set `Fields` and `Values` to bound headers and parts. Keep the source
alive until the last range or decoded body has been read.

## Trade-offs

`Document::decode` validates a transfer before reserving its exact length
and walking it again. This costs another pass and keeps partial output
from escaping on a malformed transfer.
