# isotrip radio-1 · C99 field codec

This example converts a vector of unsigned offsets into one application datagram and back. The code uses caller-owned memory, two integer widths (`uint8_t`, `uint32_t`) and `size_t`. It allocates no heap memory and retains no state between calls. Copy `isotrip_radio.h` and `isotrip_radio.c` into a C99 build. Only the host tests use the standard I/O library.

## What the caller supplies

Select the exact provisioned source, flow, epoch and slot assignment before decoding. Provide the field count and ordered list of inclusive maxima. The bearer supplies one entire datagram, its exact length and the required integrity protection. Authenticate the context and handle duplicates, ordering, wrap and replay according to the surrounding protocol. The sequence octet alone cannot establish freshness.

A valid offset vector may decode under a different schema of the same shape. Even a changed payload bit can produce another valid value. This layer cannot detect those substitutions. It carries no source identity, epoch, schema, time, integrity trailer or type declarations. The caller handles schema provisioning and any mapping between typed observations and offsets. A radio-1 datagram is separate from the self-contained ISOT file modes. This code implements only the field codec.

## Bytes and bounds

- The first octet holds a six-bit slot in its low bits. The two high bits must be zero. The second octet is the supplied sequence number modulo 256.
- A schema has 1 through 32 fields. Field i holds an unsigned offset from zero through its inclusive 32-bit maximum. Its width is the number of significant bits in that maximum, from 0 through 32. A zero maximum permits only offset zero and occupies no payload bits.
- Emit offsets in field order. Write each value least significant bit first, filling each octet from its low bit upward. Keep any unused high bits of the final octet zero. The only accepted length is `2 + ceil(sum(widths) / 8)` octets, from 2 through 130.
- Call `itp_radio_encode` with a count equal to the schema count. The packet capacity is measured in bytes. On success transmit exactly the byte count returned through `written`. Call `itp_radio_decode` with an output capacity measured in offset entries. Both calls return `ITP_RADIO_OK` on success. See the header for errors and pointer requirements.
- Both calls check the complete input before writing outputs. Keep the input, schema and maxima stable, and all output regions separate for the duration of a call. Decoding performs two bounded passes over the field bits to avoid a temporary vector.

## Known answers

Hexadecimal strings contain the complete application payload. They exclude bearer framing, integrity protection and provisioning costs.

| Slot | Sequence | Maxima | Offsets | Field bits | Hex | Bytes |
|---:|---:|---|---|---:|---|---:|
| 5 | 42 | 1650, 1000, 6000, 3, 1 | 734, 850, 3310, 2, 1 | 37 | `052ade92da9d19` | 7 |
| 0 | 255 | 1, 3, 255 | 1, 2, 19 | 11 | `00ff9d00` | 4 |
| 63 | 0 | 0 | 0 | 0 | `3f00` | 2 |

## Reproduce the host checks

Run from this directory with GCC and GNU binutils. The script builds and executes the tests in a temporary directory and removes it on exit. The second invocation also runs AddressSanitizer and UndefinedBehaviorSanitizer. Leak detection was disabled for that run because the test environment traces processes.

```sh
sh run.sh
ASAN_OPTIONS=detect_leaks=0 SANITIZE=1 sh run.sh
```

The tests check the three exact packets in both directions, all 13 shorter prefixes, three excess lengths, all 256 first octets for slot 5, and all 65,536 two-octet field tails for a single maximum of 1650. Of those tails, 1,651 represent valid offsets, 397 exceed the maximum with zero padding, and 63,488 have nonzero padding. They also exercise every width at all eight starting bit positions, the 130-byte maximum, 4,096 seeded round trips and 12 interface and refusal cases. Rejection tests check that output buffers stay unchanged.

### Measured host build

GCC 14.2.0 targeting `x86_64-linux-gnu`, C99, `-Os -ffreestanding -fno-builtin -fstack-usage -fno-asynchronous-unwind-tables`. The uninstrumented codec object had 773 bytes of text, zero bytes of initialized data, zero bytes of BSS and no undefined symbol references. The executable test harness is excluded.

| Function | GCC static stack report in bytes |
|---|---:|
| `extent` | 8 |
| `itp_radio_encode` | 72 |
| `itp_radio_decode` | 80 |

These are per-function measurements. Each public function calls `extent`. Budget caller buffers, schema storage and the rest of the call chain separately. Actual device code size, stack use, timing and radio airtime depend on the target and bearer. No hardware measurements are claimed.
