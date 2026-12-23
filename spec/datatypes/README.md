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

## Rust mapping

Use [`Engine`](../../crates/isotrip-gpd/src/lib.rs) with one shared
operation budget. `from_json` consumes a complete source. `from_cells`
requires the full matrix of decoded Profile 02 fields, including empty
strings. Use the [unit processor](../../integrations/README.md#logical-units)
to validate original source syntax and binding authority together.

- Keep the exact declaration and the zero-based path through its children.
  `Declaration::at` selects a domain. For example, path `[0, 2]` in a CSV
  declaration selects the third field of the record in the sequence.
- `Domain::mapping` identifies the domain and both maps in the
  [mathematics vocabulary](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/03d31095680813e86aeae6b94f8d1deee3c951f0/slices/grounding/math/module.ttl)
  used by [core interchange](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/03d31095680813e86aeae6b94f8d1deee3c951f0/slices/core/interchange/docs.md).
  `Engine::cardinality` returns the exact finite count or countable infinity.
- Compare `Typed` values for typed equality. `outward` exposes the
  mathematical value. Use exact rational arithmetic and ordering for
  numbers, and canonical UTC strings for chronological order. Index
  text by Unicode scalars with `chars()`, octets by byte and composites
  by declaration slot or position. Inspect the choice label before
  selecting a payload. Submit results to `inward` under the intended
  declaration to check representability.
- `read_view` checks the schema pin and canonical tree.
  `representative` produces JSON in declaration order and verifies
  reapplication. It can fail when padding exceeds the digit limit.

The defaults allow 4,096 digits per numeric component and 64 levels of
declarations including the root. Depth cannot exceed 64. The digit limit
also bounds finite cardinality results. Input bytes, JSON values,
domain and value visits, decoded CSV cells, rendered payloads and inverse
checks share the caller's logical byte and item allowances. These limits
measure logical work. They do not measure peak resident memory.
