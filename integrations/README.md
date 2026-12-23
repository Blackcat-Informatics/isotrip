<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# RDF and ontology integration

The Rust comparator uses PurRDF's
[dataset types and view interface](https://github.com/Blackcat-Informatics/purrdf/blob/3424b83fd3c00d3fc2e1bb1c07df619e8d4d704a/crates/rdf-core/README.md).
Pass two stable, complete views to [`datasets_equal`](../crates/isotrip-model/src/lib.rs)
for [Profile U §U.2](../spec/fidelity/isotrip-fidelity-0.3.md). Give independent
imports fresh blank scopes before combining them in a view.

The comparator copies named graph declarations and folds ordinary,
reifier and annotation rows into one assertion set per input. It prefixes
every non-language datatype in these private copies so that composite
literal text stays opaque. PurRDF labels blanks consistently across graph
names, ordinary terms and nested triple terms. Compare the complete
canonical line sequences. Empty named graphs have a line but no N-Quads
spelling. Neither copy escapes.

Set limits for the combined visits, UTF-8 bytes, canonical line weight
and labelling credit across both views. Count each graph declaration, row and term visit,
including nested terms and datatype IRIs. Charge repeated text each time.
These logical bounds exclude provider I/O and physical memory. Set backend
limits separately. A failed read, cancellation or refusal yields an error.
Only a completed comparison can establish inequality.

## Acceptance at the RDF boundary

Compare resident and archive-backed reads on empty graphs, shared blank
nodes, an unasserted triple term, multiple reifiers, literal direction
and distinct lexical spellings. Verify generated graph ownership against
the complete source projection. Numeric joins over a validated archive
must agree with term-based joins under the same graph selection.

[PurRDF state identity](https://github.com/Blackcat-Informatics/purrdf/blob/3424b83fd3c00d3fc2e1bb1c07df619e8d4d704a/docs/DATASET-STATE-DIGEST.md)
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
