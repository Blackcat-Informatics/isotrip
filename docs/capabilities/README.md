<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Operation contracts

This is the planned public behavior across the Rust library, CLI and
[host bindings](../../bindings/README.md). The normative operation rules
live in [Core §§1–7](../../spec/fidelity/isotrip-fidelity-0.3.md) and
[binary §§1, 6–8 and 12](../../spec/protocol/isotrip-specification-0.3.md).

| Operation | Inputs and observable result |
| --- | --- |
| Discover | A build identifies its roles, routes, directions, limits and required dependencies. |
| Inspect or open | Given bytes and an access policy, disclose what was checked, what was omitted and which commitments apply. |
| Plan | Given a scope, forward and return comparisons, permitted methods, pins and budget, identify feasible candidates, unresolved conditions and [projected losses](../../spec/loss-ledger/README.md). |
| Convert | Execute the selected direction. Return a status and report with any committed primary and witnesses. |
| Recover | Use only the declared products and authorized interpretation context to reconstruct the selected object. |
| Verify | Reopen actual artifacts from a separate invocation. Check the request, input, report, products, inverse, dependencies and claimed comparisons. |
| Project, extract or repack | Name the chosen view, the exact source asset or the complete unit respectively. Check the applicable equality and disclose exclusions. |

## Decision and commit boundaries

1. Discovery lists options. The caller selects an exact route and direction.
   Filter by authority, scope, permissions and resource ceilings before
   ranking eligible plans. State the objective and candidates considered.
2. Validate the whole required input, including late bindings. Apply the
   first feasible permitted method in Core §4 order. A failed verification
   ends the attempt. Never switch modes or weaken the request implicitly.
3. Stage the output, witnesses and report. Bound expansion, comparison,
   generated statements and scratch. Honor cancellation and wait for sink
   acceptance before reusing buffers. An irreversible sink needs staging.
4. Reopen the target to check the promised native value. For reversible
   claims, reconstruct first and use the original only as a comparator.
   Commit once after validation and sink acceptance. Keep reports outside
   the unit.

## Failure is observable

Refusal precedes provisional delivery. An abort invalidates provisional
results. A partial inspection lists verified scope and omissions. End of
input, cancellation and commit are distinct events. A late schema error
after rows have reached a provisional sink must leave no committed unit.

For a composed operation, verify the joins, step order, outer permissions,
delivered witnesses and both endpoint comparisons. A step that only copies
the intermediate bytes cannot undo an earlier loss. See the
[CSV exchange](../../examples/csv.md) for a concrete refusal.
