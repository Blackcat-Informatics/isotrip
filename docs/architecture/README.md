<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Interchange architecture

The foundation is a **computable specification**. A publisher should be able
to describe a structured format that the reader has never encountered.
A reader with the required codec and reasoning capabilities should then be
able to identify the values, interpret their meaning, explain which claims
follow and predict what would change in another representation.

The [working drafts](../../spec/README.md) define the contract. The
[reference kit](../../reference/README.md) supplies fixed examples.
Follow the [Rust workspace](../../crates/README.md) from the profile
compiler through [exchange and verification](../capabilities/README.md).

## Foundations

Four rules bound every design in this repository. A change that cannot keep
them states the conflict before it is written.

### The typed model stands alone

The typed model and its derive are usable without RDF. A program that reads
its settings from a TOML file into a derived structure needs the model, the
derive and that one format. It needs no RDF and no PurRDF package.

**Reason.** Most programs that read and write structured files hold no
graph. A model that brings a graph library with it is not chosen by them,
and the account of what a conversion loses then reaches only the programs
that already use RDF.

**Test.** Take a program that depends on [`isotrip-value`](../../crates/isotrip-value/src/lib.rs),
[`isotrip-derive`](../../crates/isotrip-derive/src/lib.rs) and one format.
The rule holds when the resolved dependencies of that program name no
PurRDF package and the program reads and writes its file.

**Present state.** The [settings program](../../crates/isotrip-tree/examples/settings.rs)
derives a structure with nested defaults, reads it from TOML and writes
it back. The program and the typed model run without an RDF model.
`python3 -B tools/check.py workspace` checks both dependency trees.
Three PurRDF helper packages remain.

| Package | PurRDF dependencies | Purpose |
| --- | --- | --- |
| `isotrip-derive` | none | Derive the typed mapping. |
| `isotrip-value` | `purrdf-hash`, `purrdf-lex`, `purrdf-xsd` | Inspect errors, account for storage, scan bytes and check layout overlap. |
| `isotrip-events` | `purrdf-hash`, `purrdf-lex` and the model helpers | Map named elements and typed items without an RDF model. |
| `isotrip-tree` | the same three | Read and write application values, validate dates and times, and locate source occurrences. |
| `isotrip-toml`, `isotrip-json`, `isotrip-yaml` | those three and the RDF model | Project a document to a dataset and verify its reconstruction. |

`isotrip-value` hashes the schema and physical layout with `thin-rust-blake3`.
It takes the domains, field framing and stream length prefix from
`thin-rust-frame`. The three document packages use `thin-rust-frame` for
their identity fields and the RDF model for the content digest.

The rule is met when both of these hold:

1. The helpers that the model and the derive take from PurRDF come from
   packages that hold no RDF, or are part of the model.
2. The typed reading and writing of each format stands in a package, or
   behind a boundary, that knows nothing of datasets and whose resolved
   dependencies name no PurRDF package. The conversion of a document to a
   dataset builds on it, in a package that depends on the RDF model.

The second condition holds for JSON, YAML, TOML, XML and CBOR apart from the three
helper packages of the first. The first condition is open: each helper
moves into a package without RDF, or into the model.

### isotrip owns the model, the derive and the account of loss

isotrip owns three things: the typed model, its derive and the account of
what a conversion loses. The readers and writers of general formats belong
in `thin-rust`, and those of the RDF syntaxes in PurRDF. isotrip adds no new
general reader or writer and uses the `thin-rust` one once it exists. The
code of a format that isotrip still holds is split into
[operations and bindings](#operations-and-bindings).

**Reason.** A reader of a format is a general part that many programs need
without a model or a ledger. One home for it gives one implementation to
correct and to measure. isotrip then spends its work on what no general
library does: stating what a structure means, and proving what a change of
format kept.

**Present state.** The typed JSON codec lives in `isotrip-value`.
The document operations in `isotrip-tree` cover JSON, TOML and YAML.
The [event mappings](../../crates/isotrip-events/src/lib.rs) cover XML and
CBOR. The structural reader also uses the CBOR mapping for the fixed
[bootstrap encoding](../../spec/formats/README.md#6-the-bootstrap).
Each format moves to the
`thin-rust` reader of a format when that reader is published. The gzip decoder in
`thin-rust-deflate` checks each header and reports it before it decodes the
member. The [binding](../../crates/isotrip-octets/src/members.rs) applies
the definition to that header and decides whether to admit a further member.
The [line binding](../../crates/isotrip-octets/src/lines.rs) and the
[record binding](../../crates/isotrip-columnar/src/delimited.rs) use
`thin-rust-delimited`. The first keeps the byte range and separator of each
line. The second passes the delimiter, quote, line ending and bare null
spelling from the definition and interprets each field under its column type.
[`boundary.toml`](boundary.toml) lists the packages that are split so far.

**Test.** `python3 -B tools/check.py boundary` holds each listed file to its
part, as [operations and bindings](#operations-and-bindings) states. No check
finds a new reader or writer. Review reads for it.

### Every outside crate needs approval

An outside crate is a package that belongs to none of PurRDF, thin-rust,
EntailKit, GMEOW Ontology and isotrip. An outside crate enters a manifest
only with approval, and the pull request that adds it states the approval.
[`deny.toml`](../../deny.toml) lists every outside package that a lockfile
may hold, each with the reason that it is there, and
`python3 -B tools/check.py outside` enforces the list.

**Reason.** An outside package is code that changes without review here and
runs beside the data of every user. A stored record reads the same in many
years when isotrip owns the code that defines its bytes. A list that names
each outside package, with the members that depend on it and the packages
that bring it, keeps what a user must trust small enough to state.

**The entry.** Each entry gives a package and a reason of one form, with the
clauses that hold and in this order:

```text
MARK: chosen by NAME, NAME; brought by NAME, NAME; through NAME, NAME
```

`MARK` is one of three:

- `approved`: `pyo3` or `wasm-bindgen`, for the members that the entry names
  under `chosen by`, or a package that an approved package brings.
- `due for removal`: a crate that isotrip replaces by its own code, or a
  package that such a crate brings. The entry records a use that ends.
- `inherited`: no member chooses it, and one of our own published crates
  depends on it directly or through other `inherited` packages. That arrival
  ends in the repository of the crate, and another listed package may bring
  it too.

An entry marked `due for removal` or `inherited` is no approval.

The clauses are:

- `chosen by` names the members of the three workspaces that depend on the
  package directly. The mark says whether that use is approved.
- `brought by` names outside packages that depend on the package directly
  and have an entry with the same mark. No package of ours stands here. The
  clause names packages through which the mark holds and need not name every
  one that depends on the package.
- `through` names our own published crates that bring the package: the
  packages outside the three workspaces from which a path of outside
  packages leads to it. A direct dependency counts, so `purrdf-stack` stands
  under `through` for `libc` and `purrdf-testkit` for `wasm-bindgen`. The
  set is taken over the three lockfiles together.

A package that packages of several marks bring has one entry, with the first
of these marks that applies: `inherited`, then `approved`, then
`due for removal`.

**Test.** The check reads `Cargo.lock`, `bindings/Cargo.lock` and
`conformance/identity/Cargo.lock` and the manifests of their workspaces.
`make policy` runs it. It reads every kind of dependency, because a lockfile
records normal, build and development dependencies alike. The rule holds
when all of these hold:

1. Every outside package in a lockfile has an entry in the list, a path or
   Git package that has the name of one of ours included, and every entry
   names a package that a lockfile holds, so the list shrinks with each
   removal.
2. A member of a workspace depends directly on an outside package only where
   the entry of that package names the member under `chosen by`.
3. The entries stay true. Each member under `chosen by` depends directly on
   the package in a lockfile, and so does each package under `brought by`.
   Each package under `brought by` is an outside package with an entry of
   the same mark. The `through` clause names exactly the crates that the
   lockfiles give, no more and no fewer. The reasons then stay true as the
   removals land.
4. Each entry has the form. The mark is one of the three, an `inherited`
   entry has a `through` clause and no `chosen by` clause, an entry marked
   `approved` or `due for removal` has a `chosen by` or a `brought by`
   clause, and an entry has the keys `crate` and `reason` and no other, so
   that it restricts no feature.
5. Each dependency that a lockfile records names one package of that
   lockfile, as in every lockfile that Cargo writes.

The check reads the marks and does not enforce them. It does not verify that
`approved` stands only on `pyo3`, `wasm-bindgen` and what they bring, and it
does not verify the precedence. A reviewer reads each mark in `deny.toml`.

A failure names the lockfile or the entry, the package, and for an unlisted
package the chain of dependencies that brings it. It ends with what to do:
remove the dependency, or name the package or the member in `deny.toml` and
state the approval in the pull request.

The check recognizes one of our own packages in two ways. A lockfile package
without a source is a member when the root workspace, the `bindings`
workspace or the conformance program holds a package of its name and version.
A package from crates.io is one of our published crates when its name is
`purrdf`, `entailkit` or `isotrip`, or begins with `purrdf-`, `entailkit-`,
`isotrip-`, `thin-rust-` or `gmeow-`. Every other package is outside, so a
path or Git package that has the name of a member or of a published crate of
ours is outside and needs an entry. crates.io reserves no beginning of a
name, so the second way holds only while each project alone publishes under
its own. A
package of ours whose name begins otherwise counts as outside and needs an
entry.

An entry names a package and covers every outside package of that name. The
check follows each dependency to one package, by name, version and source,
so a package of ours neither hides an outside package of its name nor lends
it the members that depend on ours. A dependency of a package of ours on an
outside package needs no entry of its own: the `through` clause of the
package states it.

cargo-deny refuses a table or a key that it does not know. Its `allow` list
matches whole names and exempts only the members of one workspace, so it
would refuse every PurRDF package. The list is therefore held as `features`
entries that restrict no feature: cargo-deny accepts them and acts on nothing
in them. This uses the key beside its purpose. `cargo deny --locked check
bans sources` checks the root workspace and `bindings` for banned packages,
two versions of one package and unknown sources. It does not check
`conformance/identity`.

**Present state.** No entry is marked `due for removal`. The members of the
three workspaces depend directly on two outside crates, `pyo3` and
`wasm-bindgen`, and both are `approved`. The `inherited` entries arrive
through our own published crates and end in the repositories of those
crates. These entries start the chains of the list:

| Outside crate | Mark | `chosen by` | `through` |
| --- | --- | --- | --- |
| `getrandom` | `inherited` | | `purrdf-sparql-eval` |
| `libc` | `inherited` | | `purrdf-sparql-eval`, `purrdf-stack` |
| `windows-sys` | `inherited` | | `purrdf-stack` |
| `pyo3` | `approved` | `isotrip-python` | |
| `wasm-bindgen` | `approved` | `isotrip-wasm` | `purrdf-testkit` |

Every other entry is a package that one of these crates brings. The list
holds no entry for the conformance program: its lockfile holds only packages
that arrive through our own published crates.

### A format is a definition

A format is a definition. Code names no format.

- An algorithm stays code, as a typed operation with bounded operands.
  Every choice and every composition is declared: the envelope and its
  parts, what is read, skipped or refused, the encodings that are admitted
  and the one that the writer produces, presence, nesting and the mapping
  of physical values to typed values.
- A refusal of an unsupported feature comes from the definition, which
  does not admit the feature, or from the registry, which holds no
  operation for it. A refusal of that kind that an adapter decides alone
  is a bypass.
- An operation still rejects a corrupt length, offset, structure or
  arithmetic result, stops for cancellation and enforces the budget of the
  caller. No definition makes an invalid envelope valid.
- Limits come from the caller. The engine holds no table of limits.
- Discovery, planning, conversion, verification and recovery consume one
  registry. The account of what a conversion loses is computed from the
  mappings between definitions.
- A document that isotrip itself defines and that another party reads is
  a format: a report, a ledger, a witness, a published product and a
  logical exchange document each have a definition under a version of
  their own.
- One thing is no definition: the bootstrap. It is the encoding in which
  a definition arrives and the envelope in which the host states the
  permissions and the ceilings of a request. Input from a sender never
  redefines the grammar by which it gains authority.

**Reason.** The purpose of this repository is a computable specification:
a format that the reader has never met can be described to it. A format
that exists as a member of an enumeration, an entry of a name table or a
function of its own can be added only by a change to the code, and what
it admits can be read only in that code.

**Test.** Two checks, and both must hold.

1. Behaviour. One built binary takes a definition that is supplied after
   the build and reads a structure that it has not met. A narrower
   definition changes what the same binary admits from the same file. The
   check runs on the public path, and no registry exists for tests only.
2. Source. `python3 -B tools/check.py formats` fails on a format name in
   dispatch, a default, a signature, a route table or a loss table outside
   definitions and operations.

**Present state.** The rule holds for part of the library.
[Structural definitions](../../spec/formats/README.md#8-structural-language-1)
drive the uncompressed Parquet and Arrow IPC table directions and a
delimited projection. Definitions of the models of opaque octets and of
ordered lines drive the whole extent, a sequence of gzip members and the
division of UTF-8 text into lines, with their bindings in
[`isotrip-octets`](../../crates/isotrip-octets/src/lib.rs). The host joins
those operations to its registry, and a name of octets or a gzip layer in
an endpoint selects its definition. The model divides no text into lines
itself: a caller that admits a unit supplies the operation in
`UnitOptions.lines`. For a JSON asset the caller supplies the ordered
tree binding in `UnitOptions.tree`. Without it, admission of that asset
fails with a missing capability. Documents, typed objects, named records,
text matrices and edits use the same registered tree definition.
The registry compiles the physical directions
before opening the source. The ordered row model has no predicates.
A [semantic profile](../../spec/profiles/README.md) can interpret those
rows. The matrix schema and the readable document projections have
separate contracts.

The [format register](format-register/README.md) lists the places that
break the rule: each direction that does not run from a definition, each
limit that is hidden policy, each table that names formats, each refusal
that an adapter decides alone and each route that a document defines in
prose. Its document states what the search does not find. A row is held
by its identity, its place and its count. The guard lets a row leave only
when the text of its anchor is gone from its file. A change removes the
rows of the path that it replaces and adds none for code that it adds or
alters. The count of rows rises only by a place that the register missed,
in a change that leaves the file of the place byte for byte as it was. A
row on an operation that a declaration selects takes the state
`definition` and names the behaviour case that shows it. The behaviour
cases exercise page admission, both typed transfers, a supplied catalog,
the inverse of a delimited climate projection, the admission of a second
gzip member, a last line without a separator, repeated object names and
insertion of a member. The reader of a map of layout `02` in
[`map.rs`](../../crates/isotrip-wire/src/assets/map.rs) counts lines at
the line feed in its own code, and the register keeps its rows.

The [programme check](format-programme.md) tests the boundaries of the
rule on paper against the 48 formats of the planned programme.

## Operations and bindings

Every adapter of a format is two parts.

- An **operation** knows the bytes and nothing of isotrip. It uses no type of
  an isotrip package and no item of its own package outside the operation
  modules. It has its own types for features, limits and errors.
- A **binding** knows the contract and nothing of the bytes. It registers the
  operation, passes the operands of the definition as parameters and maps the
  events of the operation to the model. It holds no literal, offset or tag of
  a format.

**Reason.** An operation that depends on nothing of isotrip can move to the
library that owns its format. A binding that holds nothing of the bytes
keeps what a format admits in its definition.

[`isotrip-matrix`](../../crates/isotrip-matrix/src/lib.rs) binds the
reader and writer of `thin-rust-delimited` to a
[rectangular text definition](../../crates/isotrip-format/src/matrix.rs).
A visitor sees each decoded cell, its quoting choice and the ending of
each row. A named record uses the first row for field names. A matrix
keeps that row as data. Neither reading needs RDF or a semantic profile.
The asset binding checks the fixed grammar of Profile 02 before it
projects cells to RDF. A different delimiter or quote belongs to a
separate document mapping.

[`isotrip-tree`](../../crates/isotrip-tree/src/lib.rs) runs without an
RDF model. Its [operations](../../crates/isotrip-tree/src/operation/mod.rs)
scan ordered occurrences, locate scalar ranges, spell replacements and
splice source bytes. Its bindings select traversals, apply exclusions and
map occurrences to typed values, records and matrices. The command
passes the address and value forms of an edit to the binding. The
[JSON cover](../../crates/isotrip-json/SPEC.md) projects the resulting
tree to RDF and verifies the inverse under the same profile identity.
The [document bindings](../../crates/isotrip-tree/src/documents.rs)
select table assignments or a stream of documents. The TOML and YAML
covers consume those same occurrences. Application values and edits
need neither cover nor a semantic profile.

[`isotrip-parts`](../../crates/isotrip-parts/src/lib.rs) gives the reader
ordered ranges of headers, parts and boundaries without an RDF model.
The [operations](../../crates/isotrip-parts/src/operation/mod.rs) scan the
original bytes and visit decoded bodies. The binding selects the transfer
operation for each declaration. The [MIME cover](../../crates/isotrip-mime/SPEC.md)
projects these occurrences and verifies the reconstructed source.

[`isotrip-outline`](../../crates/isotrip-outline/src/lib.rs) reads block
spans and ordered lines without the RDF model. The [outline definition](../../spec/formats/README.md#outlines)
selects a traversal and its operands. The host can inspect, edit and
author sources directly. The [Markdown projection](../../crates/isotrip-markdown/SPEC.md)
consumes the admitted block scan. The [Org projection](../../crates/isotrip-org/SPEC.md)
verifies each occurrence against a fresh reading of the cover.

[`boundary.toml`](boundary.toml) lists the files of the two parts of each
adapter package that is split. `python3 -B tools/check.py boundary` checks
them, and `make policy` runs it. It reads the source files that the name scan
of the [format register](format-register/README.md) reads, without comments
and inline test modules. It fails when:

- a listed path does not exist, an entry covers no source file, both lists
  cover a file or no entry covers a source file of a listed package;
- an operation file names an `isotrip_` package, takes a `crate::` path
  outside the operation modules or a braced `crate::{` import, or gives
  `crate` another name. The check also rejects `super` paths that climb
  above the operation entry, including paths within grouped imports.
- a binding file holds a byte literal, a byte string, a hexadecimal integer,
  an array of two or more integer literals, a left shift of an integer literal
  or a conversion between bytes and integers such as `from_le_bytes`.

The check judges no content of a string or character literal. It does not see
a decimal offset under a constant name, a spelling in a string literal, or a
literal that arrives from the operation. A reviewer reads for these.

## From a declaration to an exchange

```mermaid
flowchart TD
    P[Published profile and pinned dependencies] --> D[Declared interpretation]
    S[Source bytes] --> A[Adapter]
    A --> V[Logical view]
    D --> V
    D --> L[Contract ledger]
    V --> Q[Plan and projected ledger]
    L --> Q
    R[Request and permissions] --> Q
    Q --> T[Stage target and witnesses]
    T --> C[Check forward and return comparisons]
    C --> E[Commit products, report and realized ledger]
    E --> I[Independent verifier]
    R --> I
    S --> I
```

For a satellite product, a decimal encodes a number. A binding identifies
the quantity, unit, measurement method and frame. An assertion about a
model run needs its own provenance. The [climate case](../../examples/climate.md)
shows why retaining every digit can still leave a question unanswerable.

## Logical and physical identity

[Profile U](../../spec/fidelity/isotrip-fidelity-0.3.md) defines a unit
`(D, A)`. The explicit view is the RDF 1.2 dataset D. A is an ordered
sequence of assets with exact bytes, media and profiles. The expanded view
adds each profile's complete generated named graphs. Recompute those graphs
and check ownership before eliding them. A digest alone cannot reconstruct
the source or validate a supplied expansion.

Allow a validated archive, an asset-backed view and a resident dataset to
serve the same logical reads. Use local integer IDs for joins and resolve
terms when needed. Check equivalence at the declared boundary. Two encodings
can agree under unit equality while differing under wire equality. A direct
native conversion can implement its specified projection without constructing
a graph. The [RDF integration](../../integrations/README.md) defines the
checks for implementations that expose one.

## Repository map

| Responsibility | Where to work | Evidence to look for |
| --- | --- | --- |
| Standard and future design | [Specifications](../../spec/README.md) | Edition, section, role and distinguishing case |
| Domain interpretation | [Published profiles](../../profiles/README.md) | Dependencies, bindings, restrictions and rights to reuse |
| Planning and exchange | [Capabilities](../capabilities/README.md) | Request, stage boundaries and verified result |
| Shared implementation | [Rust](../../crates/README.md), [adapters](../../adapters/README.md), [integrations](../../integrations/README.md) | Public consumer and comparison at each boundary |
| Deployment | [Bindings](../../bindings/README.md), [embedded](../../embedded/README.md) | Observable behavior for each build and host |
| Qualification | [Conformance](../../conformance/README.md), [vectors](../../vectors/README.md), [benchmarks](../../benchmarks/README.md) | Repeatable results with stated scope |
| Interpretation and reproduction | [Examples](../../examples/README.md), [reference](../../reference/README.md) | Expected answers and immutable inputs |
| Input safety | [Threat model](../THREAT-MODEL.md) | Resource limits, trust assumptions and refusal boundaries |
