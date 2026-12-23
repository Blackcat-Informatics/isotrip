<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Computable profile design

A structured profile gives an admitted artifact a deterministic RDF 1.2
interpretation. A publisher describes the domain once. Independent readers
can use that description to check their capabilities, extract meaning and
identify unsupported operations. This is the model for new profiles.
[Edition 0.3](../fidelity/isotrip-fidelity-0.3.md) defines its existing views
individually.

## What a profile specifies

| Layer | Contract |
| --- | --- |
| Physical | Format edition, grammar, codec, limits and source identity |
| Structural | Occurrences, keys, ordering, multiplicity, spans and presence |
| Datatype | [Declared domains](../datatypes/README.md), parameters and operations |
| Semantic | RDF classes, relationships, identity and external vocabulary revisions |
| Observational | Method, measured feature, unit, reference frame, uncertainty and evidence |
| Inferential | Premises, assumptions, admitted reasoning fragment and conclusions |
| Fidelity | Forward and return comparisons, loss conditions and recovery evidence |
| Operational | Supported directions, resource budgets, dependencies and refusal points |

A profile may reference existing components. State which layers apply.
Keep a domain definition reusable when the storage binding changes.

## How declarations combine

- **Import** an immutable revision. **Specialize** it by narrowing its
  domain. Show that every accepted instance still satisfies the parent.
- **Extend** with new distinctions and **compose** compatible profiles.
  Check the intersection of constraints. Reject incompatible meanings,
  empty required domains and ambiguous field authority.
- **Bind** physical occurrences to declared properties. **Constrain** the
  admitted instances and identify obligations that require inspection.
- **Map** a specific direction under an explicit context. **Project** a
  selected view with its exclusions. **Derive** new claims with their
  premises and method, keeping the input observations available.

A publisher can combine a climate observation profile, a model profile and
a Parquet binding. If two parents require different units for the same
field, require an explicit mapping before accepting the composition. A
missing proof of compatibility leaves the claim unresolved.

## Semantic ownership

Use the [GMEOW grounding contract](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/03d31095680813e86aeae6b94f8d1deee3c951f0/slices/grounding/README.md)
for expression, mathematical domains and logic. The
[GMEOW core interchange slice](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/03d31095680813e86aeae6b94f8d1deee3c951f0/slices/core/interchange/docs.md) owns shared profile and ledger vocabulary. Isotrip
defines operational obligations and [publication requirements](../../profiles/README.md).
A publisher owns its domain specializations and bindings.

Separate an authored correspondence from permission to execute it. A
bounded runtime can implement a checked projection directly. Declare any
omitted constraints and withhold a claim that depends on them. A basic
file reader needs no general reasoner.
