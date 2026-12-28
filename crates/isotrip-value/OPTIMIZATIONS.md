<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-value`

## Automatic

`decode` checks the complete byte length before opening a codec reader and
rejects trailing input. `encode` sends model events to the codec writer over a
caller-supplied sink.

## Opt-in

Use `check_encoding` to test writer admission without keeping output bytes.
For a sequence of records select `stream::Framing` and reuse a
`stream::Reader`. For tables and document streams, set the
[document binding](../isotrip-tree/OPTIMIZATIONS.md) limits on source
bytes, node count, nesting depth and model bytes.

## Maximum throughput

Reuse codec settings and output capacity. Clear a vector between values once
its bytes have been consumed. A preflight with `check_encoding` runs the
writer again if followed by `encode`.

## Minimum memory

Combine `InputLimits::max_bytes` with format limits on nesting and storage.
Consume each borrowed record before asking the stream reader for the next one.

## Trade-offs

Direct writes can leave a prefix in the sink after a failure. Stage the output
when the destination requires complete values. Staging costs space for the
pending bytes.

A `HashMap` or `HashSet` sorts references to its entries before it writes
them, which costs one vector of references and a sort per value; a
`BTreeMap` or `BTreeSet` writes in its own order without one. A record field
that `skip_if` may leave out makes the record announce no member count, and
a field that `ignore_unknown_fields` passes over is still read whole,
within the reader's bounds, before the reader drops it.
