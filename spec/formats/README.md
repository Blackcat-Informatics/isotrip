<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Format definitions

This normative companion states what a format definition is and what it
must say. It assigns no edition 0.3 wire tag, route or report field. The
[architecture](../../docs/architecture/README.md#a-format-is-a-definition)
gives the reason and the state of the implementation. The
[check against the adapter programme](../../docs/architecture/format-programme.md)
gives the cases that the statements of sections 2 to 4 answer.

## 1. The rule

A format is a definition. Code names no format.

An **operation** is an algorithm in code with typed operands and stated
bounds: a transform, a checksum, a scanner, a value encoding, the assembly
of records. A **definition** declares every choice among operations and
every composition of them. A reader or a writer of a format is a
definition that the registry of the receiver compiles against the
operations it holds.

A receiver that holds the operations reads a format it has never met from
the definition alone. A narrower definition admits less from the same
bytes, on the same build.

A document that isotrip itself defines and that another party reads is a
format. A report, a ledger, a witness, a published product and a logical
exchange document each have a definition under a version of their own.
Section 6 names the one exception.

## 2. What a definition declares

A definition states the following for the format as a whole.

| Subject | Content |
| --- | --- |
| Identity | An identifier, a revision and the edition of the outside specification that the format follows |
| Parts | Each named, bounded member of a source or a product: a file, a stream, an archive member, a named blob or a fragment. A part has a role: primary, companion, dependency or witness. Its name comes from the definition and not from the host. One part is the simple case. |
| References | Each reference from one part to another: a shared index, a relationship, a record position |
| Dependencies | Each schema, descriptor, dictionary, code table or reference database that reading needs. A dependency is a part with a digest, and its absence is a refusal. A schema is read by a definition of its own. The kinds of dependency are an open list. |
| Envelope | The parts of each file, their order, their extents and how each ends |
| Disposition | For each part and member: read, skipped or refused. Each skip, collapse and repair names the feature by which the report discloses it. |
| Choices | The encodings, transforms and variants that are admitted. A choice of a reader is bound to a value that it reads from the source or, where the source does not state it, to a parameter of the request. A choice of a writer is bound to a parameter of the request. The definition names the field or the parameter, the admitted values, what each selects, the refusal for any other value and the default for a request that names none. A bound value is read before what it governs. |
| Structure | Repetition, nesting, order and presence. Presence has the states that the format distinguishes: missing, empty, null, valued or a stored default. A sentinel that stands for a missing value is declared. |
| Values | The mapping of each physical value to a typed value. A derived component is declared as derived, with its operation, its operands and the dependency that makes it exist. |
| Procedures | The operation that implements a format whose published definition is a procedure, with its edition. The definition passes the choices and the tables as operands. |
| Model | The model that the format reads into and is written from |

The list of models is open. No single representation in memory is
required of every format. A model states the following.

- Its order.
- Its identity: by value, by label in a scope, by occurrence or by content
  address.
- Its scopes. They form a tree, and the definition declares the events
  that open, close and reset a scope. A scope can hold state that later
  content updates.
- The equality of each atom and the comparator of each structure. The
  atoms are an open list.
- Its coordinates: points, runs, ranges, rectangles or interval sets, and
  whether ranges may overlap. An index is a coordinate. A storage order is
  none.

## 3. What a definition declares for each direction

A direction is one of reading, writing or describing a format. For each
direction that it offers, a definition states these obligations.

| Obligation | Content |
| --- | --- |
| Accepted structure | What the direction admits, and what it leaves to another definition |
| Rendering | The bytes that a writer produces where several carry the same value |
| Comparisons | The equality that each claim of the direction needs |
| Exclusions | What the direction never carries |
| Possible losses | Each distinction that can be lost, with its condition |
| Inverses | The direction that returns the source, and what it needs |
| Witness | The companion that recovery consumes, and how it is bound |
| Refusals | Each feature that the direction refuses, with its code |
| Limits | The quantities that the direction charges against the caller |

A direction that a definition does not offer is unavailable.

A conversion between two formats needs a mapping between their
definitions. Holding both definitions defines no conversion. A mapping is
a definition. It states its domain as a predicate over the source model,
and the comparisons that it achieves. A request outside the domain, or for
a comparison above those achieved, is refused from that statement.

## 4. Refusals and limits

A refusal of an unsupported feature has one of two sources. The definition
does not admit the feature, or the registry of the receiver holds no
operation for it. The two are distinct in the report, and both are
distinct from corrupt input.

An operation rejects a corrupt length, offset, structure or arithmetic
result whatever the definition says. It stops for cancellation and
enforces the budget of the caller. A definition narrows what a receiver
does. It never relaxes a physical invariant, and it grants no limit.

Limits come from the caller. A definition names the unit of account and
never the amount. For a construct that amplifies work, it names what is
counted: expansions of an alias or an entity, repeat runs, traversals of a
pointer, hops of a link, levels of nesting. The caller supplies the
amount. A maximum that protects the structure of a format, or that follows
from the width of a field, is an invariant of its operation.

## 5. Identity of a definition

A definition is immutable. A pin names it by identifier, revision and a
digest over the exact bytes of its portable form. A short name is an alias
of one pin. A definition that a build ships and a definition that arrives
later enter the registry by the same path and are checked alike. A
definition holds no code of its sender.

## 6. The bootstrap

A receiver understands one thing before it holds any definition: the
bootstrap. It is a protocol invariant and no definition in the sense of
section 1. It has two parts.

- The encoding in which a definition arrives. It is canonical typed CBOR
  under a version of the language that the receiver selects. Each
  reference in it is an exact pin that the receiver resolves offline.
- The local authority envelope, in which the host states the permissions
  and the ceilings of a request.

A definition may describe the grammar of the bootstrap for conformance.
Input from a sender never redefines the grammar by which that input gains
authority. The host alone selects permissions and ceilings.

Every selectable rule outside the bootstrap belongs to a definition.

## 7. The first behaviour case

The case uses one built binary and the file
`crates/isotrip/tests/list-v2.parquet`, which holds a version 2 data page.
Two definitions are supplied after the build. One admits both page
versions, and the binary reads the file. One admits version 1 only, and
the same binary refuses the same file with a refusal that names the
definition.

## 8. Present state

The grammar of the bootstrap is not assigned, and no code reads a
definition in it. The implementation does not meet the rule, and the
register under `docs/architecture/format-register/` lists each place that
breaks it. The first behaviour case is not met.

The implementation compiles two declaration languages.
[Computable semantic profiles, language 1](../profiles/README.md) declares
a flat table over two storage bindings that it fixes by name. The type
declaration `gpd-2007-v1` of the
[fidelity contract](../fidelity/isotrip-fidelity-0.3.md), Profile U §U.6,
gives types to a JSON or a CSV source. Neither declares an envelope, an
encoding or a refusal. The fidelity contract defines its routes in prose.
