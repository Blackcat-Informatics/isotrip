<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Registry and version boundaries

Use this design when publishing a revision. The current assignments remain
in the [protocol](../protocol/isotrip-specification-0.3.md) and
[fidelity contract](../fidelity/isotrip-fidelity-0.3.md).

| Versioned object | Compatibility decision |
| --- | --- |
| Protocol and fidelity documents | Cite the edition and applicable clauses. Document revisions can retain the same file grammar. |
| Wire grammar | Inspect the header. Edition 0.3 retains `00 02`. Select Radio-1 separately with its trusted context. |
| Profile and route | Bind immutable identity and revision, ordered endpoints, domain and checks. Preserve the existing 0.2 profile IRIs specified by Profile U. |
| Datatype mapping | Identify the ISO edition, mapping revision and exact pinned declaration. |
| Rust and host packages | State package versions and build capabilities independently of format support. |
| C ABI | Version exported signatures and behavior independently. Check runtime compatibility and the exported interface. |
| Corpus | Identify the immutable case manifest, requirements revision and independently reproducible expectations. |

A registry entry points to the owning definition and cases. A conflicting
definition needs a new identity. Resolve dependencies from explicitly
authorized content and reject incompatible pins or unknown mandatory
mappings. A registry listing conveys neither trust nor permission to run
code. See [publication](../../profiles/README.md).
