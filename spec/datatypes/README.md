<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Datatype authority

[Profile U §U.6](../fidelity/isotrip-fidelity-0.3.md) defines
`gpd-2007-v1`, a bounded indirect mapping to ISO/IEC 11404:2007. A claim
covers the enumerated domains and operations. General ISO conformance,
implicit unit conversion and arbitrary schema languages are outside it.

## From spelling to value

A type-dependent operation takes a source, a declaration and any externally
required pin. Check the exact source and schema bytes before interpreting a
field. A column name, a JSON number and a packing tag cannot authorize a
type. A plain source remains valid without a declaration.

For a scale of two, CSV spellings `+01.2` and `1.20` give coefficient 120.
Both can have the same typed value. The typed inverse can emit a fresh JSON
representative. To recover which CSV spelling occurred, retain the necessary
source evidence. A different declaration with the same coefficient can
change the value or the admitted domain.

## Checks for a bridge

| Distinction | Required demonstration |
| --- | --- |
| Domain and instance | An integer column containing only 3 can fit a small bounded field. A claim about every integer requires a domain argument. |
| Exact arithmetic | Reduce rationals exactly. Test scaled bounds and refuse a nonzero discarded digit. Enforce digit budgets before expensive arithmetic. |
| Presence and order | Keep absent, present null and empty text distinct. Preserve alternative labels, declaration order, repetition and sequence positions. |
| Authority | Reject a stale source, a mismatched external pin or an unsupported type. Recheck the exact declaration and typed tree on return. |

A future bridge records its edition, parameters, operations, cardinality,
range, equality, ordering, exactness, exceptions and inverse requirements.
Connect these declarations to [profile composition](../profiles/README.md).
Keep mathematical equality separate from the observed feature and unit.
