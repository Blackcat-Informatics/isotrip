<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-wasm`

## Automatic

`execute` runs synchronously and returns the complete UTF-8 reply as bytes.
The JavaScript wrapper allocates and frees a local cancellation token when
none is supplied.

## Opt-in

Use `executeTo` with a writable stream when delivery must wait for the sink to
accept the reply and close. It submits the whole reply in one write.

## Maximum throughput

Initialize the module once. Pass command bytes directly and reuse an explicit
`Cancellation` only for operations that share a stop request. Free the
explicit token when all calls have completed.

## Minimum memory

Limit simultaneous pending writes. `executeTo` stages the complete reply
before waiting for the sink. Keep only the bytes needed by the consumer and
avoid unnecessary string conversions.

## Trade-offs

A synchronous call occupies the calling thread. A cancellation request can
precede execution or interrupt pending delivery. Use a worker when the host
event loop must remain responsive during conversion.
