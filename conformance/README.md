<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Running a comparison

The planned corpus is independently versioned. Start with a
[claim](../spec/conformance/README.md), a pinned [case manifest](../vectors/README.md)
and an implementation configuration. The [kit](../reference/README.md)
can reproduce selected examples today.

## Record observations

Select the role, edition, revision, direction, scope, feature build,
platform, dependency policy and limits. Capture the actual result, including
the final visible event, diagnostics, omitted scope, evidence and product
commitments. Compare against the declared expectation. A resource refusal
cannot count as a successful conversion.

Publish discovered, applicable, attempted, passed, expected refusals,
resource refusals, failures and skipped cases. State overlaps, missing
observations and reasons. Record shared implementation dependencies.

## Publish three separate results

| Result | Comparison |
| --- | --- |
| Specification conformance | Each claimed role against applicable requirements and adverse examples |
| Binding parity | The same operation through each actual host surface, including the public Rust API |
| Interoperability | Outputs produced independently and reopened by a different implementation in each claimed direction |

A language wrapper adds host coverage. Record the engine behind it so
readers can assess independence. Preserve disagreements with the case
identity, actual observations and expected comparator intact.
