<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# What does this temperature mean?

This synthetic case illustrates an independently published profile.
**Model 145.F is fictional.** The values and inference rule serve as
test inputs. There is no claim about Earth's climate or an implemented
Parquet reader.

## Assemble the interpretation

A climate profile defines a sea surface temperature claim with an identity,
unit, uncertainty, time interval, spatial extent and method. One
specialization records a satellite retrieval. Another records an estimate
derived from a retrieval. A separate Parquet binding assigns these
properties to fields. Replacing the binding should leave the climate
questions answerable under the same declarations.

Both records cover the interval 12:00–12:05 UTC on 1 June 2026, including
the start and excluding the end. The footprint is a rectangle from 10° to
11° N and 40° to 39° W in WGS 84. Temperature is in kelvin. Uncertainty
is a stated absolute bound in kelvin for this exercise.

| Claim | Value | Bound | Method and evidence |
| --- | --- | --- | --- |
| M | 289.125 K | 0.050 K | Satellite radiometry, instrument A, calibration C, observation packet O |
| E | 289.300 K | 0.100 K | Model 145.F revision 1, run R, input M and a declared adjustment of +0.175 K |

The model assumes calibration C applies throughout the footprint and
interval. Its toy rule adds the adjustment exactly and assigns the stated
bound. It produces an estimate with a new identity. Retain the run,
input, rule, assumption and calibration reference as separate evidence.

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

## Verify a restricted export

The [request](ledgers/climate.request.json) selects ordered starts and
temperatures in a [flat CSV](ledgers/climate.csv). The
[projection](ledgers/climate.projected.json) uses the schema and row
count. The [realization](ledgers/climate.realized.json) binds the actual
files and accounts for each occurrence under the
[ledger contract](../spec/loss-ledger/README.md).

| Distinction | Prediction | Reopened primary | After recovery |
| --- | --- | --- | --- |
| Numeric value | Scale three suffices | Both coefficients match | Both match |
| Method and lineage | Two roles omitted | Neither row identifies its method | M and E have distinct roles and evidence |
| Frame and interval | Only starts travel | No row identity or end time | Both intervals and footprint associations match |
| Quality flags | Two slots omitted | Neither list is present | M has null and E has an empty list |
| Model assessment | Target count unknown | One assessment omitted | E's premises support 289.300 K |

The [context witness](ledgers/climate.context.json) pairs each output
ordinal with the remaining fields, including the original record key.
Time alone cannot distinguish M from E. Require method in the primary
and this export must refuse, even with a complete archive. Repacking
the flat file preserves the first step's omission.

From the repository root run
`python3 -B -m unittest discover -s conformance -p test_ledgers.py`.
The checks reassemble the logical rows and test the model arithmetic.
Rounding the first temperature to 289.120 fails the forward comparison.
Swapping the witness entries fails the ordinal check. Both errors remain
detectable with updated file digests.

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

The [profile design](../spec/profiles/README.md) separates storage,
meaning and inferential authority. A complete test would compare these
answers under pinned profile revisions and a declared reasoning fragment.
