<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-octets`

## Automatic

Each function that reads charges the input to `Input` before it reads it. A plan
of the whole extent passes a borrowed slice through unchanged and copies
nothing. `read_octets` decides the header of each gzip member before it
decodes the member, so a second member that the definition excludes is
refused before its content is inflated. The decoder checks every integrity
field of a member. `read_lines` returns the octet range and the borrowed text
of each line, and it allocates only the index of the lines.

## Opt-in

`registry()` states the six operations of this package. Join it to the
registry of a receiver with `Registry::join`, or build a smaller registry
for a receiver that offers less. Without `FurtherMembers`, `FinalLine` or
`LeadingMark`, the feature that the operation decides is a missing
capability, and a definition that excludes the feature refuses it
whatever the registry holds. The definition states the compression level
and the disposition of header metadata of the members, and the separator of
the lines.

## Maximum throughput

Compile a plan once for each definition and direction and pass it to every
call. An entry function builds only a meter from the plan and the ceilings,
and it takes the admission of features from the plan. Between two checks for
cancellation the reader passes at most 32 KiB to the decoder and receives
at most 32 KiB from it. The writer passes at most 32 KiB of content to the
encoder. Raise `Decoded` and `Product` only as far as the caller can use,
because the reader keeps the whole decoded sequence before it returns.

## Minimum memory

Bound `Input`, `Decoded`, `Product`, `Rows` and `Scratch` in `Amounts`.
A read of members charges a buffer of 32 KiB, or the `Scratch` that remains
if that is less, and refuses with `Scratch` when none remains. The decoder
refuses the first octet past `Decoded`, so a hostile input inflates no further
than the ceiling. A write of a member charges each of its octets to
`Product` before it keeps it. `read_lines` charges one `Rows` and the size
of one index entry to `Scratch` for each line. `write_lines` borrows its lines
and charges `Product` for each. No function returns a partial result.

## Trade-offs

The reader holds the whole decoded sequence in memory before it returns it,
so a large sequence needs a `Decoded` ceiling and the memory to match.
The gzip decoder reads each header once. It reports which metadata fields
are present and retains none of their contents. The input ceiling includes
the header of every member. An excluded feature gives `E_EXCLUDED` with the
identity of the definition. The check costs one admission call for the
second member, one for a leading mark and one for a last line without a
separator. A write of lines looks for the mark in its first line alone and
asks at most one admission for each of those two features of a line. A plan of the model of lines runs the framing alone, so a
definition cannot compose a transform with it.
