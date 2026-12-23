<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Specification index

For an edition 0.3 claim, read the two normative working drafts together.
Start with the role and follow only the clauses it invokes.

| Question | Authority |
| --- | --- |
| What bytes are legal and when is a unit complete? | [Binary protocol](protocol/isotrip-specification-0.3.md), especially §§1–2 and §§11–13 |
| Which properties survive a conversion? | [Fidelity contract](fidelity/isotrip-fidelity-0.3.md), Core §§1–8 |
| What do the profiles define? | [Fidelity contract](fidelity/isotrip-fidelity-0.3.md), U for logical units and types, T for the interchange table and N for native mappings |
| Why these choices? | [Informative proposal](isotrip-proposal-0.3.md) and [frozen experiments](../reference/README.md) |

## Independent companions

[Computable semantic profiles](profiles/README.md) specifies the
independently versioned language `isotrip-profile-1`. Its compiler exposes
preservation obligations to the [loss ledger](loss-ledger/README.md).
These contracts add no edition 0.3 wire or report fields.

## Design work

The following documents guide implementation and future standardization.
They introduce no new edition 0.3 syntax, identifiers or conformance roles.

- [Datatypes](datatypes/README.md) describes the authority of a type declaration.
- [Registries](registries/README.md) separates versions and compatibility claims.
- [Conformance](conformance/README.md) maps claims to required evidence.

For a proposed change, identify the affected role, comparison and refusal
conditions. Supply a distinguishing example and explain how an independent
reader can verify the result. A new profile can evolve without changing the
file grammar. A new wire assignment requires an explicit protocol decision.
