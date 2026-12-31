# isotrip 0.3 · Interchange and fidelity contract

**Normative working draft · 22 December 2026**  
Core §§1–8 · Profile U for units and strong datatypes · Profile T for T5 · Profile N for native mappings

A sender and receiver agree on what must arrive and what can be recovered. These are two separate tests. For example, a recipient can read every string in a JSON table while still needing a small record of quoting and line endings to reproduce a CSV file. §N.1 defines that exchange in full. It requires no intermediate file format.

The [binary protocol](../protocol/isotrip-specification-0.3.md) is the reference serialization and defines its own conformance roles, record formats and operations. A converter can also implement this contract over native formats, other containers or an in-process interface. The [proposal](../isotrip-proposal-0.3.md) explains the design and reports experiments. It is informative.

## 1. Claims and boundaries

The key words MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT, RECOMMENDED, NOT RECOMMENDED, MAY and OPTIONAL are interpreted as in BCP 14 [RFC 2119, RFC 8174] only in uppercase. Examples and passages marked informative are non-normative. Unqualified references are local.

A claim MUST identify edition `0.3`, role, complete route name and revision, **ordered** pair of input and output format identifiers and editions, admitted scope, equality and recovery combinations, options, limits and configuration. A claim applies only to these combinations. A route is the specified mapping, including its errors and reverse test. Naming two parsers is insufficient.

| Role | Obligation |
|---|---|
| **Converter** | Take a request for a supported direction, validate input, execute §§2–7 and return the report and any committed products. Implement all required refusals within the claim. |
| **Verifier** | Given the request, report, original input, products and authorized dependencies, check §6 independently of the converter's internal state. Recompute the comparisons including the inverse where claimed. Accept or reject with a diagnostic. |
| **Profile processor** | Identify the particular profile and operations. Implement their value, validation and rejection rules. A carrier or converter claim requires its own evidence. |

Implementing one role implies no other. A route MAY require a profile. A claimant MUST implement all parts that its chosen route or role invokes. A `csv-matrix-1` Converter needs the two source grammars in §U.4 and the mapping in §N.1. It need not construct RDF. A full Profile U processor implements §§U.1–U.4 and U.6. The comparison in §U.5 is an additional operation. Profiles T and N are separately claimable. A content-preserving copy earns no native mapping claim.

## 2. The two comparisons

Let x be the admitted input, y the delivered primary output, w the ordered witnesses and c the authorized interpretation context. Each route defines projections P and Q to the chosen comparison domain and a return function R. Success requires the following checks.

1. **Forward.** Require `P(x,c) ≡requested Q(y,c)`. Inspect the actual primary result in the stated target format. No witness may repair a defect in its promised native value.
2. **Return.** For a reversible result require `R(y,w,c) ≡recover selected(x,c)`. Run R with only the stated products and dependencies. Use the original input solely as a comparator after inversion. A digest or request identifier MUST NOT be used as a hidden lookup for the source.
3. **Scope.** Apply each comparison to the object selected in the request, under its exact mapping. Disclose unselected material. A caller MAY explicitly waive the return test only as specified for `irreversible` in §3. The forward obligation is unconditional.

| Equality | Required test |
|---|---|
| `wire` | Exact length and every byte of one complete encoding, including framing and terminators. For a datagram the boundary is the application payload. |
| `source` | Exact original bytes of one document or asset, including spelling, escapes, encoding and endings. In a unit report the key, profile and media. |
| `unit` | Isomorphic explicit dataset and equal ordered asset lists, including count, profiles, media and every source byte (§U.1). |
| `dataset` | RDF dataset isomorphism under §U.2 for the selected view, including empty names and one bijection across all blank occurrences. |
| `typed` | Same mapping, exact schema text checked against its digest, and equal ordered typed tree under §U.6.4, including presence and alternatives. A route may require further context equality. |
| `view` | Equality of every component of the named projection under its published comparator. The route MUST enumerate exclusions and testable distinctions. |

The names supply no total ordering. A unit comparison ignores physical compression. A typed comparison can ignore numeric spelling. A file comparison alone supplies no authority for a schema. A scope is `file`, `document`, `unit`, `explicit`, `expanded`, `asset/k` with k a positive decimal key, `observation`, or another selection defined by the route. Report a specific selection. Silently dropping one graph from `explicit` is a loss. Selecting one asset up front excludes the overlay and other assets without losing information inside that asset.

## 3. How recovery works

Classify the **actual return procedure** relative to the declared target value and comparison. Whether a witness travels in a second file or in another field of the same container has no effect on this classification.

| Method | Receiver's test |
|---|---|
| `intrinsic` | Derive the requested return value from the primary value alone under c. No instance-specific supplementary recovery data are needed. |
| `residual` | Recombine the primary value with explicitly identified missing information, such as a field mask, lexical exceptions, or the sequence in observation metadata. The residual format does not independently encode the entire return object across the admitted route domain. A degenerate instance can have a predetermined primary value. |
| `archival` | Recover using a retained complete copy or independently decodable representation of the return object carried alongside the projection. Recompute the projection from the retained object and compare it with the primary. |
| `irreversible` | Satisfy the forward comparison only. Report the foregone return distinctions. This requires explicit selection of this method **and** authorization of each actual loss by feature. No recovery claim may be made. |

An interpretation dependency defines how to read a value, such as a schema, a provisioned context or a generic compression dictionary. A copy of this input or a per-instance patch MUST be disclosed as a witness regardless of storage location. An external witness MUST be delivered and bound to the operation. An embedded witness MUST have an unambiguous extraction rule and its own commitment. Value-bearing metadata in a report used for inversion also counts as a witness. No execution, implicit resolution or mutable cache lookup is permitted by a digest.

When returning several selected components, prove each. If any authorized component cannot be recovered, classify the aggregate as irreversible. Otherwise report archival if any component requires a retained complete representation, residual if any needs a complement, and intrinsic otherwise. Keep the individual tests available. Do not infer that a source must be recoverable merely because the resulting converter can write the same format.

**Example.** When the target is a unit whose public value includes original file bytes, extracting those bytes is intrinsic under `source`. When the target is a JSON matrix and an extra copy of the CSV is needed to return its spelling, the result is archival. When the only extra data are quote flags and row endings, it is residual. These distinctions survive changes to a compressor.

## 4. Route definitions and selection

A route definition MUST fix the following before it can be offered.

- Its stable name and revision, source and target editions, admitted shapes, field ordering, interpretation parameters, scope and dependencies. Use immutable definitions. A conflicting meaning requires a new identifier.
- The forward mapping and comparator, return mapping for each method, witness formats, extraction order, validation and association rules, and rules for the empty object.
- The representability test, loss vocabulary, rejected features and error conditions. Include distinctions that the native target cannot express, limits and the exact point at which provisional data become usable.
- Positive and negative examples for the advertised directions. State which dependencies come from an independent authority, which are embedded and which can be compiled in.

Within this edition, names in Profiles U, T and N and Binary §§7.3.4 and 8.1 bind to the named definitions and cited versions. Additional mappings MUST be agreed by immutable identifier and revision before use. An unrecognized mandatory parameter or mapping fails. Route discovery returns candidates. It confers no authority to select one.

The caller selects exactly one route and direction and supplies a finite nonempty set of methods. Intersect this set with the offered methods, then choose the first feasible method in the order intrinsic, residual, archival, irreversible. For a mandatory method supply a singleton. Test feasibility against the complete input, available authorized dependencies and declared resource budget. A subsequent verification failure aborts that attempt. It MUST NOT trigger an unchecked downgrade. Without a matching method return `E_LOSS` if the representation cannot meet the promise, `E_ROUTE` for an unavailable direction or `E_LIMIT` for an exhausted budget.

Require the effective base, selection, pins and dependencies needed by the mapping. Dependency identifiers MUST be finite, typed and content-bound. Fetching a context or inferring an encoding from ambiguous content requires separate authorization. Generic JSON implies no linked-data interpretation. A failed native export MUST NOT automatically switch to a transport table, blob or default graph. A machine agent is subject to the same selection and refusal rules as a human caller.

## 5. Processing and composition

### 5.1 One operation

1. Validate the request, scope, route and authority. Check supplied commitments when the bytes become available. Establish fresh document and blank scopes. Apply finite limits on total input, output, expansion, nesting, terms, dependencies, generated statements, numerical work, scratch, decompression and comparison work as applicable. Check arithmetic before allocation.
2. Validate the entire source as required by the mapping, including any bindings outside the chosen projection that govern admission. Discover late features. Compute exclusions and prospective losses. Check all external pins. Accept no unapproved loss.
3. Stage the selected mapping, witnesses and report. Reopen y with the target settings and check §2. For reversible claims reconstruct the selected object from the delivered products and context. Recheck all relevant bindings. For archival recovery also reapply the projection. Fail if any required comparison is unavailable or inconclusive.
4. Commit the complete result and its status as one logical transaction. A streaming implementation MAY emit explicitly provisional events before the last check. Its consumer MUST be able to discard or invalidate them and distinguish a terminal commit from cancellation, failure or end of input. Validate witnesses and the sink's acceptance before commit. An application that cannot retract effects MUST stage them.

A refusal occurs before provisional delivery. An abort invalidates provisional output. A selective inspection is partial unless the route itself defines a complete, separately scoped object. A complete independent message already committed remains committed if a subsequent message fails. Order-independent checks MAY run concurrently. Such scheduling MUST NOT change admission.

### 5.2 Multiple operations

A composition is an ordered sequence of requests, reports and products plus an outer request with its own source and destination comparison. For the JSON binding set `parameters.via` on the outer request to the ordered array of exact request commitments for the steps, at least two. This field is reserved for composition. The outer route must itself define the end-to-end mapping and equality. Preplan the step controls, using null for input commitments not yet known. For each step, check the actual committed input against the previous committed output even when the step request has a null input. Require finite, acyclic expansion and count all steps and evidence against the operation budget. The receiver MUST enforce the outer authorization limits on every step, including dependency access and witness delivery. For a path through intermediate formats the following checks are REQUIRED.

1. Verify each step in order. Match the preceding output commitment to the next input, format revision, selected object, interpretation and pins. For freshly imported RDF use one consistent blank-node bijection across all positions at the join. Do not reuse a runtime blank-node scope by assumption. Any change of selection or comparator requires a named bridge with its own checked mapping. Equal strings naming a comparator are insufficient when their domains differ.
2. Bind the step order. A composition report MUST additionally give `steps` as an ordered array of objects containing `request` and `report` file commitments to the corresponding exact control documents. Retain each intermediate product needed for independent verification. Fail missing, reordered or incompatible joins with `E_CHAIN`.
3. Trace every required distinction of the outer object through the path. Preserve step losses and exclusions with their originating step, even when the final object no longer contains the feature. Carry every needed witness and dependency across the boundary to the receiver. Intermediate work files available only to the sender cannot serve as recovery evidence.
4. Recheck both outer comparisons on the original selection and actual final products. Test the inverses in reverse order or supply a separately specified direct inverse. Classify the end-to-end method from what that inverse consumes. Require fresh authorization for every unresolved loss under the outer request. A retained original can make a return archival if the forward value still passes. No later identity operation erases an earlier irreversible loss.

In the kit, `chain/repack.request.json` selects two ordered `itp-repack-1` requests. The outer report binds both exact requests and reports. The endpoint Archives are compared as complete units. Intermediate files are verification evidence. The return function uses only the final Archive and the authorized pin.

For example, converting CSV to strings and then writing those strings to CSV can preserve the matrix through both steps while losing a mixed line ending. The path cannot report intrinsic source recovery. Keeping the shape witness can repair that return. A path that omits an empty named graph cannot satisfy forward dataset equality even if the original dataset is archived.

## 6. Requests, reports and verification

Use the following abstract records. An in-process implementation MAY use native records. For interoperable evidence use the JSON binding below. Reports are separate from data and MUST NOT introduce application statements or change the output bytes.

### 6.1 Control binding

A control document is one UTF-8 JSON object without a BOM. Reject duplicate member names after decoding, non-scalar strings, malformed JSON, unknown semantic fields and trailing non-whitespace. All identifiers and enumerated values are case sensitive. A byte commitment is `file-sha256:` followed by 64 lowercase hexadecimal digits of SHA-256 over the entire artifact, including any final LF. No sorting or normalization precedes hashing. The binding covers exact bytes, so a reserialized request has a new identity. Native operations that exchange these records MUST retain the exact generated control bytes. Use decimal strings without leading zeros for unsigned ordinals, counts and offsets. The sole spelling of zero is `"0"`.

| Required request field | Meaning |
|---|---|
| `revision`, `id` | `"0.3"` and a nonempty caller correlation string unique within the associated transaction. |
| `route`, `from`, `to` | Nonempty mapping and format strings resolving to one definition and ordered pair. |
| `scope`, `requested`, `recover` | Selection, forward comparator and return comparator under §2. |
| `methods`, `allowLoss` | Arrays of distinct method strings and distinct authorized feature strings. The first is nonempty. An empty second array permits no loss. Wildcards are forbidden. |
| `input` | Exact input file commitment. For live input without a precomputed commitment the caller MAY use null. Bind the actual completed input in the report. |
| `dependencies` | Distinct permitted external identifiers in an array. Use `prior:<hex>` and `context:<hex>` for a prior package and context respectively, with lowercase complete SHA-256 hex. |
| `pins` | Object mapping target asset key strings to required lowercase schema digests. Use an empty object if none. A route with a differently scoped schema MUST specify the key correspondence. |

Use an additional `parameters` object for route-defined options whenever required, for example `base` for a relative RDF input or `media` for a file lift. Bind all interpretation parameters to the request. The default is an empty object. Trusted authorization and resource ceilings MAY be supplied independently. A document MUST NOT enlarge the receiver's policy.

### 6.2 Report fields

Echo `revision`, `id`, `route`, `from`, `to`, `scope`, `requested` and `recover`. Include `request`, the exact request commitment, and `input`, the actual complete input commitment when available. Require a match to every non-null request pin on success. For a committed byte operation the input commitment is mandatory. For a route with an in-memory value only, the binding MUST specify an evidence serialization before it can claim portable verification. Include these fields even when empty or null as specified.

| Field | Required value |
|---|---|
| `status` | `committed`, `refused`, `aborted` or `partial` under §5. |
| `achieved`, `recovery` | On commit, the exact requested comparison and actual authorized method. Otherwise both null. |
| `commitment` | Complete primary output commitment on commit, otherwise null. An inner record hash, root or schema pin is a different object. |
| `witnesses` | Ordered array of objects with `role` (`residual` or `archive`), `format` and `commitment`. Use the exact bytes of the extracted witness. Empty for intrinsic results and noncommits. |
| `losses`, `exclusions` | Arrays of objects with a nonempty `feature` string, `count` and `location`. The last two are decimal count and locator string respectively, or null where unknown. Use `step` additionally for an originating zero-based decimal step string in a composition. |
| `dependencies` | Distinct actually used external IDs, a subset of the request list. An empty list is explicit. |
| `types` | Ordered list of checks below. Use an empty array where none apply. |
| `check` | `inverse` after successful forward and return checks, `forward` for an explicitly irreversible commit, otherwise null. |
| `error` | Null exactly on commit. Otherwise an object with `code`, `record` and `offset` (§7). |

Report scope exclusions separately from actual loss. For an intrinsic, residual or archival single-step result no promised distinction is lost. Reversible spelling differences are covered by the inverse. For irreversible success require at least one actual authorized loss and explicit permission for that method. On refusal list the known prospective losses. Disclose unselected material by class and count where known. Use at least `empty-named-graph`, `named-graph`, `triple-term`, `direction`, `lexical-form`, `source-bytes`, `order`, `duplicate-key`, `overlay`, `asset`, `csv-syntax` and `native-state` where applicable. Do not echo sensitive values. In a composition retain historical losses in the referenced step reports and mark remaining losses in the outer list.

When an asset is lifted or extracted add `asset` with `key`, `profile` and `media` as strings, using the decimal profile code. For partial results add `verified`, an array of scope strings naming only completed checks. For input so malformed that the request fields cannot be identified, return an unbound diagnostic. It cannot serve as a committed report.

For each offered or required type binding include one `types` item in target key order with `asset` (decimal key), `mapping` (full IRI), `schemaHash`, `sourceHash`, `pin` (`external` or `embedded`), `check` (`validated`, `failed` or `pending`) and `coverage` (`instance` or `domain`). Use null for unavailable data on failure. Require validation for every binding on success. Report input bindings and any distinct output bindings. If both differ for one key, put input first and distinguish the two with `side` equal to `input` or `output`. A `domain` claim requires evidence for the entire admitted domain. Report a known failing `path` as an array of zero-based ordinal strings, using source order in sequences and declaration order in records and alternatives. Wrappers take no step. The root path is empty. Distinguish `declared-type`, `value`, `presence`, `precision` and `ordering`. A successful untyped extraction explicitly excludes the declaration.

### 6.3 Independent verification

The Verifier MUST check the request against the receiver's policy, bind the report to the exact request and input, match all parameters and commitments, locate and check each witness, resolve only authorized dependencies and reperform §§2–5. Verify the reported classification, feature accounting, bindings and pin origins against the actual artifacts. A claimed success with missing evidence fails `E_EVIDENCE`. A changed primary invalidates the pair even when it reparses to the same value. A genuine edit requires a new operation.

A receiver lacking the original MAY still validate a delivered artifact and, where the return is byte-exact, compare recovered bytes to an independently trusted original commitment. The receiver MUST distinguish those checks from independent verification of the entire conversion. A hash without a trusted association establishes neither authorship nor permission.

## 7. Diagnostics

Return the first established fatal condition. When several defects are independent there is no required search order. `record` and `offset` are zero-based decimal strings for the enclosing record and absolute input byte where known, otherwise null. Use the applicable profile's more specific error. Report an exhausted budget separately from invalid input. Fail closed on unknown required features.

| Code | Condition |
|---|---|
| `E_VERSION`, `E_ROUTE`, `E_SELECTION` | Unsupported revision, unavailable mapping, or missing, ambiguous or contradictory selection |
| `E_LOSS` | Required equality or permitted recovery cannot be met, or a loss lacks authority |
| `E_EVIDENCE`, `E_CHAIN` | Missing, inconsistent or altered evidence, or a broken composition boundary |
| `E_UTF8`, `E_TERM`, `E_PROFILE`, `E_TABLE` | Invalid UTF-8, RDF term, source grammar or interchange table |
| `E_OWNERSHIP`, `E_ANCHOR` | Conflicting generated graph or inadmissible comparison across revisions |
| `E_SCHEMA`, `E_BIND`, `E_TYPE` | Invalid declaration, missing or inconsistent binding or pin, or inadmissible value |
| `E_CONTEXT`, `E_PRIOR` | Invalid or unavailable required context or prior package |
| `E_LIMIT`, `E_CANCEL`, `E_IO`, `E_PARTIAL` | Limit, cancellation, I/O failure or selective inspection |

Binary §12 defines additional diagnostics including `E_LAYOUT`, `E_BEARER` and `E_PADDING`. Carrier-specific failures remain distinguishable. A failed result conveys no usable output authority.

## 8. Evidence for a claim

Publish the route declaration, implementation and build, test corpus revision, environment, limits and counts discovered, applicable, attempted, passed, refused as expected, refused under limits, failed and skipped. Separate successful exchanges from expected refusals. State overlapping counts. A claimed direction MUST include an independently produced input, a result reopened in the native target model, and a counterexample that distinguishes its comparison from a weaker one.

| Applicable claim | Required checks within scope |
|---|---|
| Converter | Each supported method, disallowed method, unauthorized loss, wrong direction, late violation, limit, cancellation and sink failure. Show the last externally visible event. |
| Verifier | Valid evidence, changed request and target, swapped or missing witness, wrong pin and incorrect method or comparison. |
| Composition | Accepted chain, substituted middle artifact, changed scope and at least one lost distinction that a later step cannot restore. |
| Profile U | Blank sharing across positions, nested triple terms, empty graphs, lexical distinctions, invalid roles, every asset grammar, generated graph mismatch and slot collision. |
| Profile U.6 | Every admitted constructor and boundary, exact and stale schema pins, instance versus domain, presence, rational reduction, scaled overflow and both directions when claimed. |
| Profile T | Empty unit, graph-only, empty declared graph, quoted term, asset, binding, duplicate and misordered rows, and malformed field and Base64 forms. |
| Profile N | Each chosen native grammar and its documented refusal boundaries. Test an edit to a recovered pair. |
| Binary roles | Apply Binary §13 to the claimed mode, layout or datagram scope. |

A fixture implementation MUST identify its subset. Implementations sharing a parser, decoder or generated logic MUST disclose that dependency when claiming independent evidence. Passing particular vectors cannot establish universal support.

## Profile U · Logical unit, source preservation and typed values

### U.1 Unit and views

One **unit** carries `V = (D,A)`. D is an explicit RDF dataset. A is an ordered sequence of zero or more assets. An asset contains a profile code, a media string and its exact source octets. Its key is its one-based list position. The empty unit has an empty default graph, no named graphs and no assets. Profile identity is `https://isotrip.dev/0.2/profile/` followed by `dec(p)`. The numeric limits on keys and byte lengths are the domain of U in §U.3. Preserve these identifiers across equivalent representations. Self-contained units MUST work without network resolution.

The **explicit** view is D. The **expanded** view is D plus the complete named graphs generated under §§U.4 and U.6. A writer lifting a supplied expansion MUST recompute the owned graphs from the assets, compare their names and contents, remove exactly those graphs and retain all remaining graphs and statements. Missing, changed or additional owned facts fail `E_OWNERSHIP`. Attaching a new source instead requires an explicit dataset without any conflicting owned graphs. Validate every source and binding even when producing no expansion.

Here `rdf:` denotes `http://www.w3.org/1999/02/22-rdf-syntax-ns#` and `xsd:` denotes `http://www.w3.org/2001/XMLSchema#`. No abbreviated spelling changes the full IRI.

### U.2 RDF value model

Use [RDF 1.2](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/), §§2–4, including full triple terms. Interpret a dataset as a default graph, a set of named graph names and the set of quads `(g,s,p,o)`. Every graph occurring in a quad exists. The default always exists. A named graph may exist without quads. There is no default union. Repeated declarations and quads are idempotent. Iteration order and duplicate counts carry no meaning.

| Position | Admitted terms |
|---|---|
| Graph name | Absolute RDF IRI or blank node. The default is a separate sentinel. |
| Subject, including inside a triple term | Absolute RDF IRI or blank node |
| Predicate, including inside a triple term | Absolute RDF IRI |
| Object, including inside a triple term | IRI, blank node, literal or finite triple term |

An IRI is a resolved [RFC 3987] IRI with a scheme as required by [RDF 1.2](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/). A fragment is permitted. The narrower RFC grammar production that omits fragments is not used. Resolve relative references in the source syntax with its effective base before encoding. Preserve the resulting scalar sequence. Never apply Unicode normalization, URL reserialization, percent decoding or case folding to RDF IRIs or literal lexical forms.

A literal retains its lexical form and datatype. A language tag MUST be well formed under BCP 47, including its well-formedness rules. Use ASCII lowercase in the interchange representation. A writer lowers ASCII tag letters only. A change of tag case is invisible to RDF 1.2 term equality. Base direction is absent, `ltr` or `rtl`. Use `rdf:langString` with a tag and absent direction, `rdf:dirLangString` with a tag and explicit direction. Other datatypes carry neither. Unknown datatypes, strings containing controls and ill-typed lexical forms remain representable. RDF validity does not require datatype value validation.

A triple term is structural. Quoting a triple does not assert it in any graph. Neither reification, assertion, annotation nor the existence of a reifier follows from dictionary inclusion. Each `rdf:reifies` assertion, including every reifier and graph of occurrence, is carried like any other quad. The same structure may be absent as an assertion, asserted in multiple graphs and referenced by multiple reifiers.

**Scope.** The blank-node key is `(unit instance, positive integer)`. Two occurrences of one integer denote the same node throughout that unit, including graph names and nested terms, regardless of dictionary resets. Different integers denote different nodes. Use a fresh scope for every imported unit, even for identical bytes. A combined dataset requires explicit scope management. Comparing datasets uses one consistent bijection across all positions.

A codec MUST NOT lean a graph, merge distinct blank nodes, replace a lexical form with a value-equivalent spelling, inject inferred facts or discard entailed assertions. Entailment equivalence does not satisfy dataset equality in §2. A store with ordering, events, reifier row types, suppression records or other non-RDF state MUST carry the extra state separately to claim its recovery.

### U.3 Shared byte functions for identifiers and evidence

Concatenation is written by adjacency or `||`. Numbers in fixed byte layouts and tag columns are hexadecimal. Ordinary counts, limits and arithmetic are decimal. Fields have no alignment, padding or terminators unless specified. Byte ranges are half open. An asterisk means zero or more and plus means one or more. Brackets in grammar denote an optional element. `X[n]` means exactly n instances. Every enclosing byte slice MUST be consumed exactly.

| Symbol | Definition |
|---|---|
| `octet` | One unsigned byte |
| `U` | Shortest unsigned little-endian base-128 integer, 0 through 2⁶⁴−1 |
| `L64(x)` | Exactly eight bytes, unsigned little-endian |
| `B` | `U(length)` followed by exactly length octets |
| `T` | A B containing strictly valid UTF-8 [RFC 3629]. Count bytes. No implicit BOM handling, replacement or normalization. |
| `hash(x)` | The 32 raw octets of SHA-256 [FIPS 180-4] over exactly x |
| `hex(x)` | Lowercase hexadecimal, two digits per octet in byte order |
| `dec(x)` | ASCII unsigned decimal without leading zeroes, with zero written `0` |

For U, each octet contributes its low seven bits at shift `7i` for zero-based i. Bit 7 indicates continuation. The final byte has bit 7 clear. A multibyte encoding MUST NOT end in `00`. A tenth octet, if present, MUST be `01`. Thus 0, 127, 128 and 300 are `00`, `7f`, `80 01` and `ac 02`. Arithmetic, including prefix sums, widths, byte counts and offset conversions, MUST be checked before allocating, indexing or truncating. Compute products with sufficient precision. Refuse a result beyond its field domain.

### U.4 Asset admission and generated graphs

For a transfer with an explicit file endpoint under a supplied unit
definition different from the installed one, a committed report MUST
include `unitDefinition`, the file commitment of the exact definition
bytes. Otherwise omit this field. Verification and recovery MUST check
the same selection even if both definitions admit the file.

[Binary §9.1](../protocol/isotrip-specification-0.3.md) fixes profile codes `00` through `04` and their meanings for revision `00 02`. A unit file definition MAY omit a profile, restrict the media types it admits or forbid an initial byte order mark in line assets. It MUST preserve the interpretation of every asset it admits. Binding a definition that adds a code or changes an interpretation fails `E_BIND`. A profile code or media type in the file that the selected definition does not admit fails `E_PROFILE`.

Source is the exact sequence of bytes, including any original terminator. Media MUST match the entire ASCII pattern `[a-z0-9][a-z0-9.+_-]*/[a-z0-9][a-z0-9.+_-]*` with no parameters. The media string alone selects no program. A unit reader MUST validate the chosen profile before full success. It MAY generate statements lazily if it enforces identical validation, ownership and work limits. Remote blob substitution is forbidden.

#### U.4.1 Common graph

Set `h = hex(hash(source))`. Let `a` be the IRI formed by concatenating `https://isotrip.dev/0.2/a/`, `dec(key)`, `/` and h. Let `G = a + "/view"`. The predicate namespace is `https://isotrip.dev/0.2/v#`. All generated statements for this asset belong to G. In this section identifiers formed by appending paths to a are IRIs. Indices use `dec` and are zero-based unless explicitly called a key. All predicate names are suffixed to the predicate namespace. Quoted or string-valued fields denote `xsd:string`, and integer fields use canonical `xsd:integer` lexical forms.

Every profile emits these four statements with subject a. The table defines the predicate and object.

| Predicate | Object |
|---|---|
| `profile` | Integer value of the profile octet |
| `media` | Media string |
| `sha256` | h as a string |
| `bytes` | Source length as an integer |

The following subsections exhaust the other generated statements. No types, list links or inference are implicit. An explicit named graph G, including an empty declaration, conflicts with its asset and MUST fail `E_OWNERSHIP`. Other graphs can use the asset, row, cell, line and value IRIs or quote generated triples. These statements form the **overlay**. They MUST NOT overwrite the generated graph. The protected names are the exact graph names computed for this unit, not an entire namespace.

The path commits to slot and bytes. The profile and media are part of the unit and its generated facts. Before merging views from separate units, implementations MUST compare profile, media and source at equal paths. If these differ, preserve the units separately or refuse with `E_OWNERSHIP`. Reordering or changing assets can invalidate existing references. Repacking MUST keep slots stable. A source edit produces a new value and MUST NOT silently move old claims to new offsets, rows or values. No general edit inverse is implied.

#### U.4.2 Profile 00 · Opaque

Admit any media satisfying §U.4 and any byte sequence, including empty. Emit only the common graph. Extraction returns the supplied bytes without evaluation. This profile is sufficient for file preservation. It carries no native structural-conversion claim.

#### U.4.3 Profile 01 · Ordered JSON

Require `application/json` and exactly one [RFC 8259] UTF-8 JSON value with permitted surrounding JSON whitespace, no initial BOM and only Unicode scalar strings after escape decoding. Reject unpaired surrogate escapes. Preserve every object-member occurrence in input order, including duplicate keys. Do not coerce any number through a host numeric type.

Number all **values** from 0 in depth-first preorder. Object keys are labels on member occurrences and do not receive their own numbers. Let `J(k) = a + "/j/" + dec(k)`. Emit `(a, root, J(0))`. For each J emit the following as applicable.

| Predicate | Object |
|---|---|
| `kind` | Exactly one of the strings `object`, `array`, `string`, `number`, `boolean`, `null` |
| `parent` | J of its containing value, on every non-root node |
| `index` | Integer ordinal within the containing array or object's member sequence, on every non-root node |
| `key` | Decoded key string exactly when the parent is an object |
| `value` | Decoded string for a string node, exact ASCII token as a string for number or boolean, absent otherwise |

For `{"x":1,"x":1.0}` there are three nodes. Both children have key `x`, indices 0 and 1 and different string values. Structural access does not preserve whitespace or escape choice by itself. Those distinctions remain in source.

#### U.4.4 Profile 02 · Rectangular CSV

Require `text/csv` and strict UTF-8 without an initial BOM. Every record is data. Do not infer a header, datatype, locale, missing-value convention or delimiter. Records have one or more fields separated by ASCII commas. A raw field is zero or more scalars excluding comma, double quote, CR and LF. A quoted field starts and ends with a double quote, admits CR, LF and comma, and represents an internal double quote only by two double quotes. No whitespace may intervene between the closing quote and the delimiter, record ending or end. Never trim.

Outside quotes, CRLF and LF end records and may be mixed. A bare CR there fails. A final ending terminates its record without starting a new one. Zero bytes mean zero rows and zero columns. An empty physical record means one empty field. A terminal comma introduces an empty final field. All records MUST have the same width. All decoded cells are strings, including empty strings.

Emit `rows` and `columns` on a with integer row count and width. For each row i set `r = a + "/r/" + dec(i)` and emit `(r, index, i)`. For each field j set `c = r + "/c/" + dec(j)` and emit `(c, parent, r)`, `(c, index, j)`, `(c, value, decodedField)`. This preserves cell identity even if two cells have identical values.

#### U.4.5 Profile 03 · UTF-8 lines

Require `text/plain` or `text/markdown`. Decode strict UTF-8, retaining an initial U+FEFF as content. Partition the bytes immediately after each LF, keeping LF and any preceding CR in the slice. Include the final nonempty tail. Zero bytes give zero lines. Offsets count source bytes.

Emit `(a, lines, lineCount)` with integer count. On `a + "/l/" + dec(i)` emit integer `index`, inclusive integer `start`, exclusive integer `end` and string `value` equal to the decoded full slice. This profile defines text locations only. A Markdown AST, vocabulary or PurRDF document profile requires a separately specified mapping.

#### U.4.6 Exact lifting and recovery

For profile p let `Fₚ(key, media, bytes)` be the complete graph defined by §§U.4.1–U.4.5 and §U.6 for that profile. The storage optimization replaces precisely this graph with its generating asset. A writer presented with graph plus witness MUST verify §U.1 before eliding any facts. A unit reader regenerates `Fₚ` and joins it to the overlay by exact RDF identifiers. If source is unavailable, a digest, rendered text or a similar graph cannot satisfy extraction. A matching source hash alone cannot validate a supplied graph. Generated assertions MUST be regenerated and checked when importing an asserted expansion.

The recovery law is `extract(lift(bytes, overlay), key) = bytes`, accompanied by equality of the explicit overlay and regenerated graph under the declared mapping. A stored original is an admissible recovery witness. The claim is about an unedited unit. It does not license reversing an arbitrary change to its view.

### U.5 Persistent anchors across revisions

The additional route `anchor-v1` produces an ordinary named RDF graph in D. It compares two complete, validated assets in distinct slots of one unit. The caller MUST authorize their order, common document IRI d, identical profile p, consistent field meanings including any §U.6 declarations and a policy ensuring that a record key K and generation J together never identify different entities within d. Reassigning K requires a fresh J. The graph alone cannot establish this promise. Absent authorization, inconsistent bindings, unsupported shapes or a graph inconsistent with recomputation fail the route with `E_ANCHOR`. Ordinary unit readers transport such graphs as explicit RDF without acting on them.

| Profile | Admitted structure and target | Equality witness |
|---|---|---|
| 02 | CSV with at least three fields per row. K, J and target are fields 0, 1 and 2. | Complete ordered sequence of decoded field strings |
| 01 | JSON array of flat objects, all member values scalar. K and J are `id` and `generation`. Target is the `value` member's value node. | Ordered sequence of decoded member names, kinds and §U.4.3 scalar values, with null distinct from any string |

K and J MUST be nonempty strings for an eligible row. Compare scalar sequences exactly. A duplicate JSON member name marks that row ambiguous. Missing or invalid identifiers or missing target mark it unresolved unless ambiguous. Index every nonempty string K in each row, including all duplicate `id` occurrences, counting a row once per K. A prior row with either defect or a nonunique K is ineligible. Report its ordinal and emit no anchor for it.

Use `base = https://isotrip.dev/0.2/`. Let a and c be the prior and next §U.4.1 asset IRIs. Use §U.3 length-prefixed strings and a single profile octet. Concatenation inside a digest joins bytes. Outside, it joins strings.

```text
A = base || "anchor/" || hex(hash(ASCII("ISOT-A1") || T(d) || p || T(K) || T(J)))
W = base || "comparison/" || hex(hash(ASCII("ISOT-C1") || T(d) || p || T(a) || T(c)))
```

In graph W assert `(W, document, d)`, `(W, priorAsset, a)` and `(W, nextAsset, c)` with IRI objects, using §U.4.1 predicates. For each eligible prior row assert `(A, priorOccurrence, oldTargetIRI)` and `(A, outcome, resultString)`. Use the first applicable outcome.

1. No next row with K gives `unresolved` if any next row lacks a usable key, otherwise `absent`.
2. Multiple next rows with K or an ambiguous candidate give `ambiguous`.
3. An unresolved candidate gives `unresolved`.
4. Different J gives `replaced`. Different witnesses with equal J give `changed`.
5. Otherwise use `unchanged` and add `(A, nextOccurrence, newTargetIRI)` only here.

Use the target IRIs from §§U.4.3–U.4.4 and string literals for outcomes. This exhausts W. On construction, require W to be unused or already exactly equal to the recomputed graph. Never merge unrelated content into it. Recompute the whole graph before using it. Retain existing assertions on their original occurrences. No outcome authorizes copying a review, equating RDF nodes or redirecting an existing claim. A is stable across record moves and value edits. W records evidence specific to this ordered pair of assets.

### U.6 Profile 04 · Strong General-Purpose Datatype binding

**Scope.** The mapping ID is `https://isotrip.dev/0.2/gpd-2007-v1`. Its token is `gpd-2007-v1`. Its reference is ISO/IEC 11404:2007, edition 2 [GPD]. It separates the value domain, the structure of a value and the carrier representation. The notation below belongs to isotrip. The target is an indirect mapping in the sense of §4.2 and clause 11 of [GPD]. Passing this profile alone establishes conformance only to this isotrip profile. No general GPD declaration parser, new ISO encoding, or support for any later edition is implied.

A unit reader MUST implement and validate every case below before committing any containing unit. Unit writers MUST support construction and validation of a binding for each admitted type. A processor claiming the complete typed route MUST provide both directions of `gpd-values` (§U.6.4). Plain JSON, CSV and RDF remain legal without such a declaration. A type-dependent request MUST specify a binding or supply schema text and source for constructing one. A missing, conflicting, stale or unsupported contract MUST fail. An application MUST NOT use packing tags, field names, the apparent spelling of a number or assertions in unrelated graphs as an implicit type authority.

#### U.6.1 Binding bytes, scope and authority

A binding is a separate asset at key b, profile `04`, media `application/json`. Its source is a UTF-8 JSON array of exactly six strings under §U.4.3 lexical rules. The fields in order are as follows.

| Index | Required value |
|---|---|
| 0 | Literal token `gpd-2007-v1` |
| 1 | `dec(k)` of one earlier asset, 1 ≤ k < b |
| 2 | `"1"` for profile 01 JSON or `"2"` for profile 02 CSV. Require the actual profile and media to match. |
| 3 | `hex(hash(source[k]))` on exact reconstructed source bytes |
| 4 | `hex(hash(UTF8(S)))` on the unescaped schema text S |
| 5 | S, one complete JSON type expression in the grammar below |

Require lowercase 64-digit hashes. S contains no leading BOM. Do not normalize, re-indent, sort or reserialize S when verifying its pin. Its exact UTF-8 bytes are the schema artifact. A different wrapping escape of the same S preserves its pin but can change the binding asset's own bytes. At most one binding per k is permitted. Validate all bindings even if the requested view would omit their values. No forward, recursive, external or executable schema reference is defined.

A request MAY supply a nonempty set of expected `(k, schemaHash)` pairs, with distinct k. A typed request relying on an externally negotiated schema MUST supply its pin. Require every expected pair to be present and equal before use. Rewriting both an input and its self-description cannot establish an independently promised type. Recheck a binding after any edit. The expected pin and a trusted commitment to the source have distinct purposes.

In addition to §U.4.1, emit exactly five statements on the binding asset IRI in its own view. Predicate `binds` points to the IRI of asset k, `mapping` to the mapping IRI above, `sourceProfile` to the numeric profile as an integer, `schemaHash` to field 4 as a string and `schema` to S as a string. Do not change the target's generated facts. Field ordinals and JSON value locations still refer to §§U.4.3–U.4.4. A T5 representation carries both complete A rows. An unadorned source extraction recovers neither the binding nor its authority.

#### U.6.2 Type expressions and atoms

Use nonempty JSON arrays of the exact shapes shown. Words in quotes are fixed strings. Other names denote arguments. No other items, maps, bare numbers or nulls occur in the schema. Parameters L and H are canonical decimal integer **strings** matching `(?:0|-?[1-9][0-9]*)`, L ≤ H. f is a `dec` string in 0 through 38. Names and labels are nonempty Unicode scalar strings, pairwise distinct within each list by scalar equality. Comparisons and regular expressions below consume whole fields. No trimming, normalization, locale, best-fit conversion, overflow, wrap, clamping or rounding is permitted.

An input value is a native JSON node or a decoded CSV field. A JSON number is tested on its exact token. JSON inputs for `integer`, `range` and `scaled` MUST be numbers. A Boolean MUST be a JSON Boolean. All other atoms MUST be JSON strings. CSV uses the indicated lexical forms as strings. Tree refers to the typed result in §U.6.4. “Decimal integer” in a tree means a canonical string as for L and H. Tree strings are decoded JSON strings, never JSON binary floating-point numbers.

| Expression | GPD correspondence and admitted input | Tree value |
|---|---|---|
| `["boolean"]` | Boolean. CSV permits only `true` and `false` | JSON Boolean |
| `["integer"]` | Integer, mathematically unbounded. `[+-]?[0-9]+` | Decimal integer |
| `["range",L,H]` | Inclusive Integer range. Same grammar, L ≤ value ≤ H | Decimal integer |
| `["scaled",f,L,H]` | Scaled with radix 10, factor f and range restricted by coefficient. `[+-]?[0-9]+(?:\.[0-9]+)?` and c = input × 10^f an integer in [L,H] | Decimal integer c |
| `["rational"]` | Rational. `[+-]?[0-9]+/[0-9]+` with positive denominator | Reduced numerator, slash, positive denominator, both canonical. Zero is `0/1` |
| `["text"]` | CharacterString over Unicode scalar values. No collation applied. Empty allowed | Identical scalar sequence |
| `["enum",label,…]` | One or more unordered state labels. Exact membership | Matching label |
| `["octets"]` | OctetString. Canonical padded Base64 including zero pad bits as in §T.2 | Same Base64. Equality is octet equality |
| `["utc"]` | Restricted Date-and-Time. Proleptic Gregorian, years 0001–9999, UTC, second precision | Identical valid string `YYYY-MM-DDThh:mm:ssZ` |

For `utc` require zero-padded ASCII fields, valid day of month including the Gregorian leap-year rule, hours 00–23, minutes and seconds 00–59. Reject offsets, leap seconds, abbreviated dates and fractions. For scaled values multiply exactly in base ten. Surplus zeroes after the declared scale are harmless. Nonzero surplus digits fail. An exponent token fails even when mathematically integral. The JSON grammar rules out a leading plus and redundant integral zeroes in numeric tokens. Negative zero has one mathematical zero value here. Preserve a negative zero spelling through source recovery.

#### U.6.3 Constructors and native bindings

| Expression | JSON domain | Tree representation |
|---|---|---|
| `["sequence",T]` | Array of zero or more T in order, repetitions retained | Array of corresponding trees in order |
| `["record",[name,mode,T],…]` | Object with only declared members. At least one declaration. Mode `"!"` requires one occurrence, `"?"` permits zero or one | Array in schema order. Each slot is `[]` if absent or `[tree]` if present |
| `["choice",[label,T],…]` | At least one declaration. A two-element array containing a declared label string and a value of that alternative | Two-element array of label and corresponding tree |
| `["nullable",T]` | Null or T. T MUST NOT itself be nullable | Null or the T tree |

Reject any duplicate decoded JSON member name under this mapping, including aliases via escapes. Record order in the source is a property of the original JSON. The tree orders by declaration. `[]`, `[null]` and `[""]` as record slots denote absence, present null and present empty text respectively. Missing and null each have their own discriminant. Constructors are finite, acyclic and fully expanded. A required component may itself carry a nullable type. No default field values exist.

A CSV schema MUST be a sequence of records, all fields required and atomic. Map column j to declaration j. Every row MUST have exactly the declared width. A zero-byte file produces an empty sequence. No row is skipped. The schema supplies the types of columns even for an empty sequence. An empty field has no special null meaning. A quoted numeric field undergoes the same lexical check as an unquoted field. A CSV header with nonnumeric labels prevents a numeric schema covering those fields even if its physical encoding uses a separate header part. Selecting a derived headerless table requires an explicit new source and mapping.

#### U.6.4 Bidirectional typed view

Use route `gpd-values`, scope `asset/k` with its binding, equality `typed`. Output one UTF-8 JSON array `["gpd-2007-v1",schemaHash,S,tree]` without a BOM. Writers avoid insignificant outer whitespace. Readers accept JSON whitespace. Check the exact pin and recursively validate all fields including canonical tree spellings. Compare the mapping token, exact S and typed tree. Verify the pin even when S is already known. Two equal values under different declarations do not satisfy `typed`. A matching pin alone does not establish tree equality. Apply a numeric digit limit separately to each schema bound, input number, scaled coefficient, rational numerator and rational denominator before reduction. Count all digits including leading and trailing zeroes, excluding signs and punctuation. Apply it again to a rendered representative before committing an inverse.

On inverse, produce a new profile 01 JSON asset at key 1 and its profile 04 binding at key 2. Emit object members in declaration order, omit absent fields, remove record slot wrappers and reconstruct arrays and choices recursively. Emit integer and range strings as their number tokens. Render a scaled coefficient with exactly f fractional digits, padding a leading integral zero as needed. Render zero with no sign. Emit Boolean and null directly and all other atoms as strings. Use UTF-8 without BOM. Preserve S exactly in the new binding. Check that reapplication yields the original typed view. When given a CSV-origin tree, this inverse still produces a JSON representative. A request for original syntax, order, source medium, overlay, certification evidence or exact bytes requires the original unit or an independently verified complement.

For example, with `["scaled","2","-999999","999999"]` the CSV spellings `+01.2` and `1.20` map to `"120"` and re-emit as JSON `1.20`. With `["text"]` the strings `0011` and `11` remain distinct. A binding for station data can use the following S.

```json
["sequence",["record",["station","!",["text"]],["utc","!",["utc"]],["temperature_c","!",["scaled","2","-999999","999999"]],["humidity_pct","!",["range","0","100"]],["site","!",["enum","north, exposed","south, sheltered"]]]]
```

For the single line above, excluding the final newline, the schema hash is `464a622af2d176fecb18a1a93161f850b21d8a2b7e6b3c8b6f81a4b6119bef67`.

#### U.6.5 Mapping statement and limits

For [GPD] clause 11, **outward** maps an isotrip typed value to its indicated GPD domain. **Inward** maps a member of that domain to the typed value for a supplied declaration. Both directions are required for every instance above within declared resource limits. The internal datatype includes S and its path in S. Fix these before mapping. The outward function interprets the tree by the tables. Inward uses the unique reduced, canonical or structural tree shown there. Reverse-inward is defined on that image only. Distinct declarations can project to the same mathematical value. Retaining the declaration is required for reverse type identity. The source-to-tree projection is generally many-to-one.

- For Integer, ranges, Scaled and Rational, use exact mathematical equality and numerical order. Characterizing comparisons and arithmetic are interpreted in the corresponding mathematical domain. Respect range, scale and partiality of operations. No implicit rounding operation is authorized at this boundary. Unbounded integer and rational domains are countably infinite. The two bounded coefficient domains contain H − L + 1 members.
- Boolean has two values. State cardinality is the number of labels. Text and octets are finite sequences with equality and indexing by their respective components. Both sequence spaces are countably infinite. UTC values have chronological order and finite cardinality given by valid days times 86,400. This binding introduces no host-specific ordering on labels, strings or composite values.
- Use Record for named fields, Sequence for ordered collections and discriminated Choice for alternatives. Model optional membership by a two-alternative choice of absent or payload, and nullability by a separate choice of null or payload. Each empty alternative has one value. Preserve construction, discrimination, selection, membership, length and indexed access as applicable. Record cardinality is the product of field cardinalities including the absent cases. Choice cardinality is the sum of alternatives. Equality is componentwise including discriminants and multiplicity. Composite values are exact and nonnumeric.
- Apply no other inward or outward mapping for any clause 8 or 10 type, generator, parameter range or extension outside these correspondences. In particular, approximate Real, Complex, object references, general temporal precision, sets, bags and multidimensional arrays have no automatic mapping. A `binary64` bit pattern can be preserved as octets only under an explicit bytes contract. It acquires no Real semantics by that operation. Language tags, directions and unknown RDF datatype IRIs remain under §U.2. A JSON number is never by itself evidence for a GPD Real declaration.

A further typed bridge MUST publish its edition, type identity and parameters, direction, operations, representable domain, preserved equality and order, bounds, cardinality, exactness, numeric character, mandatory components, exceptions and recovery witnesses. Distinguish total support for a type from successful checking of one instance. A bare `int64` field cannot carry the full unsigned 64-bit domain. A bare `binary64` number cannot carry arbitrary integer distinctions. Check actual representability and require an inverse preserving the declaration for `typed`. An explicitly authorized weaker result is a separate `view`. It MUST list changed types, values and lexical evidence individually. The profile contains no unit-of-measure conversion or assumption about business semantics.

Use `E_SCHEMA` for invalid contract structure, unknown editions or invalid type expressions, `E_BIND` for missing or conflicting associations, wrong pins or source mismatches and `E_TYPE` for domain, lexical or tree violations. Preserve underlying profile syntax failures and `E_LIMIT`. Do not downgrade an invalid contract to an opaque asset. A typed partial selection cannot imply whole-binding validation until the full binding and source have been validated for that exact commitment.

## Profile T · T5 five-field interchange table

The route `t5-1` binds any advertised ordered pair of Profile T formats or a Profile U serialization and one Profile T format. Select `unit` scope and both comparisons `unit`, method `intrinsic`. Validate the entire source and reopen the emitted representation. Reconstruct the unit. Test §2, including the empty graph set, blank scopes and complete ordered asset bytes.

T5 is a **unit** mapping. It exposes graph membership and term structure and preserves assets. It provides a path through formats that lack named graphs or triple terms. A T5 CSV is a transport table. A native CSV asset is the user's table. A Converter MUST require an explicit route identifier and MUST NOT infer one from the contents of the first row.

### T.1 Terms

A term field is one complete UTF-8 JSON text representing one of the following arrays. The following examples show each allowed shape. Quoted tag letters are literal discriminators, and nested terms are actual nested arrays. No object, extra element, unpaired surrogate or alternate tag is permitted. All fields are JSON strings except the direction code and nested arrays.

```text
["I","urn:s"]
["B","7"]
["L","01","http://www.w3.org/2001/XMLSchema#integer"]
["D","قطة","ar",2]
["T",["B","7"],["I","urn:p"],["D","قطة","ar",2]]
```

| Tag | Remaining elements |
|---|---|
| `I` | Absolute IRI |
| `B` | `dec(number)`, positive and in U, with §U.2 scope |
| `L` | Lexical form, datatype IRI, excluding `rdf:langString` and `rdf:dirLangString` |
| `D` | Lexical form, lowercase tag, direction as exactly one numeric token `0`, `1` or `2` for absent, `ltr` or `rtl` respectively |
| `T` | Subject, predicate, object as term arrays obeying §U.2 |

Writers MUST use compact arrays without insignificant whitespace. Readers MAY accept JSON whitespace. Escaped and unescaped spellings of the same string compare by scalar sequence after unescaping. Compare decoded terms, never JSON spelling. Ordinary strings have the explicit `xsd:string` datatype IRI.

### T.2 Row language

A table is an ordered sequence `G* Q* A*` of rows of exactly five non-null strings in the field order `op,g,s,p,o`. The operation is the literal uppercase letter. In the table below an empty field means a string of length zero.

| op | g | s | p | o |
|---|---|---|---|---|
| `G` | Named graph term | Empty | Empty | Empty |
| `Q` | Graph term, or empty for default | Subject term | Predicate term | Object term |
| `A` | `dec(key)` | `dec(profile)` | Media | Standard padded Base64 of exact source |

Declare **every** named graph in D exactly once, including graphs with quads. Default has no G row. Each nonempty Q graph MUST be declared. Emit each explicit quad once. Reject duplicate G or Q rows under decoded RDF equality. Ordering within G and within Q has no semantic effect. Asset rows MUST be in consecutive key order starting at 1. Use [RFC 4648] §4 with zero pad bits and no whitespace. The empty source has empty Base64. Enforce §U.4 on decode, including all pin and value checks after reconstructing the asset list. Do not emit generated view graphs as G or Q rows. An empty table denotes the empty unit. Failure of this mapping is `E_TABLE` or the more specific applicable error.

### T.3 Transport bindings

Each binding preserves row order, field order and string contents. The format ID includes the T5 qualifier. A consumer MUST reject native inputs that violate the selected T5 schema. External libraries may split files or batches only if logical sequence and field values survive. Unless specifically permitted, no header, comments, extra metadata rows or null substitutions are allowed.

| Format ID | Binding |
|---|---|
| `t5-json` | UTF-8 [RFC 8259] array of five-string arrays. No BOM. A term field is itself a string containing the term JSON. |
| `t5-csv` | UTF-8 without BOM, comma-separated, every field quoted with internal quotes doubled. CRLF after each row including the last. No header. Empty table is zero bytes. |
| `t5-jsonl` | Each row as one compact five-string UTF-8 JSON array followed by LF. No BOM or blank line. Empty table is zero bytes. |
| `t5-cbor` | One definite-length CBOR array of definite-length arrays of five definite text strings. Use shortest argument lengths under [RFC 8949], with no tags or trailing data. |
| `t5-arrow` | One Arrow IPC stream, one schema, five non-nullable `Utf8` fields named exactly `op,g,s,p,o` in order. No dictionaries, extensions or compression. Zero or more RecordBatches and the IPC end marker. |
| `t5-parquet` | One Parquet file with five flat REQUIRED BYTE_ARRAY fields annotated STRING in the same order and names. Read in physical row-group and row order. Reject nested, null or reordered schema. |
| `t5-xml` | UTF-8 XML 1.0. Root `table`, children `row`, each with five `field` children in order, all in `https://isotrip.dev/0.2/t5`. Each field contains canonical standard padded Base64 of its UTF-8 string bytes, empty for empty. Ignore element-only XML whitespace between child elements. No DTD, processing instructions, extra attributes except namespace declarations, comments, nested field markup or external resources. |

An unqualified T5 claim requires both T5 JSON and T5 CSV in both directions. A binding-specific claim names its exact format and direction. Additional binding claims are bidirectional unless explicitly designated read-only or write-only. XML encodes each field separately so that XML scalar restrictions and line-ending processing do not alter strings. For tabular stores without a stable row order, preserve an external ordinal and restore order before exporting a T5 table. No sixth field is part of T5.

## Profile N · Native mappings

### N.1 CSV to JSON with an exact optional return

The [installed matrix definition](../../crates/isotrip-format/examples/distribute.rs) names the operations and return methods in this section. A supplied definition can select different control bytes, output quoting and endings, feature names, witness name and method order. It does not change the grammar of an existing Profile 02 asset. Discover the available directions under the selected definition.

For either direction between text and sequences, a committed report under a different matrix definition MUST include `matrixDefinition`, the file commitment of the exact definition bytes. The installed definition omits this field. Before interpreting a primary, recovery MUST check both the presence and the value against the selected definition. Two definitions with identical endpoint and route names can divide the same text into different cells.

The installed projection `csv-matrix-1` reads `csv-rect` (the source grammar of §U.4.4) and writes `json-matrix` (one §U.4.3 JSON array of equal-width arrays of strings). Select `document`, `requested=view` and `recover=source`. The forward test is equal row and column counts and identical Unicode scalar sequences at every coordinate. For zero rows use zero columns and `[]`. Reject nonempty zero-width matrices, ragged rows, nulls and non-strings. No header, whitespace trimming, nulls, numerical interpretation or locale is inferred. Preserve the complete sequence. The JSON primary MUST have exactly that shape.

Define the following return algorithms. Check dimensions, the actual CSV grammar and the result of reparsing every reconstructed document. Require source equality for all three reversible methods. Treat the original CSV spelling as a single feature `csv-syntax` for this route.

- **Intrinsic.** Quote every field, doubling each internal double quote. Separate fields with a comma. Terminate every record including the last with CRLF. Zero records yield zero bytes. Accept this method only when the reconstructed bytes equal the input.
- **Residual.** Emit one witness of role `residual` and format `csv-shape-1`. The UTF-8 JSON value is `["csv-shape-1",rows]` under §U.4.3. For each row in order include exactly `[flags,ending]`. The first string contains one ASCII digit per cell. Digit `1` quotes as above. Digit `0` emits the cell unquoted and is forbidden when it contains comma, quote, CR or LF. Join with commas. The second string is `crlf`, `lf` or `none` for the exact ending. Only the last row may use `none`. Match every row and column, reject other digits and endings, and consume all rows. A single empty unquoted cell with no ending cannot encode a one-row document. Require the reconstructed bytes to match the committed source. The flags and endings MUST describe the actual input.
- **Archival.** Emit the exact input file as one `archive` witness of format `csv-rect`. Require its matrix to equal the primary and its bytes to equal the source.
- **Irreversible.** Permit omission of spelling evidence only with the required authorization for `csv-syntax` and this method. Report the loss. When the canonical algorithm already returns the exact source, including the zero-byte case, this method is infeasible. An irreversible-only request then fails `E_LOSS`. A requested exact source as the forward comparison is outside this mapping.

A receiver given a matrix can always construct a **new** CSV using the intrinsic algorithm. The installed reverse mapping is `matrix-csv-1`, `json-matrix` to `csv-rect`, scope `document` with both comparisons `view` and intrinsic return. Reparse and compare the ordered matrix. It supplies no guarantee of the original JSON formatting or the syntax of an earlier CSV. A change to a primary or companion breaks the original evidence pair.

**Worked example · Informative.** The input, shown as an escaped string, is `"\"0011\",+01.2\r\n7,\"a,b\"\n"`. The primary is `[["0011","+01.2"],["7","a,b"]]`. The shape is `["csv-shape-1",[["10","crlf"],["01","lf"]]]`. For the request and report below, use the exact kit files, including indentation and the final LF of the control documents and shape. The matrix has no trailing LF. Selecting only `intrinsic` for this input yields the refusal below. Quoting everything would change the source.

**residual.request.json**

```json
{
  "revision": "0.3",
  "id": "residual",
  "route": "csv-matrix-1",
  "from": "csv-rect",
  "to": "json-matrix",
  "scope": "document",
  "requested": "view",
  "recover": "source",
  "methods": [
    "residual"
  ],
  "allowLoss": [],
  "input": "file-sha256:b51cf2740016e3c6a11c6bc1e72f2807c9a5c2df4c864bab5a43c92cc1c507ea",
  "dependencies": [],
  "pins": {}
}
```

**residual.report.json**

```json
{
  "revision": "0.3",
  "id": "residual",
  "route": "csv-matrix-1",
  "from": "csv-rect",
  "to": "json-matrix",
  "scope": "document",
  "requested": "view",
  "recover": "source",
  "input": "file-sha256:b51cf2740016e3c6a11c6bc1e72f2807c9a5c2df4c864bab5a43c92cc1c507ea",
  "request": "file-sha256:6b4e737ef45523c567ff0cfa2f80e355b2b4d7167291b097c71f31046f3c5454",
  "status": "committed",
  "achieved": "view",
  "recovery": "residual",
  "commitment": "file-sha256:067237269993c9e6e66f617509243b069f41d5cd1f0b6ca14235d109f1cb868c",
  "witnesses": [
    {
      "role": "residual",
      "format": "csv-shape-1",
      "commitment": "file-sha256:2cdf812dd9fc447252b9991a18f8a455f13580f2a78342a867a9f2f73f36bae2"
    }
  ],
  "losses": [],
  "exclusions": [],
  "dependencies": [],
  "types": [],
  "check": "inverse",
  "error": null
}
```

**refuse.report.json**

```json
{
  "revision": "0.3",
  "id": "refuse",
  "route": "csv-matrix-1",
  "from": "csv-rect",
  "to": "json-matrix",
  "scope": "document",
  "requested": "view",
  "recover": "source",
  "input": "file-sha256:b51cf2740016e3c6a11c6bc1e72f2807c9a5c2df4c864bab5a43c92cc1c507ea",
  "request": "file-sha256:71ccc895ebec24f6b77d5a47f531f45be2237d829224583c8e349fd2d6e88609",
  "status": "refused",
  "achieved": null,
  "recovery": null,
  "commitment": null,
  "witnesses": [],
  "losses": [
    {
      "feature": "csv-syntax",
      "count": null,
      "location": null
    }
  ],
  "exclusions": [],
  "dependencies": [],
  "types": [],
  "check": null,
  "error": {
    "code": "E_LOSS",
    "record": null,
    "offset": null
  }
}
```

### N.2 Other matrix and typed operations

For a selected Profile 02 asset, extract `asset/k` under the source comparison. Apply the document projection of §N.1 to the extracted bytes. The projection covers only that source. It makes no claim about other assets, bindings or explicit RDF.

The installed batch mapping `matrix-arrow` carries `json-matrix` to and from an Arrow IPC stream named `arrow-matrix-1`, scope `document`, both comparisons `view`. Use non-nullable Utf8 fields named `c0`, `c1`, … in order, a single schema, no extension or dictionary, and no missing cells. RecordBatch boundaries carry no meaning. For empty input use an empty schema and no batches. Refuse overlength cells or unsupported empty schemas. Both batch directions use intrinsic matrix return. Name each offered direction separately.

For `gpd-values` the typed JSON format token is `gpd-values`. Use §U.6.4 in either specified direction, both comparisons `typed`, intrinsic under the declaration. On import into a new unit, identify `asset/1` as the target. On export name the actual bound key. Disclose excluded spelling, explicit RDF and unrelated assets. A conversion requiring the original bytes must retain them by a separately chosen route.

### N.3 Native RDF bindings

Use the route of the selected [dataset definitions](../formats/README.md#dataset-documents) between two advertised endpoints or between one endpoint and a Profile U representation. Pin the grammar and edition of each endpoint. Require `dataset` for both comparisons, intrinsic for the selected view. Use `explicit` on import and native-to-native conversion. For export select `explicit` or `expanded`. On return compare the reimported native dataset directly with the selected dataset. Report exclusions of assets and unselected views. A required base MUST be supplied as `parameters.base`, an absolute IRI. Pin any loader settings and context inputs under the route before use.

When either native endpoint uses a definition outside its installed registration, the committed report includes `datasetDefinitions`. List the identifier, revision and hexadecimal digest of each native endpoint as a pin triple, in source then target order. Skip file endpoints. Otherwise omit the field. Check the same selection before recovery, even when both definitions admit the same data.

RDF import creates D and no assets unless capture of source bytes is separately requested using `parameters.capture=true` and the exact media in `parameters.media` on import to a unit. Capture records the input as an opaque asset in addition to the parsed dataset. A graph-only input goes in the default graph. A dataset import retains named graphs across blocks and handles blank nodes with syntax-defined document scope. Source prefixes, comments, whitespace, internal graph order, relative spelling and duplicate occurrence counts require source capture for byte recovery.

Apply the declared graph inventory and feature exclusions to the complete dataset, including graphs without statements and terms inside triple terms. Retain one blank node scope across graphs. Refuse any inventory that the writer cannot express, even if the statement stream alone would round trip.

Additional grammars must qualify the actual reader and writer for every admitted feature. For XML check reserved names, legal characters and the split of each predicate into a namespace and a valid local name. For a context processor pin the algorithms, loader and base, disable generalized RDF and native numeric coercion on output, and check language direction and triple terms. A stream declaration must preserve message scopes and account for empty graphs. A 1.1 declaration excludes triple terms and directional literals and discloses the tag case policy. Capture the source to recover spelling.

A directed literal encoded by a different RDF datatype, a fresh reification node or a flattening of named graphs is a **different mapping**. Such workarounds require an identified profile and inverse before being called reversible. No inference rule may be substituted for a missing carrier. A native graph export of one selected graph is a projection of a larger dataset. Report every excluded graph, including the default where applicable.

### N.4 GMEOW-GTS v2

These additional mappings use the pinned GTS draft in the references. For `gts-blob` use `file` and both comparisons `wire` over the selected inner bytes with the qualified P4 name in `parameters.name`. For `gts-rdf` use `explicit` and both comparisons `dataset` over the selected projection with `parameters.visibility`. In either case use intrinsic return for the selected object only. A claim specifies direction and the other representation.

- **`gts-blob`** stores the entire standalone unit as a GTS P4 blob, or reconstructs the same octet string by its P4 chunk and recipe rules. Select the qualified name explicitly. Verify GTS reconstruction, then validate the extracted unit independently. A reference-dependent unit needs the same external prior store. This route may claim `wire` equality for those extracted bytes. Do not infer a new GTS kind, registry number, execution grant or implicit decoder from media.
- **`gts-rdf`** takes an explicit `visible` or `whole` selection and the P3 §10a projection `rdf(F,v) = (Q,G0)`. Validate projected text and terms for §U.2. Transfer the quads with graph position reordered as required and declare every graph in G0. Map blank identity consistently. Compare tags under RDF 1.2 and report any collapsed distinctions relative to the fold. On the reverse route use GTS RDF import as ordinary quad and empty-graph lines. The achievable equality is the selected RDF dataset. Native line kinds, multiplicity, bindings, VALUES, hidden-state distinctions, suppression and blobs need separately retained evidence to claim recovery.

No isotrip operation reinterprets a GTS content digest as an isotrip root. Conversely, storing a GTS file under profile 00 simply preserves that file. A gateway using a GTS P4 name for schema distribution MUST verify reconstruction under GTS and separately verify the §U.6 schema pin over the exact bytes. A physical layout agreement for a state frame does not supply a datatype declaration. No operation or mutable state update is implied.

## References

The dated editions below fix this draft's interpretation. For continuously maintained references use the named format version or the documented subset as of 22 December 2026. The RDF 1.2 publications have differing standards status. Newer publications do not change this edition automatically.

- [GPD · ISO/IEC 11404:2007, Information technology — General-Purpose Datatypes, second edition](https://www.iso.org/standard/39479.html), especially clauses 4, 6, 8, 10 and 11. [N506, 2007 project editor’s draft](https://www.open-std.org/jtc1/sc22/wg11/docs/n506.pdf) is an informative aid. The [third-edition project](https://www.iso.org/standard/85324.html) is outside this mapping.
- [RDF 1.2 Concepts and Abstract Data Model, 16 November 2026](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/), especially §§2–4.
- [TriG 1.2, 26 November 2026](https://www.w3.org/TR/2026/WD-rdf12-trig-20261126/), [Turtle 1.2, 18 December 2026](https://www.w3.org/TR/2026/WD-rdf12-turtle-20261218/), [N-Triples 1.2, 22 December 2026](https://www.w3.org/TR/2026/CR-rdf12-n-triples-20261222/), [N-Quads 1.2, 18 December 2026](https://www.w3.org/TR/2026/WD-rdf12-n-quads-20261218/).
- [RDF/XML 1.2, 10 December 2026](https://www.w3.org/TR/2026/WD-rdf12-xml-20261210/), [RDF 1.1 Concepts](https://www.w3.org/TR/rdf11-concepts/), [JSON-LD 1.1 Processing Algorithms, 16 July 2020](https://www.w3.org/TR/2020/REC-json-ld11-api-20200716/), [Jelly-RDF 1.2, wire version 3](https://jelly-rdf.github.io/dev/specification/serialization/).
- [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119), [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174), [UTF-8](https://www.rfc-editor.org/rfc/rfc3629), [IRIs](https://www.rfc-editor.org/rfc/rfc3987), [BCP 47 language tags](https://www.rfc-editor.org/rfc/rfc5646).
- [FIPS 180-4](https://csrc.nist.gov/pubs/fips/180-4/upd1/final), [Zstandard](https://www.rfc-editor.org/rfc/rfc8878), [window sizing update](https://www.rfc-editor.org/rfc/rfc9659), [Base64](https://www.rfc-editor.org/rfc/rfc4648), [JSON](https://www.rfc-editor.org/rfc/rfc8259), [CBOR](https://www.rfc-editor.org/rfc/rfc8949), [HTTP Semantics](https://www.rfc-editor.org/rfc/rfc9110).
- [XML 1.0 fifth edition](https://www.w3.org/TR/2008/REC-xml-20081126/), [Arrow Columnar Format 1.5 and IPC](https://arrow.apache.org/docs/format/Columnar.html), [Parquet logical types](https://parquet.apache.org/docs/file-format/types/logicaltypes/). These additional routes use only the subsets specified here.
- [GMEOW-GTS v2 P3 §10a](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P3.md#L1887-L2018) and [P4](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P4.md#L62-L85), revision `d07e378c`.

*End of the 0.3 interchange and fidelity contract.*
