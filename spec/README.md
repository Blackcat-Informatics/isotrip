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

[Format definitions](formats/README.md) states the rule that a format is a
definition, and what a definition declares for each direction.

## Document formats

Each document crate but `isotrip-yaml` carries the specification of its
format beside its source. These contracts are versioned on their own and add no edition 0.3
wire or report fields. [Provenance](../PROVENANCE.md#document-specifications)
names the source revision of each.

| Format | Authority |
| --- | --- |
| JSON | [Ordered JSON byte-cover contract](../crates/isotrip-json/SPEC.md) |
| TOML | [Lossless TOML profile](../crates/isotrip-toml/SPEC.md) |
| Org | [Org structural profile](../crates/isotrip-org/SPEC.md) |
| Markdown | [Structural Markdown slicing law](../crates/isotrip-markdown/SPEC.md) |
| MIME | [Original-byte MIME carrier](../crates/isotrip-mime/SPEC.md) |
| YAML | [YAML source schema](https://github.com/Blackcat-Informatics/purrdf/blob/fddc38f678c0b5da682d93d4200b608b4b33ece2/crates/yaml/SPEC.md) in PurRDF |
| XML for a typed model | [XML mapping](../crates/isotrip-events/XML.md) |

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
