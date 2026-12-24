<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-radio`

## Automatic

`Layout` borrows the inclusive maxima and caches their total bit width. A zero
maximum uses no payload bits. Both directions work without a heap in `no_std`.
Each direction moves whole fields through a 64-bit accumulator and visits
every payload octet once.

## Opt-in

Select the provisioned six-bit slot and call `Layout::new` once for its
ordered maxima. Check `packet_len()` against the link payload limit.

## Maximum throughput

Keep the layout and reuse the packet and offset buffers. Transmit only the
prefix whose length `encode` returns. Give `decode` the exact datagram slice.

## Minimum memory

Provide `packet_len()` bytes and one output `u32` per field. For a buffer
shared across unknown layouts, `MAX_BYTES` is 130 and `MAX_FIELDS` is 32.

## Trade-offs

Smaller maxima save bits only when the schema allows them. Both peers need the
same field order and maxima. Validation keeps output untouched on refusal,
even when the final field fails.
