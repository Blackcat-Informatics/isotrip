<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-events`

## Automatic

The item reader borrows definite strings. It records the bounds of arrays
and maps once per read. The writer sorts map entries by encoded key and
streams the linked pieces to the sink once it has a complete root.

## Opt-in

Use the [registered binding](../isotrip-tree/src/events.rs) to check all
fields against a selected definition, including values a typed reader skips.
Use the [element layout](XML.md) to choose grouped children when order
between unlike children carries no information.

## Maximum throughput

Reuse the compiled binding for inputs under the same definition. Use
`rewrite` for a fresh spelling when the application needs no typed value.
A typed read checks the complete source before projecting it.

## Minimum memory

Set the source, depth and model storage limits for the expected shape.
Borrow definite item text from the source. Allow space for the native
document and any transcoded source in addition to element model storage.

## Trade-offs

Deterministic map order and definite lengths require staged output.
A nested item can require more space for the compound index than a
single string of the same encoded size. Ordered element content retains
each text run between children as a separate value.
