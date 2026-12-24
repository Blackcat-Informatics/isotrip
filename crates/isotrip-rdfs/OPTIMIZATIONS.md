<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-rdfs`

## Automatic

The closure runs only when a declared field has neither a binding nor an exact
predicate. One closure serves every such field of a call.

## Opt-in

Add this package and supply an `Rdfs` in the `Semantics` of a `Resolution`.
Build it with the shared cancellation token of the engine.
Ordinary conversion does not build or link it.

## Maximum throughput

Declare a binding for each correspondence that is already known. A declared
field costs no closure. Each export and each recovery that needs inference
computes its own closure.

## Minimum memory

Pass a schema that holds only the property declarations the mapping needs,
in its default graph. Lower the limits below `LIMITS` for a small schema.

## Trade-offs

Small limits refuse the export instead of returning a partial answer.
The engine also closes each named graph of the schema under the limits,
while only default graph declarations count.
