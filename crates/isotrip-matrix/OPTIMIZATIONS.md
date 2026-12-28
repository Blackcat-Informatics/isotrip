<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-matrix`

## Automatic

A traversal borrows unescaped fields from the source. It reuses one buffer
for fields with doubled quotes. The writer measures each field before it
grows the output, then reopens the result and compares the cells in order.

## Opt-in

Compile a `Binding` once with the selected definition and receiver limits.
Ask `Binding::read` for spelling only when a comparison or inverse needs
the original quote flags and record endings.

## Maximum throughput

Use `Binding::visit` when the consumer can process fields in order. For
example, a unit can emit its row and cell statements as each field arrives.
Discard all provisional results if the traversal fails.

## Minimum memory

Set `Scratch` for the largest field that needs unescaping. Bound the number
of rows, fields per row and total cells separately. A visitor can retain
a count or a comparison result without storing a second matrix.

## Trade-offs

An owned matrix keeps decoded strings after the input goes away. A visitor
borrows a field only until it returns. Reserve work for both rendering and
reopening before choosing an inverse. A spelling witness can cost more
bytes than the original source for short records.
