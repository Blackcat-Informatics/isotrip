<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-python`

## Automatic

`execute` borrows the input `bytes` object and detaches from the Python
interpreter while the Rust operation runs. It copies the completed reply into
a new Python `bytes` object.

## Opt-in

Pass a `Cancellation` object to `execute` when another thread must be able to
request a stop. Without one, the binding supplies a local token.

## Maximum throughput

Reuse already encoded command bytes. Allow independent operations to overlap
only within the memory budget. Check each returned reply for a structured
refusal.

## Minimum memory

Consume or release reply bytes before processing the next large command.
During handoff the native vector and the Python copy coexist. Decoding the
whole reply to text can add another copy.

## Trade-offs

Detaching permits other Python work during execution. Concurrent operations
multiply the space used by inputs and staged results. A cancelled token stays
set, so use a fresh token for a retry.
