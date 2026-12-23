<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Radio field codec

This `no_std` library implements both directions of `radio-field-codec-1`
for [binary edition 0.3 §§7.3.2–3](../../spec/protocol/isotrip-specification-0.3.md).
Supply an admitted `radio-1` datagram boundary and a trusted assignment.
The [endpoint](../../embedded/README.md) handles provisioning, mapping
typed values to offsets, integrity, replay and the payload budget. No
endpoint, gateway or file role follows from this codec.

## Use a fixed layout

Construct a [`Layout`](src/lib.rs) with slot 0 through 63 and 1 through 32
inclusive `u32` maxima in field order. A zero maximum requires a zero offset
and consumes no bits. Check `packet_len()` against the available payload.

* `encode(sequence, offsets, packet)` takes one offset per maximum and
  returns the exact number of bytes written, from 2 through 130.
* `decode(packet, offsets)` takes exactly one packet and returns the
  sequence octet. Provide space for every offset. A sequence octet carries
  no freshness guarantee.

Both operations leave excess capacity untouched and preserve **all** output
on refusal. For example, a maximum of 2 takes two bits but code 3 fails
with `E_TYPE`. Nonzero high padding bits fail with `E_PADDING` even when
every offset fits. Byte positions and field indices start at zero.

There is no heap allocation or retained packet state. A call processes at
most 1,024 field bits. The decoder stages 32 words (128 bytes) plus scalar
locals before copying a verified result. The caller supplies both buffers
and keeps the borrowed maxima live for the layout.

## Reproduce B15

Run from the repository root. The C99 comparison requires Python 3.11+
and a host C compiler supporting shared objects. Set `CC` to the compiler
executable if needed.

```sh
RUSTFLAGS="-D warnings" cargo test --release --locked -p isotrip-radio
python3 -B conformance/radio.py
sh reference/isotrip-0.3/radio/run.sh
```

The [shared table](../../vectors/radio/1.0.0.tsv) contains ASCII rows with
six tab-separated fields. Read the name, decimal slot and sequence, two
comma-separated lists of decimal maxima and offsets, and the complete
packet in hexadecimal. In each direction, the Rust test and the
[C99 comparison](../../conformance/radio.py) independently consume the
table. Compare the encoded bytes exactly and separately decode the given
bytes to the recorded sequence and offsets. The comparison compiles the
frozen C99 source in a temporary directory. The last command runs its
separate host checks.

[The Rust cases](tests/packets.rs) also cover all 64 slots, every width
from 0 through 32 at a nonaligned position, the maximum 130-byte packet,
invalid field counts, capacity, flags, slot mismatch, spare codes,
padding, truncation, surplus and unchanged output on failure.

### Host observations

On x86-64 Linux with Rust 1.103.0-nightly (47a8f579a), release warnings
denied, Python 3.13.5 and GCC 16.2.1, count each encoding, decoding or
invalid layout request once. All discovered cases apply and ran.
The result columns are disjoint. Capacity refusals are expected.

| Observer | Attempted | Successful | Invalid input refused | Capacity refused | Failed | Skipped |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Rust | 152 | 138 | 12 | 2 | 0 | 0 |
| C99 on the shared table | 8 | 8 | 0 | 0 | 0 | 0 |

The eight shared operations occur in both rows. The separate C99 host
suite contributes no counts to this comparison.
