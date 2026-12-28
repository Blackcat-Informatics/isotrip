<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-outline`

## Automatic

A scan borrows the source and records byte offsets. The block reader
sorts a compact index of reference hashes and ordinals. It compares the
original normalized keys on a hash match and resolves repeated labels
in source order.

## Opt-in

Call `Binding::scan` for block spans and `Binding::authoring` for the
physical authoring view. Use `Binding::headings` for an ordered line
traversal with one work account across edits and verification.

## Maximum throughput

Compile the binding once. Batch edits in source order against a single
revision. The reader checks the complete result once per batch.

## Minimum memory

Use `Scratch` to limit the block scanner and `Values` to limit the
occurrence count. Visit the ranges in the original source. Request a
projection only when the consumer needs one.

## Trade-offs

A large overlap repeats bytes during splitting, hashing and claim
generation. Each repeated byte consumes work. Changing the overlap
changes the chunking identity.
