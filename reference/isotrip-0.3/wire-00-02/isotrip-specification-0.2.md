# isotrip 0.2 · Interchange protocol

**Working draft · 22 December 2026**  
Proposed identifier [https://isotrip.dev/spec/0.2/](https://isotrip.dev/spec/0.2/) · Wire revision `00 02` · Suggested extension `.itp`

**Status.** This is an implementable experiment. The identifiers are proposals under the project domain. Neither publication there nor media type registration is implied. Conformance is to this dated revision only. A change to what any byte means, what must be accepted, or which RDF statements a profile generates requires a new wire revision and distinct profile identifiers. There is no stability promise before 1.0.

**Purpose.** Two implementations can exchange a complete RDF 1.2 dataset, original files with reversible projections, or both. Archive supports selective reads. Stream supports incremental delivery. Compact bounds the overhead of small, independent RDF messages. A checked datatype declaration can accompany a JSON or CSV source. Conversion can proceed entirely within a browser.

**Guide.** §§1–3 define meaning and primitive encodings. §§4–8 define the wire. §§9–11 define source recovery and format conversion. §§12–14 cover the browser, transport, errors and conformance. §15 gives examples. §16 identifies references. Examples, rationales, implementation hints and the companion proposal are informative. Other provisions are normative.

## 1. Contract and roles

The key words MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT, RECOMMENDED, NOT RECOMMENDED, MAY and OPTIONAL have the meanings in BCP 14 [RFC 2119, RFC 8174] only in uppercase.

One **unit** carries one value `V = (D, A)`. `D` is an explicit RDF dataset. `A` is an ordered list of zero or more assets. An asset contains a profile code, a media type and its exact source octets. Its key is its one-based list position. The empty value has an empty default graph, no named graphs and no assets. A unit has an independently selected **mode**, Archive (A), Stream (S) or Compact (C). Hereafter the word “assets” disambiguates the list from the mode.

| Claim | Required behaviour |
|---|---|
| Reader | Accept all three modes and every defined kind, term, vector, compression method and asset profile within its declared limits. Validate before success. Support a caller-supplied prior store, which can be empty. |
| Writer | Emit Archive and Stream for any admitted value. Support Compact within §7.2, including at least uncompressed Rows for data fitting that representation. Support §9.10 binding construction. Provide self-contained output with no external dependencies on request and by default. A writer need not exercise every encoding optimization. |
| Converter | Reader and Writer plus both directions of TriG 1.2, Turtle 1.2, N-Triples 1.2, N-Quads 1.2, native assets §§9.2–9.5, the typed view and binding operations §9.10 and T5 JSON and CSV §10 on their stated domains. Enforce §11. |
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
| `typed` | Identical mapping, pinned schema bytes and ordered typed value under §9.10, including distinctions such as absent, null and empty. |
| `wire` | Identical complete encoded bytes. Requires retaining or copying those bytes. |

A unit round trip is the default for repacking and for structured interchange (§10). A native RDF export requests `dataset`, and a file extraction requests `source`. If no selection is supplied where one is needed, return `E_SELECTION`. A caller MAY explicitly authorize a specified projection with losses (§11). “Lossless” without a domain is not a conformance claim.

Let `expand(Ai)` be §9's deterministically generated named graph. The **expanded** view is the union of `D` and all such graphs under their names. The **explicit** view is `D` alone. The source and the graph it generates can be accessed separately. A writer lifting an already expanded dataset MUST recompute the complete owned graphs, compare their names and contents, remove exactly those graphs and retain every remaining graph and statement. Missing, changed or additional owned facts fail with `E_OWNERSHIP`. Attaching a new source to an explicit dataset instead generates a new view. These are separate operations.

### 1.2 Draft namespaces and portability

The closed numeric asset profile p has the identifier `https://isotrip.dev/0.2/profile/` followed by `dec(p)` (§3). The revision IRI is `https://isotrip.dev/spec/0.2/`. These are identifiers. A conforming implementation MUST be able to process self-contained units without resolving them. Receipt of an identifier alone supplies no evidence of authority or support. This draft defines neither a MIME registration nor an IPFS multicodec number.

### 1.3 Revision boundary

Revision 0.2 changes the wire header, available modes, record grammar, type contracts and generated vocabulary. Readers for this revision MUST reject 0.1 as `E_VERSION`. An explicitly selected migration tool may decode the earlier revision under its own rules. It MUST retain explicit RDF identifiers unchanged unless a separately approved, reversible mapping identifies which references to rewrite, including nested terms and graph names. Generated names and profile identifiers differ between revisions. A tool MUST report references left pointing at earlier views. Never patch a header, silently reinterpret an old prior or perform a global string replacement over user data.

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
H      = 49 53 4f 54 00 02 mode 00
mode   = 00 / 01 / 02
R      = kind:octet key:U codec:octet rawLength:U stored:B
```

The magic is ASCII `ISOT`. Bytes 4 and 5 select exactly revision 0.2. Byte 6 is Archive `00`, Stream `01` or Compact `02`. R applies to Archive and Stream only. Compact uses §7.2. Byte 7 is reserved and MUST be zero. No version probing or downgrade is permitted. The `stored:B` field is `U(payload length) || payload`. The codec applies only to payload. `rawLength` counts uncompressed octets. No second stored length is inserted. A record's **extent** is the length of R from its kind through the last stored byte, including both lengths. Digests outside R are excluded.

| Kind | Name | Key | Modes |
|---|---|---|---|
| `0f` | PRIOR | 0 | A, S |
| `10` | DICT | 0 | A |
| `11` | GRAPH | 0 | A |
| `12` | GROUP | Consecutive group number starting at 1 | A |
| `13` | COLUMN | Predicate dictionary ID specified by its GROUP | A |
| `14` | PAGE | Consecutive bucket starting at 1 | A |
| `20` | RESET | Consecutive epoch number starting at 1 | S |
| `21` | BATCH | 0 | S |
| `30` | ASSET | Consecutive asset key starting at 1 | A, S |
| `31` | MAP | Next asset key | A, S |
| `32` | PART | Current MAP key | A, S |
| `33` | TABLE | Next asset key | A, S |
| `34` | TABLEPART | Current MAP key | A, S |
| `7f` | END | 0 | S |

The set is closed. Validate placement, key, extent, physical integrity, declared bounds, decoded length, payload grammar and semantic constraints. Never skip an unknown record on a complete read. A digest matching malformed data does not make it valid.

### 4.1 Compression

| Codec | Stored bytes |
|---|---|
| `00` | Exactly rawLength uncompressed bytes |
| `01` | One independent regular Zstandard frame without an external dictionary |
| `02` | One independent regular Zstandard frame using the active raw-content dictionary |

PRIOR, RESET, MAP and END MUST use `00`. PAGE, PART and TABLEPART allow only `00` or `01`. All remaining kinds accept all three, subject to the prior requirement. There is no implicit compression history across records. For `01` and `02` apply [RFC 8878] with standard magic `28 b5 2f fd`, zero unused and reserved header bits, absent Dictionary_ID field, explicit Frame_Content_Size equal to rawLength and exactly one decoded result of that length. Validate a present content checksum. Reject a skippable frame, concatenation or surplus bytes. Require the declared window to fit the receiver's stated ceiling before decompression. Codec `02` requires a nonempty active dictionary even if the frame would decompress without it.

### 4.2 Priors

```text
PRIOR.body = 00 package / 01 id:octet[32]
package    = zdict:B terms:Dictionary
id         = hash(ASCII("ISOT-P1") || package)
```

An inline package occupies the entire remaining record. For a reference, retrieve exact package bytes only from the caller's approved store keyed by the full id, recompute the id and require equality before use. No online resolution, short-hash substitution, profile execution or guessing is allowed. A missing or mismatched package fails `E_PRIOR`. The store does not persist across trust boundaries by implication. A sender MUST use external form only with specific evidence the recipient offers that id, or explicit caller instruction for a dependent artifact. The result MUST be labelled dependent and list all required ids.

The raw-content zdict is empty or 8 through 131,072 bytes. It MUST NOT start with `37 a4 30 ec`, the formatted dictionary magic. Treat it as history bytes per [RFC 8878], never as a formatted dictionary. The term prelude MAY interleave tags `00`, `05` and `07` from §5 in any order. Other tags are forbidden. Assign IDs in physical entry order. The prelude consumes the first IDs of the current table. It supplies no facts, context expansion, shapes or entailment. One prior is permitted before any regular dictionary work per archive or stream epoch. A new epoch clears both prior components. Without a prior both begin empty.

### 4.3 Adaptive writer policy

A Writer can use any permitted encoding that preserves the requested object. No adaptive choice adds a decoder tag. The additional named policy `size-v1` has these requirements.

1. Fix the caller's admissible modes, equality, dependency policy, access constraints and search budget. Record the candidates attempted and exclusions. Include an ordinary self-contained candidate whenever feasible. Within the budget, compare raw and independent Zstandard records where both are legal. For CSV compare an eligible TABLE with a complete ASSET, retaining spellings and validating both. Reject a failed trial without committing output.
2. Compare byte counts of **complete** candidates. Charge headers, lengths, directory, integrity fields, residuals, bindings, maps, empty buckets and dependencies. Price any required external package missing from the stated initial cache in full once per authorized reuse scope. Price inline bytes where transmitted. Report cold and cached costs separately. No cache assumption grants permission to use a prior.
3. Choose the least total among successful measured candidates satisfying the same constraints. For equal costs prefer fewer dependencies, then the lexicographically least complete unit as unsigned octets. If a search changes IDs, remap all dependent references including graph declarations and triple terms. Never reorder source occurrences or asset slots. For each emitted solution verify equality under the requested contract.
4. Report the policy, search budget, individual wire costs and selected dependency cost. A finite search establishes only the best of those trials. Writers optimizing access latency, CPU or another objective MUST describe their different policy explicitly if reporting optimization results.

No rANS, FSST, ALP or formatted trained-dictionary payload is assigned a wire code. A writer can prepare training history for §4.2 or use different ordering, packing and independent frame decisions. It MUST NOT label an experimental payload as a defined vector or codec.

## 5. Term tables, declarations and vectors

### 5.1 Dictionary

```text
Dictionary = n:U Term[n]
Graphs     = n:U nameId:U[n]
```

DICT and GRAPH bodies are respectively Dictionary and Graphs. A Dictionary appends terms in sequence. IDs start at 1 and advance by one per entry, including equal terms and prelude entries. The table persists across DICT records or across BATCH records in an epoch. A reference inside a term MUST resolve to an earlier entry of the current table, ruling out cycles and forward references. A reference elsewhere MUST already exist. ID 0 is legal only for the default graph in GROUP or a quad graph position, including a Compact row. A Graphs list adds named graphs without asserting triples. Each ID in it MUST be nonzero and resolve to an admitted name.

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
Records   = (Global / PAGE+) AssetUnit*
Global    = [PRIOR] DICT* GRAPH* (GROUP COLUMN+)*
D         = count:U Entry[count]
Entry     = kind:octet key:U extent:U digest:octet[32]
L         = L64(byteLength(D))
root      = hash(H || D || L || ASCII("IEND"))
digest    = hash(R)
```

Each record name denotes one R. AssetUnit expands as in §9.7. COLUMN count is fixed by its immediately preceding GROUP. The final 44 bytes are L, the 32-octet root and `IEND`. For a file of length F, the directory starts at `F − 44 − L.value`, at or after offset 8. A minimal archive is 53 bytes. Verify header, trailer, bounds and root before trusting D. The first extent starts at 8. Each next record starts at the previous start plus its extent. The list MUST tile the entire record region exactly in physical order. Each extent MUST contain one complete R whose kind and key match D. Each digest MUST match the actual R bytes. Zero entries are valid only with an empty record region.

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

A partial read MUST identify the archive root, the selected extents, their verification status and the omitted scope. It MUST NOT report a validated whole unit. Verify the directory, then each fetched digest before use. To interpret a column, also obtain the matching GROUP, the prior if present, and sufficient DICT records to establish every referenced ID and dependency. The directory does not supply dictionary ID ranges. Reconstructing those ranges can require reading all preceding dictionaries. GRAPH records and independently implied graphs matter for catalogue queries. An expanded query may also need one or more complete AssetUnits.

The directory authenticates inclusion relative to a trusted root. It does not prove that unfetched GROUP headers, omitted source graphs or secondary indexes were valid, or that a filtered result is complete. A byte-identical record may be reused by digest after verifying the new directory and its decoding context. Equal ID bytes alone do not establish equal RDF terms across archives.

### 6.4 PAGE · Outgoing statements for an IRI

An Archive MAY replace the entire global dictionary and group prefix with P consecutive PAGE records, P ≥ 1. The directory determines P. Keys MUST be exactly 1 through P in physical order, including empty buckets. Do not combine PAGE with PRIOR, DICT, GRAPH, GROUP or COLUMN. The ordinary asset suffix may follow. Use codec `00` or `01` only.

Each PAGE body is exactly one §7 BATCH.body, without RESET, R nesting, chain or END. Start with no terms. Resolve all references locally. Reset local IDs and prefix state on each page. Preserve one unit-wide blank-node scope even when a blank number occurs in different local dictionaries. Union all page datasets using the set rules of §2. Every globally empty named graph MUST be declared on page 1 only. Nonempty graph names may be declared on any page, and a quad also declares its graph.

For every stored quad the outer subject MUST be an IRI s. Let u be the unsigned big-endian integer given by the first eight octets of `hash(UTF8(s))`, with no length prefix. Its page key MUST equal `1 + (u mod P)`. Check each occurrence before set deduplication. Enforce these conditions even when different IRIs have the same bucket. Compare full terms after lookup. Blank subjects inside nested triple terms, blank graph names and blank objects retain their §2 interpretation. A writer with a blank outer subject MUST use the ordinary layout or refuse a specifically requested PAGE layout. It MUST NOT mint an IRI to fit.

A selected-page query verifies §6.3 and the bucket rule for all fetched quads and selects by exact subject IRI. Completeness for outgoing explicit quads requires a full validation of this layout tied to the same trusted root. Otherwise report a partial result even for a bucket containing no match. Neither incoming edges, quoted occurrences within terms, complete graph catalogues nor generated asset graphs are covered by one bucket. A wrong bucket, forbidden subject or misplaced empty graph declaration fails `E_PAGE`. Key gaps and mixed prefixes fail `E_ORDER`.

## 7. Stream mode

```text
Stream     = H (RESET [PRIOR] BATCH+)* AssetUnit* END
framed(R)  = R chain[i]
chain[-1]  = hash(H)
chain[i]   = hash(chain[i−1] || R)
BATCH.body = Dictionary Graphs n:U graph:V(n) subject:V(n) predicate:V(n) object:V(n)
```

Every individual record in Stream, including every MAP, part and END, is emitted as `framed(R)`. Record indices start at zero. The previous chain value is 32 raw bytes. Neither the header nor any chain value is an R. RESET and END have zero stored and raw lengths. An empty stream unit has only H and a framed END. An assets-only unit needs no RESET. There is no implicit initial epoch.

1. A RESET starts a new numbered epoch. Drop term IDs and the active prior. Retain the dataset, blank-node scope and previous chain value. At least one BATCH MUST follow before the next RESET, AssetUnit or END, allowing one intervening PRIOR immediately after RESET.
2. Validate each BATCH against a tentative state. Append new terms, then apply graph declarations. Process equal positions in its four vectors as quads in the shown order. n may be zero. Graph ID 0 selects the default. A nonzero graph declares its name. Do not reference any discarded ID. Redefining a previous blank number in this epoch recovers the same node.
3. Commit the record to the running state only after its chain value, grammar, references, counts and roles validate. After the first AssetUnit only more AssetUnits or END may follow. A MAP and all its parts form one such unit. Each is a separately chained R. The last epoch's compression dictionary, if any, remains available only for eligible records. A later binding can invalidate a provisional result.
4. END plus its valid chain value closes the unit. A complete standalone read also requires exhaustion of the input. A premature boundary, trailing data, missing batch or bad digest fails the unit. Any caller-supplied expected final commitment MUST match.

A transport chunk can split any field at any octet, including a multibyte integer, UTF-8 sequence or digest. A Reader MUST wait for more input unless the boundary is final or a violation is already decidable. Verified intermediate events are provisional with respect to the whole unit. A consumer accepting them MUST receive a distinct commit or abort and MUST NOT publish an aborted result as complete. A fatal error poisons the current unit. Do not scan for an apparent RESET inside failed input.

### 7.1 Live channels and restart

A **sequence** is an explicitly selected outer transport of zero or more complete Stream units concatenated without separators. Only a sequence receiver consumes a new H after a verified END. Each unit has a fresh table, blank scope and chain. A receiver emits one commit per verified unit, preserving unit order and empty units. It MUST NOT union them implicitly. End of input between units closes a sequence. Failure stops the sequence at the last committed boundary and aborts the current unit. An endless channel SHOULD bound each unit by a time or work budget so completed units remain consumable.

Within a unit, restart at a RESET requires the preceding verified chain, expected epoch number, blank scope, prior output and accumulated budget state from a trusted checkpoint. Without them the reader MUST replay from H or label the operation partial. RESET is neither a unit boundary nor a deletion. Inserting or deleting whole valid units in a sequence cannot be detected by their independent chains. Bind sequence identifiers, ordering and replay protection in an authenticated transport when required.

The wire contains additions and declarations. Duplicates collapse. It has no delete, patch, timestamp, arbitrary update or event-count semantics. An event requiring its own identity needs a separate unit or explicit RDF representation. Bounding the term table by emitting RESET does not bound the storage needed by an in-memory union, event history, blank-node interning or uncommitted output. A streaming reader may derive stable blank handles from scope and number and deliver events to a transactional sink.

### 7.2 Compact mode

Compact (mode `02`) carries a standalone, self-contained RDF dataset with no assets. It uses one integrity commitment, a fresh empty term table and one blank-node scope. It supports §2 in full within the following size bounds. There is no prior, R wrapper, directory, RESET or END.

```text
Compact    = H encoded:B commitment:octet[32]
commitment = hash(H || encoded)
Payload    = empty / 00 Rows / 01 BATCH.body / 02 CompressedRows / 03 CompressedBatch
Rows       = Dictionary Graphs n:U Row[n]
Row        = g:U s:U p:U o:U
CompressedRows  = rawLength:U frame
CompressedBatch = rawLength:U frame
```

In the commitment calculation, encoded includes the minimal U length of the B followed by its contents. Payload names those contents alone. The payload MUST have at most 65,536 bytes, including its selector and any internal length. The uncompressed Rows or BATCH.body MUST independently have at most 65,536 bytes. A wire value exactly at the payload ceiling has 65,579 bytes. Reject either excess with `E_LIMIT` before allocating for that length. A writer exceeding either limit MUST select a fitting alternative or refuse. It may use a different mode only if the caller offered it.

The zero-length payload denotes an empty dataset. For every nonempty payload consume one selector byte. Selector `00` carries Rows directly. Selector `01` carries the unframed BATCH body from §7. Selectors `02` and `03` carry the same respective bodies compressed as one standard codec-`01` Zstandard frame under §4.1. The frame fills the remaining payload, without an extra stored-length field. Its content size and actual decoded length MUST equal rawLength. Reject unknown selectors and invalid compressed framing with `E_CODEC`, and length disagreement with `E_LENGTH`.

Validate the dictionary and named graph declarations, then interpret each row in graph, subject, predicate, object order with exactly the reference, position and set rules of §7. Declarations can preserve empty named graphs with zero rows. A nonempty body representing an empty dataset is permitted. The mode has no state across units. Exactly exhaust the chosen body and standalone input. Verify the commitment (`E_HASH` on mismatch) before accepting a unit. A truncated field fails with `E_EOF` and surplus bytes fail with `E_TRAILING`. No prefix may commit. A Compact unit is not a Stream sequence member. Grouping multiple units or replacing their commitments requires a separately defined outer protocol.

## 8. Transcoding and physical identity

An Archive-to-Stream writer MUST preserve graph existence even when a name has no quads. It MAY issue terms and graph declarations in zero-row batches. It MUST reintroduce any referenced terms after each reset in dependency order, remapping IDs and maintaining blank numbers or one consistent renaming. A Stream-to-Archive writer resolves each epoch's references before releasing it, retains every graph declaration, interns terms under dataset equality and emits groups or eligible pages followed by assets. This operation can require spooling or multiple passes.

On all paths, preserve the asset sequence and every source byte, and regenerate physical digests. If prior dependencies are removed, materialize every required term and recompress any dependent frame. Do not copy references against a new dictionary without verifying their bindings. A successful `unit` transcode satisfies §1.1 even when its record hashes differ.

When transcoding from PAGE, resolve local IDs before discarding a page. Repacking any physical asset layout preserves one logical source at the same key, all binding bytes and all generated identifiers. Compact can be converted to either larger mode. Conversion to Compact requires zero assets and a fitting body. Reject assets with `E_LOSS` and an oversize result with `E_LIMIT`. Preserve the dataset-wide blank scope and graph declarations across all three modes.

When reporting identity, distinguish these values explicitly.

| Identifier | Octets committed |
|---|---|
| `source-sha256` | Entire reconstructed source, excluding lengths and wrappers |
| `prior-id` | §4.2 domain string and package |
| `record-sha256` | R alone, excluding its directory entry and chain |
| `archive-root` | §6.1 root inputs |
| `stream-final` | Final chain through END |
| `compact-commitment` | Header and complete B field in §7.2 |
| `file-sha256` | The entire standalone encoded file |

A digest supplied only by the same input checks consistency. External trust requires a separately authenticated commitment or trusted channel. No signer, trust policy, encryption, semantic RDF digest, CID allocation or validity of embedded statements follows from a digest.

## 9. Source assets and generated RDF

```text
ASSET.body = profile:octet media:T source:B
```

Profile codes outside `00` through `04` fail `E_PROFILE`. Source is the exact sequence of bytes, including any original terminator. Media MUST match the entire ASCII pattern `[a-z0-9][a-z0-9.+_-]*/[a-z0-9][a-z0-9.+_-]*` with no parameters. The media string alone selects no program. A Reader MUST validate the chosen profile before full success. It MAY generate statements lazily if it enforces identical validation, ownership and work limits. One logical asset may occupy multiple physical records under §9.7. Remote blob substitution is forbidden. An ASSET is the only physical representation of profile 04.

### 9.1 Common graph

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

For profile p let `Fₚ(key, media, bytes)` be the complete graph defined by §§9.1–9.5 and §9.10 for that profile. The storage optimization replaces precisely this graph with its generating asset. A writer presented with graph plus witness MUST verify §1.1 before eliding any facts. A Reader regenerates `Fₚ` and joins it to the overlay by exact RDF identifiers. If source is unavailable, a digest, rendered text or a similar graph cannot satisfy extraction. A matching source hash alone cannot validate a supplied graph. Generated assertions MUST be regenerated and checked when importing an asserted expansion.

The recovery law is `extract(lift(bytes, overlay), key) = bytes`, accompanied by equality of the explicit overlay and regenerated graph under the declared mapping. A stored original is an admissible recovery witness. The claim is about an unedited unit. It does not license reversing an arbitrary change to its view.

### 9.7 MAP, PART and TABLEPART · Independent source chunks

```text
AssetUnit = ASSET / TABLE / (MAP (PART / TABLEPART)+)
MAP.body  = profile:octet media:T layout:octet sourceBytes:U digest:octet[32]
            width:U count:U PartSpec[count]
PartSpec  = size:U items:U
PART.body = octet[size]
TABLEPART.body = TABLE.body
```

The top-level records ASSET, TABLE and MAP each take the next asset key, starting at 1. A MAP MUST be immediately followed by exactly count parts in manifest order, without other records. Each part repeats that MAP's key. No other part occurrence is legal. A MAP with no parts or a part with zero reconstructed bytes is invalid. For an empty source use ASSET or an eligible TABLE. Profile 04 requires ASSET. MAP admits profiles 00–03 with their original media restrictions.

MAP is uncompressed. Decode each part independently without a prior. PART supplies its uncompressed body verbatim. TABLEPART uses all of §9.8, including its local source length and digest. It contributes the reconstructed CSV bytes. It is allowed only in layout `01`. Parts may mix these two encodings there. Check each resulting size against its PartSpec and require their sum to equal sourceBytes. Concatenate without separators, verify SHA-256 against digest, then validate the complete profile. Implementations MAY do this incrementally. Both part and aggregate counts require checked arithmetic. Source length, sum of items and all prefix sums MUST fit U.

| Layout | Permitted profile and metadata | Mandatory boundary and count checks |
|---|---|---|
| `00` | Any admitted MAP profile. width and each items are zero | Arbitrary source byte slices, including cuts inside UTF-8, escapes, quoted fields and CRLF. Apply text parsing to the reassembled stream. |
| `01` | CSV 02. width is positive | Each part contains exactly items > 0 complete §9.4 records of that width. Every nonfinal part ends at a record terminator outside quotes. A part-local opening U+FEFF after the start of the source is ordinary content in PART. TABLEPART independently satisfies §9.4. |
| `02` | Lines 03. width is zero | Each part contains exactly items > 0 complete §9.5 slices. Every nonfinal part ends immediately after LF. |

The address of byte offset x lies in the unique half-open interval of cumulative sizes containing x. For layout 01 or 02, use cumulative item counts the same way for a global row or line ordinal. Local indices subtract the preceding total. A cell additionally requires a column ordinal below width. To obtain a span [x,y), verify 0 ≤ x ≤ y ≤ sourceBytes, retrieve precisely the intersecting parts as needed, and trim to the selected bytes. Empty spans return no bytes. A text API MUST check requested Unicode boundaries. The graph always uses the complete asset digest and global indices and offsets. No graph or new asset key is generated for a part. Never reset a document's identity at a chunk boundary.

For Archive partial access follow §6.3. Validate the header, directory, MAP and chosen parts, including directory adjacency, kinds and keys, size and item ranges, codec, record digests and local grammar where defined. A raw span alone confers no text, row, type or document validity. Without a prior full validation of the same committed archive, cumulative counts, placement and the claimed whole-source digest remain assertions by the writer. Disclose those dependencies and the omitted parts. A Stream chain supplies no independent random access.

Misplaced, missing, extra or wrongly keyed records fail `E_ORDER`. Layout, boundary, length-sum, width and item-count violations fail `E_MAP`. A wrong digest fails `E_HASH`. Preserve more specific primitive, table and complete-source errors.

### 9.8 TABLE · Reversible CSV columns

TABLE (kind `33`) represents one asset with implicit profile `02` and media `text/csv`. It consumes exactly one ordinary asset key and may replace an ASSET in either Archive or Stream. Apply the enclosing record codec once to the entire body. No profile octet, media string or second copy of the CSV follows.

```text
TABLE.body = sourceBytes:U digest:octet[32] n:U m:U endings:octet[n] columns:B[m]
Column     = quoted:octet[ceil(n/8)] Values
Values     = 00 T[n] / 01 Fixed / 02 Fixed
Fixed      = scale:octet width:octet codes:U[n] count:U Override[count]
Override   = row:U spelling:T
```

Each column B contains exactly one Column in left-to-right order. Its values run top to bottom. Row count n and column count m MUST both be zero or both positive. Check dimensions, their product, reconstructed bytes and expansion against limits before committing resources. Each ending is `01` for LF or `02` for CRLF. Only the final row MAY use `00` for no ending. Bit `i mod 8` of quoted byte `floor(i/8)` flags row i, least significant bit first. Unused high bits MUST be zero.

- `00` stores the decoded string of every field directly.
- For `01` and `02`, decode each U as a signed 64-bit integer using the zigzag rule of §5.1 tag `06`. For `01`, these integers are coefficients. For `02`, each integer is the difference from the preceding coefficient, starting from zero. Each addition MUST fit signed 64 bits. No wrap or saturation is allowed.
- The scale s is 0 through 18 and minimum integral width w is 1 through 255. A coefficient c represents exactly `c × 10^(−s)`. Predict a string by padding the decimal digits of the magnitude of c with leading zeroes to at least w + s digits. For positive s insert a full stop before the last s digits. Prefix a minus sign only for negative c. Compute the magnitude of the minimum signed value without signed overflow.
- Require at most n overrides in strictly increasing zero-based row order within bounds. Each spelling MUST differ from its prediction, match the entire ASCII pattern `[+-]?[0-9]+(?:\.[0-9]+)?` and equal the same numeric value exactly. Compare in decimal without rounding. Use that spelling as the decoded field. For example, coefficient 120 at scale 2 and width 1 predicts `1.20`. The spelling `+01.2` is valid, `1.21` is invalid.

Reconstruct each field in UTF-8. A flagged field doubles internal double quotes and encloses the result in double quotes. An unflagged field MUST exclude double quote, comma, CR and LF. Join fields with one comma and append the exact ending per row. Require the whole result to match sourceBytes and the SHA-256 digest, then require §9.4 parsing to reproduce the same dimensions and strings. In particular, zero bytes cannot represent one unquoted empty field in an unterminated row. The generated graph and T5 asset row use the reconstructed source exactly as for ASSET.

Use `E_TABLE` for malformed dimensions, endings, flags, column tags, numeric fields, overrides, coefficient overflow and illegal unquoted fields. Primitive encoding and limit errors retain their usual codes. Use `E_LENGTH` for source length disagreement, `E_HASH` for digest mismatch and `E_PROFILE` for CSV admission or reparse failure.

Numeric columns are a storage choice. A physical coefficient conveys no authority to change a cell's RDF datatype, interpret an identifier as a measurement, treat a first row as a header or infer nulls. Use text for a column whose values cannot all be represented exactly. Empty strings, the literal text `null` and the text `NULL` remain distinct as specified by §9.4. A column length permits skipping other columns **after** decoding its enclosing record. A selected column alone cannot establish full source recovery.

### 9.9 Persistent anchors across revisions

The additional route `anchor-v1` produces an ordinary named RDF graph in D. It compares two complete, validated assets in distinct slots of one unit. The caller MUST authorize their order, common document IRI d, identical profile p, consistent field meanings including any §9.10 declarations and a policy ensuring that a record key K and generation J together never identify different entities within d. Reassigning K requires a fresh J. The graph alone cannot establish this promise. Absent authorization, inconsistent bindings, unsupported shapes or a graph inconsistent with recomputation fail the route with `E_ANCHOR`. Ordinary unit readers transport such graphs as explicit RDF without acting on them.

| Profile | Admitted structure and target | Equality witness |
|---|---|---|
| 02 | CSV with at least three fields per row. K, J and target are fields 0, 1 and 2. | Complete ordered sequence of decoded field strings |
| 01 | JSON array of flat objects, all member values scalar. K and J are `id` and `generation`. Target is the `value` member's value node. | Ordered sequence of decoded member names, kinds and §9.3 scalar values, with null distinct from any string |

K and J MUST be nonempty strings for an eligible row. Compare scalar sequences exactly. A duplicate JSON member name marks that row ambiguous. Missing or invalid identifiers or missing target mark it unresolved unless ambiguous. Index every nonempty string K in each row, including all duplicate `id` occurrences, counting a row once per K. A prior row with either defect or a nonunique K is ineligible. Report its ordinal and emit no anchor for it.

Use `base = https://isotrip.dev/0.2/`. Let a and c be the prior and next §9.1 asset IRIs. Use §3 length-prefixed strings and a single profile octet. Concatenation inside a digest joins bytes. Outside, it joins strings.

```text
A = base || "anchor/" || hex(hash(ASCII("ISOT-A1") || T(d) || p || T(K) || T(J)))
W = base || "comparison/" || hex(hash(ASCII("ISOT-C1") || T(d) || p || T(a) || T(c)))
```

In graph W assert `(W, document, d)`, `(W, priorAsset, a)` and `(W, nextAsset, c)` with IRI objects, using §9.1 predicates. For each eligible prior row assert `(A, priorOccurrence, oldTargetIRI)` and `(A, outcome, resultString)`. Use the first applicable outcome.

1. No next row with K gives `unresolved` if any next row lacks a usable key, otherwise `absent`.
2. Multiple next rows with K or an ambiguous candidate give `ambiguous`.
3. An unresolved candidate gives `unresolved`.
4. Different J gives `replaced`. Different witnesses with equal J give `changed`.
5. Otherwise use `unchanged` and add `(A, nextOccurrence, newTargetIRI)` only here.

Use the target IRIs from §§9.3–9.4 and string literals for outcomes. This exhausts W. On construction, require W to be unused or already exactly equal to the recomputed graph. Never merge unrelated content into it. Recompute the whole graph before using it. Retain existing assertions on their original occurrences. No outcome authorizes copying a review, equating RDF nodes or redirecting an existing claim. A is stable across record moves and value edits. W records evidence specific to this ordered pair of assets.

### 9.10 Profile 04 · Strong General-Purpose Datatype binding

**Scope.** The mapping ID is `https://isotrip.dev/0.2/gpd-2007-v1`. Its token is `gpd-2007-v1`. Its reference is ISO/IEC 11404:2007, edition 2 [GPD]. It separates the value domain, the structure of a value and the carrier representation. The notation below belongs to isotrip. The target is an indirect mapping in the sense of §4.2 and clause 11 of [GPD]. Passing this profile alone establishes conformance only to this isotrip profile. No general GPD declaration parser, new ISO encoding, or support for any later edition is implied.

A Reader MUST implement and validate every case below before committing any containing unit. Writers MUST support construction and validation of a binding for each admitted type. Converters and Web MUST also provide both directions of `gpd-values` (§9.10.4). Plain JSON, CSV and RDF remain legal without such a declaration. A type-dependent request MUST specify a binding or supply schema text and source for constructing one. A missing, conflicting, stale or unsupported contract MUST fail. An application MUST NOT use packing tags, field names, the apparent spelling of a number or assertions in unrelated graphs as an implicit type authority.

#### 9.10.1 Binding bytes, scope and authority

A binding is a separate ASSET at key b, profile `04`, media `application/json`. Its source is a UTF-8 JSON array of exactly six strings under §9.3 lexical rules. The fields in order are as follows.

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

In addition to §9.1, emit exactly five statements on the binding asset IRI in its own view. Predicate `binds` points to the IRI of asset k, `mapping` to the mapping IRI above, `sourceProfile` to the numeric profile as an integer, `schemaHash` to field 4 as a string and `schema` to S as a string. Do not change the target's generated facts. Field ordinals and JSON value locations still refer to §§9.3–9.4. T5 carries both complete A rows. An unadorned source extraction recovers neither the binding nor its authority.

#### 9.10.2 Type expressions and atoms

Use nonempty JSON arrays of the exact shapes shown. Words in quotes are fixed strings. Other names denote arguments. No other items, maps, bare numbers or nulls occur in the schema. Parameters L and H are canonical decimal integer **strings** matching `(?:0|-?[1-9][0-9]*)`, L ≤ H. f is a `dec` string in 0 through 38. Names and labels are nonempty Unicode scalar strings, pairwise distinct within each list by scalar equality. Comparisons and regular expressions below consume whole fields. No trimming, normalization, locale, best-fit conversion, overflow, wrap, clamping or rounding is permitted.

An input value is a native JSON node or a decoded CSV field. A JSON number is tested on its exact token. JSON inputs for `integer`, `range` and `scaled` MUST be numbers. A Boolean MUST be a JSON Boolean. All other atoms MUST be JSON strings. CSV uses the indicated lexical forms as strings. Tree refers to the typed result in §9.10.4. “Decimal integer” in a tree means a canonical string as for L and H. Tree strings are decoded JSON strings, never JSON binary floating-point numbers.

| Expression | GPD correspondence and admitted input | Tree value |
|---|---|---|
| `["boolean"]` | Boolean. CSV permits only `true` and `false` | JSON Boolean |
| `["integer"]` | Integer, mathematically unbounded. `[+-]?[0-9]+` | Decimal integer |
| `["range",L,H]` | Inclusive Integer range. Same grammar, L ≤ value ≤ H | Decimal integer |
| `["scaled",f,L,H]` | Scaled with radix 10, factor f and range restricted by coefficient. `[+-]?[0-9]+(?:\.[0-9]+)?` and c = input × 10^f an integer in [L,H] | Decimal integer c |
| `["rational"]` | Rational. `[+-]?[0-9]+/[0-9]+` with positive denominator | Reduced numerator, slash, positive denominator, both canonical. Zero is `0/1` |
| `["text"]` | CharacterString over Unicode scalar values. No collation applied. Empty allowed | Identical scalar sequence |
| `["enum",label,…]` | One or more unordered state labels. Exact membership | Matching label |
| `["octets"]` | OctetString. Canonical padded Base64 including zero pad bits as in §10.2 | Same Base64. Equality is octet equality |
| `["utc"]` | Restricted Date-and-Time. Proleptic Gregorian, years 0001–9999, UTC, second precision | Identical valid string `YYYY-MM-DDThh:mm:ssZ` |

For `utc` require zero-padded ASCII fields, valid day of month including the Gregorian leap-year rule, hours 00–23, minutes and seconds 00–59. Reject offsets, leap seconds, abbreviated dates and fractions. For scaled values multiply exactly in base ten. Surplus zeroes after the declared scale are harmless. Nonzero surplus digits fail. An exponent token fails even when mathematically integral. The JSON grammar rules out a leading plus and redundant integral zeroes in numeric tokens. Negative zero has one mathematical zero value here. Preserve a negative zero spelling through source recovery.

#### 9.10.3 Constructors and native bindings

| Expression | JSON domain | Tree representation |
|---|---|---|
| `["sequence",T]` | Array of zero or more T in order, repetitions retained | Array of corresponding trees in order |
| `["record",[name,mode,T],…]` | Object with only declared members. At least one declaration. Mode `"!"` requires one occurrence, `"?"` permits zero or one | Array in schema order. Each slot is `[]` if absent or `[tree]` if present |
| `["choice",[label,T],…]` | At least one declaration. A two-element array containing a declared label string and a value of that alternative | Two-element array of label and corresponding tree |
| `["nullable",T]` | Null or T. T MUST NOT itself be nullable | Null or the T tree |

Reject any duplicate decoded JSON member name under this mapping, including aliases via escapes. Record order in the source is a property of the original JSON. The tree orders by declaration. `[]`, `[null]` and `[""]` as record slots denote absence, present null and present empty text respectively. Missing and null each have their own discriminant. Constructors are finite, acyclic and fully expanded. A required component may itself carry a nullable type. No default field values exist.

A CSV schema MUST be a sequence of records, all fields required and atomic. Map column j to declaration j. Every row MUST have exactly the declared width. A zero-byte file produces an empty sequence. No row is skipped. The schema supplies the types of columns even for an empty sequence. An empty field has no special null meaning. A quoted numeric field undergoes the same lexical check as an unquoted field. A CSV header with nonnumeric labels prevents a numeric schema covering those fields even if its physical encoding uses a separate header part. Selecting a derived headerless table requires an explicit new source and mapping.

#### 9.10.4 Bidirectional typed view

Use route `gpd-values`, scope `asset/k` with its binding, equality `typed`. Output one UTF-8 JSON array `["gpd-2007-v1",schemaHash,S,tree]` without a BOM. Writers avoid insignificant outer whitespace. Readers accept JSON whitespace. Check the exact pin and recursively validate all fields including canonical tree spellings. Compare the mapping token, exact S and typed tree. Verify the pin even when S is already known. Two equal values under different declarations do not satisfy `typed`. A matching pin alone does not establish tree equality. Apply a numeric digit limit separately to each schema bound, input number, scaled coefficient, rational numerator and rational denominator before reduction. Count all digits including leading and trailing zeroes, excluding signs and punctuation. Apply it again to a rendered representative before committing an inverse.

On inverse, produce a new profile 01 JSON asset at key 1 and its profile 04 binding at key 2. Emit object members in declaration order, omit absent fields, remove record slot wrappers and reconstruct arrays and choices recursively. Emit integer and range strings as their number tokens. Render a scaled coefficient with exactly f fractional digits, padding a leading integral zero as needed. Render zero with no sign. Emit Boolean and null directly and all other atoms as strings. Use UTF-8 without BOM. Preserve S exactly in the new binding. Check that reapplication yields the original typed view. When given a CSV-origin tree, this inverse still produces a JSON representative. A request for original syntax, order, source medium, overlay, certification evidence or exact bytes requires the original unit or an independently verified complement.

For example, with `["scaled","2","-999999","999999"]` the CSV spellings `+01.2` and `1.20` map to `"120"` and re-emit as JSON `1.20`. With `["text"]` the strings `0011` and `11` remain distinct. A binding for station data can use the following S.

```json
["sequence",["record",["station","!",["text"]],["utc","!",["utc"]],["temperature_c","!",["scaled","2","-999999","999999"]],["humidity_pct","!",["range","0","100"]],["site","!",["enum","north, exposed","south, sheltered"]]]]
```

For the single line above, excluding the final newline, the schema hash is `464a622af2d176fecb18a1a93161f850b21d8a2b7e6b3c8b6f81a4b6119bef67`.

#### 9.10.5 Mapping statement and limits

For [GPD] clause 11, **outward** maps an isotrip typed value to its indicated GPD domain. **Inward** maps a member of that domain to the typed value for a supplied declaration. Both directions are required for every instance above within declared resource limits. The internal datatype includes S and its path in S. Fix these before mapping. The outward function interprets the tree by the tables. Inward uses the unique reduced, canonical or structural tree shown there. Reverse-inward is defined on that image only. Distinct declarations can project to the same mathematical value. Retaining the declaration is required for reverse type identity. The source-to-tree projection is generally many-to-one.

- For Integer, ranges, Scaled and Rational, use exact mathematical equality and numerical order. Characterizing comparisons and arithmetic are interpreted in the corresponding mathematical domain. Respect range, scale and partiality of operations. No implicit rounding operation is authorized at this boundary. Unbounded integer and rational domains are countably infinite. The two bounded coefficient domains contain H − L + 1 members.
- Boolean has two values. State cardinality is the number of labels. Text and octets are finite sequences with equality and indexing by their respective components. Both sequence spaces are countably infinite. UTC values have chronological order and finite cardinality given by valid days times 86,400. This binding introduces no host-specific ordering on labels, strings or composite values.
- Use Record for named fields, Sequence for ordered collections and discriminated Choice for alternatives. Model optional membership by a two-alternative choice of absent or payload, and nullability by a separate choice of null or payload. Each empty alternative has one value. Preserve construction, discrimination, selection, membership, length and indexed access as applicable. Record cardinality is the product of field cardinalities including the absent cases. Choice cardinality is the sum of alternatives. Equality is componentwise including discriminants and multiplicity. Composite values are exact and nonnumeric.
- Apply no other inward or outward mapping for any clause 8 or 10 type, generator, parameter range or extension outside these correspondences. In particular, approximate Real, Complex, object references, general temporal precision, sets, bags and multidimensional arrays have no automatic mapping. A binary64 bit pattern can be preserved as octets only under an explicit bytes contract. It acquires no Real semantics by that operation. Language tags, directions and unknown RDF datatype IRIs remain under §2. A JSON number is never by itself evidence for a GPD Real declaration.

A further typed bridge MUST publish its edition, type identity and parameters, direction, operations, representable domain, preserved equality and order, bounds, cardinality, exactness, numeric character, mandatory components, exceptions and recovery witnesses. Distinguish total support for a type from successful checking of one instance. A bare int64 field cannot carry the full unsigned 64-bit domain. A bare binary64 number cannot carry arbitrary integer distinctions. Check actual representability and require an inverse preserving the declaration for `typed`. An explicitly authorized weaker result is a separate `view`. It MUST list changed types, values and lexical evidence individually. The profile contains no unit-of-measure conversion or assumption about business semantics.

Use `E_SCHEMA` for invalid contract structure, unknown editions or invalid type expressions, `E_BIND` for missing or conflicting associations, wrong pins or source mismatches and `E_TYPE` for domain, lexical or tree violations. Preserve underlying profile syntax failures and `E_LIMIT`. Do not downgrade an invalid contract to an opaque asset. A typed partial selection cannot imply whole-binding validation until the full binding and source have been validated for that exact commitment.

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

Declare **every** named graph in D exactly once, including graphs with quads. Default has no G row. Each nonempty Q graph MUST be declared. Emit each explicit quad once. Reject duplicate G or Q rows under decoded RDF equality. Ordering within G and within Q has no semantic effect. Asset rows MUST be in consecutive key order starting at 1. Use [RFC 4648] §4 with zero pad bits and no whitespace. The empty source has empty Base64. Enforce §9 on decode, including all pin and value checks after reconstructing the asset list. Do not emit generated view graphs as G or Q rows. An empty table denotes the empty unit. Failure of this mapping is `E_TABLE` or the more specific applicable error.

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
| `t5-xml` | UTF-8 XML 1.0. Root `table`, children `row`, each with five `field` children in order, all in `https://isotrip.dev/0.2/t5`. Each field contains canonical standard padded Base64 of its UTF-8 string bytes, empty for empty. Ignore element-only XML whitespace between child elements. No DTD, processing instructions, extra attributes except namespace declarations, comments, nested field markup or external resources. |

Only T5 JSON and CSV are required of all Converters. Additional binding claims are bidirectional unless explicitly designated read-only or write-only. XML encodes each field separately so that XML scalar restrictions and line-ending processing do not alter strings. For tabular stores without a stable row order, preserve an external ordinal and restore order before exporting a T5 table. No sixth field is part of T5.

### 10.4 Native table projection

The distinct route `csv-matrix` maps a §9.4 asset to the ordered rectangular sequence of its decoded strings. Equality is the pair of dimensions and every ordered cell string. To serialize a matrix to a new CSV quote every field, double internal quotes and end each row with CRLF. Zero rows imply zero columns. To serialize it as native JSON use an array of arrays of strings. Its inverse rejects nulls, ragged or zero-width nonempty matrices and non-string cells. No header or inferred types are added. These routes can promise `view` equality. A caller asking for the original CSV bytes must use extraction or retain the unit.

The optional `matrix-arrow` route represents that same matrix by non-nullable Arrow Utf8 fields named `c0`, `c1`, … in order. RecordBatch boundaries carry no meaning. For empty input use an empty schema and no batches. Require lossless reconstruction of the same matrix. Refuse overlength cells or unsupported empty schemas. Neither this profile nor T5 implies that any user-supplied Parquet file has an unambiguous RDF mapping.

## 11. Conversion protocol

### 11.1 Planning and refusal

A conversion request identifies an input format and edition, a target format and edition, requested equality, selected scope, effective base where applicable, authorized mappings and a bounded set of approved dependency IDs. The implementation MUST check the whole selected object for features relevant to the target, including features discovered late. It MAY stage output or prove representability incrementally. It MUST NOT commit output before checking the complete route.

1. Identify the source contract. Interpret RDF syntax as a dataset, a native document as a selected §9 asset, a T5 binding as a unit, a matrix only under §10.4 and `gpd-values` under §9.10.4. Generic JSON never implies JSON-LD.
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

For repacking and T5, use `unit` scope and equality. For graph and dataset imports into an otherwise empty unit use `explicit` and `dataset`. Native RDF export accepts `explicit` or `expanded` with `dataset`. Native file import creates an empty explicit dataset and one asset at key 1, using the caller-selected profile 00–03 and media. Profile 04 can be appended only to a unit with an eligible earlier target. A typed view import builds the pair in §9.10.4. Its scope identifies the new target and it promises `typed` equality. The standalone native import and extraction guarantee is `source` with scope `asset/1` or the actual selected extraction key. An application assembling multiple inputs MUST provide their asset order and a scope policy for blank nodes. For the matrix route, use the selected asset key and identify `csv-matrix` as the mapping and `view` as the equality.

Reject an unavailable asset, conflicting direction or unspecified required choice. When requesting a projection from a richer object, distinguish explicitly selecting an existing component from discarding unrepresentable distinctions inside that component. For example, extracting one asset is a selection. Exporting only one named graph in reply to a request for the entire dataset is a loss.

### 11.4 Observable result

Each operation returns a machine-readable report. Required fields have the following types. Identifiers are exact strings. Counts and offsets use decimal strings in JSON, avoiding 53-bit rounding. Optional values that are unknown use null, never zero by assumption.

```json
{
  "revision":"0.2",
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

When any bindings are offered or required, include a `types` array containing one object per binding in target key order with `asset` (decimal key), `mapping` (full IRI), `schemaHash`, `sourceHash`, `pin` (`external` or `embedded`), `check` (`validated`, `failed` or `pending`) and `coverage` (`instance` or `domain`). Use null for unavailable values on failure. `domain` requires published evidence for the full declared domain. Report the first failing path in `path` as an array of zero-based ordinal strings when known, starting at the root. Use source order for sequences, declaration order for record fields and alternatives, and no step for wrappers. Use an empty array for the root. Omit the field when unknown or inapplicable. Include the features `declared-type`, `value`, `presence`, `precision` and `ordering` where applicable. A successful untyped extraction explicitly omits the declaration. A typed-to-native projection losing the declaration cannot claim `typed` even when all sample numbers fit.

The following successful report is for the kit's annotated station Archive exported to the typed view, with the separately supplied schema pin. The review lies outside the selected scope. The commitment covers the typed output file.

```json
{
  "revision": "0.2",
  "from": "itp-a",
  "to": "gpd-values",
  "scope": "asset/1",
  "requested": "typed",
  "achieved": "typed",
  "status": "committed",
  "losses": [],
  "dependencies": [],
  "commitment": "file-sha256:74fe65d8a3b983091e006c53fe0abe2effcbe5ce8506043f100786d261816515",
  "error": null,
  "types": [
    {
      "asset": "1",
      "mapping": "https://isotrip.dev/0.2/gpd-2007-v1",
      "schemaHash": "464a622af2d176fecb18a1a93161f850b21d8a2b7e6b3c8b6f81a4b6119bef67",
      "sourceHash": "3d02b51a5883f71c0dae5c56dbd430d8f674a287a1373521a960a766d8526878",
      "pin": "external",
      "check": "validated",
      "coverage": "instance"
    }
  ]
}
```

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

- `Capabilities` contains revision, roles, route records with `from`, `to`, `scope` and `equalities`, offered prior IDs and limits. `RequestSpec` uses the §11 report's `from`, `to`, `scope` and `requested` plus optional `base`, supplied dependency bytes indexed by id, expected schema pins indexed by target key, permitted projections and limits. Scope is `unit`, `explicit`, `expanded`, `asset/<key>` or a declared view profile. A caller can lower limits. An unsupported route or requested elevation of host limits fails before output.
- Required role tokens are `reader`, `writer`, `converter` and `web` for a Web implementation. Required format tokens are `itp-a`, `itp-s`, `itp-c`, `gpd-values`, `trig12`, `turtle12`, `ntriples12`, `nquads12`, `t5-json`, `t5-csv` and `asset-00` through `asset-03`. Include media for native assets. List profile `04` as a binding operation on an existing unit with its mapping ID and edition. Advertise both unit directions for each required format on its admitted domain. A route may compose through a unit. No Cartesian product of native formats is presumed.
- `inspect` validates one unit in full and returns a report including mode, source keys, distinct graph and quad counts if computed, presence of triple terms and directions, external dependencies and the applicable root, final chain or Compact commitment and a §11.4 binding report. A successful inspection uses the input format as output format, scope `unit` and achieved `unit`. It emits no encoded output. Report unknown counts as null.
- Run parsing and compression off the main UI thread in a dedicated Worker or equivalent isolated worker. The unit decoder and encoder MUST execute in Wasm. The required path MUST operate without server upload, cross-origin isolation, shared memory, SIMD or stack-switching requirements. Capabilities MAY describe accelerated builds. Results MUST agree across builds.
- Accept arbitrary chunks. Await each sink write before issuing another. Limit outstanding input and output. The sink owns a stable copy or a lease lasting through resolution of `write`. Reacquire Wasm memory views after growth. Use checked 64-bit values or BigInt for IDs, byte counts and offsets. Check bounds before conversion to a local index. Never route a U through an imprecise Number. Tokenize native numbers before host coercion. Use exact digit or integer operations on coefficients and pins. Do not load a JSON object into a key-overwriting map before duplicate checks.
- `write` stages only. `commit` makes the staged result visible atomically or rejects with no publication. Call it once only after all validation and successful writes. On failure before a successful commit, stop reading and writing, cancel upstream, call `abort` once and discard tentative state. A failed commit requires abort. A successful commit is terminal. Serialize cancellation with the commit decision. No further output follows either terminal event.
- Check cancellation between bounded work quanta, including during decompression and profile expansion. Return `E_CANCEL` for cancellation before commit. A failed read, write, commit or disposal is `E_IO`, preserving the original cause when available. A Wasm trap aborts the unit and requires clean state before reuse.

### 12.1 Resources and data handling

Publish limits for stored bytes, raw bytes per record and per unit, Zstandard window, directory length, record count, active term count and expanded term bytes, vector length, emitted row and graph events, triple depth, asset count and bytes, document nesting, MAP parts, matrix cells, page count, schema bytes, constructor depth, numeric digits, typed nodes, generated statements, output bytes and total working memory. Enforce limits on all paths, including zero-width vectors, repeated prefixes and nested references. Count repeated events before set deduplication. Check cancellation even if no output results.

A reproducible **W64 test configuration** uses 64 MiB maximum Wasm linear memory, 64 MiB stored input per unit, 8 MiB raw per record, 64 MiB cumulative raw, 8 MiB Zstandard window, 4 MiB directory, 65,536 records, 65,536 active terms, 16 MiB expanded term bytes per table, 1,048,576 entries per vector, 1,048,576 total quad and graph events, depth 64 for triple terms and documents, 64 assets of at most 4 MiB each and 16 MiB combined, 1,048,576 generated statements and 128 MiB staged output. For W64 also bound pages and parts to the record limit, matrix cells and typed nodes to 1,048,576 each, schema UTF-8 to 1 MiB, constructor depth to 64 and each numeric component to 1,024 digits. Count the root as depth one. Charge all selected union events across page and epoch resets. One MiB is 1,048,576 bytes. Count expanded term bytes as UTF-8 bytes of each full IRI or literal component, including datatype, tag and direction, eight bytes per blank number and the recursive sum of components for a triple term, charged once per entry. Document nesting counts open containers. Triple depth counts triple constructors along a path. These are ceilings, not preallocation targets. The configuration is a named test condition. Report additional host memory, worker transfer buffers, peak allocation and any earlier refusal. Claims MUST NOT imply every combination fits in 64 MiB.

Treat input as untrusted data. No IRI, media type, profile, context, HTML, Markdown or embedded Wasm triggers code execution, rendering, ambient file access or network access. The default resolver uses only inputs explicitly supplied for the operation. Reject or disable external entities and remote loaders. Restrict prior reuse to the authorized context. Do not decompress into unchecked sizes or expose content through diagnostic logs. Explicitly requested range reads are a host operation under §13.

## 13. Transport and ecosystem bindings

### 13.1 HTTP and local files

Use `application/octet-stream` for unregistered deployments by agreement. The suggested suffix is `.itp` for all standalone modes. A filename, HTTP header or asset media type never overrides the parsed header. An explicit mode mismatch is `E_MODE`. A sequence endpoint MUST be agreed separately, including its unit count or open-ended status.

On HTTP endpoints implementing this draft's negotiation, use `Isotrip-Mode: archive`, `Isotrip-Mode: stream` or `Isotrip-Mode: compact` to select one standalone mode. Absence requests the sender's self-contained default. The response MUST identify the selected mode. An unsupported requested mode yields 406. The optional request field `Isotrip-Priors` is a comma-separated list of 64-character lowercase hex ids with optional surrounding spaces or horizontal tabs per element. Absence permits no external dependencies. Reject malformed lists with 400. A server MAY choose a self-contained encoding regardless of that list. It MUST NOT select an unoffered external dependency. Use `Vary: Isotrip-Mode, Isotrip-Priors` for shared cacheable negotiated responses, adding other selecting fields as applicable. The field names and values are experimental bilateral conventions.

For archive range access use a representation whose byte ranges map to the encoded archive without additional content coding. Retrieve the header, final 44 bytes and directory before deriving other ranges. Verify returned status, Content-Range and complete length. Bind requests to one immutable version with a strong validator, a trusted root plus consistent length and verified extents, or both. Never splice different representations. If a Range request yields a full representation, treat it as a fresh full read within bounds or refuse. A browser host must be able to read the necessary response headers under its origin policy. Partial results obey §6.3.

### 13.2 GMEOW-GTS v2

Two distinct additional routes are defined against the exact GTS draft cited in §16.

- **`gts-blob`** stores the entire standalone unit as a GTS P4 blob, or reconstructs the same octet string by its P4 chunk and recipe rules. Select the qualified name explicitly. Verify GTS reconstruction, then validate the extracted unit independently. A reference-dependent unit needs the same external prior store. This route may claim `wire` equality for those extracted bytes. Do not infer a new GTS kind, registry number, execution grant or implicit decoder from media.
- **`gts-rdf`** takes an explicit `visible` or `whole` selection and the P3 §10a projection `rdf(F,v) = (Q,G0)`. Validate projected text and terms for §2. Transfer the quads with graph position reordered as required and declare every graph in G0. Map blank identity consistently. Compare tags under RDF 1.2 and report any collapsed distinctions relative to the fold. On the reverse route use GTS RDF import as ordinary quad and empty-graph lines. The achievable equality is the selected RDF dataset. Native line kinds, multiplicity, bindings, VALUES, hidden-state distinctions, suppression and blobs need separately retained evidence to claim recovery.

No isotrip operation reinterprets a GTS content digest as an isotrip root. Conversely, storing a GTS file under profile 00 simply preserves that file. A gateway using a GTS P4 name for schema distribution MUST verify reconstruction under GTS and separately verify the §9.10 schema pin over the exact bytes. A physical layout agreement for a state frame does not supply a datatype declaration. No operation or mutable state update is implied.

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
| `E_PROFILE`, `E_OWNERSHIP`, `E_TABLE` | Invalid profile code, media or profile source grammar, owned-graph conflict, or invalid transport table or malformed TABLE body |
| `E_PAGE`, `E_MAP` | Page assignment or graph placement failure, or source-part manifest disagreement |
| `E_SCHEMA`, `E_BIND`, `E_TYPE` | Invalid schema, binding integrity or association failure, or value outside the declaration |
| `E_ANCHOR` | Unauthorized, unsupported or inconsistent anchor comparison |
| `E_ROUTE`, `E_SELECTION`, `E_LOSS` | Unavailable mapping, missing or invalid selection or unauthorized loss |
| `E_SYNTAX`, `E_DEPENDENCY` | Invalid native syntax or unavailable base, context or other non-prior dependency |
| `E_LIMIT`, `E_CANCEL`, `E_IO`, `E_PARTIAL` | Resource refusal, cancellation, host or sink failure, or incomplete inspection |

### 14.2 Evidence

Publish the revision, build, platform, role, route, configuration and counts of discovered, applicable, attempted, passed, refused as expected, refused for resource limits, failed and skipped cases. State whether counts overlap. A deliberately unsupported case cannot be recorded as a positive pass. A named test suite is evidence about tested cases only.

| ID | Required evidence for the applicable role |
|---|---|
| C01 | Read all three empty units, one-quad examples, two encodings of one dataset and a named graph with zero quads. |
| C02 | Cross graphs and resets with the same blank. Compare nested terms, an unasserted outer triple, multiple reifiers, duplicate input rows, unknown datatypes, direction and distinct lexical forms. |
| C03 | Exercise vector encodings, non-byte alignment, widths 0 and 64, all codecs, term preloads, inline and external priors. Reject mutated references, padding, length, order and digest. |
| C04 | Use every two-chunk split of small valid streams and truncation at every byte. Test missing END, swapped records, stale IDs, a bad second unit, empty sequence and interleaved cancellation. |
| C05 | Repack A → S → A and S → A → S with different IDs and record boundaries. Compare §1.1 unit equality and all source bytes. |
| C06 | Verify generated graphs against independent expected triples, conflicting graph ownership, duplicate keys, ragged CSV, line endings, BOM policy, impossible edits and exact extraction. |
| C07 | Cross T5 CSV and JSON with an empty named graph and an annotated source. Reject undeclared names, missing fields, bad Base64 and invalid nesting. Exercise each additional binding claimed. |
| C08 | For each native syntax publish exact admissions and refusals. Include an empty named graph to N-Quads, a named dataset to Turtle, and a triple term to RDF 1.1. Require no committed output on failure. |
| C09 | For Web, exercise slow sink, failed sink, memory growth, input transfer, offline operation, limits and cancellation on each claimed engine. Record peak Wasm and host memory separately. |
| C10 | For range and GTS routes, test stale ranges, a corrupt leaf, unavailable prior, extraction and independent validation, and preservation of G0 under RDF projection. |
| C11 | Read every Compact selector, zero payload, empty graph, exact ceilings and overflows. Exercise every truncated prefix, a changed selector and bad commitment. Repack a dataset across A, S and C. |
| C12 | Mix ASSET, TABLE and mapped parts in both modes. Verify cell and document locations, all one-cut splits of small sources, embedded LF, quotes, UTF-8 cuts, sizes, counts, illegal part placement, damaged selected and unselected parts. |
| C13 | Reconstruct text, absolute and delta TABLE columns with fractional overrides, negative zero, minimum integer, overflow and invalid quote flags. Compare source and every generated statement with ASSET. |
| C14 | Test PAGE against global groups, local ID resets, cross-page blanks, empty buckets, globally empty graphs, wrong bucket with recomputed digests and partial query disclosure. |
| C15 | For size-v1, independently price all declared trials with raw, compressed and dependency costs. Show both a winning and losing trial for storage alternatives. |
| C16 | For anchor-v1 compare moves, edits, missing and duplicate keys, reuse with a new generation, replaced targets and untrusted reuse. Verify recomputation. Assert that no review is copied. |
| C17 | For profile 04 test every constructor, empty sources, UTF-8 pin bytes, duplicate members, late mismatches, type substitution, absent versus null, integer precision, exact scale, bad Base64, malformed bounds and mandatory refusal under a missing external pin requirement. |
| C18 | For Converters cross GPD bindings through T5 CSV and JSON and revalidate. Test typed readback via a different source syntax, native lexical differences, late failure and precision limits. No early commit is permitted. |

## 15. Worked wire examples · Informative

Hex whitespace is editorial. These are example encodings, with no canonical encoder implied.

**Empty archive** has count zero in a one-byte directory and no R.

```text
49 53 4f 54 00 02 00 00 00 01 00 00 00 00 00 00
00 98 83 52 11 6d 74 74 da 68 49 ef 37 13 52 78
23 8a 48 20 44 4d 3e 00 f6 db a1 12 e4 32 fa 09
df 49 45 4e 44
```

**Empty stream** is the following 45 bytes.

```text
49 53 4f 54 00 02 01 00 7f 00 00 00 00 d1 20 16
7b d7 91 66 12 93 02 57 8d 75 aa af 45 1d 1f d5
24 bd 64 ce 0b 0e 50 1f 04 a4 a0 fd bd
```

**One default-graph statement** `<urn:s> <urn:p> "cat" .` occupies this complete 150-byte stream.

```text
49 53 4f 54 00 02 01 00 20 01 00 00 00 2c 71 ba
0b 31 fc d1 0d 8f 9e 8b 09 e9 bf 64 93 f8 13 36
ce db e2 f2 f8 02 51 17 1f 25 27 62 b4 21 00 00
1f 1f 03 00 05 75 72 6e 3a 73 05 04 01 70 07 03
63 61 74 00 01 01 00 00 01 01 00 01 02 00 01 03
00 6c 9a 65 42 80 e6 22 f8 c2 55 50 ed 08 21 6a
6e d9 8d e9 fe 20 a2 12 d3 9d 30 93 00 b9 31 e4
41 7f 00 00 00 00 4c b8 e1 1d d8 4c 59 23 87 29
c0 73 3b 2f 1e 82 67 db c4 82 62 56 ff ca 44 95
92 80 4a 20 d5 4e
```

The first two term IDs use `urn:s` and a four-byte prefix plus `p`. ID 3 is an `xsd:string`. The graph list is empty. The four one-element vectors use width zero and bases 0, 1, 2 and 3. A reader splitting the third digest across network reads reaches exactly the same result.

**The same statement in Compact** occupies 65 bytes. After H, `18` is the length 24. Selector `00` introduces Rows. The last four body bytes are the graph and term references `00 01 02 03`. The final 32 bytes commit the header, length and payload.

```text
49 53 4f 54 00 02 02 00 18 00 03 00 05 75 72 6e
3a 73 05 04 01 70 07 03 63 61 74 00 01 00 01 02
03 26 b2 db 6c 4f f4 f6 06 f1 43 8e 54 56 65 a5
ad 86 87 e1 7e c3 fc 9c b4 07 78 2e c5 49 74 1b
6b
```

**Cross-mode RDF fixture.** The Archive, Stream and Compact `rdf12` samples have the following abstract shape, written in TriG. There are two named graphs including an empty graph, five distinct quads and one dataset-wide blank node. The inner triple is asserted in `urn:g`. The outer triple has two reifiers and is never independently asserted.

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

- [GPD · ISO/IEC 11404:2007, Information technology — General-Purpose Datatypes, second edition](https://www.iso.org/standard/39479.html), especially clauses 4, 6, 8, 10 and 11. [N506, 2007 project editor’s draft](https://www.open-std.org/jtc1/sc22/wg11/docs/n506.pdf) is an informative aid. The [third-edition project](https://www.iso.org/standard/85324.html) is outside this mapping.
- [RDF12 · RDF 1.2 Concepts and Abstract Data Model, 16 November 2026](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/), especially §§2–4.
- [TriG 1.2, 26 November 2026](https://www.w3.org/TR/2026/WD-rdf12-trig-20261126/), [Turtle 1.2, 18 December 2026](https://www.w3.org/TR/2026/WD-rdf12-turtle-20261218/), [N-Triples 1.2, 22 December 2026](https://www.w3.org/TR/2026/CR-rdf12-n-triples-20261222/), [N-Quads 1.2, 18 December 2026](https://www.w3.org/TR/2026/WD-rdf12-n-quads-20261218/).
- [RDF/XML 1.2, 10 December 2026](https://www.w3.org/TR/2026/WD-rdf12-xml-20261210/), [RDF 1.1 Concepts](https://www.w3.org/TR/rdf11-concepts/), [JSON-LD 1.1 Processing Algorithms, 16 July 2020](https://www.w3.org/TR/2020/REC-json-ld11-api-20200716/), [Jelly-RDF 1.2, wire version 3](https://jelly-rdf.github.io/dev/specification/serialization/).
- [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119), [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174), [UTF-8](https://www.rfc-editor.org/rfc/rfc3629), [IRIs](https://www.rfc-editor.org/rfc/rfc3987), [BCP 47 language tags](https://www.rfc-editor.org/rfc/rfc5646).
- [FIPS 180-4](https://csrc.nist.gov/pubs/fips/180-4/upd1/final), [Zstandard](https://www.rfc-editor.org/rfc/rfc8878), [window sizing update](https://www.rfc-editor.org/rfc/rfc9659), [Base64](https://www.rfc-editor.org/rfc/rfc4648), [JSON](https://www.rfc-editor.org/rfc/rfc8259), [CBOR](https://www.rfc-editor.org/rfc/rfc8949), [HTTP Semantics](https://www.rfc-editor.org/rfc/rfc9110).
- [XML 1.0 fifth edition](https://www.w3.org/TR/2008/REC-xml-20081126/), [Arrow Columnar Format 1.5 and IPC](https://arrow.apache.org/docs/format/Columnar.html), [Parquet logical types](https://parquet.apache.org/docs/file-format/types/logicaltypes/). These additional routes use only the subsets specified here.
- [WHATWG Streams](https://streams.spec.whatwg.org/) and [WebAssembly JavaScript Interface, 11 December 2026](https://www.w3.org/TR/2026/CRD-wasm-js-api-2-20261211/).
- [GMEOW-GTS v2 P3 §10a](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P3.md#L1887-L2018) and [P4](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P4.md#L62-L85), revision `d07e378c`.

*End of working draft 0.2.*
