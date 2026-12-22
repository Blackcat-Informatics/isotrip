<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# RDF and ontology integration

The planned Rust implementation uses PurRDF's
[dataset types and view interface](https://github.com/Blackcat-Informatics/purrdf/blob/485a87be958e6fca2124a3e3780600899b6f80e3/crates/rdf-core/README.md).
Keep storage access behind a bounded view. Preserve graph declarations
alongside quads, including names with no rows. Share one blank-node
correspondence across graph names, ordinary terms and nested triple terms.

## Acceptance at the RDF boundary

Compare resident and archive-backed reads on empty graphs, shared blank
nodes, an unasserted triple term, multiple reifiers, literal direction
and distinct lexical spellings. Verify generated graph ownership against
the complete source projection. Numeric joins over a validated archive
must agree with term-based joins under the same graph selection.

[PurRDF state identity](https://github.com/Blackcat-Informatics/purrdf/blob/485a87be958e6fca2124a3e3780600899b6f80e3/docs/DATASET-STATE-DIGEST.md)
can distinguish internal roles beyond the dataset equality of Profile U.
Require a separate mapping and checks before promising that stronger return.

## Interpretation and transport

Use the [GMEOW correspondence laws](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/9ae49a55d843d7b51b9352b6d84b7033316392f0/slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md)
to distinguish source recovery with a complement from updating a prior
state. Keep evidence scoped to the exercised law and inputs. A profile
can travel separately from its execution engine.

When packaging a unit through another transport, verify the outer delivery
and the inner unit independently. See the [proposal](../spec/isotrip-proposal-0.3.md)
for the GTS example.
