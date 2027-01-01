<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Computable semantic profiles, language 1

This normative companion defines `isotrip-profile-1`. A compiler takes a
root pin, an authorized offline store, codec capabilities and limits.
It returns a checked declaration, two directional mappings and their
preservation obligations, or refuses. An interpreter may evaluate the same
contract directly. Language versions evolve independently of wire editions,
profile revisions and codec versions. This document assigns no edition 0.3
wire tag, route or report field.

The [GMEOW core interchange contract](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/03d31095680813e86aeae6b94f8d1deee3c951f0/slices/core/interchange/docs.md)
and [grounding](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/03d31095680813e86aeae6b94f8d1deee3c951f0/slices/grounding/README.md)
fix the vocabulary for this language. Use `gmeow:` for
`https://blackcatinformatics.ca/gmeow/`, `logic:` for
`https://blackcatinformatics.ca/logic/` and `p:` for the reserved
`https://isotrip.dev/profile/1/` namespace. Use standard RDF and XML
Schema namespaces for `rdf:` and `xsd:`. See the
[worked climate exchange](../../examples/climate.md).

## 1. Identity and resolution

A declaration is one UTF-8 RFC 8259 object without a BOM. Reject duplicate
decoded names, unpaired surrogates, unknown members, extra tuple elements
and every value outside the grammar below. Compare decoded strings by
Unicode scalar sequence. Apply no normalization, relative IRI resolution
or case folding. An IRI is absolute per RFC 3987, including an optional
fragment. All integers in declarations and example rows are strings in
canonical decimal form matching `0|-?[1-9][0-9]*` in full.

| Required member | Value |
| --- | --- |
| `language` | Exact string `isotrip-profile-1` |
| `id` | Publisher-controlled IRI |
| `revision` | Positive integer |
| `imports` | Array of pins, possibly empty |

A pin is `[id,revision,digest]` with 64 lowercase hexadecimal digits of
SHA-256 over the exact declaration bytes. Bind each source to one
independently selected root pin and exact source digest. Verify both
before interpreting a source. Check every pin against bytes and identity,
including the root. Allow only one pin per id in a closure. Reject cycles.
Resolve only explicitly trusted content by pin. Never follow URLs, load
publisher code or infer authorization from hashes. Fix any external
vocabulary interpretation by a separately agreed immutable digest in the
operation context. Otherwise treat its IRIs as opaque constants.

Visit imports depth first in increasing pin order, comparing components as
UTF-8 bytes. Process each distinct declaration once after its parents.
Keep the resulting ordered pins and direct edges as dependency evidence.
A shared ancestor contributes its declarations once. Repeated edges count
toward limits. A fragment can omit required mapping components or refer to
fields supplied by another parent. Only a complete checked root can run.

## 2. Composition and specialization

The remaining members are optional. Merge `codec`, `base`, `key`, `fields`
and `rule` by single assignment. Repetitions must agree exactly as decoded
JSON values, including array order. Require all except `rule` after merging.
For `definitions`, `bounds`, `facts` and `checks`, take the set union of
array entries. An omitted array contributes nothing. Process these sets
in the order just given. Within a set compare tuples lexicographically,
ordering null before strings before arrays, UTF-8 bytes for strings and
shorter prefixes first. Retain the contributing pins for each entry.

* `base` is an absolute HTTPS IRI ending in a slash without query or
  fragment. Reserve the generated graph, row, list and assessment IRIs in
  §5 for this exchange. Reject authored vocabulary in these spaces or
  in the `p:` namespace.
* `fields` is a nonempty ordered array of
  `[name,type,predicate,distinction]`. Require distinct names and distinct
  predicate IRIs. A name matches `[A-Za-z][A-Za-z0-9_-]*` in full. The
  `key` names a mandatory text field. Require its values to match the
  same grammar and to be unique throughout the source.
* A distinction names the suffix of a `gmeow:distinction` individual.
  Allow Physical, Lexical, Structural, Datatype, Semantic, Dimensional,
  Contextual, Observational, Epistemic, Provenance, Inferential and Logical.
  This is the field's primary accounting category. Also account for the
  cross-field dependencies in §6.
* Each definition `[IRI,gloss]` fixes a single nonempty string for that
  term. Preserve it with the declaration. Text supplies no inference rule.
* Each bound `[name,low,high]` restricts an existing scaled coefficient
  of any width,
  including under nullable. Require a nonempty inclusive interval within
  the declared type. Intersect all intervals per field. Reject an empty
  intersection. A local bound must also lie within the intersection
  inherited through that declaration's imports.

An extension adds compatible declarations. A specialization restricts
the domain by conjunction. Composition retains every parent obligation.
Reject contradictory assignments, including different codec selections,
units on overlapping rows, and unequal definitions. No import order,
override or implicit conversion resolves a conflict.

## 3. Values and registered storage bindings

The `codec` member names the token of a binding in the receiver's registry.
A supplied catalog can register other tokens and physical layouts for the
same values. Use the type expressions, tree values, domains, operations,
exactness, cardinalities and discriminants of
[Profile U §§U.6.2–5](../fidelity/isotrip-fidelity-0.3.md) for its whole
ISO/IEC 11404:2007 mapping. These bindings use tree cells directly. The abstract table is an ordered array of rows.
Each row has one cell per declaration in order, without record slot
wrappers. Missing cells are invalid. An empty table still has its schema.
Type identity includes the pinned declaration, field path and effective
restrictions. Declared restrictions reduce the admitted set. For example,
a closed coefficient interval contains high minus low plus one values.

| Type | Cell value |
| --- | --- |
| `["text"]` or `["enum",label,…]` | Unicode text |
| `["scaled",f,L,H]` | Signed coefficient with `f` fractional digits |
| `["utc"]` | Signed Unix milliseconds of a whole second |
| `["instant"]` | Signed Unix milliseconds |
| `["sequence",["nullable",["text"]]]` | List of nullable text |
| Every other type expression | Canonical tree text |

The scaled row holds where a signed 32-bit coefficient holds the scale and
the interval: `f` from 0 through 9, and `L` and `H` from −2147483648 through
2147483647, after every bound is applied. A wider scaled type has the last
row, as do `boolean`, `integer`, `range`, `rational`, `octets`, `record`,
`choice` and every other `sequence`. The type alone decides the row.

The canonical tree text is the tree of §U.6.4. Write a sequence, a record or
a choice as JSON without optional whitespace, and write an atom without
quotation marks. For example, an integer has the text `-12`, a rational
`-1/3`, and a record with an absent second member `[["a"],[]]`. A value has
one such text under its type. Refuse any other text with `E_TYPE`.

The storage definition that the token selects declares the physical
representation of each type, which includes the decimal precision and
width, the unit and zone of an instant and the names of a list. See
[structural language 1](../formats/README.md#8-structural-language-1) and
the [columnar adapter](../../adapters/columnar.md), which states the decimal,
zone and list details of each shipped binding.

Allow one outer `["nullable",T]` around any table entry. A nullable field
is an optional physical field. Preserve null lists, empty lists, null
elements, repetitions and order independently.
A storage definition holds a column of coefficients only when `f` does not
exceed its declared precision, and otherwise the operation refuses with
`E_EXCLUDED`. It holds a coefficient only when the magnitude has no more
digits than that precision, and otherwise refuses with `E_TYPE`. Store the
coefficient exactly. It holds a column of canonical tree text only when it
lists that type, and otherwise the operation refuses with `E_EXCLUDED`. The
shipped definitions do not list it. Convert
signed Unix milliseconds to UTC using 86,400 seconds per day. For
`["utc"]` require an exact multiple of 1000 in the permitted years. Invert
by multiplying the signed whole seconds by 1000. Validate UTF-8 and enum
membership.

This language adds `["instant"]` to the mapping. Profile U has no such type,
and a Profile U binding refuses it. It differs from `["utc"]` in that it
admits every millisecond of the same years, 0001 through 9999, and its tree
value is the string `YYYY-MM-DDThh:mm:ss.sssZ` with exactly three fractional
digits. Refuse any other spelling with `E_TYPE`. Both types have the same
physical representation.

The storage tokens select independently pinned
[format definitions](../formats/README.md). When authorizing a variant,
include its exact pin in the [ledger context](../loss-ledger/README.md).
Require the same physical authority on the return path.

The shipped `parquet-1` and `arrow-ipc-1` bindings each admit one carrier,
an unencrypted, self-contained [Parquet file](https://github.com/apache/parquet-format/blob/apache-parquet-format-2.10.0/LogicalTypes.md)
or one non-dictionary [Arrow IPC stream](https://arrow.apache.org/docs/20.0/format/Columnar.html)
with metadata version V5 and an explicit end marker. Require exact column
names, order, types, parameters and nullability throughout. Reject schema
changes, extension types, conflicting annotations, external data and
trailing input. Traverse row groups or record batches in physical order,
then rows in order. Preserve this order across boundaries. Register
separate read and write capabilities for each codec and its supported
encodings and compression methods. Refuse unsupported variants. Encoding,
padding, ignored null payloads, group boundaries and ancillary metadata
are outside this logical view. Account for them separately.

## 4. Validation and inference

Resolve all field references and check operand types at compile time.
A guard is null (all rows) or `[name,label]` testing a declared label of
one nonnullable enum. All nontrivial guards in a closure use the same
field. Guards overlap if either is null or both labels agree.

* A fact `[guard,predicate,object]` asserts a constant pair of IRIs.
  Reject predicates used by fields and unequal objects for the same
  predicate under overlapping guards.
* A check `["eq",guard,name,cell]` requires exact tree equality when
  active. Use a text field or a scaled field of any width other than the
  key, optionally
  nullable. Require the constant to inhabit the effective domain.
  Reject disagreements on overlapping guards.
* A check `["before",left,right]` requires strict chronological order
  of two nonnullable `utc` or `instant` fields. Reject cycles in these edges.

Validate the complete physical schema and every cell, then keys and all
active checks, before inference. Validate even rows that no rule selects.
The sole optional rule has this exact tuple shape.

```text
["sum",IRI,targetGuard,input,sourceGuard,value,delta,result,
 matchedFields,sourceRequirements,targetRequirements]
```

Require disjoint nontrivial guards. The input field references a key by text.
The value, delta and result fields are scaled with the same factor and
can be of any width.
These operands may be nullable. Matched fields are a list of distinct
scalar field names. Each requirements list contains `[name,cell]` pairs
with distinct scalar fields and valid non-null tree constants. Scalar
fields here include their nullable forms.

For each target row perform one lookup of its input in the key index.
Require a source matching the source guard, equal non-null values for each
matched field on both rows, and exact agreement with both sets of
requirements on their respective rows. If any premise or numeric operand
is null or a premise fails, return `logic:InfoNeither`. Otherwise add
the source value coefficient and target delta coefficient as mathematical
integers. Return `logic:InfoSupported` if the result equals the target's
claimed coefficient and `logic:InfoOpposed` otherwise. Allow a widened
intermediate sum. Never round or wrap. A required supported conclusion
fails validation for either other state.

This one pass assesses existing claims. It creates no observation,
changes no input and feeds no assessment back into a rule. No other
entailment, query, script or network access participates.

## 5. Projection and inverse

Construct an RDF 1.2 dataset with an empty default graph and exactly two
named graphs, even if empty. Append the paths below directly to `base`.
Use zero-based canonical `xsd:integer` indices and lengths.

1. In graph `data` give subject `row/K` for key K a `p:index` equal to
   its row ordinal. Add every applicable fact and one triple per field
   using its declared predicate. Use RDF set semantics.
2. Map null to `p:null`, text and labels to exact `xsd:string`, `utc` and
   `instant` to the tree spelling as `xsd:dateTime` and scaled values to
   `xsd:decimal`. Render as in §U.6.4, with a trailing `.0` for scale
   zero. Map `boolean` to `xsd:boolean`, `integer` and `range` to
   `xsd:integer`, `rational` to `owl:rational` and `octets` to
   `xsd:base64Binary`, each with its canonical text. Preserve lexical
   forms even for equal mathematical values.
3. For a present sequence in field F use object `row/K/list/F`. Give
   it a `p:length` and a `p:item` link to `row/K/list/F/I` for every
   position I. Give each item its `p:index` and `p:value` using step 2.
4. For a present record in field F use object `row/K/record/F`. Give it
   a `p:length` equal to the number of declared members and a `p:item`
   link to `row/K/record/F/I` for the position I of every present member.
   Give each item its `p:index`, its `p:name` and its `p:value`. An absent
   member has no item, and a present null has the value `p:null`.
5. For a present choice in field F use object `row/K/choice/F`. Give it
   the label as `p:alternative` and the payload as `p:value`.
6. Where the `p:value` of a node N is itself a sequence, a record or a
   choice, use object `N/value` and apply step 3, 4 or 5 to it.
7. In graph `assessment` emit the following properties on
   `assessment/K` for each target. When lookup succeeds and the source
   guard matches, also link the target row to the referenced row with
   `gmeow:requiresPremise` in this graph. Emit no other triples.

| Predicate | Object |
| --- | --- |
| `rdf:type` | `gmeow:ConclusionAssessment` |
| `gmeow:assessedConclusion` | Target row IRI |
| `gmeow:assessedOver` | Data graph IRI |
| `gmeow:assessedInformation` | State from §4 |
| `p:rule` | Rule IRI |

For the inverse, use the supplied declarations and dataset alone.
Enumerate rows and sequence items by their unique contiguous indices, and
record items by their declared positions. Require one
term per field and the stated lengths. Decode the terms above under the
declared types, including exact decimal scale. Revalidate the table and
regenerate the entire dataset. Require exact RDF term and graph membership
equality, including empty graphs. Reject extra, missing or inconsistent
statements. Write a representative under the selected output codec by
reversing §3. Reopen it and repeat validation and projection before commit.

## 6. Comparison and ledger obligations

The named `view` comparison `isotrip-profile-1` requires identical merged
declarations under §2 except for `codec`, the same language and
vocabulary context, equal ordered typed cells, and equal §5 datasets.
Compare effective intervals and the other merged sets. Retain both
root pins and their closures as separate evidence.
A change of carrier can satisfy this comparison.
A separate `typed` claim still requires the exact authority in §U.6.4.

Expose the following obligations to the [loss ledger](../loss-ledger/README.md).
Use the indicated GMEOW classes for their meaning. No particular ledger
serialization is required by this language.

| Object | Required evidence and comparison |
| --- | --- |
| `ProfileRevision` and `DirectionalMapping` | Both ordered pin closures, context, source and target commitments, selected codecs, direction, scope and comparator |
| `FieldDeclaration` and `StorageBinding` | For each row ordinal and field, preserve occurrence, order, presence, declared type, parameters, cell, predicate and distinction |
| `PreservationClaim` | For each fact predicate and row, compare the applicable unit, feature, frame, method and context. For each rule IRI and target compare premises, provenance and information state |
| `FidelityLossEntry` | For each obligation record the condition, coverage, known count or unknown, primary result, return method and required authorization at contract, projected and realized stages |
| `RecoveryWitness` and `ExchangeReport` | Verify delivered companion digests, occurrence associations and actual endpoint comparisons. Record commit or refusal |

Record physical and lexical exclusions explicitly. The intrinsic inverse
recovers the selected view within the registered physical limits. Check
that every length and offset fits the target, including a single string
or list within one Arrow batch. Refuse an unrepresentable instance.
Exact original bytes require a verified complement or archive. Check
the primary independently before consuming a witness.
Keep losses from earlier steps. A sample supports only its checked
extent. Resolve every required unknown before commit. A prediction grants
no permission to lose data.

## 7. Limits and refusal

Fix finite nonnegative ceilings in the operation context before compilation.
Publish them with the supported capabilities. Use inclusive maxima. Charge
the following quantities separately for each compilation or directional
execution, including its verification. Count logical work independent of
caching, threading or internal representation.

* At compilation count total declaration bytes, distinct pins, import
  edges, longest import path in edges, maximum JSON container depth
  (outermost 1), JSON values including containers, total decoded UTF-8
  bytes including member names, fields, checks and facts before union.
  A type expression has its own bound of 64 nested declarations, the root
  included, whatever JSON depth the context admits. A deeper one is refused
  as a depth limit.
* At execution count input bytes, decompressed bytes, rows, cells including
  each list item and each value inside a tree, decoded UTF-8 bytes, active check and fact evaluations,
  target lookups, additions and distinct emitted quads per projection.
  Count null cells, including null elements. Count the input once per
  required read, independently of buffering. Limit serialized product
  bytes separately. Also enforce and report the local peak scratch byte
  limit, which can vary by implementation.
* In both phases limit digits per integer, coefficient, intermediate sum
  and rendered number, excluding signs and punctuation. Check sizes,
  offsets and products before allocation or expansion. Check the next
  charge before consuming it. Refuse overflow. Poll cancellation on entry,
  per declaration, codec block, row, list item and immediately before
  publication, including empty results.

Report phase, code, responsible pin, and the applicable JSON Pointer or
zero-based row and field, rule IRI or limit name. Check resolution and
grammar before composition, capabilities before source processing, then
§§3–6 in order. Report the first failing phase. Within a phase report
the earliest failing declaration in traversal order, row in input order
and field or check in declaration or merged order as applicable. Limits
and cancellation interrupt at the point detected. Never publish a partial
plan or product.

| Code | Refusal |
| --- | --- |
| `E_SCHEMA` | Invalid grammar, unknown language, type or operator, missing component or invalid reference |
| `E_BIND` | Untrusted or unavailable dependency, inconsistent identity, cycle, wrong pin or source |
| `E_CONFLICT` | Incompatible assignments, impossible bounds or contradictory checks |
| `E_CAPABILITY` | Unknown codec, unavailable direction or unsupported physical feature |
| `E_EXCLUDED` | Representation excluded by the selected physical definition |
| `E_TYPE` | Invalid physical schema, malformed cell or value outside its domain |
| `E_CONSTRAINT` | Invalid key, failed check or required support absent |
| `E_LIMIT`, `E_CANCEL` | Exceeded ceiling or cancelled operation |
| `E_EVIDENCE` | Incomplete or inconsistent projection, inverse, witness or verification |
| `E_LOSS` | Unmet preservation requirement or unauthorized loss |
