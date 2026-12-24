<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-wire`

## Automatic

`decode` returns records borrowing the stored bytes. `unpack` can borrow
uncompressed data and owns decompressed payloads. `Reader::open` validates the
complete file before exposing the unit.

One decompressor expands every compressed record of an envelope, and a prior's
history is parsed once for the consecutive records that use it. Buffers kept
between records stay within the scratch available to the record being
expanded. Each payload is reserved at its declared length and filled once.
`encode` reserves its output from the stored sizes, within the wire limit.

## Opt-in

Set `Reader::predicate` for Archive inputs that must support predicate
queries. Bind the resulting `PredicateIndex` to its commitment with `at_root`
and reuse the checked view.

## Maximum throughput

Call `Reader::open` directly on resident bytes. It performs framing and
payload checks internally. Repeating `decode` and `unpack` as separate
preflights repeats work.

## Minimum memory

Inspect `FileLimits::reservation` against the workspace ceiling. Tune wire
size, raw expansion, window and scratch together. `Reader::receive` buffers a
finite transport and charges those bytes to scratch.

## Trade-offs

The reservation includes verification in both directions and excludes
caller-owned input and allocator overhead. Physical framing alone cannot
establish compression validity, asset ownership or a logical unit verdict.
