<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Compiling format definitions

## Automatic

The compiler resolves each distinct pin in a mapping once. It checks the
digest and deterministic encoding before it admits the declaration.

## Opt-in

Pass a subset of the available algorithms to `Registry::new`. Omit a
direction by leaving its operation sequence empty.

## Maximum throughput

Resolve a mapping once for files with the same authority, pins and limits.
Each execution starts with the budget that remains after compilation.

## Minimum memory

Bound declaration bytes, pins and fields before loading a store. Drop the
store once the plan owns the definitions needed for the exchange.

## Trade-offs

A plan retains the target reader as well as the writer. Reopening the
primary costs a traversal and lets the receiver compare the delivered
values before accepting recovery evidence.
