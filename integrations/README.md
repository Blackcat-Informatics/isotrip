<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# RDF and ontology integration

## Logical units

Use [`Unit`](../crates/isotrip-model/src/unit.rs) for the explicit and
expanded views in [Profile U](../spec/fidelity/isotrip-fidelity-0.3.md).
An asset carries an exact media string, a profile octet and the original
bytes. Profiles 00 through 03 cover opaque bytes, ordered JSON, rectangular
CSV and UTF-8 lines. Profile 04 binds an earlier JSON or CSV source to
an [exact declaration](../spec/datatypes/README.md). Each binding adds
five statements to its own graph. Validation checks all bindings even
when the caller only requests the explicit view.

Use `UnitOptions` to require independent schema pins by source key and
set numeric and depth limits. Passing `Limits` alone selects default
type limits without an external pin. Keep the source commitment separate.
After admission, `Unit::typed(1)` selects the checked value for the first
source if bound. Use `gpd::Engine::write_view` to serialize it and
`Unit::from_typed` to construct a new JSON source and binding. Recover
exact original bytes from the original assets or a verified complement.

- Use `Unit::validate` to check the sources and graph names without
  assembling a combined view. Use `Unit::attach` to build both views.
  A protected name conflicts even if its graph is empty.
- Use `Unit::lift` for an asserted expansion. It regenerates the exact
  graph names and assertions and removes only verified graphs. An overlay
  can quote generated triples and use their identifiers in other graphs.
- Keep one builder per imported unit. Call `intern_unit_blank` with the
  same positive key across dictionary resets. Use `merge_expanded` to
  give each import a fresh scope and reject incompatible witnesses
  at the same path.
- Use `asset(1)` for the first witness. Compare `source` for byte equality,
  the whole asset to include profile and media, or `units_equal` to check
  every slot in order and compare the explicit datasets.

Admission charges each asset, generated assertion, input term, declaration
and RDF row against the item limit. The byte limit covers media, source
and the input RDF payload. Unit comparison charges both asset lists before
spending the remaining allowance on dataset comparison.

## Dataset comparison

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
