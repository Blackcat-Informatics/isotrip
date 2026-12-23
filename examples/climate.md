<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# What does this temperature mean?

This synthetic case illustrates [profile language 1](../spec/profiles/README.md).
**Model 145.F is fictional.** The examples specify expected results.
They make no scientific claim or implementation claim.

## Assemble the interpretation

Take the [Parquet](../profiles/climate/parquet.json) or
[Arrow](../profiles/climate/arrow.json) root from the
[offline catalog](../profiles/climate/catalog.json). Each catalog entry
pairs a local filename with a pin. Trust the selected pins explicitly for
this exercise. Check the root bytes and both direct imports. One publisher
supplies a [Parquet](../profiles/climate/parquet-carrier.json) or
[Arrow](../profiles/climate/arrow-carrier.json) binding to a registered
codec. Another supplies the [domain](../profiles/climate/domain.json).
Both roots narrow the temperature coefficient to 271000 through 313000.
The same declarations now apply with either carrier.

Both records cover the interval 12:00–12:05 UTC on 1 June 2026, including
the start and excluding the end. The footprint is a rectangle from 10° to
11° N and 40° to 39° W in WGS 84. Temperature is in kelvin. Uncertainty
is a stated absolute bound in kelvin for this exercise.

| Claim | Value | Bound | Method and evidence |
| --- | --- | --- | --- |
| M | 289.125 K | 0.050 K | Satellite radiometry, instrument A, calibration C, observation packet O |
| E | 289.300 K | 0.100 K | Model 145.F revision 1, run R, input M and a declared adjustment of +0.175 K |

The model assumes calibration C applies throughout the footprint and
interval. The rule tests the estimate and the profile checks the bound.
Retain the run, input, rule, assumption and calibration reference as
separate evidence.

## Bind the fields

Bind temperature to Parquet `DECIMAL(8,3)` and interpret it as an exact
scaled number with coefficient range −99999999 through 99999999. The
coefficients are 289125 and 289300. Bind both interval endpoints to UTC
instants at millisecond resolution. Mapping to the restricted whole-second
UTC type requires checking that no fractional second is lost. The example
passes that instance check. The entire millisecond domain does not.

Use an optional list of optional quality flags. Preserve three distinct
cases across row groups. A null list means the assessment is unavailable,
an empty list means no flags were raised, and a list containing one null
means one assessment slot has no result. These meanings come from the
profile. A Parquet type alone cannot assign them.

## Verify both readings

The [decoded rows](../profiles/climate/rows.json) represent either input
after physical decoding. Use the declared column order. In Parquet read
the temperature coefficients from annotated 32-bit integers. In Arrow
read the same coefficients from `Decimal128(8,3)`. The start and end
times are 1780315200000 and 1780315500000 Unix milliseconds respectively.
Both divide exactly by 1000. Both rows pass the interval and role checks.

Compare the entire [expected dataset](../profiles/climate/expected.trig).
Graph `data` distinguishes measurement M from simulation E by type,
method and evidence. Both refer to the same footprint. Resolve E's input
to M, match the interval, check calibration C and the assumption, then
add 289125 and 175. The result matches 289300. Graph `assessment`
therefore records support for E under the rule. On return, read the
two indices, restore the cells, recheck both graphs and reopen the
new physical representation. Expect the same rows under both bindings.

Change one input at a time to check these boundaries.

| Case | Expected result |
| --- | --- |
| Compile [conflicting parents](../profiles/climate/conflict.json) | `E_CONFLICT` on kelvin and Celsius for the same predicate |
| Compile [disjoint bounds](../profiles/climate/disjoint.json) | `E_CONFLICT` on an empty temperature interval |
| Append whitespace to a pinned import | `E_BIND` before composition |
| Give M an end equal to its start | `E_CONSTRAINT` on `before` |
| Add one millisecond to either start | `E_TYPE` before the interval check |
| Replace E's flags with `[null]` | One indexed item with `p:null` survives the inverse |
| Set M's calibration to null | `InfoNeither`, or `E_CONSTRAINT` if support is required |
| Set E's temperature coefficient to `"289500"` | `InfoOpposed` under the complete premises |
| Remove the assessment from the expected dataset | `E_EVIDENCE` on inverse regeneration |

## Predict a restricted export

Consider a flat export carrying only interval start and temperature.
The following are expected outcomes for that hypothetical operation.

| Distinction | Contract | Projected | Expected realized outcome |
| --- | --- | --- | --- |
| Numeric value | Three fractional digits allowed | Both coefficients fit | Both values recover exactly under the agreed scale |
| Method and lineage | No target fields | Both records lose method in the primary | A separate keyed witness is required to recover roles and evidence |
| Frame and interval | Only the start travels | Extent and end time omitted | No spatial or duration claim from the primary alone |
| Quality flags | No list representation | Count unknown until inspection | A null list, an empty list and a null element collapse if omitted |

A recovery witness must identify each original occurrence and bind it to
the corresponding output row. Time alone cannot distinguish M from E.
If the complete original is delivered, classify that return as archival.
If the primary must independently preserve method, refuse the restricted
export even with that archive. Copying the flat file again preserves
the first step's loss in the end-to-end ledger.

## Questions for an independent reader

- **Which value was measured?** M is the satellite retrieval. E is a model
  conclusion. Both numbers survive flattening, but neither row identifies
  its own method after the projection.
- **Is the estimate justified?** With the declared assumption and evidence,
  the arithmetic yields 289.300 K. Without the calibration or frame, the
  applicability of the rule is unknown. A claim of 289.500 K under those
  same complete premises contradicts the rule.
- **Which specializations conflict?** Two parents assigning kelvin and
  degrees Celsius to the same unqualified field require an explicit mapping.
  Reject unresolved disagreement. A numeric equality check cannot supply it.
- **Which narrowing fails?** A target with scale two cannot represent
  289.125 exactly, although 289.300 fits. A coefficient of 100000000 is
  outside the declared eight-digit domain. Refuse the corresponding exact
  claim in either case.
