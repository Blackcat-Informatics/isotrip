<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Format definitions

This normative companion states what a format definition is and what it
must say. It assigns no edition 0.3 wire tag, route or report field. The
[architecture](../../docs/architecture/README.md#a-format-is-a-definition)
gives the reason and the state of the implementation. The
[check against the adapter programme](../../docs/architecture/format-programme.md)
gives the cases that the statements of sections 2 to 4 answer.

The [specification publication](publication.md) connects these declarations
to their texts, examples, evidence and comparisons for interactive reading.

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

A direction is one of reading, writing, describing or editing a format. For each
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
from the width of a field, is an invariant of its operation. An extent
that enters an identifier belongs to the accepted structure that the
definition declares and grants no limit.

### Portable preset

The portable preset, `Amounts::PORTABLE`, is a set of ceilings that a caller
selects by name; no type supplies it by default. Loading an installed record
declaration and several package presets start from it. The host
command starts its operation ceilings from it and applies each ceiling that
the caller states. For a command document, the tree, matrix, document and
part ceilings start from their own presets, which the caller can only lower.
`isotrip convert` applies the caller's ceilings to all of them. Each ceiling
is inclusive and
counts the quantity of its name.

| Quantity | Ceiling |
| --- | ---: |
| `DeclarationBytes` | 1048576 |
| `Pins` | 256 |
| `Edges` | 4096 |
| `Path` | 64 |
| `Depth` | 32 |
| `Values` | 1048576 |
| `Text` | 1048576 |
| `Fields` | 4096 |
| `Checks` | 4096 |
| `Facts` | 4096 |
| `Input` | 1048576 |
| `Decoded` | 1048576 |
| `Product` | 1048576 |
| `Rows` | 1048576 |
| `Cells` | 1048576 |
| `Evaluations` | 1048576 |
| `Assertions` | 1048576 |
| `Lookups` | 1048576 |
| `Additions` | 1048576 |
| `Quads` | 1048576 |
| `Digits` | 64 |
| `Scratch` | 67108864 |
| `Work` | 16777216 |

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

## 8. Structural language 1

The [typed declarations](../../crates/isotrip-format/src/definition.rs)
give the grammar of this edition. The [publisher](../../crates/isotrip-format/examples/publish.rs)
constructs the examples. The [command contract](../../examples/format-exchange.md)
gives the local authority envelope and complete requests.

Encode each `FormatSpec` and `MappingSpec` separately with the deterministic
typed CBOR codec. Use the same codec for the `Pin` that holds the absolute
identifier, positive decimal revision and SHA-256 of the exact bytes.
The digest covers the declaration alone. Require a byte-for-byte match
after decoding and encoding. Resolve references only in the authorized
store. Reject any change of identity, revision or digest. A mapping
commits to both endpoint pins. The target must offer a reader that admits
the output of its writer.

A catalog binds carrier names, alternate spellings, interpretation tokens
and media types to exact storage pins. The [catalog grammar](../../crates/isotrip-format/src/catalog.rs)
also defines imports by name, endpoint roles and permitted methods.
A projection binds a separate storage pin and selects columns by name,
predicate, type and presence. A specialized coefficient interval fits
the declared interval at the same scale. The context predicate and unit
must match exactly. The catalog assigns the languages of both witnesses.
The [distribution publisher](../../crates/isotrip-format/examples/distribute.rs)
uses the same typed encoding and pin checks as a supplied publication.
The host admits one additional catalog with distinct names, media types
and tokens. A local name binds its exact pin. The host may also supply
a restricted storage definition for any registered alias. It must preserve
the edition, named parts, envelope literals and positions, terminal read
operation and, when present, the complete writer and edit traversals.
An empty traversal withdraws that direction. A reversible exchange
requires both reading and writing.

Opening a catalog validates all its entries. An unsupported model
rejects the whole catalog, including otherwise readable entries.
Install compatible readers before distributing a catalog that uses
new models. Keep the prior catalog root and its referenced store
together and restore both when rolling back the reader.

Count both mapping references against `Edges`, even when their pins
match. Within a mapping or catalog, deduct the columns of each distinct
storage declaration and the fields of each mapping or projection from
`Fields`. Opening a definition or resolving a mapping against an
independent store charges that request for its own declarations.
The remainder bounds the width of each physical schema. For example,
a mapping with two distinct three-column declarations and no explicit
field selection needs six fields to resolve and nine to run.

Each storage binding gives the outer-to-inner operation order. Check the
input and output ports and the local availability of every operation.
Each scalar in the type set requires a locally available cell operation.
Withdrawing an operation prevents every plan that requires it. A prefix
or suffix consumes one literal in declaration order. For a page
reader the two level decoders are alternatives selected by the page
header. The writer uses one level representation. Array and record
traversals use their own operands. The [columnar contract](../../adapters/columnar.md)
states the physical preconditions, admitted values and generation rules.
An empty direction is unavailable.

An optional operation names its parent operation and the feature that
selects it. The compiler records the receiver's available extensions
for each read traversal. At the point where a feature occurs, reject an
explicit exclusion first. Otherwise run the registered extension or
report a missing capability. Withdrawing an extension leaves inputs
that lack the feature readable. A write traversal needs no extension: it
refuses content that holds an excluded feature and carries every other
feature itself.

The operations of the row model consume one named primary part and the
ordered row model. The models of opaque octets and of ordered lines have
operations of their own, and a receiver that holds no operation of a
model refuses a definition of that model as a missing capability. A
traversal of rows changes its extent by a prefix and a suffix alone, and
one that holds an operation of octets is a composition that the receiver
lacks. A definition can withdraw its writer with an empty traversal.
Where it offers a writer of octets or lines, the reader must hold the same
steps in the same order. A difference is a conflict before the write.
A mapping, an import and a projection relate tables. Each of their
endpoints is a definition of rows, and an
endpoint of another model is refused as a missing capability before a
plan is reported or a source is read. Other
sets of parts or model identities require operations that understand
them. A self-describing input supplies its own names,
types, order and nullability. A declared schema constrains that input.
A record source requires a schema. No physical direction supplies
predicates, keys or facts.

A [text matrix](../../crates/isotrip-format/src/matrix.rs) holds ordered
rows of equal width. An empty field is present. The `TextRecords`
operation takes the field separator and quote from the definition.
`MixedEndings` admits a noncanonical row ending through `AlternateEnding`.
`LastRecord` admits a final record without a separator through
`FinalRecord`. The writer chooses its canonical ending, quotes all cells
or only those that need quotes, and checks the reopened matrix. A named
record has a separate choice for quoting empty fields.

Profile 02 uses the installed matrix registration. A replacement definition
for that registration must preserve its delimiter, quote and canonical
ending to admit a Profile 02 asset. The record companion of a typed file under
that profile also keeps the installed spelling of empty cells so another
receiver can verify the same bytes. A separate export of named records uses
the selected writer's empty-cell rule.

A table definition states how a unit holds a physical table. `assets` lists
the assets in order: the source file once, and the rows as text at most
once. Each has its asset profile, and the text names the registration that
writes it. A unit holds a table only if every asset has the stated place,
profile and media type. A unit that holds a table in the form of another
definition is refused, since an export would pass its rows over. Text beside
the source file counts as its rows if a registered matrix has its media type
or no registration of the receiver has it. `columns`
is the fewest columns of an admitted table. `exact` lists the column
properties that a source shares with a declared target binding. Name, kind
and scale are always among them, since a cell would otherwise change its
meaning. `omissions` lists the distinctions that the text of a table may
omit, a null and the structure of a list. Each one that a text omits is a
loss at its cell, and a table that holds another one has no text. `text`
is optional and states what stands in their place. Its `null` is the text of
a null. Its `list` gives the `separator` between two elements, the text of a
`null` element and whether a mapping can `read` a text as a list. All of them
are stated together. A definition without `text` spells a null as an empty
text, joins list elements with a comma and a space, and reads no list. Where
`read` holds, each separator ends an element, an element equal to `null` is a
null and an empty text is a list without elements. The separator is then not
empty and the text of a null element does not hold it, or the definition is
refused with `E_SCHEMA`. `direct`
permits a transfer between two tables without a unit. `E_EXCLUDED` names
the definition that excludes a table. The installed definition is implicit.
A step that reads or writes a typed file, or writes text, under a supplied
one names its pin, and a replay under another definition is refused.

A loss definition states what a conversion can lose. Each rule in `losses`
names one loss of an operation, such as a null cell or the language of a
literal, and gives its `code` and `note` in a report, its `distinction` and
its `targets`: `Rows` for a physical table, `Records` for a matrix or an
ordered document and `Dataset` for an RDF syntax. A code holds lower-case
ASCII letters, digits and hyphens, and no two rules share a loss or a code.
A conversion that needs a loss without a rule for its target is refused with
`E_LOSS`, whatever its preset permits. The installed definition is implicit. A
step that writes one of these targets under a supplied definition names its
pin, and a replay under another definition is refused.

The matrix mapping names the text, sequence and batch endpoints, their
directions, the two compared features and the spelling witness. It orders
the recovery methods. A receiver intersects them with the caller's
choices and checks the costs of the inverse. See
[Profile N](../fidelity/isotrip-fidelity-0.3.md#n1-csv-to-json-with-an-exact-optional-return)
for the installed spelling and the comparison of witnesses.

An ordered tree retains each occurrence, its parent, ordinal, path and
source span. A repeated member name still has a distinct occurrence.
`OrderedValues` reads this model and reopens the product of its writer.
The source bytes, number of occurrences, depth and aggregate path bytes
enter the [identity of the cover](../../crates/isotrip-json/SPEC.md#identity).
Apply the smaller of each declared extent and the corresponding local
ceiling. A lower ceiling leaves the identity unchanged.

The ordered asset of Profile U uses the same traversal without cover
paths. Its depth is bounded by the source length and the caller's depth
ceiling. The document cover depth applies only to the cover.

The traversal offers `RepeatedKey` through `RepeatedKeys`. The typed
object mapping requires unique text keys. Its exclusions cover byte
strings, temporal values, enum tags that are neither external nor
internal, non-text keys, non-finite numbers and present nulls. An
internal tag is the first member of its object. The matrix mapping requires
rectangular rows of text. Neither mapping requires an RDF projection.

The [edit direction](../../docs/capabilities/README.md#edit-a-document)
reads the source with `OrderedValues` and selects `ReplaceScalar`.
`InsertMember` supplies the optional feature `Insertion`. The receiver
has no operation for `Removal`, `CompositeTarget`, `NullContent` or
`NonFiniteNumber`. Check explicit exclusions before reporting a missing
operation. The same read traversal must admit the whole edited product.

An empty field selection preserves all columns. Otherwise select by
unique source name, in mapping order, and use the declared target names.
Compare every type, presence and value after reopening the primary.
Refuse omissions unless the mapping selects a witness and the inverse
joins by ordinal. Retain omitted cells in source column order for every
row. Check the primary before consulting the witness. Bind the report
to the mapping pin, input digest, source schema, row count, omissions,
row digest, primary digest and optional witness digest. Recovery requires
the independent commitment to that report. It returns structural rows.
Before committing, admit the complete verification input under both
`Input` and `Decoded`. Count the source, primary, report and any witness.
Allow for decoding the report, validating the restored rows and returning
the encoded rows and schema under the same receiver ceilings.
Exact input bytes require separate evidence.

The [format register](../../docs/architecture/format-register/README.md)
tracks the directions that still need definitions. The optional
[semantic profile language](../profiles/README.md) and the type declaration
`gpd-2007-v1` of the [fidelity contract](../fidelity/isotrip-fidelity-0.3.md)
supply interpretations with separate authority.

### Ordered parts

An [ordered part definition](../../crates/isotrip-format/src/parts.rs)
selects `HeaderParts` to scan a message and reopen its exact source.
Each part retains its parent, ordinal and absolute ranges. The root is
at depth zero. The definition selects the implicit transfer and maps
case-insensitive declarations to body decoders. An excluded transfer or
nested part gives `E_EXCLUDED` with the definition identity. A missing
decoder gives `E_CAPABILITY`. Unknown declarations and malformed bodies
remain visible as defects unless the definition excludes the observation.
Only complete successful transfers yield decoded digests.

The [cover identity](../../crates/isotrip-mime/SPEC.md#cover-and-identities)
commits to the declared name, vocabulary and five extents. The receiver
applies its own ceilings independently. Charge `Fields` per header,
`Values` per part, `Work` for each visited part extent and `Decoded`
for bytes emitted during transfer validation. Bound the projected graph
by `Quads` and the reconstructed source by `Input` and `Product`.
Exact export requires a writer and one asset whose reread reproduces the
whole unit.

### Outlines

The [outline definition](../../crates/isotrip-format/src/outline.rs)
selects a source identifier, vocabulary base, grammar, operations and
excluded heading levels. A forbidden level gives `E_EXCLUDED` with the
definition identifier. A missing operation gives `E_CAPABILITY`. A
ceiling below the required level gives `E_LIMIT`. Receiver ceilings
do not enter document identity.

| Traversal | Declared operands | Optional operations |
| --- | --- | --- |
| `BlockSpans` | Profile name and version, maximum unit bytes, overlap and anchor context | `AuthorBlocks` reads the authoring view. `MaskCode` transforms a decoded scalar. |
| `HeadingLines` | Ordered task words, identifier and word bounds, source bytes, node count and maximum level | `DraftLines` writes fresh lines. The edit chain adds `ChangeLines` after `HeadingLines`. |

The [Markdown reading](../../crates/isotrip-markdown/SPEC.md) splits a
unit at a newline or a scalar boundary. Its maximum fits the widest
UTF-8 scalar and exceeds its overlap. The context bound affects a
stand-off anchor only. The [Org reading](../../crates/isotrip-org/SPEC.md)
recognizes task words in headings. A word outside the vocabulary stays
in the title.

The reader charges `Work` and bounds source bytes, storage, occurrences,
nesting, projection statements and reconstructed bytes. An exact writer
requires the same scan as its reader. Its source asset must agree with
the entire unit on reread. A native graph export accounts for
each omitted source asset in the shared loss ledger.

### Table assignments and document streams

The [document definition](../../crates/isotrip-format/src/documents.rs)
gives the source identifier, vocabulary, cover name and version, phase
limits and exclusions. It selects one of two traversals for each available
direction. A writer requires a matching reader. The edit chain appends
`ReplaceScalar` to that reader.

| Traversal | Source structure | Optional operations |
| --- | --- | --- |
| `TableAssignments` | One table with ordered statements, keys, nested tables and scalar spans | `TemporalAssignment` admits dates and times. `WideAssignment` admits integers above the signed 64-bit maximum. `InsertAssignment` adds a key. |
| `DocumentStream` | Ordered roots with markers, trivia and lexical occurrences | `AliasReference` admits acyclic aliases when the grammar permits them. `NextDocument` admits a further root. `InsertEntry` adds a key. |

A lexical read preserves the source. Typed projection is a separate
choice. The [table mapping](../../crates/isotrip-toml/SPEC.md#application-model-mapping)
requires text keys. Its integers fit the signed 64-bit range. A definition
that does not exclude `WideInteger` extends that range through the unsigned
64-bit maximum. The mapping distinguishes temporal values from text. The [stream mapping](../../crates/isotrip-tree/src/stream.rs)
resolves Core scalars and aliases. It checks for duplicate resolved keys
and permits scalar keys in maps. A lexical stream can contain values
that a typed projection refuses. A receiver reports an explicit exclusion
before a missing operation for the same feature.

The extent of a cover enters its identity. A receiver can lower its own
limits without changing that identity. Each scan checks input bytes,
occurrences, nesting and model storage. A stream also limits the number
of documents, numeric conversion, partition spans and storage for
projection and reconstruction. The typed document count can be lower
than the lexical count. The [command](../../docs/capabilities/README.md#rewrite-typed-documents)
can emit a fresh spelling or change selected source ranges.

### Single-root event mappings

An [event definition](../../crates/isotrip-format/src/events.rs) maps
one complete root to typed events. The [binding](../../crates/isotrip-tree/src/events.rs)
checks the whole source, including fields an application skips. A writer
requires the reader for the same pin. It reopens the complete product
before returning it. A rewrite preserves the mapped values and discards
source spelling. This route offers no source cover, edit or byte recovery.

| Traversal | Mapping | Optional operation |
| --- | --- | --- |
| `NamedElements` | Entry zero is the root of the [layout](../../crates/isotrip-events/XML.md). Expanded names bind attributes and children to fields. Content holds scalar text, consecutive child groups or an ordered sequence of variants. | `OrderedText` admits nonempty character runs among children. |
| `TypedItems` | Maps preserve typed keys. Text and bytes remain distinct. Integers include bignums in the model range. A writer orders keys by their encoded bytes and refuses duplicate encodings. | `BinaryScalar` admits byte strings as values or keys. |
| `NamedMembers` | A record is an object with unique text member names in the order of the model. An absent option is null. An enum is its variant name, or an object with that one member. | None. |

An element layout must resolve every child reference and distinguish every
mapped field, expanded name and ordered variant in its scope. The emitted
prefixes can differ from the source. For items, `Presence::Array` maps
absence to an empty array and presence to a one-member array.
`Presence::Required` excludes optional projections. An untyped rewrite
leaves ordinary arrays as arrays. The bootstrap in section 6 uses
the fixed item mapping independently of the installed catalog.

The [exchange protocol](../../examples/profile-exchange.md#select-a-command-protocol)
assigns its six document roles to registrations of single roots with named
members. A role selects its registration before applying local storage
overrides.

For named members the definition also declares the white space of a product.
`Compact` writes none. `Lines` states the spaces for each level and the
number of levels that break into lines, which is at least one. The root is
at level one. An array or object at a broken level starts each element or
member on its own line and closes on its own line, also when it is empty. A
deeper one stays on one line with a space after each comma. A space follows
each colon, and a newline ends the document. Options and newtypes add no
level. `Indented` states the spaces for each level and breaks every level
in the same way, but an empty array or object stays on one line. A reader
accepts any white space that the grammar permits.

A definition can also declare the `framing` of a stream of roots. Its steps
then name `FramedRecords` before the traversal, and one alias describes the
whole stream. Without a framing the source is one root.

| Framing | Boundary |
| --- | --- |
| `Lines` | One record on each line. A writer ends each with a newline. A reader also accepts CRLF and a last line without an end. A layout that breaks lines is invalid here. |
| `LengthPrefixed` | The length of the record in octets, in eight little-endian octets, then the record. |

A program reads and writes such a stream one record at a time, with a
blocking or an asynchronous transport. The ceilings below apply to each
record. A rewrite holds the whole stream and applies the input and product
ceilings to it as well. An empty stream has no record. The catalog registers
`record-lines`, compact named members on lines, and `record-frames`, typed
items after their length.

The receiver and the declaration cap input and product bytes, depth, event
count and staging storage. Each scan charges source octets and events to
`Work`. The same ceiling bounds candidate comparisons during a layout
projection. Item staging includes an allowance for the native compound
index before parsing. Element staging bounds the projected model, with
native parsing bounded separately by input size and depth.

### Placed fields

An [image definition](../../crates/isotrip-format/src/image.rs) declares a
fixed octet image: the schema of its fields, its size, the bit position of
every field and the reserved bits. It also declares the RDF term of each
field that has one, and whether a write admits only canonical literals
(`Exact`) or every spelling in the lexical space (`Value`). Its steps name
`PlacedFields`, followed by `FieldTerms` where it declares a term.

A literal names an XSD datatype whose value space holds every stored value
of its field. A reference reads an enum code as the IRI of its entry. A
presence map follows the field that it governs and has no term of its own.
The exclusion `OptionalValue` refuses an absent element, also of a field
without a term.

The receiver's `Work` ceiling bounds the proof that no two fields share a
bit, over all pairs of fields together, and the image fits the `Input` and `Product` ceilings. A layout has a
schema pin and a layout pin, independent of the definition that carries it.
Both pins must match the selected binding on every field access, presence
check and move. A move validates the source terms even when no field changes.

The installed catalog registers no image. A receiver catalog names one, and
`image` reads and writes it: the command opens the `source` octets under
`carrier`, applies each change in `set`, checks the elements that the
definition requires, moves the image to the layout of `to` where that is
present, and replies with the octets and the term of
every element with a term. A move names the fields that it carried, initialized,
dropped and truncated. The command admits at most `Values` elements, whose
terms hold at most `Text` bytes.

### Unit files

A [unit file definition](../../crates/isotrip-format/src/unit.rs) states how
a file carries one complete unit. `headers` holds the first octets of each
envelope, which state its edition. `assets` holds one rule for each asset
profile that the unit admits: its media types, how its source is read and
whether it may start with a byte order mark.

A reader names one envelope operation. A writer names that same operation
and emits its envelope. An empty writer traversal withdraws writing.
The installed definition selects `DirectoryRecords`. A registration under
a distinct name can select a chain or a single payload in both directions.
Replacing the storage under an existing name preserves its operation.

The `endpoints` record names the directory, chain and single payload for
explicit transfer controls. Its members `directory`, `chain` and `single`
are distinct nonempty strings of lower case ASCII letters, digits and
hyphens. The installed names are `itp-a`, `itp-s` and `itp-c`. A storage
selection for the installed unit registration can change these names.
They must not shadow a carrier name, an alternate name or another
endpoint. A separate registration does not add explicit endpoints.

An explicit endpoint selects an envelope under the registered reader.
It checks the header against the requested mode and applies the body and
asset rules with only the prior packages the request authorizes. An
explicit write also requires the writer. It can select an admitted
envelope without changing the default output of a transfer that names
the registration itself. A repack requires writes at both ends for
recovery. A verified copy needs only a read. Discovery omits unavailable
directions and never offers asset routes for a single payload. Each asset
route requires the corresponding reader. Withdrawing the line reader
removes line asset routes and prevents admission of files containing
lines. Files without line assets remain eligible.

For the headers of revision `00 02`, a definition may omit a profile,
restrict its media types or forbid an initial byte order mark in line assets.
It must preserve each remaining assignment and its interpretation from
[the binary specification, §9.1](../protocol/isotrip-specification-0.3.md).
Binding a definition that extends these rules fails with `E_BIND`.
A directory reader also admits the two other envelopes when the receiver
registers their operations and the definition permits them. A chain or
single payload reader admits only its own envelope. Another known header
gives `E_EXCLUDED`. An exclusion of the selected operation gives `E_SCHEMA`.

| Envelope | Operation | Exclusion |
| --- | --- | --- |
| Records and a closing directory | `DirectoryRecords` | none |
| Records that each commit to the one before | `ChainedRecords` | `RecordChain` |
| One payload without records | `SinglePayload` | `SinglePayload` |

The registered reader checks the following features where they occur,
after verifying the envelope and before expanding the affected body.
Directory and chain readers share all three operations. A single payload
can use only the last. An explicit exclusion gives `E_EXCLUDED` even if
the receiver lacks the operation. Otherwise a missing operation gives
`E_CAPABILITY`. Both identify the body offset and the record when present.

| Body | Operation | Exclusion |
| --- | --- | --- |
| MAP and its parts | `AssembleParts` | `MappedAsset` |
| TABLE or TABLEPART | `RestoreColumns` | `ColumnAsset` |
| Compressed record or single payload | `ExpandFrame` | `CompressedBody` |

Use `UnitFile::select` and `SelectedUnit::open` to apply the same
registration to the header, body operations and asset rules of a
self-contained file. For an explicit endpoint use `UnitFile::select_mode`
and `SelectedUnit::open_with_store`. The physical `Reader` and `unpack` interfaces take
an explicit mode and impose no registration restrictions.

The single payload carries no assets. Its writer refuses a unit with
assets with `E_SELECTION`. No writer falls back to another envelope.

The [binary specification](../../reference/isotrip-0.3/isotrip-specification-0.3.md) fixes the octets inside
an envelope. The catalog registers `itp`. The first registration of a unit
file also carries the witness of each conversion. A registration whose
headers the receiver does not implement keeps its name and its place, and
each conversion that uses it is refused with `E_CAPABILITY`. A conversion
that needs no witness still runs.

### Dataset documents

A `DatasetBinding` names a native grammar by canonical media type and a
route for dataset comparison. Each direction uses `DatasetText`. The
receiver checks the grammar against the installed codec, including base
resolution and graph support. Use discovery to select endpoints with a
common route and both directions for intrinsic return. The source needs
no semantic profile. A replacement for an installed name keeps its grammar,
route, internal role, graph inventory and base rules.

The graph inventory is `Default` for the default graph alone, `Occupied`
when a name requires a statement and `Declared` when an empty graph has its
own spelling. Report the number of unrepresentable graphs as `E_LOSS`.
A definition may also exclude named graphs, triple terms, directional
literals, a supplied base or capture of the original. A use of an excluded
feature returns `E_EXCLUDED` with the selected definition identifier.
A missing operation returns `E_CAPABILITY`.

For example, supply the pin and bytes of `examples/definitions/trig12.cbor`
in the storage selection and store. Convert a dataset with a directional
literal inside a triple term. Repeat with `trig12-narrow.cbor` and its
pin to refuse the same input. The examples use the same grammar.

Intersect document bytes, graph count and work with the receiver ceilings.
Controlled readers also enforce `parser_memory` and charge parser progress.
Line readers charge input bytes against work. Their parser has no storage
admission callback. The receiver refuses a line grammar that sets
`parser_memory` and a controlled grammar that omits it. The input and
resident model limits still apply. Check each staged product under the output
allowance and compare the complete dataset under one blank node bijection.
The [fidelity contract](../fidelity/isotrip-fidelity-0.3.md#n3-native-rdf-bindings)
defines the view and exclusions. Set `Engine.document` for document size
and record counts, `Engine.rdf` for native datasets and `Engine.file` for
archive budgets and required schema pins. The archive ceilings apply on
both read and write, including the binary dataset body in `Engine.file.rdf`.
The physical registry supplies the asset readers.

The installed distribution selects the exchange grammar and the grammar
for embedded claims by role. A physical exchange between two profiles
appends the pin of a replacement exchange grammar to the contract context
after the physical endpoint pins. Verification and recovery require the
same selection.

### Recovery of document trees, part trees and outlines

Keep the Rust `Product` and the selected reader definition for sidecar
or archive recovery. The resident unit carries the registration and the
selected pin through export, including mapped export. Recovery checks
both, reopens the sole asset and compares the entire unit before replay.
The recovered unit retains the same requirement. The archive stores the
datasets and assets alone. A `transcode` reply with a source document
witness includes `documentReader`. Its `carrier` names the registration and
its `pin` holds the canonical pin in hexadecimal. A returned occurrence
in the ledger records retention in the reopened archive. To verify recovery,
supply the selected definition and retain the product for replay.
