<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip`

## Automatic

`transcode` parses source and target names and runs the document engine with
the physical Parquet and Arrow IPC functions of `engine`. A target without a
preset selects `useful`. Every successful conversion returns a ledger.

## Opt-in

Use `engine` for direct access to the conversion intermediate. Declare a
compiled profile with `Engine::with_binding` to read Arrow IPC, to write
either typed format or to fix a Parquet schema. `transcode` takes the
compiled profiles, and its command compiles them from `roots` and `store`
once for each request. Use `parquet_unit` with a compiled profile when the
file must contribute a verified semantic dataset as well as its source and
CSV assets.

## Maximum throughput

For several targets from the same decoded source, read one unit and export it
to each endpoint. Keep the complete `transcode` path when the report must
include source admission and decoding steps.

## Minimum memory

Process each product before exporting the next one. Call `ledger.count()` for
the number of primary losses or borrow `ledger.steps()` for detail. Rendering
JSON or TriG builds a complete string.

## Trade-offs

`execute` accepts the portable command protocol and returns a complete reply.
Direct Rust calls avoid the command envelope. The protocol also carries
receiver permissions and evidence for operations that require them.

Within one comparison, `convert`, `verify` and `compose` open the primary once
and reuse it for recovery. They open the source for each check and release it
before recovery starts, which limits peak memory at the cost of a second read.
