# isotrip 0.1 · Interchange protocol

**Working draft · 22 December 2026**  
Proposed identifier [https://isotrip.dev/spec/0.1/](https://isotrip.dev/spec/0.1/) · Wire revision `00 01` · Suggested extension `.itp`

**Status.** This is an implementable experiment. The identifiers are proposals under the project domain. Neither publication there nor media type registration is implied. Conformance is to this dated revision only. A change to what any byte means, what must be accepted, or which RDF statements a profile generates requires a new wire revision and distinct profile identifiers. There is no stability promise before 1.0.

**Purpose.** Two implementations can exchange a complete RDF 1.2 dataset, original files with reversible projections, or both. One representation favours selective reads and whole-dataset compression. The other favours incremental delivery. Conversion can proceed entirely within a browser.

**Guide.** §§1–3 define meaning and primitive encodings. §§4–8 define the wire. §§9–11 define source recovery and format conversion. §§12–14 cover the browser, transport, errors and conformance. §15 gives examples. §16 identifies references. Examples, rationales, implementation hints and the companion design paper are informative. Other provisions are normative.

## 1. Contract and roles

The key words MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT, RECOMMENDED, NOT RECOMMENDED, MAY and OPTIONAL have the meanings in BCP 14 [RFC 2119, RFC 8174] only in uppercase.

One **unit** carries one value `V = (D, A)`. `D` is an explicit RDF dataset. `A` is an ordered list of zero or more assets. An asset contains a profile code, a media type and its exact source octets. Its key is its one-based list position. The empty value has an empty default graph, no named graphs and no assets. A unit has an independently selected **mode**, Archive (A) or Stream (S). Hereafter the word “assets” disambiguates the list from the mode.

| Claim | Required behaviour |
|---|---|
| Reader | Accept both modes and every defined kind, term, vector, compression method and asset profile within its declared limits. Validate before success. Support a caller-supplied prior store, which can be empty. |
| Writer | Emit both modes for any admitted value. Provide self-contained output with no external dependencies on request and by default. A writer need not exercise every encoding optimization. |
| Converter | Reader and Writer plus both directions of TriG 1.2, Turtle 1.2, N-Triples 1.2, N-Quads 1.2, native assets §9 and T5 JSON and CSV §10 on their stated domains. Enforce §11. |
| Web | Converter running the unit codec in WebAssembly under §12. Expose a machine-readable account of its actual limits and routes. |
| Additional route | State source and target format, edition, profile, direction, admitted domain, fidelity and test evidence. Implement the applicable binding in §§10–13. |

A partial implementation MUST identify its subset. A fixture reader, a single-mode writer and a syntax recognizer do not qualify for these roles. All conformance claims are relative to published resource ceilings. Exhausting a ceiling MUST produce a limit refusal distinct from malformed data.

### 1.1 What “lossless” means

An API MUST name its requested equality and the object being compared. It MUST NOT silently weaken the equality, change the object or discard an asset to complete a conversion.

| Name | Equality test |
|---|---|
| `unit` | Same explicit dataset up to dataset isomorphism and same length, order, codes, media strings and octets for every asset. |
| `dataset` | Dataset isomorphism of the selected `explicit` or `expanded` view, including empty named graphs. |
| `source` | Exact octet equality for the selected asset key, with its media and profile reported. |
| `view` | Equality under a specific named projection and comparison rule, with any excluded dimensions declared. |
| `wire` | Identical complete encoded bytes. Requires retaining or copying those bytes. |

A unit round trip is the default for repacking and for structured interchange (§10). A native RDF export requests `dataset`, and a file extraction requests `source`. If no selection is supplied where one is needed, return `E_SELECTION`. A caller MAY explicitly authorize a specified projection with losses (§11). “Lossless” without a domain is not a conformance claim.

Let `expand(Ai)` be §9's deterministically generated named graph. The **expanded** view is the union of `D` and all such graphs under their names. The **explicit** view is `D` alone. The source and the graph it generates can be accessed separately. A writer lifting an already expanded dataset MUST recompute the complete owned graphs, compare their names and contents, remove exactly those graphs and retain every remaining graph and statement. Missing, changed or additional owned facts fail with `E_OWNERSHIP`. Attaching a new source to an explicit dataset instead generates a new view. These are separate operations.

### 1.2 Draft namespaces and portability

The closed numeric asset profile p has the identifier `https://isotrip.dev/0.1/profile/` followed by `dec(p)` (§3). The revision IRI is `https://isotrip.dev/spec/0.1/`. These are identifiers. A conforming implementation MUST be able to process self-contained units without resolving them. Receipt of an identifier alone supplies no evidence of authority or support. This draft defines neither a MIME registration nor an IPFS multicodec number.

## 2. RDF value model

Use [RDF12], §§2–4, including full triple terms. Interpret a dataset as a default graph, a set of named graph names and the set of quads `(g,s,p,o)`. Every graph occurring in a quad exists. The default always exists. A named graph may exist without quads. There is no default union. Repeated declarations and quads are idempotent. Iteration order and duplicate counts carry no meaning.

| Position | Admitted terms |
|---|---|
| Graph name | Absolute RDF IRI or blank node. The default is a separate sentinel. |
| Subject, including inside a triple term | Absolute RDF IRI or blank node |
| Predicate, including inside a triple term | Absolute RDF IRI |
| Object, including inside a triple term | IRI, blank node, literal or finite triple term |

An IRI is a resolved [RFC 3987] IRI with a scheme as required by [RDF12]. A fragment is permitted. The narrower RFC grammar production that omits fragments is not used. Resolve relative references in the source syntax with its effective base before encoding. Preserve the resulting scalar sequence. Never apply Unicode normalization, URL reserialization, percent decoding or case folding to RDF IRIs or literal lexical forms.

A literal retains its lexical form and datatype. A language tag MUST be well formed under BCP 47, including its well-formedness rules. Use ASCII lowercase in the wire representation. A writer lowers ASCII tag letters only. A change of tag case is invisible to RDF 1.2 term equality. Base direction is absent, `ltr` or `rtl`. Exactly the language datatypes in §5 carry language, and only the directional one carries direction. Unknown datatypes, strings containing controls and ill-typed lexical forms remain representable. RDF validity does not require datatype value validation.

A triple term is structural. Quoting a triple does not assert it in any graph. Neither reification, assertion, annotation nor the existence of a reifier follows from dictionary inclusion. Each `rdf:reifies` assertion, including every reifier and graph of occurrence, is carried like any other quad. The same structure may be absent as an assertion, asserted in multiple graphs and referenced by multiple reifiers.

**Scope.** The blank-node key is `(unit instance, positive integer)`. Two occurrences of one integer denote the same node throughout that unit, including graph names and nested terms, regardless of dictionary resets. Different integers denote different nodes. Use a fresh scope for every imported unit, even for identical bytes. A combined dataset requires explicit scope management. Comparing datasets uses one consistent bijection across all positions.

A codec MUST NOT lean a graph, merge distinct blank nodes, replace a lexical form with a value-equivalent spelling, inject inferred facts or discard entailed assertions. Entailment equivalence does not satisfy §1.1. A store with ordering, events, reifier row types, suppression records or other non-RDF state MUST carry the extra state separately to claim its recovery.

## 3. Byte conventions

Concatenation is written by adjacency or `||`. Numbers in fixed byte layouts and tag columns are hexadecimal. Ordinary counts, limits and arithmetic are decimal. Fields have no alignment, padding or terminators unless specified. Byte ranges are half open. An asterisk means zero or more and plus means one or more. Brackets in grammar denote an optional element. `X[n]` means exactly n instances. Every enclosing byte slice MUST be consumed exactly.

| Symbol | Definition |
|---|---|
| `octet` | One unsigned byte |
| `U` | Shortest unsigned little-endian base-128 integer, 0 through 2⁶⁴−1 |
| `L64(x)` | Exactly eight bytes, unsigned little-endian |
| `B` | `U(length)` followed by exactly length octets |
| `T` | A B containing strictly valid UTF-8 [RFC 3629]. Count bytes. No implicit BOM handling, replacement or normalization. |
| `hash(x)` | The 32 raw octets of SHA-256 [FIPS 180-4] over exactly x |
| `hex(x)` | Lowercase hexadecimal, two digits per octet in wire order |
| `dec(x)` | ASCII unsigned decimal without leading zeroes, with zero written `0` |

For U, each octet contributes its low seven bits at shift `7i` for zero-based i. Bit 7 indicates continuation. The final byte has bit 7 clear. A multibyte encoding MUST NOT end in `00`. A tenth octet, if present, MUST be `01`. Thus 0, 127, 128 and 300 are `00`, `7f`, `80 01` and `ac 02`. Arithmetic, including prefix sums, widths, byte counts and offset conversions, MUST be checked before allocating, indexing or truncating. Compute products with sufficient precision. Refuse a result beyond its field domain.

## 4. Common framing

```text
H      = 49 53 4f 54 00 01 mode 00
mode   = 00 / 01
R      = kind:octet key:U codec:octet rawLength:U stored:B
```

The magic is ASCII `ISOT`. Bytes 4 and 5 select exactly revision 0.1. Byte 6 is Archive `00` or Stream `01`. Byte 7 is reserved and MUST be zero. No version probing or downgrade is permitted. The `stored:B` field is `U(payload length) || payload`. The codec applies only to payload. `rawLength` counts uncompressed octets. No second stored length is inserted. A record's **extent** is the length of R from its kind through the last stored byte, including both lengths. Digests outside R are excluded.

| Kind | Name | Key | Modes |
|---|---|---|---|
| `0f` | PRIOR | 0 | A, S |
| `10` | DICT | 0 | A |
| `11` | GRAPH | 0 | A |
| `12` | GROUP | Consecutive group number starting at 1 | A |
| `13` | COLUMN | Predicate dictionary ID specified by its GROUP | A |
| `20` | RESET | Consecutive epoch number starting at 1 | S |
| `21` | BATCH | 0 | S |
| `30` | ASSET | Consecutive asset key starting at 1 | A, S |
| `7f` | END | 0 | S |

The set is closed. Validate placement, key, extent, physical integrity, declared bounds, decoded length, payload grammar and semantic constraints. Never skip an unknown record on a complete read. A digest matching malformed data does not make it valid.

### 4.1 Compression

| Codec | Stored bytes |
|---|---|
| `00` | Exactly rawLength uncompressed bytes |
| `01` | One independent regular Zstandard frame without an external dictionary |
| `02` | One independent regular Zstandard frame using the active raw-content dictionary |

PRIOR, RESET and END MUST use `00`. Every other kind accepts all three, subject to the prior requirement. There is no implicit compression history across records. For `01` and `02` apply [RFC 8878] with standard magic `28 b5 2f fd`, zero unused and reserved header bits, absent Dictionary_ID field, explicit Frame_Content_Size equal to rawLength and exactly one decoded result of that length. Validate a present content checksum. Reject a skippable frame, concatenation or surplus bytes. Require the declared window to fit the receiver's stated ceiling before decompression. Codec `02` requires a nonempty active dictionary even if the frame would decompress without it.

### 4.2 Priors

```text
PRIOR.body = 00 package / 01 id:octet[32]
package    = zdict:B terms:Dictionary
id         = hash(ASCII("ISOT-P1") || package)
```

An inline package occupies the entire remaining record. For a reference, retrieve exact package bytes only from the caller's approved store keyed by the full id, recompute the id and require equality before use. No online resolution, short-hash substitution, profile execution or guessing is allowed. A missing or mismatched package fails `E_PRIOR`. The store does not persist across trust boundaries by implication. A sender MUST use external form only with specific evidence the recipient offers that id, or explicit caller instruction for a dependent artifact. The result MUST be labelled dependent and list all required ids.

The raw-content zdict is empty or 8 through 131,072 bytes. It MUST NOT start with `37 a4 30 ec`, the formatted dictionary magic. Treat it as history bytes per [RFC 8878], never as a formatted dictionary. The term prelude MAY interleave tags `00`, `05` and `07` from §5 in any order. Other tags are forbidden. Assign IDs in physical entry order. The prelude consumes the first IDs of the current table. It supplies no facts, context expansion, shapes or entailment. One prior is permitted before any regular dictionary work per archive or stream epoch. A new epoch clears both prior components. Without a prior both begin empty.

## 5. Term tables, declarations and vectors

### 5.1 Dictionary

```text
Dictionary = n:U Term[n]
Graphs     = n:U nameId:U[n]
```

DICT and GRAPH bodies are respectively Dictionary and Graphs. A Dictionary appends terms in sequence. IDs start at 1 and advance by one per entry, including equal terms and prelude entries. The table persists across DICT records or across BATCH records in an epoch. A reference inside a term MUST resolve to an earlier entry of the current table, ruling out cycles and forward references. A reference elsewhere MUST already exist. ID 0 is legal only for the default graph in GROUP or a quad graph column. A Graphs list adds named graphs without asserting triples. Each ID in it MUST be nonzero and resolve to an admitted name.

In the table below, `rdf:` expands to `http://www.w3.org/1999/02/22-rdf-syntax-ns#` and `xsd:` to `http://www.w3.org/2001/XMLSchema#`.

| Term tag | Following fields | Result and checks |
|---|---|---|
| `00` | `iri:T` | IRI. Set previous IRI bytes to the entire string. |
| `01` | `number:U` | Blank node. Require number > 0. |
| `02` | `datatypeId:U lexical:T` | Typed literal. ID must reference an IRI other than `rdf:langString` or `rdf:dirLangString`. |
| `03` | `tag:T dir:octet lexical:T` | `00` yields `rdf:langString`. `01` and `02` yield `rdf:dirLangString` with `ltr` and `rtl` respectively. Enforce §2. |
| `04` | `s:U p:U o:U` | Triple term. Validate the referenced components in their respective roles. |
| `05` | `keep:U tail:B` | Take the first keep bytes of the previous IRI and append tail. Check bounds, decode the complete result as strict UTF-8, validate as IRI, and replace previous IRI bytes. |
| `06` | `z:U` | `xsd:integer` with signed value `z/2` for even z or `−(z+1)/2` for odd z, computed mathematically. Write its ordinary shortest decimal lexical form with minus only for negative values. |
| `07` | `lexical:T` | `xsd:string` |

Previous IRI bytes start empty for **each Dictionary**, including the prior's dictionary. Only `00` and `05` update them. The cut in `05` may fall inside a multibyte scalar. The combined result must be valid. Tag `06` represents exactly signed 64-bit values. Use it only if reconstructing the lexical form matches exactly. `+1`, `01`, `-0`, arbitrary-precision integers beyond that range and ill-typed strings use `02`. Numeric shortcuts never change RDF term equality.

### 5.2 Unsigned vectors

`V(n)` begins with an encoding octet. The enclosing field supplies n. An empty vector still carries its encoding and any required base and width. Each resulting value MUST fit U.

| Encoding | Payload | Reconstruction |
|---|---|---|
| `00` | `U[n]` | Values verbatim |
| `01` | `base:U w:octet data:octet[ceil(n×w/8)]` | `w` from 0 through 64. Add base to each unsigned w-bit offset. |
| `02` | `U[n]` | Inclusive prefix sums, starting from zero. Zero gaps are allowed unless the enclosing field requires strict increase. |

In `01` the jth bit of offset i is bit `(i×w+j) mod 8` in byte `floor((i×w+j)/8)`, numbering both from zero, least significant first. Unused high bits of the final byte MUST be zero. Width zero emits no data and returns n copies of base. Width need not be minimal. For example `01 0c 03 d1 01` at n=4 gives `13, 14, 19, 12`. Validate cardinality against work limits even for constant vectors.

## 6. Archive mode

### 6.1 Layout and directory

```text
Archive   = H Records D L root ASCII("IEND")
Records   = [PRIOR] DICT* GRAPH* (GROUP COLUMN+)* ASSET*
D         = count:U Entry[count]
Entry     = kind:octet key:U extent:U digest:octet[32]
L         = L64(byteLength(D))
root      = hash(H || D || L || ASCII("IEND"))
digest    = hash(R)
```

Each record name denotes one R. COLUMN count is fixed by its immediately preceding GROUP. The final 44 bytes are L, the 32-octet root and `IEND`. For a file of length F, the directory starts at `F − 44 − L.value`, at or after offset 8. A minimal archive is 53 bytes. Verify header, trailer, bounds and root before trusting D. The first extent starts at 8. Each next record starts at the previous start plus its extent. The list MUST tile the entire record region exactly in physical order. Each extent MUST contain one complete R whose kind and key match D. Each digest MUST match the actual R bytes. Zero entries are valid only with an empty record region.

The root commits to the physical header, ordered directory and through it the encoded records. It does not name a canonical RDF dataset. Dictionary numbering, record boundaries, ordering and compression can change the root while preserving a unit. External prior identifiers commit to required inputs, which may still be unavailable.

### 6.2 Groups and columns

```text
GROUP.body  = graph:U rows:U columns:U subjects:V(rows) predicates:V(columns)
COLUMN.body = 00 objects:V(rows)
            / 01 extras:V(rows) objects:V(sum(1 + extras[i]))
```

Both dimensions MUST be positive. Derived degrees and their sum MUST fit U. Validate the sum before consuming the flattened vector. Subjects and predicates MUST be strictly increasing **by numeric ID**, separately, and have valid roles. Graph ID 0 selects the default. The next `columns` records MUST be COLUMN records in predicate-vector order, each keyed by its predicate ID. There is no intervening record. A missing or extra column fails.

For form `00` each row has one object. For `01` each row has degree `1 + extras[i]`, and its objects occupy the next degree entries of the flattened vector, in strictly increasing ID order within that row. Subject, predicate and object lists may contain different IDs denoting equal terms. Check the numeric ordering before set deduplication. For each pair (row i, column j), resolve `subjects[i]` and `predicates[j]` and insert one quad in graph g with those terms for each referenced object in that row. Nonzero graph IDs also declare their graph. No missing cell, null or Cartesian product across columns is implied.

For example, subjects `[4,7]`, predicate `[3]`, extras `[1,0]` and objects `[8,9,8]` assert `(4,3,8)`, `(4,3,9)` and `(7,3,8)` in the selected graph. Writers can group by exact predicate set, partition a wide group, or emit a single row and predicate. Groups need not be maximal or disjoint. GRAPH records allow a name to survive with no rows.

### 6.3 Selective reads

A partial read MUST identify the archive root, the selected extents, their verification status and the omitted scope. It MUST NOT report a validated whole unit. Verify the directory, then each fetched digest before use. To interpret a column, also obtain the matching GROUP, the prior if present, and sufficient DICT records to establish every referenced ID and dependency. The directory does not supply dictionary ID ranges. Reconstructing those ranges can require reading all preceding dictionaries. GRAPH records and independently implied graphs matter for catalogue queries. An expanded query may also need ASSET records.

The directory authenticates inclusion relative to a trusted root. It does not prove that unfetched GROUP headers, omitted source graphs or secondary indexes were valid, or that a filtered result is complete. A byte-identical record may be reused by digest after verifying the new directory and its decoding context. Equal ID bytes alone do not establish equal RDF terms across archives.

## 7. Stream mode

```text
Stream     = H (RESET [PRIOR] BATCH+)* ASSET* END
framed(R)  = R chain[i]
chain[-1]  = hash(H)
chain[i]   = hash(chain[i−1] || R)
BATCH.body = Dictionary Graphs n:U graph:V(n) subject:V(n) predicate:V(n) object:V(n)
```

Every named record in Stream, including END, is emitted as `framed(R)`. Record indices start at zero. The previous chain value is 32 raw bytes. Neither the header nor any chain value is an R. RESET and END have zero stored and raw lengths. An empty stream unit has only H and a framed END. An assets-only unit needs no RESET. There is no implicit initial epoch.

1. A RESET starts a new numbered epoch. Drop term IDs and the active prior. Retain the dataset, blank-node scope and previous chain value. At least one BATCH MUST follow before the next RESET, ASSET or END, allowing one intervening PRIOR immediately after RESET.
2. Validate each BATCH against a tentative state. Append new terms, then apply graph declarations. Process equal positions in its four vectors as quads in the shown order. n may be zero. Graph ID 0 selects the default. A nonzero graph declares its name. Do not reference any discarded ID. Redefining a previous blank number in this epoch recovers the same node.
3. Commit the record to the running state only after its chain value, grammar, references, counts and roles validate. After the first ASSET only ASSET or END may follow. The last epoch's compression dictionary, if any, remains active through assets.
4. END plus its valid chain value closes the unit. A complete standalone read also requires exhaustion of the input. A premature boundary, trailing data, missing batch or bad digest fails the unit. Any caller-supplied expected final commitment MUST match.

A transport chunk can split any field at any octet, including a multibyte integer, UTF-8 sequence or digest. A Reader MUST wait for more input unless the boundary is final or a violation is already decidable. Verified intermediate events are provisional with respect to the whole unit. A consumer accepting them MUST receive a distinct commit or abort and MUST NOT publish an aborted result as complete. A fatal error poisons the current unit. Do not scan for an apparent RESET inside failed input.

### 7.1 Live channels and restart

A **sequence** is an explicitly selected outer transport of zero or more complete Stream units concatenated without separators. Only a sequence receiver consumes a new H after a verified END. Each unit has a fresh table, blank scope and chain. A receiver emits one commit per verified unit, preserving unit order and empty units. It MUST NOT union them implicitly. End of input between units closes a sequence. Failure stops the sequence at the last committed boundary and aborts the current unit. An endless channel SHOULD bound each unit by a time or work budget so completed units remain consumable.

Within a unit, restart at a RESET requires the preceding verified chain, expected epoch number, blank scope, prior output and accumulated budget state from a trusted checkpoint. Without them the reader MUST replay from H or label the operation partial. RESET is neither a unit boundary nor a deletion. Inserting or deleting whole valid units in a sequence cannot be detected by their independent chains. Bind sequence identifiers, ordering and replay protection in an authenticated transport when required.

The wire contains additions and declarations. Duplicates collapse. It has no delete, patch, timestamp, arbitrary update or event-count semantics. An event requiring its own identity needs a separate unit or explicit RDF representation. Bounding the term table by emitting RESET does not bound the storage needed by an in-memory union, event history, blank-node interning or uncommitted output. A streaming reader may derive stable blank handles from scope and number and deliver events to a transactional sink.

## 8. Transcoding and physical identity

An Archive-to-Stream writer MUST preserve graph existence even when a name has no quads. It MAY issue terms and graph declarations in zero-row batches. It MUST reintroduce any referenced terms after each reset in dependency order, remapping IDs and maintaining blank numbers or one consistent renaming. A Stream-to-Archive writer resolves each epoch's references before releasing it, retains every graph declaration, interns terms under dataset equality and emits groups and assets. This operation can require spooling or multiple passes.

On both paths, preserve the asset sequence and every source byte, and regenerate physical digests. If prior dependencies are removed, materialize every required term and recompress any dependent frame. Do not copy references against a new dictionary without verifying their bindings. A successful `unit` transcode satisfies §1.1 even when its record hashes differ.

When reporting identity, distinguish these values explicitly.

| Identifier | Octets committed |
|---|---|
| `source-sha256` | Exact source B contents, excluding its length |
| `prior-id` | §4.2 domain string and package |
| `record-sha256` | R alone, excluding its directory entry and chain |
| `archive-root` | §6.1 root inputs |
| `stream-final` | Final chain through END |
| `file-sha256` | The entire standalone encoded file |

A digest supplied only by the same input checks consistency. External trust requires a separately authenticated commitment or trusted channel. No signer, trust policy, encryption, semantic RDF digest, CID allocation or validity of embedded statements follows from a digest.

## 9. Source assets and generated RDF

```text
ASSET.body = profile:octet media:T source:B
```

Profile codes outside `00` through `03` fail `E_PROFILE`. Source is the exact sequence of bytes, including any original terminator. Media MUST match the entire ASCII pattern `[a-z0-9][a-z0-9.+_-]*/[a-z0-9][a-z0-9.+_-]*` with no parameters. The media string alone selects no program. A Reader MUST validate the chosen profile before full success. It MAY generate statements lazily if it enforces identical validation, ownership and work limits. A source is one logical record in 0.1. No implicit splitting or remote blob substitution is defined.

### 9.1 Common graph

Set `h = hex(hash(source))`. Let `a` be the IRI formed by concatenating `https://isotrip.dev/0.1/a/`, `dec(key)`, `/` and h. Let `G = a + "/view"`. The predicate namespace is `https://isotrip.dev/0.1/v#`. All generated statements for this asset belong to G. In this section identifiers formed by appending paths to a are IRIs. Indices use `dec` and are zero-based unless explicitly called a key. All predicate names are suffixed to the predicate namespace. Quoted or string-valued fields denote `xsd:string`, and integer fields use canonical `xsd:integer` lexical forms.

Every profile emits these four statements with subject a. The table defines the predicate and object.

| Predicate | Object |
|---|---|
| `profile` | Integer value of the profile octet |
| `media` | Media string |
| `sha256` | h as a string |
| `bytes` | Source length as an integer |

The following subsections exhaust the other generated statements. No types, list links or inference are implicit. An explicit named graph G, including an empty declaration, conflicts with its asset and MUST fail `E_OWNERSHIP`. Other graphs can use the asset, row, cell, line and value IRIs or quote generated triples. These statements form the **overlay**. They MUST NOT overwrite the generated graph. The protected names are the exact graph names computed for this unit, not an entire namespace.

The path commits to slot and bytes. The profile and media are part of the unit and its generated facts. Before merging views from separate units, implementations MUST compare profile, media and source at equal paths. If these differ, preserve the units separately or refuse with `E_OWNERSHIP`. Reordering or changing assets can invalidate existing references. Repacking MUST keep slots stable. A source edit produces a new value and MUST NOT silently move old claims to new offsets, rows or values. No general edit inverse is implied.

### 9.2 Profile 00 · Opaque

Admit any media satisfying §9 and any byte sequence, including empty. Emit only the common graph. Extraction returns the supplied bytes without evaluation. This profile is sufficient for file preservation. It carries no native structural-conversion claim.

### 9.3 Profile 01 · Ordered JSON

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

### 9.4 Profile 02 · Rectangular CSV

Require `text/csv` and strict UTF-8 without an initial BOM. Every record is data. Do not infer a header, datatype, locale, missing-value convention or delimiter. Records have one or more fields separated by ASCII commas. A raw field is zero or more scalars excluding comma, double quote, CR and LF. A quoted field starts and ends with a double quote, admits CR, LF and comma, and represents an internal double quote only by two double quotes. No whitespace may intervene between the closing quote and the delimiter, record ending or end. Never trim.

Outside quotes, CRLF and LF end records and may be mixed. A bare CR there fails. A final ending terminates its record without starting a new one. Zero bytes mean zero rows and zero columns. An empty physical record means one empty field. A terminal comma introduces an empty final field. All records MUST have the same width. All decoded cells are strings, including empty strings.

Emit `rows` and `columns` on a with integer row count and width. For each row i set `r = a + "/r/" + dec(i)` and emit `(r, index, i)`. For each field j set `c = r + "/c/" + dec(j)` and emit `(c, parent, r)`, `(c, index, j)`, `(c, value, decodedField)`. This preserves cell identity even if two cells have identical values.

### 9.5 Profile 03 · UTF-8 lines

Require `text/plain` or `text/markdown`. Decode strict UTF-8, retaining an initial U+FEFF as content. Partition the bytes immediately after each LF, keeping LF and any preceding CR in the slice. Include the final nonempty tail. Zero bytes give zero lines. Offsets count source bytes.

Emit `(a, lines, lineCount)` with integer count. On `a + "/l/" + dec(i)` emit integer `index`, inclusive integer `start`, exclusive integer `end` and string `value` equal to the decoded full slice. This profile defines text locations only. A Markdown AST, vocabulary or PurRDF document profile requires a separately specified mapping.

### 9.6 Exact lifting and recovery

For profile p let `Fₚ(key, media, bytes)` be the complete graph above. The storage optimization replaces precisely this graph with its generating asset. A writer presented with graph plus witness MUST verify §1.1 before eliding any facts. A Reader regenerates `Fₚ` and joins it to the overlay by exact RDF identifiers. If source is unavailable, a digest, rendered text or a similar graph cannot satisfy extraction. A matching source hash alone cannot validate a supplied graph. Generated assertions MUST be regenerated and checked when importing an asserted expansion.

The recovery law is `extract(lift(bytes, overlay), key) = bytes`, accompanied by equality of the explicit overlay and regenerated graph under the declared mapping. A stored original is an admissible recovery witness. The claim is about an unedited unit. It does not license reversing an arbitrary change to its view.

## 10. T5 · A common five-field interchange table

T5 is a **unit** mapping. It exposes graph membership and term structure and preserves assets. It provides a path through formats that lack named graphs or triple terms. A T5 CSV is a transport table. A native CSV asset is the user's table. A Converter MUST require an explicit route identifier and MUST NOT infer one from the contents of the first row.

### 10.1 Terms

A term field is one complete UTF-8 JSON text representing one of the following arrays. The following examples show each allowed shape. Quoted tag letters are literal discriminators, and nested terms are actual nested arrays. No object, extra element, unpaired surrogate or alternate tag is permitted. All fields are JSON strings except the direction code and nested arrays.

```json
["I","urn:s"]
["B","7"]
["L","01","http://www.w3.org/2001/XMLSchema#integer"]
["D","قطة","ar",2]
["T",["B","7"],["I","urn:p"],["D","قطة","ar",2]]
```

| Tag | Remaining elements |
|---|---|
| `I` | Absolute IRI |
| `B` | `dec(number)`, positive and in U, with §2 scope |
| `L` | Lexical form, datatype IRI, same exclusions as §5 tag `02` |
| `D` | Lexical form, lowercase tag, direction as exactly one numeric token `0`, `1` or `2` per §5 |
| `T` | Subject, predicate, object as term arrays obeying §2 |

Writers MUST use compact arrays without insignificant whitespace. Readers MAY accept JSON whitespace. Escaped and unescaped spellings of the same string compare by scalar sequence after unescaping. Compare decoded terms, never JSON spelling. Ordinary strings have the explicit `xsd:string` datatype IRI.

### 10.2 Row language

A table is an ordered sequence `G* Q* A*` of rows of exactly five non-null strings in the field order `op,g,s,p,o`. The operation is the literal uppercase letter. In the table below an empty field means a string of length zero.

| op | g | s | p | o |
|---|---|---|---|---|
| `G` | Named graph term | Empty | Empty | Empty |
| `Q` | Graph term, or empty for default | Subject term | Predicate term | Object term |
| `A` | `dec(key)` | `dec(profile)` | Media | Standard padded Base64 of exact source |

Declare **every** named graph in D exactly once, including graphs with quads. Default has no G row. Each nonempty Q graph MUST be declared. Emit each explicit quad once. Reject duplicate G or Q rows under decoded RDF equality. Ordering within G and within Q has no semantic effect. Asset rows MUST be in consecutive key order starting at 1. Use [RFC 4648] §4 with zero pad bits and no whitespace. The empty source has empty Base64. Enforce §9 on decode. Do not emit generated view graphs as G or Q rows. An empty table denotes the empty unit. Failure of this mapping is `E_TABLE` or the more specific applicable error.

### 10.3 Transport bindings

Each binding preserves row order, field order and string contents. The format ID includes the T5 qualifier. A consumer MUST reject native inputs that violate the selected T5 schema. External libraries may split files or batches only if logical sequence and field values survive. Unless specifically permitted, no header, comments, extra metadata rows or null substitutions are allowed.

| Format ID | Binding |
|---|---|
| `t5-json` | UTF-8 [RFC 8259] array of five-string arrays. No BOM. A term field is itself a string containing the term JSON. |
| `t5-csv` | UTF-8 without BOM, comma-separated, every field quoted with internal quotes doubled. CRLF after each row including the last. No header. Empty table is zero bytes. |
| `t5-jsonl` | Each row as one compact five-string UTF-8 JSON array followed by LF. No BOM or blank line. Empty table is zero bytes. |
| `t5-cbor` | One definite-length CBOR array of definite-length arrays of five definite text strings. Use shortest argument lengths under [RFC 8949], with no tags or trailing data. |
| `t5-arrow` | One Arrow IPC stream, one schema, five non-nullable `Utf8` fields named exactly `op,g,s,p,o` in order. No dictionaries, extensions or compression. Zero or more RecordBatches and the IPC end marker. |
| `t5-parquet` | One Parquet file with five flat REQUIRED BYTE_ARRAY fields annotated STRING in the same order and names. Read in physical row-group and row order. Reject nested, null or reordered schema. |
| `t5-xml` | UTF-8 XML 1.0. Root `table`, children `row`, each with five `field` children in order, all in `https://isotrip.dev/0.1/t5`. Each field contains canonical standard padded Base64 of its UTF-8 string bytes, empty for empty. Ignore element-only XML whitespace between child elements. No DTD, processing instructions, extra attributes except namespace declarations, comments, nested field markup or external resources. |

Only T5 JSON and CSV are required of all Converters. Additional binding claims are bidirectional unless explicitly designated read-only or write-only. XML encodes each field separately so that XML scalar restrictions and line-ending processing do not alter strings. For tabular stores without a stable row order, preserve an external ordinal and restore order before exporting a T5 table. No sixth field is part of T5.

### 10.4 Native table projection

The distinct route `csv-matrix` maps a §9.4 asset to the ordered rectangular sequence of its decoded strings. Equality is the pair of dimensions and every ordered cell string. To serialize a matrix to a new CSV quote every field, double internal quotes and end each row with CRLF. Zero rows imply zero columns. To serialize it as native JSON use an array of arrays of strings. Its inverse rejects nulls, ragged or zero-width nonempty matrices and non-string cells. No header or inferred types are added. These routes can promise `view` equality. A caller asking for the original CSV bytes must use extraction or retain the unit.

The optional `matrix-arrow` route represents that same matrix by non-nullable Arrow Utf8 fields named `c0`, `c1`, … in order. RecordBatch boundaries carry no meaning. For empty input use an empty schema and no batches. Require lossless reconstruction of the same matrix. Refuse overlength cells or unsupported empty schemas. Neither this profile nor T5 implies that any user-supplied Parquet file has an unambiguous RDF mapping.

## 11. Conversion protocol

### 11.1 Planning and refusal

A conversion request identifies an input format and edition, a target format and edition, requested equality, selected scope, effective base where applicable, authorized mappings and a bounded set of approved dependency IDs. The implementation MUST check the whole selected object for features relevant to the target, including features discovered late. It MAY stage output or prove representability incrementally. It MUST NOT commit output before checking the complete route.

1. Identify the source contract. Interpret RDF syntax as a dataset, a native document as a selected §9 asset, a T5 binding as a unit, and a matrix only under §10.4. Generic JSON never implies JSON-LD.
2. Validate the input. Determine any dependencies and scope. Resolve syntax-defined relative IRIs only with an effective base. An absent required base or context is a refusal.
3. Select the exact target route. Compare the source's required distinctions with target capabilities. If a route cannot establish the requested equality, return `E_LOSS` with the affected features, or `E_ROUTE` if no mapping exists. Do not silently upgrade to T5, package a blob, project to the default graph or fetch a context.
4. If a caller explicitly requests a named projection, compute and report its exclusions. Any additional realized loss beyond the authorized set aborts conversion. Version and identify each projection. No global “allow all” switch qualifies.
5. Emit, validate and commit. For an exact native RDF export, a writer MUST establish by a checked mapping or by reparsing the produced bytes with the declared settings that the selected dataset is isomorphic. If it cannot establish equality within limits it MUST refuse. A report of full-unit equality after native export requires actual recovery of both D and assets.

A caller that wants both native output and later unit recovery can retain the original unit or a T5 companion. The report MUST distinguish the native output's own guarantee from the pair's guarantee and bind the two by their individual file digests. On paired import, verify both digests, reapply the stated mapping and compare the view before accepting recovery. Changed native files are edits requiring a new mapping decision. A sidecar from another revision is inadmissible.

### 11.2 Native RDF bindings

RDF import creates D and no assets unless capture of source bytes is separately requested. Capture records the input as an opaque asset in addition to the parsed dataset. A graph-only input goes in the default graph. A dataset import retains named graphs across blocks and handles blank nodes with syntax-defined document scope. Source prefixes, comments, whitespace, internal graph order, relative spelling and duplicate occurrence counts require source capture for byte recovery.

| Target | Exact `dataset` admission |
|---|---|
| TriG 1.2 | All §2 features in the pinned grammar within limits. Observe graph-start events or equivalent graph declarations. Emit an explicit block for every empty named graph and preserve blank sharing. |
| Turtle 1.2 and N-Triples 1.2 | No named graph, even empty. Support nested triple terms and directional strings as the pinned syntaxes require. |
| N-Quads 1.2 | No empty named graph. Use dataset-wide blank labels. |
| RDF/XML 1.2 | Graph only. Check RDF/XML reserved names, XML character legality and the ability to split each predicate into a valid XML name and namespace. Check the actual writer's triple-term and language-direction support. |
| Native RDF 1.1 syntax | Additionally refuse triple terms and directional literals. Where tag case matters to a 1.1 source, disclose the 1.2 case policy and require source capture for spelling recovery. |
| JSON-LD 1.1 | Require the pinned algorithms, controlled context loader, explicit base policy, generalized RDF disabled and native numeric coercion disabled on output. Refuse unsupported language directions, triple terms, empty named graphs and any loss under the selected processing options. |
| Jelly-RDF 1.2 | Select an explicit 1.2 full stream configuration supporting the required positions and terms. Preserve its message scopes where applicable. A flat triples/quads encoding cannot carry empty named graph declarations. |

A directed literal encoded by a different RDF datatype, a fresh reification node or a flattening of named graphs is a **different mapping**. Such workarounds require an identified profile and inverse before being called reversible. No inference rule may be substituted for a missing carrier. A native graph export of one selected graph is a projection of a larger dataset. Report every excluded graph, including the default where applicable.

### 11.3 Route selections

For repacking and T5, use `unit` scope and equality. For graph and dataset imports into an otherwise empty unit use `explicit` and `dataset`. Native RDF export accepts `explicit` or `expanded` with `dataset`. Native file import creates an empty explicit dataset and one asset at key 1, using the caller-selected profile and media. The standalone native import and extraction guarantee is `source` with scope `asset/1` or the actual selected extraction key. An application assembling multiple inputs MUST provide their asset order and a scope policy for blank nodes. For the matrix route, use the selected asset key and identify `csv-matrix` as the mapping and `view` as the equality.

Reject an unavailable asset, conflicting direction or unspecified required choice. When requesting a projection from a richer object, distinguish explicitly selecting an existing component from discarding unrepresentable distinctions inside that component. For example, extracting one asset is a selection. Exporting only one named graph in reply to a request for the entire dataset is a loss.

### 11.4 Observable result

Each operation returns a machine-readable report. Required fields have the following types. Identifiers are exact strings. Counts and offsets use decimal strings in JSON, avoiding 53-bit rounding. Optional values that are unknown use null, never zero by assumption.

```json
{
  "revision":"0.1",
  "from":"itp-a",
  "to":"nquads12",
  "scope":"explicit",
  "requested":"dataset",
  "achieved":null,
  "status":"refused",
  "losses":[{"feature":"empty-named-graph","count":"1","location":"blank:7"}],
  "dependencies":[],
  "commitment":null,
  "error":{"code":"E_LOSS","record":null,"offset":null}
}
```

Use status `committed`, `refused`, `aborted` or `partial`. Only committed results carry a non-null achieved equality and a null error. A partial inspection reports `E_PARTIAL` and its verified scope. A failure reports an error with code and zero-based record and wire-byte positions where known. `losses` is an array of objects with feature, count and location as string or null for the latter two. Use distinct feature names at least for `empty-named-graph`, `named-graph`, `triple-term`, `direction`, `lexical-form`, `source-bytes`, `order`, `duplicate-key`, `overlay` and `native-state` when applicable. A requested extraction identifies `asset/<key>` as scope. Exclusions from the chosen scope are not losses within it, but a narrowing projection MUST declare them. Avoid echoing sensitive values in diagnostics.

`dependencies` lists consumed external IDs as lowercase hex SHA-256 strings with their type in the form `prior:<hex>` or `context:<hex>`. `commitment` is the output file digest `file-sha256:<hex>` for completed byte outputs, otherwise null. The report is out of band. It MUST NOT introduce triples into D. Report the route name, version and any projection parameters as additional fields whenever a short format token does not uniquely specify them.

## 12. Browser and WebAssembly binding

The Web role implements the following behavioural interface. Host language ABI, allocator and module organization are implementation choices. A conforming JavaScript facade exposes these asynchronous operations or a documented adapter with equivalent observables.

```ts
interface Isotrip {
  capabilities(): Promise<Capabilities>
  convert(request: RequestSpec, input: ReadableStream<Uint8Array>,
          sink: StagedSink, signal?: AbortSignal): Promise<Report>
  inspect(input: ReadableStream<Uint8Array>, signal?: AbortSignal): Promise<Report>
}
interface StagedSink {
  write(part: Uint8Array): Promise<void>
  commit(): Promise<void>
  abort(code: string): Promise<void>
}
```

- `Capabilities` contains revision, roles, route records with `from`, `to`, `scope` and `equalities`, offered prior IDs and limits. `RequestSpec` uses the §11 report's `from`, `to`, `scope` and `requested` plus optional `base`, supplied dependency bytes indexed by id, permitted projections and limits. Scope is `unit`, `explicit`, `expanded`, `asset/<key>` or a declared view profile. A caller can lower limits. An unsupported route or requested elevation of host limits fails before output.
- Required role tokens are `reader`, `writer`, `converter` and `web` for a Web implementation. Required format tokens are `itp-a`, `itp-s`, `trig12`, `turtle12`, `ntriples12`, `nquads12`, `t5-json`, `t5-csv` and `asset-00` through `asset-03`. Include media for native assets. Advertise both unit directions for each required format on its admitted domain. A route may compose through a unit. No Cartesian product of native formats is presumed.
- `inspect` validates one unit in full and returns a report including mode, source keys, distinct graph and quad counts if computed, presence of triple terms and directions, external dependencies and the applicable root or final chain. A successful inspection uses the input format as output format, scope `unit` and achieved `unit`. It emits no encoded output. Report unknown counts as null.
- Run parsing and compression off the main UI thread in a dedicated Worker or equivalent isolated worker. The unit decoder and encoder MUST execute in Wasm. The required path MUST operate without server upload, cross-origin isolation, shared memory, SIMD or stack-switching requirements. Capabilities MAY describe accelerated builds. Results MUST agree across builds.
- Accept arbitrary chunks. Await each sink write before issuing another. Limit outstanding input and output. The sink owns a stable copy or a lease lasting through resolution of `write`. Reacquire Wasm memory views after growth. Use checked 64-bit values or BigInt for IDs, byte counts and offsets. Check bounds before conversion to a local index. Never route a U through an imprecise Number.
- `write` stages only. `commit` makes the staged result visible atomically or rejects with no publication. Call it once only after all validation and successful writes. On failure before a successful commit, stop reading and writing, cancel upstream, call `abort` once and discard tentative state. A failed commit requires abort. A successful commit is terminal. Serialize cancellation with the commit decision. No further output follows either terminal event.
- Check cancellation between bounded work quanta, including during decompression and profile expansion. Return `E_CANCEL` for cancellation before commit. A failed read, write, commit or disposal is `E_IO`, preserving the original cause when available. A Wasm trap aborts the unit and requires clean state before reuse.

### 12.1 Resources and data handling

Publish limits for stored bytes, raw bytes per record and per unit, Zstandard window, directory length, record count, active term count and expanded term bytes, vector length, emitted row and graph events, triple depth, asset count and bytes, document nesting, generated statements, output bytes and total working memory. Enforce limits on all paths, including zero-width vectors, repeated prefixes and nested references. Count repeated events before set deduplication. Check cancellation even if no output results.

A reproducible **W64 test configuration** uses 64 MiB maximum Wasm linear memory, 64 MiB stored input per unit, 8 MiB raw per record, 64 MiB cumulative raw, 8 MiB Zstandard window, 4 MiB directory, 65,536 records, 65,536 active terms, 16 MiB expanded term bytes per table, 1,048,576 entries per vector, 1,048,576 total quad and graph events, depth 64 for triple terms and documents, 64 assets of at most 4 MiB each and 16 MiB combined, 1,048,576 generated statements and 128 MiB staged output. One MiB is 1,048,576 bytes. Count expanded term bytes as UTF-8 bytes of each full IRI or literal component, including datatype, tag and direction, eight bytes per blank number and the recursive sum of components for a triple term, charged once per entry. Document nesting counts open containers. Triple depth counts triple constructors along a path. These are ceilings, not preallocation targets. The configuration is a named test condition. Report additional host memory, worker transfer buffers, peak allocation and any earlier refusal. Claims MUST NOT imply every combination fits in 64 MiB.

Treat input as untrusted data. No IRI, media type, profile, context, HTML, Markdown or embedded Wasm triggers code execution, rendering, ambient file access or network access. The default resolver uses only inputs explicitly supplied for the operation. Reject or disable external entities and remote loaders. Restrict prior reuse to the authorized context. Do not decompress into unchecked sizes or expose content through diagnostic logs. Explicitly requested range reads are a host operation under §13.

## 13. Transport and ecosystem bindings

### 13.1 HTTP and local files

Use `application/octet-stream` for unregistered deployments by agreement. The suggested suffix is `.itp` for either standalone mode. A filename, HTTP header or asset media type never overrides the parsed header. An explicit mode mismatch is `E_MODE`. A sequence endpoint MUST be agreed separately, including its unit count or open-ended status.

On HTTP endpoints implementing this draft's negotiation, use `Isotrip-Mode: archive` or `Isotrip-Mode: stream` to select one standalone mode. Absence requests the sender's self-contained default. The response MUST identify the selected mode. An unsupported requested mode yields 406. The optional request field `Isotrip-Priors` is a comma-separated list of 64-character lowercase hex ids with optional surrounding spaces or horizontal tabs per element. Absence permits no external dependencies. Reject malformed lists with 400. A server MAY choose a self-contained encoding regardless of that list. It MUST NOT select an unoffered external dependency. Use `Vary: Isotrip-Mode, Isotrip-Priors` for shared cacheable negotiated responses, adding other selecting fields as applicable. The field names and values are experimental bilateral conventions.

For archive range access use a representation whose byte ranges map to the encoded archive without additional content coding. Retrieve the header, final 44 bytes and directory before deriving other ranges. Verify returned status, Content-Range and complete length. Bind requests to one immutable version with a strong validator, a trusted root plus consistent length and verified extents, or both. Never splice different representations. If a Range request yields a full representation, treat it as a fresh full read within bounds or refuse. A browser host must be able to read the necessary response headers under its origin policy. Partial results obey §6.3.

### 13.2 GMEOW-GTS v2

Two distinct additional routes are defined against the exact GTS draft cited in §16.

- **`gts-blob`** stores the entire standalone unit as a GTS P4 blob, or reconstructs the same octet string by its P4 chunk and recipe rules. Select the qualified name explicitly. Verify GTS reconstruction, then validate the extracted unit independently. A reference-dependent unit needs the same external prior store. This route may claim `wire` equality for those extracted bytes. Do not infer a new GTS kind, registry number, execution grant or implicit decoder from media.
- **`gts-rdf`** takes an explicit `visible` or `whole` selection and the P3 §10a projection `rdf(F,v) = (Q,G0)`. Validate projected text and terms for §2. Transfer the quads with graph position reordered as required and declare every graph in G0. Map blank identity consistently. Compare tags under RDF 1.2 and report any collapsed distinctions relative to the fold. On the reverse route use GTS RDF import as ordinary quad and empty-graph lines. The achievable equality is the selected RDF dataset. Native line kinds, multiplicity, bindings, VALUES, hidden-state distinctions, suppression and blobs need separately retained evidence to claim recovery.

No isotrip operation reinterprets a GTS content digest as an isotrip root. Conversely, storing a GTS file under profile 00 simply preserves that file.

### 13.3 Profile evolution

For a candidate profile publish a versioned IRI, source grammar, permitted media, equality, normalization and base policy, identifier allocation, deterministic expansion and inverse or witness, owned graph set, overlap and conflict rules, dependencies, resource model, routes and positive and negative vectors. Identify tests separately for source recovery, native view recovery, RDF isomorphism and edited views. A dependency digest is never authorization to execute code. Reuse an existing profile code only for unchanged semantics. This revision has no dynamic extension slots or “must understand” escape.

### 13.4 Limits of compression context

Encoders MUST isolate private data from unrelated principals when building reusable priors, and MUST NOT publish a trained prior without authorization to disclose its contents. A host that exposes encoded lengths across trust boundaries SHOULD isolate secret and untrusted inputs into separate units with separate compression histories. A shared dictionary can reveal training fragments. A content identifier can reveal that a party already holds a particular object. Treat prior advertisements and access logs accordingly. See [RFC 8878 §8](https://www.rfc-editor.org/rfc/rfc8878#section-8) and [RFC 9110 §17.6](https://www.rfc-editor.org/rfc/rfc9110#section-17.6).

## 14. Errors and conformance

### 14.1 Diagnostic classes

Readers and Converters MUST expose the applicable code. For independent simultaneous defects report the first established fatal defect. A reader need not decompress corrupt input to find a deeper error. Failure of a prior-dependent input without an offered prior is a dependency refusal. Unknown critical input and malformed fields are fatal. No corrupt prefix counts as a committed unit.

| Code | Condition |
|---|---|
| `E_MAGIC`, `E_VERSION`, `E_MODE`, `E_FLAGS` | Invalid magic, revision, mode or reserved header respectively |
| `E_EOF`, `E_END`, `E_TRAILING` | Truncated field, stream ending between records without END, or unconsumed body or standalone stream bytes |
| `E_VARINT`, `E_LENGTH`, `E_UTF8` | Invalid U, inconsistent decoded length, or malformed T |
| `E_INDEX`, `E_ROOT`, `E_HASH` | Invalid directory, extents or trailer, archive root mismatch, or record, chain or expected digest mismatch |
| `E_ORDER` | Unknown kind, invalid placement, key, group dimensions, order, missing prescribed column or bad epoch transition |
| `E_CODEC`, `E_PRIOR` | Unsupported or invalid compression framing, or invalid, missing or mismatched prior |
| `E_TERM`, `E_REF` | Invalid tag, components, role or prefix, or absent, zero-forbidden, forward or discarded ID |
| `E_VECTOR` | Unsupported encoding or form, invalid width, padding, degree or arithmetic overflow in a vector |
| `E_PROFILE`, `E_OWNERSHIP`, `E_TABLE` | Invalid profile code, media or profile source grammar, owned-graph conflict, or invalid transport table |
| `E_ROUTE`, `E_SELECTION`, `E_LOSS` | Unavailable mapping, missing or invalid selection or unauthorized loss |
| `E_SYNTAX`, `E_DEPENDENCY` | Invalid native syntax or unavailable base, context or other non-prior dependency |
| `E_LIMIT`, `E_CANCEL`, `E_IO`, `E_PARTIAL` | Resource refusal, cancellation, host or sink failure, or incomplete inspection |

### 14.2 Evidence

Publish the revision, build, platform, role, route, configuration and counts of discovered, applicable, attempted, passed, refused as expected, refused for resource limits, failed and skipped cases. State whether counts overlap. A deliberately unsupported case cannot be recorded as a positive pass. A named test suite is evidence about tested cases only.

| ID | Required evidence for the applicable role |
|---|---|
| C01 | Read both empty units, one-quad examples, two encodings of one dataset and a named graph with zero quads. |
| C02 | Cross graphs and resets with the same blank. Compare nested terms, an unasserted outer triple, multiple reifiers, duplicate input rows, unknown datatypes, direction and distinct lexical forms. |
| C03 | Exercise vector encodings, non-byte alignment, widths 0 and 64, all codecs, term preloads, inline and external priors. Reject mutated references, padding, length, order and digest. |
| C04 | Use every two-chunk split of small valid streams and truncation at every byte. Test missing END, swapped records, stale IDs, a bad second unit, empty sequence and interleaved cancellation. |
| C05 | Repack A → S → A and S → A → S with different IDs and record boundaries. Compare §1.1 unit equality and all source bytes. |
| C06 | Verify generated graphs against independent expected triples, conflicting graph ownership, duplicate keys, ragged CSV, line endings, BOM policy, impossible edits and exact extraction. |
| C07 | Cross T5 CSV and JSON with an empty named graph and an annotated source. Reject undeclared names, missing fields, bad Base64 and invalid nesting. Exercise each additional binding claimed. |
| C08 | For each native syntax publish exact admissions and refusals. Include an empty named graph to N-Quads, a named dataset to Turtle, and a triple term to RDF 1.1. Require no committed output on failure. |
| C09 | For Web, exercise slow sink, failed sink, memory growth, input transfer, offline operation, limits and cancellation on each claimed engine. Record peak Wasm and host memory separately. |
| C10 | For range and GTS routes, test stale ranges, a corrupt leaf, unavailable prior, extraction and independent validation, and preservation of G0 under RDF projection. |

## 15. Worked wire examples · Informative

Hex whitespace is editorial. These are example encodings, with no canonical encoder implied.

**Empty archive** has count zero in a one-byte directory and no R.

```text
49 53 4f 54 00 01 00 00
00
01 00 00 00 00 00 00 00
c3dd6a893216972ec109694c7ed5e7d6c539eff140c48c332e18f91e513644f5
49 45 4e 44
```

**Empty stream** is the following 45 bytes.

```text
49 53 4f 54 00 01 01 00
7f 00 00 00 00
e053b61d4c700e5c397120256d82bfa929024b7b852d0fb405645e65168c30d3
```

**One default-graph statement** `<urn:s> <urn:p> "cat" .` occupies this complete 150-byte stream.

```text
49 53 4f 54 00 01 01 00
20 01 00 00 00
3de289f1237a390860a83073a26cac9b3996aa8ad062b1e804f629f49caad1df
21 00 00 1f 1f
03 00 05 75 72 6e 3a 73 05 04 01 70 07 03 63 61 74
00 01 01 00 00 01 01 00 01 02 00 01 03 00
84875fc75bcb1a515c06cd102d4c20a8919619a8e527ac3ace3a08c5e30ada1a
7f 00 00 00 00
e7b0c37b9fd67f6be95c6c4d3129565e4955ef19ef75c64a45155132a94334a0
```

The first two term IDs use `urn:s` and a four-byte prefix plus `p`. ID 3 is an `xsd:string`. The graph list is empty. The four one-element vectors use width zero and bases 0, 1, 2 and 3. A reader splitting the third digest across network reads reaches exactly the same result.

**Cross-mode RDF fixture.** The two `rdf12` samples have the following abstract shape, written in TriG. There are two named graphs including an empty graph, five distinct quads and one dataset-wide blank node. The inner triple is asserted in `urn:g`. The outer triple has two reifiers and is never independently asserted.

```trig
PREFIX xsd: <http://www.w3.org/2001/XMLSchema#>
PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
_:b7 <urn:p> "01"^^xsd:integer, "1"^^xsd:integer .
GRAPH _:b7 {}
GRAPH <urn:g> {
  _:b7 <urn:p> "قطة"@ar--rtl .
  <urn:r> rdf:reifies <<( <urn:g> <urn:p> <<( _:b7 <urn:p> "قطة"@ar--rtl )>> )>> .
  <urn:r2> rdf:reifies <<( <urn:g> <urn:p> <<( _:b7 <urn:p> "قطة"@ar--rtl )>> )>> .
}
```

## 16. References

The dated editions below fix this draft's interpretation. For continuously maintained references use the named format version or the documented subset as of 22 December 2026. The RDF 1.2 publications have differing standards status. Newer publications do not change this wire revision automatically.

- [RDF12 · RDF 1.2 Concepts and Abstract Data Model, 16 November 2026](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/), especially §§2–4.
- [TriG 1.2, 26 November 2026](https://www.w3.org/TR/2026/WD-rdf12-trig-20261126/), [Turtle 1.2, 18 December 2026](https://www.w3.org/TR/2026/WD-rdf12-turtle-20261218/), [N-Triples 1.2, 22 December 2026](https://www.w3.org/TR/2026/CR-rdf12-n-triples-20261222/), [N-Quads 1.2, 18 December 2026](https://www.w3.org/TR/2026/WD-rdf12-n-quads-20261218/).
- [RDF/XML 1.2, 10 December 2026](https://www.w3.org/TR/2026/WD-rdf12-xml-20261210/), [RDF 1.1 Concepts](https://www.w3.org/TR/rdf11-concepts/), [JSON-LD 1.1 Processing Algorithms, 16 July 2020](https://www.w3.org/TR/2020/REC-json-ld11-api-20200716/), [Jelly-RDF 1.2, wire version 3](https://jelly-rdf.github.io/dev/specification/serialization/).
- [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119), [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174), [UTF-8](https://www.rfc-editor.org/rfc/rfc3629), [IRIs](https://www.rfc-editor.org/rfc/rfc3987), [BCP 47 language tags](https://www.rfc-editor.org/rfc/rfc5646).
- [FIPS 180-4](https://csrc.nist.gov/pubs/fips/180-4/upd1/final), [Zstandard](https://www.rfc-editor.org/rfc/rfc8878), [window sizing update](https://www.rfc-editor.org/rfc/rfc9659), [Base64](https://www.rfc-editor.org/rfc/rfc4648), [JSON](https://www.rfc-editor.org/rfc/rfc8259), [CBOR](https://www.rfc-editor.org/rfc/rfc8949), [HTTP Semantics](https://www.rfc-editor.org/rfc/rfc9110).
- [XML 1.0 fifth edition](https://www.w3.org/TR/2008/REC-xml-20081126/), [Arrow Columnar Format 1.5 and IPC](https://arrow.apache.org/docs/format/Columnar.html), [Parquet logical types](https://parquet.apache.org/docs/file-format/types/logicaltypes/). These additional routes use only the subsets specified here.
- [WHATWG Streams](https://streams.spec.whatwg.org/) and [WebAssembly JavaScript Interface, 11 December 2026](https://www.w3.org/TR/2026/CRD-wasm-js-api-2-20261211/).
- [GMEOW-GTS v2 P3 §10a](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P3.md#L1887-L2018) and [P4](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P4.md#L62-L85), revision `d07e378c`.

*End of working draft 0.1.*
