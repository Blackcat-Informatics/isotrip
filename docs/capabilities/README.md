<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Operation contracts

The [Rust library](../../crates/isotrip/src/lib.rs) supplies the shared
operations for the [host bindings](../../bindings/README.md). The normative operation rules
live in [Core §§1–7](../../spec/fidelity/isotrip-fidelity-0.3.md) and
[binary §§1, 6–8 and 12](../../spec/protocol/isotrip-specification-0.3.md).

| Operation | Inputs and observable result |
| --- | --- |
| Discover | A build identifies its roles, routes, directions, limits and required dependencies. |
| Inspect or open | Given bytes and an access policy, disclose what was checked, what was omitted and which commitments apply. |
| Plan | Given a scope, forward and return comparisons, permitted methods, pins and budget, identify feasible candidates, unresolved conditions and [projected losses](../../spec/loss-ledger/README.md). |
| [Edit](#edit-a-document) | Resolve changes against the original document and return the reopened product. |
| Convert | Execute the selected direction. Return a status and report with any committed primary and witnesses. |
| Recover | Use only the declared products and authorized interpretation context to reconstruct the selected object. |
| Verify | Reopen actual artifacts from a separate invocation. Check the request, input, report, products, inverse, dependencies and claimed comparisons. |
| Project, extract or repack | Name the chosen view, the exact source asset or the complete unit respectively. Check the applicable equality and disclose exclusions. |

## Document conversions

The [transcode operation](../../integrations/README.md#document-conversion)
selects a policy for a document and an ordered stack of encodings. Its
ledger uses the shared Rust occurrence registry and follows the
[conversion report](#conversion-reports) contract. Use the exact
operation contract below for requests with explicit comparison and
verification controls.

### Recover a transcode

A `transcode` reply that holds a `witness` also holds `report`, the exact
ledger bytes in lowercase hexadecimal. `isotrip convert` writes the same
three products as files: the target, the witness beside it with the suffix
`.itp`, and the JSON ledger. Either set is enough for a later invocation.
Send `recover_transcode` with the `from` and `to` of the conversion and its
`primary`, `witness` and `report`. The report holds the reader of a document
source, so `documentReader` is an optional cross-check.

The receiver replays the conversion from the witness under its own
registrations. The primary, the witness and the report must equal the replay,
so a changed product, step, encoding order or definition is refused. The
reply states what it `restored`:

| `restored` | Sources | Member | `verification` |
| --- | --- | --- | --- |
| `source` | a document or a typed file | `source`, the original file bytes, with `media` | `complete` |
| `content` | a document or a typed file inside encodings | `content`, the decoded document, with `media` | `withheld` |
| `unit` | RDF text or an `itp` archive | `unit`, an archive of the logical unit | `withheld` |

A `withheld` reply names in `unchecked` each claim of the report that no
product binds. The witness holds neither the encoded file nor the text or
archive that was read as a unit, so the replay takes the digests that the
report states for those steps on trust. The recovered content or unit itself
is checked.

A step that removes an encoding records the digest of the decoded content, and
the report holds no digest of the encoded file. A holder of the original
removes the encodings one at a time, the outermost first, and compares each
result with the `primary` of its step. For RDF text or an archive without an
encoding, the holder compares the SHA-256 of the file with the `primary` of the
first step.

A refused recovery is an error with no product: `E_EVIDENCE` for a difference
in the primary, the witness, the report or the reader, and the code of the
failed read when the witness does not parse as an archive (`E_TYPE` for a
witness without the header of an envelope, an empty one included, `E_LIMIT`
for a trailing byte, `E_ROUTE` for a second archive after the first, and `E_ROUTE` or `E_LIMIT` for a witness that ends
early, by the part that is incomplete). A recovery takes
no prior data, so a request that names `priors` is refused with `E_EVIDENCE`.
The reply claims no edit law.

The request declares no bindings, so a transcode that used `roots` does not
replay. Supply the `authority` of the transcode when it selected other
definitions than the installed ones. In Rust, `Engine::recover_delivered` in
[`isotrip-convert`](../../crates/isotrip-convert/src/lib.rs) checks the same
outputs, and `Recovered::verified` states whether the products bind every
claim.

## Edit a document

Send one `edit` request to the [host command](../../bindings/README.md).
The `carrier` names a registration. Supply the original bytes in lowercase
hexadecimal as `source`. The optional [local authority](../../examples/format-exchange.md#supply-the-authority)
can bind the registration to a pin through `storage`, withdraw operations
and lower ceilings. This request replaces the first element of `[1]`.

```json
{"op":"edit","carrier":"json","source":"5b315d","changes":[
  {"change":"set","at":{"path":[{"index":"0"}]},"value":{"integer":"2"}}
]}
```

Each change has an action `change` and an address `at`. A `set` or
`insert` supplies a `value`. An insertion in a named collection also
supplies `name`. A `remove` takes only the address. Each address and
value is an object whose one member names a form of the selected model.

The ordered tree takes a `path` array. Start at the root with `[]`.
Use `{"key":"a"}` for a decoded member name and `{"index":"0"}` for a
zero-based array index in canonical decimal. The content forms are
`text`, `boolean`, `integer`, `float` and `null`. Give numbers as
decimal strings. The installed operations replace a scalar and insert
a named scalar into an object. The [structural language](../../spec/formats/README.md#8-structural-language-1)
states which features have operations.

The command reads the source, resolves all changes against its original
occurrences and preserves every byte outside the selected ranges. It
reads the whole result again under the same definition and ceilings
before returning it. An empty `changes` array returns the source after
validation. The reply here is `{"primary":"5b325d","status":"edited"}`.
An error returns no product. Editing writes no ledger or report.

`Input` bounds the source, `Product` the result, and `Depth` and
`Values` each scan. `Scratch` bounds the path and name text held.
`Work` counts occurrences visited across reads and selection.

| Condition | Error |
| --- | --- |
| A member outside the request contract | `E_ROUTE` |
| Invalid hexadecimal source | `E_EVIDENCE` |
| Unknown carrier, missing or incorrect pin, or definition for another carrier | `E_BIND` |
| Missing edit chain, withdrawn operation, unsupported form or unavailable feature | `E_CAPABILITY` |
| Explicit exclusion | `E_EXCLUDED` with the definition identifier in `record` |
| Malformed source, unrepresentable content or malformed product | `E_TYPE` |
| Missing, ambiguous or mistyped address, existing name, overlapping changes or two insertions at one place | `E_SELECTION` |
| Exceeded ceiling | `E_LIMIT` |

Table assignments and document streams accept the same path and
content forms. Use a decoded key or a zero-based sequence index.
An insertion names the containing table or mapping and a new text key.
A table can be implicit, dotted, inline or an element of an array of
tables. A stream edit requires a single document. It refuses paths
through aliases or shared anchors, ambiguous keys and replacement of
tagged or block scalars. All changes refer to the original input.
If any change fails, the command returns no edited bytes.

### Rewrite typed documents

Send `rewrite` with a registered `carrier`, a hexadecimal `source` and
optional `authority`. The following request reads the table `a=1`.

```json
{"op":"rewrite","carrier":"toml","source":"613d31"}
```

The reply gives `status` as `rewritten` and the fresh spelling in
hexadecimal `primary`. The command maps each typed event to the selected
writer and reads the complete output again before returning it.
A rewrite discards comments and presentation, including anchor names.
Use a strict conversion to keep every source byte.

A rewrite requires one root by default. For `yaml` or `yml`, set
`stream` to `true` to process every root in order, including an empty
stream. The table traversal refuses stream mode. A failure in any
document returns no product. The source and product share the
`Work` allowance with typed event transfer. Numeric conversion has a
separate phase limit capped by `Work` across all stream roots. The selected [document definition](../../spec/formats/README.md#table-assignments-and-document-streams)
and the receiver both bound the scans and the typed projection.

For `xml` and `cbor`, supply one root and omit `stream`. The selected
[event definition](../../spec/formats/README.md#single-root-event-mappings)
determines the element layout or item mapping. The installed element
layout reads a `document` root with an optional `id` attribute and ordered
text and `item` children. The item writer emits deterministic lengths and
key order. These routes provide typed rewriting without a semantic profile.
Keep the original source independently if recovery is required.

### Inspect and change outlines

Use `outline` with `carrier` and the original hexadecimal `source`.
For `markdown` or `md`, `headings` gives each authoring heading with
its byte range, level and interpreted text. For `org`, `nodes` gives
lines and details in occurrence order with `kind`, `start`, `end` and
`parent`. Ranges are half open and include the ending of a physical
line. Ordinals and byte offsets are decimal strings. A null parent
denotes the document. The response also gives `base`, the hexadecimal
SHA-256 digest of the binary definition digest followed by the original
source bytes.

For an Org `edit`, return that `base` with the original `source` and
the same authority. Send changes in source order. This change replaces
the title at occurrence three.

```json
{"change":"set","at":{"occurrence":"3","kind":"Title"},"value":{"text":"Revised"}}
```

A `remove` names a whole line by occurrence and kind. An `insert`
takes the occurrence before which to insert, or the node count to
append. Its optional `under` names the parent line. Its `value` holds
`lines`, an array of objects with `kind` and `text`. Inserted lines use
the surrounding line ending. A stale base, protected field, overlapping
change or altered surrounding structure gives `E_SELECTION` without a
product. `Product` bounds the edited bytes independently of the input.

Use `author` with `carrier` and `lines` to create a fresh Org source.
Each line must parse as the declared kind and receives one LF. For
a decoded Markdown scalar use `mask` with `carrier` and `text`.
Each complete code span becomes one space. The result is a text value.
These operations take no base or occurrence address.

## Conversion reports

Every conversion in [`isotrip-convert`](../../crates/isotrip-convert/src/report.rs)
returns a `Ledger`, exact routes included. Each `Step` holds four records,
each written at its own moment:

| Record | Written | Content |
| --- | --- | --- |
| `contract` | Before the input is read | The losses that the route can cause and the selected definition states for the target. An empty contract claims that the step is exact. |
| `projected` | Before the target exists | One entry for each predicted code, with its count. |
| `realized` | After the target is written and reopened | One entry for each observed occurrence, with its subject, graph and permission. |
| `returned` | After recovery is decided | The occurrences that remain lost. A witness that the archive writer reopened and compared with the unit returns every occurrence. Without a witness nothing returns, and `returned` shares the entries of `realized`. |

A record that was never written is absent. It is never empty, because an
empty record states that nothing was found.

Each kind of step observes its target in its own way:

| Step | Observation |
| --- | --- |
| A CSV or JSON table | The writer reopens the table and reads every source cell against it. A row that the table carries has lost each cause gathered for it from its source term, because a cell holds text only. A source cell that the table lacks refuses the step. A JSON record has one member for each distinct column name, so of columns that share a name every one but the last lacks its cell, whatever their values. A CSV table carries its columns by position. A table that has a header and no row becomes an empty array, which holds no column name; no cell is lost, so the report states no loss for the names and records only the omitted source cover. It is delivered because the conversion of such a table is valid, and no registered code names a lost header. |
| A native RDF target | The writer compares the reopened dataset with the selection. When the carrier holds assets, the engine also reads the target back and counts the assets it carries. |
| An archive | The writer reopens the target and compares it with the unit. |
| A typed source file in its own format | The engine reopens the file and compares its unit with the unit. |
| A [new typed file](#typed-files) | The writer reopens the file and compares every cell before it returns the bytes. The file has lost each cause gathered for its source. |
| A document, CSV or typed file input | The step is exact when the unit holds the input bytes as an asset. |
| A layer that the target adds | The engine reads the product back under the definition of the layer. The step is exact when the bytes that it reads reproduce the content. |
| RDF text, an archive or a layer as input | Nothing. The reading is not compared with the input bytes, so the step states no prediction, observation or recovery, and it claims nothing about what the reading kept. The operation of a layer checks the integrity fields of the layer. What the definition of the layer skips is not in its content. |

`Engine::expanded` predicts nothing. A dataset holds no asset, so its
ledger states one omitted cover for each asset of the unit.

The engine compares the observation with the contract and the prediction
before it delivers anything, and refuses:

- `E_LOSS` for a loss outside a non-empty contract, a code observed more
  often than predicted, any observed loss under `Preset::Strict`, a source
  cell that the reopened table lacks, and a part of the selection that an
  RDF text target cannot represent.
- `E_EVIDENCE` for a loss in a step whose contract is empty, an exact step
  whose output does not reproduce its input, a target that was not
  examined, an RDF target that does not reproduce the selection, and an
  input to `Engine::convert_after` that is not the product its ledger
  records.

A predicted loss that does not occur is not charged. A refusal is a
`Refusal` error that names the diagnostic code, the loss, the ordinal of
the step, the first offending occurrence and the reason. Its evidence holds
every step gathered so far, the refused one included, and `Refusal::json`
and `Refusal::trig` render it. No primary or witness is returned.

A step that its writer refused holds its contract and its prediction and
no observation. No registered code names a lost cell or a graph that the
target cannot hold, so the refusal charges none: its `loss`, `occurrence`
and `reason` name what the writer refused.

### Counts and causes

`Ledger::counts` gives, for each pair and permitted code, the observed
occurrences summed over the steps. A permitted code that did not occur
counts zero. A code of a step that was not examined has no count, because
an unknown count is never zero. Each occurrence is charged once, to one
cause:

- A row that the target carries as display text is charged for its term
  spelling and for each part of its object that the text leaves out: an
  explicit datatype, a language tag, a base direction or a triple term. A
  language tag implies its datatype. The terms inside a triple term are part
  of that triple's display.
- A row that the target does not carry, such as an assertion that no mapped
  field selects or an overlay beside a typed table, is charged only as
  unmapped.
- An empty named graph is charged once. A mapped field without a value is a
  missing cell, and an empty string is a value.

A plan of [supplied bindings](#supplied-bindings) is the exception. It
charges every assertion of its dataset as unmapped, which is an upper
bound.

The graph of an occurrence is the default graph or an IRI. A blank graph
name is left out, because its label is not stable across reads.

### Origins

`Ledger::standing` lists every occurrence that remains after a step, with
the ordinal of the step where it occurred. A layer adds a step
and leaves the earlier losses standing. `Engine::convert_after` continues a
ledger: its input must be the product whose digest the last step records,
and the earlier steps open the new ledger. A later repack therefore keeps
every irreversible loss with its origin. A standing loss is derived and
never copied, so `Ledger::counts` and `Ledger::count` charge it once.

The preset of `Engine::convert_after` governs the new steps only.
`Preset::Strict` refuses a new loss and accepts the losses that earlier
steps left standing. A witness belongs to the operation that delivered it.
A later operation does not deliver it again, and `Engine::recover` refuses
the later product without an archive of its own. An occurrence that a
witness returns therefore stands after every step of every later operation
with `Carried::archive`, the SHA-256 of the archive that recovers it, however
many operations separate them. The holder of a later product needs that
archive.

### Report forms

`Ledger::json` writes version 3 of the JSON report as compact JSON, through
the installed `conversion-report` definition. `Ledger::records_under` writes it
through the definition that a receiver selects, as a `transcode` does. A
recovery needs the same definition, because it compares the exact bytes. The
report has `version`,
`status` (`committed` or `refused`), `steps` and `counts`, and a refused
report adds `refusal` with `code`, `loss`, `step`, `occurrence` and
`reason`. `reader` names the registration and the definition that read a
document source, or is `null`. Each step has `from`, `to`, `preset`,
`operation`, `primary`, `witness`, `pins`, the four records and `carried`,
which lists the earlier losses standing at the step by `origin`, `code` and
`count`, with `archive` when an archive of an earlier operation recovers
them. A record that was never written is `null`, and an unknown count has no
`count` member. A `returned` record that holds the same entries as
`realized`, as it does when no witness returns anything, is the string
`"realized"`.

`pins` lists the definitions that select the readers and writers of the
step. Each entry has a `direction`, `read` or `write`, and the canonical
`pin` in lowercase hexadecimal, which holds the identifier, revision and
digest of the definition. A step that reads or writes an archive lists the
definition of its unit file, for the archive of its witness too. A step that reads or writes a typed file, or
writes a matrix or an ordered document, also lists a supplied [table definition](../../spec/formats/README.md#8-structural-language-1).
A step that writes one of these targets or an RDF syntax lists a supplied
loss definition.
The list is empty for a typed file without a binding under
the installed table definition. The steps stand in execution
order, so they state the route and the order of the encodings.

The version changes when the bytes that a conversion writes for its report
change. Recovery compares the report with a replay, so it accepts the version
that this build writes and refuses any other with `E_EVIDENCE`. Recover an
older report with the release that wrote it. Version 3 adds `pins` and
`reader` to version 2.

`operation` is `exact` for a byte-level step: an admission, an encoding layer
or `bytes` to `bytes`. A step that delivers from a unit is `original` when it
returns the bytes of an admitted typed file or document after that source was
reopened and matched the unit, `typed` when it writes a new
[typed file](#typed-files), and `projection` for every other form derived from
the unit, an RDF syntax and an archive included. The RDF report states no
operation.

`Ledger::trig` writes the evidence of the report in the named graph
`urn:isotrip:ledger` with the terms of the GMEOW interchange vocabulary
under `https://blackcatinformatics.ca/gmeow/`. The report is named
`urn:isotrip:report:` followed by the SHA-256 of what it states, and every
node of the report extends that name. Two reports in one store therefore
share no node except the format profiles under `urn:isotrip:profile:`.

An `ExchangeReport` states its status, a `DirectionalMapping` for each
step and its entries. A committed report adds the delivered product, each
witness that its own operation delivered with the digest, and each
distinction lost beyond recovery as `authorizedLoss`. A refused report adds
its refusal code (`refusalLoss` for `E_LOSS`, `refusalEvidence` for
`E_EVIDENCE`) and the refused step as `reportSubject`. The loss, the
occurrence and the reason of a refusal are in the JSON report only.
When a rule is missing, the variant named in that refusal has no registered
code and creates no RDF loss entry.

Each record of each step has one `FidelityLossEntry` for each code, with
`ledgerStage`, `countKnowledge`, `lossCount`, the registered code as
`lossCondition`, `affectedFeature`, `entryMapping` and `originatingStep`.
In a committed report an observed loss also states `recoveryMethod`:
`recoveryArchival` when a
witness returns it and `recoveryIrreversible` otherwise. An entry that a
witness returns names that witness as `lossEvidence`. The witness of an
earlier operation appears only so, as a `RecoveryWitness` with its digest
and never as `deliveredWitness`. A loss standing from an earlier step is a
realized entry whose `originatingStep` names that step, so a sum of
observed counts takes only the entries whose two steps agree. The RDF
report aggregates by code. The subjects, graphs and permissions of single
occurrences are in the JSON report only, and the RDF report states no
`lossLocation`. A step without a contract, such as the admission of RDF text
or of an archive or the removal of a layer, has no entry of its own, as an exact step has none, so
only the JSON
report tells them apart: it states `null` for a record that was never
written and an empty record for an exact step. A step that its writer
refused has a contract entry, a projected entry and a realized entry with an
unknown count.

The loss definition states the distinction of each loss. The installed one
states these:

| Distinction | Codes |
| --- | --- |
| `distinctionPhysical` | `source-cover-omitted` |
| `distinctionLexical` | `rdf-term-spelling`, `decimal-spelling-normalized` |
| `distinctionDatatype` | `rdf-datatype-omitted`, `record-schema-omitted` |
| `distinctionContextual` | `rdf-language-omitted`, `rdf-direction-omitted` |
| `distinctionStructural` | `rdf-empty-graph-omitted`, `rdf-triple-display`, `unmapped-assertion`, `record-identity-omitted`, `missing-field-empty`, `null-cell-empty`, `list-cell-joined` |

A reader of version 3 takes `realized` as the observation of the target,
`realized` and `returned` as `null` when they were not written, `returned`
as the string `"realized"` when it holds the same entries, a projected
entry as a count with no location, and `carried` as the earlier losses with
an optional `archive`. The RDF report states its evidence as RDF terms.

A native RDF target permits only omitted assets. Its writer reopens the
dataset and refuses any other drop, such as statement rows, named-graph
rows or directional literals. The registry has no code for those losses on
a pair from `unit` to an RDF syntax, so they are refused rather than
recorded. The refusal is a `Refusal` whose evidence holds the admission
and the refused step.

### Report size

The JSON report states each observed occurrence once, as an entry of about
600 bytes in `realized`, so its size follows the occurrences and not the
input. A typed literal that a table carries has two occurrences, its term
spelling and its datatype. The RDF report holds one entry for each code of
each record of each step, so its size follows the steps and the codes.

| Typed N-Triples rows | Input | JSON report | RDF report | `transcode` reply |
| --- | --- | --- | --- | --- |
| 1,000 | 35.8 kB | 1.2 MB | 53.6 kB | 1.1 MB |
| 3,784 | 141.6 kB | 4.6 MB | 53.6 kB | 4.3 MB |
| 3,785 | 141.6 kB | 4.6 MB | 53.6 kB | `E_LIMIT` |
| 10,000 | 377.8 kB | 12.1 MB | 53.6 kB | `E_LIMIT` |
| 60,000 | 2.4 MB | 72.8 MB | 53.6 kB | `E_LIMIT` |

Each row is `<urn:sN> <urn:p> "N"^^<urn:t> .`, converted from `nt` to `json`
under the `useful` preset. Three separate bounds apply:

- **The report** has no bound of its own. `isotrip convert` writes either
  report form in full.
- **The `transcode` reply** holds the JSON report as a value. The portable
  command limits admit 250,000 values in it, and each row adds 66, so the
  largest report of this shape has 3,784 rows. A longer one is `E_LIMIT`. The
  whole reply stays within 64 MiB. A reply with a witness repeats the report
  in hexadecimal: 3,784 rows to `json+archive` give 14.3 MB.
- **The input and the target** of `isotrip convert` are each at most 1 MiB by
  default, whatever the size of the report. `--limit Input=COUNT` and
  `--limit Product=COUNT` raise them. The conversion reads its target back, so
  `Input` must also admit the target. The 60,000 rows were converted with
  `--limit Input=10000000 --limit Product=1000000000`.

A refusal whose evidence does not fit replies with its diagnostic and a
`null` ledger. `Ledger::counts`, `Ledger::standing` and `Ledger::trig` read
the same ledger without that bound, and the CLI writes either report form to
a file without it.

## Field mappings

`Engine::mapped` in [`isotrip-convert`](../../crates/isotrip-convert/src/fields.rs)
writes one record per subject and graph to a registered matrix, an
ordered document or a [typed file](#typed-files). The plan binds the
selected writer and its dependencies. Columns follow the
field declaration. A repeated cell is refused. A `Resolution` says how
each field finds its source predicate. `Engine::mapped` prepares a
[plan](#prepared-mappings) for its input and runs it once.

| Resolution | A field reads | Inference |
| --- | --- | --- |
| `Resolution::default()` | The predicate equal to its property | None |
| With `bindings` | The bound predicate only. An unbound field reads its exact predicate | None |
| With `inference` | As above. A field with neither reads the single inferred candidate | At most one run per preparation |

The complete declaration is validated first: names, IRIs, the bound of
1024 fields, predicates and bindings, and duplicates. An exact predicate
precedes inferred candidates. Several inferred candidates without one are
ambiguous. Schema statements in a named graph do not count.

Inference is an `Inference` implementation that the caller supplies with
a schema and `InferenceLimits`. It observes the engine's cancellation. A request
that is unavailable, cancelled or incomplete returns an `InferenceError`
and no product. `Engine::recover_mapped` needs the same fields and
resolution, and runs the inference again where the export did.

Depend on [`isotrip-rdfs`](../../crates/isotrip-rdfs/src/lib.rs) for RDFS
`subPropertyOf` inference through the `PurRDF` engine. Its answer is the
closure of the statements in the default graph of the schema. RDFS entails
two kinds of inclusion that the answer lacks, and a schema that needs one
states it:

- `rdfs:isDefinedBy` below `rdfs:seeAlso`. Every inclusion that follows from
  it is present.
- Every inclusion that depends on the axioms of a container membership
  property such as `rdf:_1`, unless the schema types the property as
  `rdfs:ContainerMembershipProperty`. For an untyped property the answer
  holds only the inclusions that the schema states or that follow from
  stated ones. A predicate that only an axiom relates to a field neither
  matches the field nor makes it ambiguous.

The closure covers the schema together with every document that it
imports. An import is an `owl:imports` statement about one of these nodes:
an ontology header, a SHACL shapes graph, a node whose `owl:versionIRI`
names one of the two, or the IRI under which a document is supplied. The
schema holds a document when it holds the `owl:Ontology` header, the shapes
graph declaration or the `owl:versionIRI` of that name, and `Rdfs::import`
supplies a document under its IRI. The evaluator reads no file and no
network location. An import of a document that neither holds gives an
incomplete inference: supply the document, merge it into the schema or
remove the import. A supplied document that the schema does not import is
refused. An `owl:imports` statement about any other node is data.
The evaluator holds the cancellation token of its engine as a shared
pointer, so the engine can stop a running closure. An engine with another
token needs its own evaluator.

### Prepared mappings

`Engine::prepare` in [`isotrip-convert`](../../crates/isotrip-convert/src/prepared.rs)
prepares a `Mapping` once. The `Prepared` plan holds what does not depend
on an input: the validated columns and their source predicates, the schema,
the selected dataset, the dependencies, the authorization of losses, the
target and the pins of its binding, the resource limits and the overlaps.
It holds the pins of a typed binding and not its ceilings: an engine with
the same pins runs the plan under the ceilings of its own binding.
A selected inference runs during preparation and never during a run. A
plan is immutable, `Send` and `Sync`, so one plan serves every input and
thread. `Prepared::identity` is the SHA-256 of everything that the plan
binds. It encodes the declared property of each column of a direct plan
beside the predicate that the property resolves to, and the notes of each supplied
binding under the identity of the binding, so two plans that differ in
either have different identities. A plan states the pin of the table
definition only where that definition reads a text as a list for a list
column of the mapping. The identity of every other plan states no table
definition.

`Engine::execute` runs a plan over a carrier. It admits and freezes the
view, reads the schema of the selected dataset and compares the input with
the plan by `Prepared::check`, and then reads every assertion of the
selected dataset once more, in Archive order, to build the records. For one
input, a reused plan and a fresh plan give the same bytes, ledger and
`Execution::records`. `Engine::mapped_view` prepares a plan for its carrier
and runs it once, and `Engine::recover_prepared` replays a plan over the
witness of a product.

A run makes one comparison of its own output. It reopens a CSV or JSON
target and compares each reopened record with the record written, by its
text. It reopens a Parquet or Arrow file and compares each cell with the
cell written, and such a file holds a value only when the column type
parses it exactly. A witness that the authorization attaches is reopened
and compared with the input unit, and `Engine::recover_prepared` compares a
replay with the product byte for byte. The plan fixes no other comparison,
such as an equality of datasets or a law of recovery.

A run refuses an input that differs from the plan in one of four facts,
with a `Mismatch` that names the difference:

| Fact | The input must |
| --- | --- |
| Schema | Hold exactly the predicates of the plan, as `Schema::of` reads them |
| Scope | Select the dataset of the logical unit that the plan reads |
| Dependencies | Require exactly the external packages of the plan |
| Authorization | Ask for the preset of the plan |

A plan for a typed target also refuses an engine whose binding for that
target differs from the binding that the plan was prepared with. A plan for
any target refuses an engine that reads the lists of the mapping under
another table definition, or that reads none where the plan does. Each
refusal is a `Mismatch::Binding` that names the target. A plan
never adapts to a changed input. Prepare one plan for each schema.

A column reads the objects of a property (`Column::forward`), the subjects
of a property for the record that its object names (`Column::reverse`), or
one fixed text (`Column::fixed`). Each case has one outcome:

| Case | Outcome |
| --- | --- |
| A field with no source predicate | Refused at preparation |
| A record with no value for a field | An empty cell, charged as `missing-field-empty` |
| Two values for one field of one record | `MapRefusal::Multiple`, which names the field, the record and both assertions |
| A reversed field over a literal object | `MapRefusal::Reversed`, which names the assertion |
| Two columns that read one property in one direction | Both carry each value, and `Prepared::overlaps` and `Execution::overlaps` name them |
| A reverse `Flow` | `MapRefusal::Reverse` at preparation |

`Execution::records` names the source of each cell that an assertion or a
solution fills: the Archive number of the assertion, or the solution of a
supplied binding. A cell that holds a fixed value or no value has no
source. The ledger numbers its
`record` and `cell` entries in output order, so record `n` of the ledger is
`records[n - 1]`. An assertion that fills no column is charged as
`unmapped-assertion`.

A cell keeps the lexical form of its literal. The datatype, language tag
and base direction that it leaves out are each charged. A direct plan
charges them to the number of the assertion that fills the cell. A supplied
plan charges them to the number of the cell, because a solution names no
assertion.
`Column::converting` declares the type that a value of a readable target
must hold exactly. A value that the type would round, or whose spelling it
would normalize, is refused with `MapRefusal::Conversion`. The same rule
judges the fixed value of a converted column once, when the plan is prepared
for a readable target: a value that it refuses is a
`MapRefusal::Declaration` that names the field and the reason. A typed target
takes its types from its binding. A declared conversion there must equal
the type of the column, and a decimal whose spelling the column normalizes
is charged as `decimal-spelling-normalized`.

`Engine::mapped`, `Engine::mapped_view` and `Engine::recover_mapped` keep
their signatures and their output. A caller that maps several inputs with
one declaration converts each field with `Column::from`, prepares one
`Mapping` with the schema of the inputs, and calls `Engine::execute` for
each input. A repeated value is a `MapRefusal::Multiple` whose message is
`multiple values for one mapped field`.

The byte limit of a plan bounds the text of the assertions that a run
spells and the written primary. A Parquet or Arrow file longer than the
limit is refused with its size and the limit, and no file is released.

`Prepared::preparations` counts the preparations behind a plan: one for
its declaration and one for each query that the evaluator prepared. A run
prepares nothing. `Engine::preparations` counts the plans that an engine
has prepared. `Prepared::retained_bytes` is the logical size of a plan: its
own structure, the length of every text and list that it holds, such as
fixed values, conversions, source predicates, target layers and pins,
and the evaluator's account of each distinct prepared query, counted once
when bindings share it. Each layer contributes a handle and the length of
its registered name, even when selected by an alternate spelling. The
remaining registration metadata belongs to the catalog. The count excludes
allocator overhead and spare capacity.

### Supplied bindings

A host that holds selected bindings of a program that it has already
authenticated passes them as `SuppliedBinding` values to
`Engine::prepare_supplied` in
[`supplied.rs`](../../crates/isotrip-convert/src/supplied.rs). A binding
carries its identity and order, its source selection with its base IRI,
its construction template, its selected templates, its lossy drops, its
lowering residue, its proof references and its diagnostics. A `Selected`
template names the output field and the variables of the subject and the
value. The `PurRDF` evaluator prepares each source selection once.
Set `RecordTerms.subject_prefix` to constrain record IRIs. Set
`RecordTerms.values` to `Iri` or `Literal` to restrict bound cells. The
default accepts every record IRI and both kinds of cell. The plan identity
includes both choices. An unbound value leaves the cell absent.

Preparation refuses a binding with a lowering residue
(`MapRefusal::Residue`), bindings that share an order
(`MapRefusal::Order`), a source selection that is not a SPARQL SELECT
query or that calls `NOW`, `RAND`, `UUID` or `STRUUID` anywhere, a
selected template whose subject or value variable the selection
does not project (`MapRefusal::Unprojected`, which names the binding, the
field and the variable), a repeated identity or field, and a reverse flow.
Columns follow the order of the bindings and then the order of their
selected templates. Bindings whose source selections are the same text
overlap: both run, and the plan names them. The value of each of those
four functions differs between two runs over one input, and recovery
replays a plan and compares the bytes, so a selection calls none of them
in any position. For the same reason the answer of a selection must not
depend on the label of a blank node, as an order over blank nodes with a
slice does: the witness holds each blank node under the label of its key,
whatever label the source holds, and recovery refuses a product whose
replay gives other bytes. Preparation does not detect such a selection.

A run evaluates each binding under the `QueryLimits` of the plan and under
the cancellation of the engine, so the plan runs in an engine made by
`Engine::shared`, and an engine made by `Engine::new` is refused at
preparation with `MapRefusal::Unshared`. The `stop` field of the engine
stays on the shared token: a run in an engine whose `stop` holds another
token is refused with `MapRefusal::Unshared` before a query runs. A client of
the facade that writes Parquet or Arrow makes its engine with
`isotrip::shared_engine`, which holds the physical directions of the host.

A run keeps once the cells of each answer that a selected template reads,
and its matches borrow the subject and the value from them. A cell of a
variable that no selected template reads is released as soon as its binding
is evaluated, so its text does not stay for the bindings that follow. A match
is one solution read by one selected template. The item limit of the plan
bounds the matches of a run, also where several fill one cell, and the cells
of its records; a run beyond either is refused with `mapped cell limit`. The
run validates the whole final match before it builds a record. A record is
named by an IRI, and a value is an IRI or a well-formed literal. No output
exists after any of these refusals:

| Case | Outcome |
| --- | --- |
| A blank node, a triple term or a malformed literal | `MapRefusal::Malformed`, which names the binding, the solution and the variable |
| An exhausted ceiling | `MapRefusal::Budget` |
| A failed evaluation | `MapRefusal::Evaluation` |
| A cancelled engine | `Interrupt::Cancelled` |

A solution whose value is unbound still names its record, and the cell
stays empty: a readable target charges it as `missing-field-empty`, and a
typed target writes a null. A solution that repeats a term fills its cell
once. A different term for the same cell, by its value, datatype, language
tag, base direction or kind, is `MapRefusal::Multiple`. `Execution::notes`
returns the proof references, diagnostics and drops of each binding
unchanged, under its identity and in binding order, and the identity of the
plan encodes them in the same way.

A solution does not say which assertions it covers, so a run charges every
assertion of the selected dataset as `unmapped-assertion`, and each empty
named graph as `rdf-empty-graph-omitted`, even when no solution exists.
This count is an upper bound of what the records leave out. A supplied plan
over a dataset with an assertion therefore never meets `Preset::Strict`,
and `Preset::Sidecar` attaches its witness. A run also evaluates each
binding once over the selected dataset.

### Migrate callers of schema mappings

`correspond`, `mapped` and `recover_mapped` take a `Resolution` in place
of a bare schema dataset. Declarations that name source predicates exactly
pass `Resolution::default()`. Declarations that rely on the schema add
`isotrip-rdfs` and pass this value.

```rust
let stop = Arc::new(Cancellation::default());
let engine = Engine::new(&stop);
let rdfs = isotrip_rdfs::Rdfs::new(Arc::clone(&stop));
let resolution = Resolution {
    bindings: &[],
    inference: Some(Semantics {
        operation: &rdfs,
        schema,
        limits: isotrip_rdfs::LIMITS,
    }),
};
let product = engine.mapped(&unit, &resolution, &fields, &target, preset)?;
engine.recover_mapped(&product, &resolution, &fields, &target)?;
```

`correspond` takes the resolution, the source predicates, the fields and
the cancellation token.

## Borrowed dataset views

A `Carrier` in [`isotrip-convert`](../../crates/isotrip-convert/src/carrier.rs)
lends one immutable `PurRDF` view to an export: a frozen dataset, a pack
reader, a composite or another `FallibleDatasetView`. It holds four parts
apart: the graph selection, the ordered assets, the names of the graphs
that the assets own in the expanded view, and the identifiers of the
packages that the source requires.

| Entry point | Reads | Frozen copy of the view |
| --- | --- | --- |
| `Engine::export_view` to an RDF syntax | The unit the carrier holds, otherwise the view | Only for declared assets or an `Archive` witness |
| `Engine::export_view` to another format | The frozen unit | One for each carrier |
| `Engine::mapped_view` | The frozen unit | One for each carrier |
| `Engine::freeze` | The view | One for each carrier |

A frozen copy is charged to the portable model limits and kept in the
carrier. From then on no target of the same carrier reads a row of the
view, an RDF target included. `Carrier::frozen` returns it. A carrier that declares assets is frozen
before its first target, because the assets are verified against the
view. `Engine::export` and `Engine::mapped` carry the expanded view of a
unit through the same path and never copy the unit.

Only a native RDF target fills `Product::exclusions`. It names the other
selection and, when the carrier has assets, their count. A carrier without
assets has one dataset, so the other selection holds the same data. Every
other target leaves the list empty and states its losses in the ledger.
`Product::dependencies` keeps the declared package identifiers, and the
product embeds none of those packages. Recovery replays the export under
the same selection and compares the primary bytes, the witness and the
ledger steps.

### Blank node labels in RDF text

A native RDF product is a function of the dataset, the target and the
preset. It writes each blank node as `_:N`, where `N` is the key that this
writer gives the node in an Archive of the explicit dataset of the unit:
its rank among the terms that the Archive dictionary holds, ordered by term
identifier. The witness of a product is that Archive, so the label of a
node in the text is its key in the witness. This holds under either
selection. The generated graphs of the expanded dataset hold no blank node,
so each node of the expansion has a key in the explicit dataset, found by
its label and scope. Every blank node of the dataset has a label of this
form and no other label occurs. Equal labels in the source name equal nodes
and distinct nodes keep distinct labels, so a document that is read again
has the dataset of the source up to one renaming of its blank nodes. A node
that two scopes of a composite view hold under one label is two nodes with
two keys.

The label that a product of a unit writes is therefore the rank of the node,
whatever label the unit holds:

- A unit read from RDF text holds the labels of its source. They do not
  reach the product, which writes the rank of each node.
- A unit read from an Archive that this writer produced holds each node
  under the label of its key, which is the rank of the node. The product
  writes the label that the unit holds.
- Under [binary §2.2](../../spec/protocol/isotrip-specification-0.3.md) an
  Archive can number a node with any positive integer, and the reader
  restores the node under the label of that number. The kit vectors
  `a-rdf12.itp` and `s-rdf12.itp` number their blank node 7, and a product
  of either writes `_:1`, its rank. The witness of that product is an
  Archive of this writer, which numbers the node 1, so the product
  recovers.

An Archive carries no row kind: under [binary
§2.2](../../spec/protocol/isotrip-specification-0.3.md) each `rdf:reifies`
assertion is carried like any other quad. The unit read from an Archive
therefore holds each reifier and annotation as an ordinary row. The text
writer does the same: it writes every row of the dataset once, as an
ordinary row, so the row family does not change the text.
[`ArchiveRows`](../../crates/isotrip-model/src/rows.rs) states the order of
the rows once: every row of a dataset once, as one set, in the order of a
frozen dataset, by subject, predicate, object and graph identifier, which
is the order of the unit read back from an Archive. The Archive writer
emits the rows in that order. The assertion and mapped exports to CSV and
JSON number their rows and losses in that order, and so does the account of
the overlay rows that a CSV or JSON export of a typed unit leaves out.

Every unit expands through one construction: the generated graphs of its
assets, then the terms of its explicit dataset in that row order, then the
rest of the dataset. `Unit::attach` builds the expansion so. `Unit::lift`
verifies the supplied expansion, takes its explicit dataset and rebuilds
the expansion from that dataset and the generated graphs, so its expanded
view holds the facts of the supplied dataset under the numbering that
`Unit::attach` gives. `Engine::freeze` lifts a view with assets under the
expanded selection, so a dataset view and a pack view of an expansion
expand in the same way. A unit and the unit read from its Archive therefore
expand to one order of terms, however the unit came to exist. A unit and
the unit read from its Archive write the same text, the same Archive and
the same CSV and JSON under either selection, and the witness of a product
recovers its primary through every carrier. The label of a blank node in
the source is not part of the dataset and does not reach the product.
Capture the source bytes with `Adapter::import` when its spelling must
survive.

A view that is not a unit has no witness of its own. Without a witness, a
product of a view writes keys in the order of the view's own identifiers,
so two views of one dataset can write different labels. When a native RDF
product carries a witness, `Engine::export_view` freezes the carrier first
and writes the text of the frozen unit, so the text labels each node by its
key in the witness.

A composite literal can spell a blank label inside its lexical form, as in
`_:b <urn:p> "[_:b]"^^cdt:List`. The writer renames the node and keeps the
lexical form, so the text holds `_:1 <urn:p> "[_:b]"^^cdt:List`, and the
label inside the literal no longer names the node. An Archive keeps the
lexical form in the same way. The comparison treats the lexical form as
opaque and reports no loss. Recovery can refuse a product whose literal
spells the label that the writer gives another node:
`<urn:s> <urn:p> "[_:5]"^^cdt:List . _:z <urn:p> "x" .` writes `_:z` as
`_:5`, the unit read from its witness writes that node as `_:4`, and
recovery refuses the product. These products recover:
`_:z <urn:p> "[_:1]"^^cdt:List`, written as
`_:1 <urn:p> "[_:1]"^^cdt:List`, spells the label of its own subject, and
`"[_:9]"` beside `_:z` matches no written label.

`Adapter::write` in [`isotrip-rdf`](../../crates/isotrip-rdf/src/write.rs)
takes any `FallibleDatasetView`. It admits the view, refuses graphs that the
target syntax cannot carry, stages the bytes, reopens them and compares
them with the view. It samples the status of the view before the first
read and after the comparison. When either sample has failed, it returns
`Error::Read` and no bytes. This catches a view that stops yielding rows
after a fault. A view that cannot enumerate its graph declarations, such
as a triple-only read, is refused with `ComparisonError::GraphsUnavailable`,
because an equality claim would ignore them.

A direct export builds no dataset from the view. Admission keeps one entry
for each term identifier it reaches. The comparison reads the view through
canonical labelling and charges the comparison limits as it reads. The
transient copies are the serializer's model of the view, with its own text
of every distinct term and every row, the staged bytes, the dataset
reopened from them and the labelling state of both sides: their constants
and canonical lines. The serializer reserves table capacity for every term
the view reports, including terms that no row of a selection reaches. Size
`RdfLimits` for those.

A view with reifier or annotation rows is read once more before the
serializer reads it, to list the rows that no ordinary row repeats. With a
four-byte term identifier the list takes 16 bytes for each reifier and
annotation row, at most 48 bytes while it doubles, and one byte of flag for
each while the ordinary rows are read. A view with a blank node is walked
once more, to give each blank node its key. For the expanded selection of a
unit whose expansion differs from its explicit dataset, the walk reads the
explicit dataset, and each read of a blank node copies its label to find
the node there by its label and scope. A view with neither is written as it is. The walk copies
no row and no term text. For a four-byte term identifier, its table takes
at most 21 bytes for each term that the Archive dictionary holds, and at
most 31 bytes while the table doubles. The table is then released into a
list sorted by identifier, 8 bytes for each term, and that list into the
keys, 16 bytes for each blank node, which remain until the serializer ends.
A million dictionary terms cost at most 31 MB at the peak, and a million
blank nodes keep 16 MB while the serializer reads the view. Each read of a
blank node through the keys makes one short label.

A direct export builds no dataset of the input, and its peak is still above
that of a freeze. Beside the staged output it holds three transient copies
of the text, each for a part of the export: the serializer's model, the
output read back, and the labelling state of each side of the comparison.
The [allocation probe](../../benchmarks/README.md#conversion-allocations)
packs 1,024 rows with 1,048,576 bytes of literal text. Its table states the
peak of a direct `TriG` export of that pack view and the peak of a freeze of
the same view. The export reaches its peak while it reads the output back.

### Migrate callers of the native writer

`Adapter::write` is generic, and a call with `&RdfDataset` or
`&Arc<RdfDataset>` compiles unchanged. A `match` on `isotrip_rdf::Error`
without a wildcard needs an arm for `Error::Read`. Admission charges the
terms that rows and graph declarations reach, in place of every term in
the dictionary of a frozen dataset.

## Typed resources

[`isotrip_rdf::resource`](../../crates/isotrip-rdf/src/resource.rs) reads
and writes a typed record as one resource in one RDF graph. The caller
supplies the vocabulary and the identity. A `Mapping` names the class and
one `Field` for each property: its predicate, its `Cardinality` and the
`ValueKind` of an object. A `ResourceRef` names the subject and one exact
graph.

| Entry point | Result |
| --- | --- |
| `read_resource` | The typed value and its `StatementLayer`, or no resource when the graph does not assert the class for the subject |
| `write_resource` | A new frozen dataset. A refusal publishes no dataset and changes no existing one |
| `open_resource_edit` | A `ResourceEdit` bound to the facts that it read. `ResourceEditPlan::apply` takes explicit snapshot limits and refuses when the class assertion is gone or when a field that the edit changes no longer has the facts that were read. It does not refuse a change to another field, and a plan without a change checks nothing |
| `LayoutBinding` | The canonical term of a field in an [`isotrip_value::layout`](../../crates/isotrip-value/src/layout.rs) image, and the stored value of a term, under the [terms that a definition declares](../../spec/formats/README.md#placed-fields) |

Only ordinary assertions in the selected graph feed the fields and the RDF
list spines. A reference keeps its graph and its class, and only
`ResourceRef::follow` reads its target. Reifiers and annotations stay in
the statement layer, with the assertion state of each quoted statement. A
field of type `String`, `char`, `bool`, an integer, a float or `Bytes`
holds a canonical XSD literal, and `ModelLiteral` holds one for another
scalar of the typed model. Select `ValueKind::Lexical` for a text field
that keeps the exact spelling of a valid XSD value such as a date or a
decimal. A field holds the original term through
`NativeTerm` or `TermValue` where the lexical form, the language, the
direction, the scope of a blank node or a triple term must survive.
A document decoded as `NativeTerm` requires lowercase language tags.
Decode as `FoldedTerm` to fold ASCII case on input, including nested terms.

A type implements `ResourceModel` by hand or derives it. The derive names
the module.

```rust
#[derive(::isotrip_value::Model)]
#[model(crate = ::isotrip_value, resource = ::isotrip_rdf::resource)]
pub struct Entry {
    label: String,
}
```

A `PurRDF` shapes generator that takes the paths of the derive, the model
crate and the resource module is given the same three for the types that
it writes: `::isotrip_value::Model`, `::isotrip_value` and
`::isotrip_rdf::resource`.

## Typed files

The [format compiler](../../crates/isotrip-format/src/lib.rs) resolves
portable declarations for the [table operations](../../crates/isotrip-columnar/src/lib.rs).
The [format command](../../examples/format-exchange.md) accepts supplied
definitions, verifies the reopened primary and recovers ordered cells.

The [document engine](../../crates/isotrip-convert/src/columnar.rs) also
offers short names for the shipped definitions. Both Parquet and Arrow
IPC supply their own column names, types, order and nullability. Neither
structural read asserts predicates or produces an RDF dataset.
`isotrip::engine` installs structural readers and writers for both.
`Engine::new` installs none.

Use `Engine::with_binding` to add a pinned interpretation. It fixes the
schema, directions and ceilings. A mapping from graph fields to a typed
target needs a schema. An ordinary transfer between self-describing files
can instead use the source schema. `Engine::routes` reports the available
directions, whether they require a binding and the pins of each binding.

Pass the host's physical ceilings to `isotrip::engine`, `isotrip::shared_engine`
and `isotrip::transcode`. A compiled binding may tighten each ceiling.
Resolve names with `Engine::endpoint` against that engine's registrations.
`isotrip::transcode` takes compiled bindings. The `transcode` command
declares them in two optional members in the shapes of the profile
command: `roots` lists the pins to compile, and `store` maps each pin to
its declaration in lowercase hexadecimal. Give both or neither. A member
that is `null` counts as absent, as every optional member of a command
does. A pin
that does not match its declaration, an unknown pin or a second binding
for one codec refuses the request. One member without the other answers
`E_BIND`. A declaration that does not compile answers the code that the
profile command gives it. A second binding for one codec answers
`E_ROUTE`. The receiver reports physical exclusions, exhausted ceilings
and missing operations with the [format codes](../../examples/format-exchange.md).
None of these returns a product. The `columnar` member of
discovery lists each direction in which a whole table converts and whether
it needs a binding, which a command supplies through these members. It lists
the writer of a file only while another file can be read. A route through
a unit requires admission of the source profile and media type, and of
the companion records when the table declares them. A direct transfer
between files needs neither asset. Discovery is empty when
the receiver withdraws the definition of the report or its operation, since
every conversion states its report. It is also empty when the table
definition permits no direct transfer and its text has no writer, or when
that text has no writer and no file has a counterpart to convert with. A table
definition that names an unknown writer refuses discovery with `E_BIND`.

| Request | Ledger operation | Result |
| --- | --- | --- |
| The admitted file's own format | `original` | The admitted bytes, after the file is reopened and its unit compares equal |
| CSV or JSON | `projection` | Readable records of the reopened rows |
| The other typed format, or `mapped` to a typed target | `typed` | A new file under the target binding, reopened and compared row by row |

Of these, only `original` returns the source bytes. A new typed file never claims
them, however closely its table matches. Its step records the source file
and its readable records as asset losses, each assertion of the unit's
dataset as `unmapped-assertion` and each empty graph, as a readable
projection does. The sidecar and archive presets carry the source file,
so recovery returns it byte for byte.

Recovery of a product that holds a new typed file writes the file again
and compares the bytes. A writer therefore returns the same bytes for the
same binding and rows. `Engine::recover` and `Engine::recover_mapped`
refuse the product of a writer that does not.

Between two typed formats `convert` decodes the input once and writes the
target from its rows. No CSV or JSON document stands between the two
files. The sidecar and archive presets also spell the rows as readable
records, which the archive holds beside the source file. An export of an
admitted unit to the other typed format decodes the source file again and
refuses the unit unless the decoded rows spell its readable records
exactly.

The target binding must hold the source columns exactly: the same names
in the same order, each of the same kind and, for a decimal, the same
scale. Otherwise the request returns `TypedRefusal::Schema` with the first
column that differs. Nullability, enumeration labels and decimal
intervals are checked value by value when the target file is written.
The target binding declares the meaning of its columns. The comparison
covers count, names, order, kind and scale, and does not compare the
predicate of a column.

An archive whose source asset is a typed file returns that file through
`original` without a binding for the write direction. Converting an
archive to the other typed format needs both directions.

A readable projection records the omitted schema once. It records each
null and each list at its one-based cell number in row order, excluding
the header. A null is an empty field, and list elements are joined with
a comma and a space, unless the
[table definition](../../spec/formats/README.md#8-structural-language-1)
states another text. The octets that a stated text adds count toward the
`Scratch` ceiling of the receiver, and text beyond it gives `E_LIMIT`. JSON
records keep row order.

`mapped` to a typed target reads each value as the type of its column.
The field names and their order must equal the binding's columns. An
absent value is a null in a nullable column. A decimal whose spelling
differs from its column's spelling at the declared scale is recorded at
its cell as `decimal-spelling-normalized`. Fewer fractional digits than
the scale, extra leading zeros and a negative zero each differ. A column
of scale 0 spells one zero digit, as in `7.0`, and reads it. A list is
divided at the separator that the table definition states if that definition
reads lists from text. If it states a text and reads none, it refuses the
value with `TypedRefusal::Excluded`. The installed one states no text, and a
list column then refuses each value. A value the type cannot hold exactly
refuses the file.

The engine charges the rows, the cells and the text bytes of the mapping
to the ceilings of the target binding as it builds the rows. A mapping
beyond a ceiling returns `TypedRefusal::Ceiling` with the quantity. No value
beyond the ceiling is copied, and the writer does not run. One value mapped
to many columns is therefore never copied beyond the text ceiling of the
binding. A decimal is read from its spelling in place and is not copied.
Before it builds the rows, the engine reads the assertions of the unit and
groups them, as it does for a CSV or JSON target. The item limit of the
plan bounds the groups for every target, and the ceilings of the binding do
not apply to that work. The writer then applies the same ceilings to its own
work and refuses with its own error. The writer of isotrip counts the rows,
the cells and the text bytes once when it writes and once when it reads its
file back,
and it counts the names of the columns as text. A write therefore needs
ceilings of at least twice its amounts.

A [loss definition](../../spec/formats/README.md#8-structural-language-1)
states the code, the meaning and the targets of each loss. The engine checks
and renders the ledger of a step against the losses that the definition
states for its target. `Registry::select_losses` selects a supplied one, and
`Physical::losses` gives it to the engine. The builtin registry of
`isotrip_ledger` lists the installed losses of the carriers of records and
datasets. It lists no carrier of typed rows.

These requests return an error and no product. A `TypedRefusal` carries no
report. A loss that the preset does not permit is a
[`Refusal`](#conversion-reports) with its evidence.

| Request | Error |
| --- | --- |
| A direction the host does not supply | `TypedRefusal::Unsupplied`, before any physical file is decoded. An archive source is opened first |
| A direction that needs a binding and has none | `TypedRefusal::Unbound` |
| A binding that does not authorize the direction | `TypedRefusal::Incompatible` |
| A second binding for one codec | `TypedRefusal::Duplicate` |
| Mapping fields that differ from the binding's columns | `TypedRefusal::Fields` |
| Source columns that the target binding does not hold exactly | `TypedRefusal::Schema` with the first column that differs |
| A table or a list in text that the table definition excludes, or a unit that holds a table in the form of another definition | `TypedRefusal::Excluded` with the pin of the definition |
| A value the target type cannot hold | `TypedRefusal::Value` with its column and zero-based record |
| Rows, cells or text bytes of a field mapping beyond a ceiling of the target binding | `TypedRefusal::Ceiling` with the quantity; no value beyond the ceiling is copied |
| A typed target for a unit without a typed source file and without a field mapping, such as CSV to Arrow IPC | `TypedRefusal::Cover` |
| A pin whose declaration has another digest | `Profile::compile` refuses the binding |
| A file schema, logical value, batch or limit that the binding refuses | The physical function's error |

A route between typed files calls no `Inference`. The workspace check
refuses a reasoner or a physical codec among the dependencies of the
document engine.

Run the PyArrow observer from the repository root to check these routes
independently of the Rust codecs.

```sh
cargo build --locked --release -p isotrip --example typed_conversion
uv run --script conformance/conversion.py target/release/examples/typed_conversion
```

The [observer](../../conformance/conversion.py) writes a Parquet file and
an Arrow IPC stream with a row group or batch for each row, and a TriG
source. It reads every product with PyArrow or Python alone. It compares
the values and their order. It compares the restored Parquet file byte for
byte, and checks the operation and loss cells of each ledger.

### Migrate callers of the Parquet hook

`ParquetReader`, `ParquetCell`, `Engine::with_parquet_reader` and
`Engine::parquet_records` are removed. A host that embeds the standalone
engine builds a `Physical` with `reading` and `inferring` functions that
return `Typed` rows and a `writing` function that takes rows and returns
the bytes of the file, and passes it to `with_physical`.
Admit a file with `Engine::read` and a typed format. A binding given to
`with_binding` replaces the dataset previously passed to `parquet_records`.

### Migrate callers of the byte and gzip endpoints

The engine holds no `Format::Bytes`, `Encoding` or `Endpoint::encodings`. An
endpoint of opaque octets is `Format::Octets`, and each entry of
`Endpoint::layers` is the `Alias` of a registered definition of the model of
opaque octets. `Engine::endpoint` resolves `bytes`, `gzip` and `gz` from the
registrations, and the suffix `.bytes` names a layer that changes no octet. A
host that embeds the standalone engine installs the plans of each name with
`Physical::octets`, the one definition that takes the whole extent with
`Physical::whole_extent` and the operation of lines with `Physical::lines`,
and passes the result to `with_physical`. `isotrip::physical` does this from
a `Registry`, which must hold the operations of `isotrip_octets::registry()`
for the names to run. `Engine::new` without `with_physical` knows no name of
octets and no layer, and refuses a source of the lines profile as a missing
operation. A caller of `Unit::attach`, `Unit::validate` or `Unit::lift` with
such a source supplies the operation in `UnitOptions.lines`. The ceilings of
an endpoint of octets and of each layer are the `Amounts` of the request.

The whole extent has a reader that takes the extent alone. Its writer
takes the same extent or is absent. Withdrawing the writer leaves the
reader and layers over other content available. A read of the whole
extent charges `Input`. A write charges both `Input` and `Product`.
The member writer charges the content to `Input` before compression
and the compressed member to `Product` as it writes.

Multiple registrations of one definition qualify as one candidate for
the whole extent or the lines profile. Distinct qualifying definitions
give `E_CONFLICT`. Each direct endpoint keeps its registered name. Inside
a layer the whole extent takes an installed name first, then the first
name in byte order among ties. Archive replay uses the source registration
identified by the asset's media type.

## Decision and commit boundaries

1. Discovery lists options. The caller selects an exact route and direction.
   Filter by authority, scope, permissions and resource ceilings before
   ranking eligible plans. State the objective and candidates considered.
2. Validate the whole required input, including late bindings. Apply the
   first feasible permitted method in Core §4 order. A failed verification
   ends the attempt. Never switch modes or weaken the request implicitly.
3. Stage the output, witnesses and report. Bound expansion, comparison,
   generated statements and scratch. Honor cancellation and wait for sink
   acceptance before reusing buffers. An irreversible sink needs staging.
4. Reopen the target to check the promised native value. For reversible
   claims, reconstruct first and use the original only as a comparator.
   Commit once after validation and sink acceptance. Keep reports outside
   the unit.

## Failure is observable

Refusal precedes provisional delivery. An abort invalidates provisional
results. A partial inspection lists verified scope and omissions. End of
input, cancellation and commit are distinct events. A late schema error
after rows have reached a provisional sink must leave no committed unit.

For a composed operation, verify the joins, step order, outer permissions,
delivered witnesses and both endpoint comparisons. A step that only copies
the intermediate bytes cannot undo an earlier loss. See the
[CSV exchange](../../examples/csv.md) for a concrete refusal.

## Calling the engine

Use `Context::portable` with a fresh cancellation token, a local prior
store, permitted methods and loss waivers. Narrow the public limits
before use. Calls return owned results. Keep each document byte for byte.
Stage the whole result before publishing it to another process. A caller
must discard an unsuccessful write.

The [byte interface](../../crates/isotrip/src/command.rs) takes one UTF-8
JSON object. Begin with `{"op":"discover"}`. Each route entry lists the
route, source and target tokens in that order. A receiver without a
definition of the control or of the evidence lists no route. Use the exact edition 0.3
request as `control`. Encode it, the source and each separate artifact as
lowercase hexadecimal. An empty file is `""`. An absent product is null.

The `profile` member of discovery describes the separate
[profile exchange commands](../../examples/profile-exchange.md). Use
`op` equal to `profile` with their own contract, pins and permissions.

For the operations in the table below, set `methods` and `waivers` in
the command from local policy. For example, allow `["residual"]` and
`[]` for the [CSV case](../../examples/csv.md). Commands are trusted
host inputs. Never let a remote request set receiver permissions.
Optional `priors` maps approved package digests to hex bytes. Supply
the corresponding identifiers in the control. No digest triggers a fetch.

| Operation | Required documents | Result |
| --- | --- | --- |
| `inspect` | `control`, file `source` | Complete file admission, commitment, counts, assets, dependencies and type checks |
| `plan` | `control`, `source` | `contract`, `projection`, selected method or refusal |
| `convert` | `control`, `source` | `contract`, `projection`, `realization`, `report`, `primary`, `witness` |
| `recover` | `control`, `report`, `primary`, `witness` | Selected return value in `source` |
| `verify` | `control`, `source` and all six conversion results | Verified commitment or verified refusal |
| `compose` | Outer `control`, initial `source`, ordered `steps` | Conversion results and bound `triples` |
| `verifychain` | Initial `source`, `outer`, `steps`, `triples` | Verified composition |

Each step and `outer` contains `control` and the six conversion results.
Supply the same optional `authority` for `compose` and `verifychain` to
check every step under the same definitions and ceilings.
Use `parameters.via` on the outer control. Supply either consecutive unit
repacks or alternating CSV and JSON matrix operations ending in JSON.
Only the first matrix conversion may require a witness or waive spelling.
Later steps require intrinsic return. Check the outer comparisons again
with a direct inverse. Recovery alone cannot establish the step history.

## Direction and evidence

Use the [binary file routes](../../spec/protocol/isotrip-specification-0.3.md)
and [native mappings](../../spec/fidelity/isotrip-fidelity-0.3.md).
A copy preserves the entire encoding. New binary products are self-contained.
Extraction returns just the selected asset. Typed export returns a checked
tree and recovers a new JSON representative with its binding. Native RDF
export returns the selected dataset in the target syntax. Import captures
source bytes only when requested. Never infer a base or an alternate mode.

The [matrix definition](../../crates/isotrip-format/src/matrix.rs)
names each transfer, its endpoints, the cell and spelling features,
the residual witness and the recovery methods in preference order.
The installed mapping uses `matrix-arrow` for both directions between
`json-matrix` and `arrow-matrix-1`. Request `document` scope, `view` for both comparisons and
intrinsic return. The [string matrix](../../adapters/columnar.md) retains
the sequence of cells across batch boundaries, including empty strings.

The projection of delimited text accounts for each cell and spelling
gap under [ledger §4](../../spec/loss-ledger/README.md). Select the first
method the definition, caller and receiver permit and the inverse can
complete within its ceilings. The residual must fit the tree reader
and writer. Reopening the recovered text spends work too. For the other operations
the single required feature has the comparator's name. It covers the
complete selection, including declared types for typed equality. Refuse
any in-scope gap. The control fixes the direction. Only the declared spelling feature
admits a waiver. Recompute the ledger from reopened products. Bind hashes
to the supplied serialization even when the JSON values compare equal.

The matrix preset allows 16 MiB of text for writing and reopening a
batch stream together. A tighter receiver ceiling still applies.
The portable preset limits each document to 8 MiB, each JSON value count
to 250,000 and nesting to 64. The host command and reply each have a
64 MiB ceiling. Use the [preset](../../crates/isotrip/src/operations.rs)
for stage-specific limits. A precommit refusal retains evidence without
products. Unbound errors have status `error`, code, record and offset.

Run `cargo test --locked --release -p isotrip` for exact reports, composition,
recovery and negative controls. Run the cross-read exercise from the root
with Node 24 or later and Python assertions enabled.

```sh
cargo build --locked --release -p isotrip --example operation
uv run --no-project --with zstandard==0.25.0 --with-requirements conformance/requirements.txt python -B conformance/exchange.py target/release/examples/operation
```

The [observer](../../conformance/exchange.py) runs the release example
and uses a fresh process for each operation. The producer and verifier
share Rust implementations. PyArrow checks both matrix directions,
Python checks CSV and JSON values, PyOxigraph
checks native RDF and the frozen Node reader checks the file products.
The frozen Python writer frames the typed CSV and binding as a Stream.
The runner requires each advertised pair, a successful return for
reversible commits and refusal of a changed primary. Negative cases
exercise wrong scope, malformed syntax, graph loss and mode constraints.

## Measured exchange coverage

The release build of `isotrip` 0.1.0 ran on x86_64 Linux with rustc
1.103.0-nightly, Python 3.13.12 and Node 27.0.0-alpha.0.4.0. The
edition 0.3 cases use the portable preset above. The
[profile cases](../../examples/profile-exchange.md) use the separate
profile ceilings, the [pinned PyArrow](../../conformance/requirements.txt)
and RDFLib 7.2.1.

| Conversion cases | Discovered, applicable and attempted | Committed | Expected refusal |
| --- | ---: | ---: | ---: |
| Core and native routes, including binary B18 | 98 | 83 | 15 |
| Profiled Arrow IPC and Parquet | 2 | 2 | 0 |
| Climate CSV projection | 3 | 2 | 1 |

All 78 directed Core and native pairs had a successful exchange. Cases
include different return methods for the same pair. Each verified commit
also had a separate negative verification with a changed primary. Both
climate returns rejected a missing witness. The climate refusal required
the observation method in the primary. No cases failed, exhausted their
budget or were skipped. The counts exclude negative verification calls,
unit tests and host parity checks.
