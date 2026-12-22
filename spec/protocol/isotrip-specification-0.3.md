# isotrip 0.3 · Binary interchange protocol

**Normative working draft · 22 December 2026**  
Document edition **0.3** · File wire revision **`00 02`** · Datagram profile **`radio-1`** · Suggested file extension **`.itp`**

isotrip carries an RDF 1.2 dataset, an ordered collection of original files, or both. A sender can encode a rectangular CSV file as reversible columns, cut it into independently readable parts, or send its bytes directly. In all three cases the recipient recovers the exact file and the same RDF identifiers. The protocol also defines how to check a typed declaration about that file. No particular execution environment, storage system or transport is required.

**Choose the deployment first.** A full library can support all modes, a stream producer can publish batches, a reasoner can consume predicate columns and a microcontroller can emit fixed-schema measurements. The following entry points have distinct conformance claims. Use §6.5 for reasoning indexes, §7 for ordered incremental exchange and §7.3 for the provisioned datagram path. No generic file decoder or numerical datatype parser is required on a Radio Field Codec endpoint.

**For files, start with the first eight octets.** One standalone input contains exactly one unit. The header is `49 53 4f 54 00 02 mm 00`. Select the grammar by byte 6, shown as `mm`. Hexadecimal octets below are in transmission order.

| Format token | Byte 6 | Mode and data | How to check completion |
|---|---|---|---|
| `itp-a` | `00` | **Archive** · RDF and assets with a directory for range reads | Validate the directory and its root, every record and the reconstructed unit (§6). |
| `itp-s` | `01` | **Stream** · RDF batches followed by assets | Verify the chain through END and validate the accumulated unit (§7). |
| `itp-c` | `02` | **Compact** · One bounded RDF dataset without assets | Verify the length-delimited payload and commitment, then validate the dataset (§7.2). |

All three file modes require exact consumption. Radio-1 is a separately selected datagram protocol. It cannot be inferred from the first bytes of an arbitrary payload. Archive and Stream share the record envelope in §4. Compact starts a length field immediately after the header.

**First decoding exercise.** In the 65-byte Compact example in §15, byte 8 is `18`, a length of 24. Bytes 9 through 32 contain a selector, a dictionary, an empty list of graph declarations and one row. Verify SHA-256 of bytes 0 through 32 against bytes 33 through 64. Selector `00` uses four integer references per row. Resolve `00 01 02 03` as the default graph, subject `urn:s`, predicate `urn:p` and string `cat`. Decode the 150-byte Stream in the same section to check that both representations yield the same dataset.

**Version boundary.** Edition 0.3 introduces the Radio-1 datagram grammar, the predicate-1 layout and explicit fidelity obligations for negotiated transformations. For standalone files it keeps the wire grammar, acceptance rules, hash inputs, profile codes and generated IRIs of wire revision `00 02`. An existing valid 0.2 unit needs no rewriting. A file writer MUST continue to put `00 02` in the header. Neither the document edition nor the name of a route changes those bytes. The format identifiers and HTTP field names in this draft are proposals. No registration is implied.

## 1. Implementer contract

The key words MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT, RECOMMENDED, NOT RECOMMENDED, MAY and OPTIONAL have the meanings in BCP 14 [RFC 2119, RFC 8174] only in uppercase. Examples and §15 are informative. Unless explicitly marked otherwise, requirements in this document are normative.

An unqualified section number refers to this document. **Core**, **Profile U** and **Profile T** refer to [isotrip interchange and fidelity contract, edition 0.3](../fidelity/isotrip-fidelity-0.3.md). Core §§1–8 supply the operation, fidelity, reporting, diagnostic and conformance rules. Profile U supplies the logical unit and its interpretation. This document defines how to encode and validate its bytes. Profile T defines the T5 interchange route if separately selected.

### 1.1 Independent roles

| Claim | Required implementation |
|---|---|
| **Binary Reader** | MUST accept Archive, Stream and Compact, including every defined record kind, term, vector, codec, selector, physical layout and asset profile within its declared limits. MUST support a caller-supplied store of prior packages, which may be empty. MUST validate the complete unit, including every Profile U §U.6 binding, before success. |
| **Binary Writer** | MUST emit both Archive and Stream for every admitted unit. MUST support Compact as specified in §7.2, including at least uncompressed Rows for datasets that fit that representation. MUST support construction and validation of bindings for all types admitted by Profile U §U.6. MUST provide self-contained output by default and on request. Use of every packing, compression and layout option is unnecessary. |

A product MAY claim either full file role or both. A partial implementation MUST identify its subset. A single-mode reader or writer, a fixture decoder or a recognizer of record boundaries cannot claim either full role on that basis. The Converter and Verifier roles in Core §1 require separate claims. HTTP negotiation, T5, anchor comparison, range service and named writer policies carry their own requirements when offered. Publish limits and evidence under §§11 and 13.

### 1.1.1 Focused implementations

The following additional claims are independently testable. Publish the exact spelling, direction, limits and edition. A focused claim never implies one of the two full roles. A sender MUST NOT infer support for a second mode from a claim about the first. A field codec plus unvalidated application values is insufficient for a Radio Endpoint claim.

| Claim | Complete obligation for the selected scope |
|---|---|
| `archive-reader`, `stream-reader`, `compact-reader` | All Binary Reader requirements for that file mode including every valid encoding and mandatory rejection within limits. Compact has no assets or priors. |
| `archive-writer`, `stream-writer`, `compact-writer` | All Binary Writer requirements applicable to the selected mode. Stream unit output includes RESET rules and the terminating END. |
| `predicate-1-reader` or `predicate-1-writer` | Applicable Archive role plus §6.5 verification or emission, respectively. |
| `radio-field-codec-1` | Both directions of the offsets and field layout in §§7.3.2–3, given a validated maxima vector, slot and already admitted datagram boundary. Check lengths, capacities, reserved bits, slot, codes and padding. No context provisioning claim. |
| `radio-sender-1` or `radio-receiver-1` | Applicable Radio Endpoint direction under §§7.3.1–3, including the provisioned context and bearer requirements. A compiled subset MUST declare its supported context pins and maxima. |
| `radio-gateway-1` | Both Radio Endpoint directions, §7.3.4, Profile U, Archive and Stream read and write, and Core Converter for the two declared mappings. No Compact obligation follows. |

The binary roles above implement the indicated wire rules and the referenced value semantics. A separate claim to plan or execute Core routes also requires the corresponding Core operation, report and evidence rules. The term Reader or Writer in a mode-specific clause applies to all roles that read or write that mode.

### 1.2 Complete processing

For file operations apply the following algorithm. Datagram processing follows §7.3.

1. Establish the selected format, permitted dependencies, resource ceilings, expected commitments or schema pins, and whether the input is a standalone unit or an explicitly selected Stream sequence. Reject an incompatible header or an unrecognized revision. Allocate a fresh blank-node scope for each unit.
2. Apply the exact primitive encodings (§3) and the framing and integrity rules of the selected mode. Establish bounds before allocating or decompressing. Validate every term and every occurrence, including unreferenced terms, repeated quads and empty graph declarations.
3. Reconstruct the explicit dataset under §2. For each logical asset in key order, recover the complete original source and validate its profile (§9). Check graph ownership, bindings to earlier sources and every externally required pin. An asset arriving at the end of a Stream can still invalidate the unit.
4. Require completion of all physical and semantic checks, the mode's final boundary and every expected commitment before reporting success. Mark any provisional results. On a fatal defect abort the current unit, discard or invalidate provisional output and report the defect under §12. Report a selective inspection under §6.3 as partial.

These are logical prerequisites. Implementations MAY pipeline, stage or reorder independent checks without changing the result or permitting early commit. A writer MUST check the output against the requested equality before committing it. A transport chunk, compression frame, dictionary reset, page or part supplies no additional unit boundary.

### 1.3 Revision and identifiers

Use `https://isotrip.dev/0.2/profile/` followed by `dec(p)` for numeric profile p. Preserve the generated asset base `https://isotrip.dev/0.2/a/`, vocabulary `https://isotrip.dev/0.2/v#`, mapping `https://isotrip.dev/0.2/gpd-2007-v1` and other Profile U identifiers exactly. The historical wire specification IRI is `https://isotrip.dev/spec/0.2/`. Self-contained units MUST be processable without resolving any such identifier. An identifier conveys no authority or implementation support.

An ISOT file reader MUST reject a different wire revision, including `00 01` and `00 03`, with `E_VERSION`. An explicitly selected migration tool may decode a different revision under its own rules. It MUST retain explicit RDF identifiers unchanged unless a separately approved, reversible mapping identifies which references to rewrite, including nested terms and graph names. Report references left pointing at earlier views. Never patch a header, silently reinterpret an old prior or perform a global string replacement over user data.

## 2. What the bytes represent

### 2.1 Unit and equality

One unit carries `(D, A)`, an explicit RDF dataset D and an ordered list A of zero or more assets. An asset contains a profile code, media string and exact source octets. Its key is its one-based list position. The empty unit has an empty default graph, no named graphs and no assets. In the wire grammar, single-letter mode abbreviations A, S and C mean Archive, Stream and Compact. The symbol D in the Archive grammar is local to that grammar and denotes directory bytes.

Use Profile U §§U.1–U.2 for the unit and RDF model and Core §§2–3 for equality and recovery. Repacking defaults to `unit` equality. Require isomorphic explicit datasets, including empty named graphs, and equal asset counts, order, profiles, media and source bytes. For `wire` equality retain or copy every encoded byte. Re-encoding alone cannot guarantee byte identity. Extraction under `source` recovers the exact bytes of one selected key with its profile and media reported. An implementation MUST NOT silently change the selected object, discard an asset or weaken the requested equality.

The **explicit** view is D. The **expanded** view joins D with the graphs generated by all assets under Profile U §U.4 and §U.6. Each generated graph name is reserved to its asset for this unit. Additional assertions in other graphs may refer to generated identifiers. Repacking preserves these assertions. Recovering a source, verifying a supplied expansion and editing an existing source are distinct operations (§9.1).

### 2.2 RDF and reference scope

Use §§2–4 of [RDF 1.2](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/), including full triple terms. Interpret a dataset as a default graph, a set of named graph names and the set of quads `(g,s,p,o)`. Every graph occurring in a quad exists. The default always exists. A named graph may exist without quads. There is no default union. Repeated declarations and quads are idempotent. Iteration order and duplicate counts carry no meaning.

| Position | Admitted terms |
|---|---|
| Graph name | Absolute RDF IRI or blank node. The default is a separate sentinel. |
| Subject, including inside a triple term | Absolute RDF IRI or blank node |
| Predicate, including inside a triple term | Absolute RDF IRI |
| Object, including inside a triple term | IRI, blank node, literal or finite triple term |

An IRI is a resolved [RFC 3987] IRI with a scheme as required by [RDF 1.2](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/). A fragment is permitted. The narrower RFC grammar production that omits fragments is not used. Resolve relative references in the source syntax with its effective base before encoding. Preserve the resulting scalar sequence. Never apply Unicode normalization, URL reserialization, percent decoding or case folding to RDF IRIs or literal lexical forms.

A literal retains its lexical form and datatype. A language tag MUST be well formed under BCP 47, including its well-formedness rules. Use ASCII lowercase in the wire representation. A writer lowers ASCII tag letters only. A change of tag case is invisible to RDF 1.2 term equality. Base direction is absent, `ltr` or `rtl`. Exactly the language datatypes in §5.1 carry language, and only the directional one carries direction. Unknown datatypes, strings containing controls and ill-typed lexical forms remain representable. RDF validity does not require datatype value validation.

A triple term is structural. Quoting a triple does not assert it in any graph. Neither reification, assertion, annotation nor the existence of a reifier follows from dictionary inclusion. Each `rdf:reifies` assertion, including every reifier and graph of occurrence, is carried like any other quad. The same structure may be absent as an assertion, asserted in multiple graphs and referenced by multiple reifiers.

**Scope.** The blank-node key is `(unit instance, positive integer)`. Two occurrences of one integer denote the same node throughout that unit, including graph names and nested terms, regardless of epochs, pages or dictionary resets. Different integers denote different nodes. Use a fresh scope for every imported unit, even for identical bytes. A combined dataset requires explicit scope management. Comparing datasets uses one consistent bijection across all positions.

A Binary Reader or Writer MUST NOT lean a graph, merge distinct blank nodes, replace a lexical form with a value-equivalent spelling, inject inferred facts or discard entailed assertions. Entailment equivalence does not satisfy §2.1. A store with ordering, events, reifier row types, suppression records or other non-RDF state MUST carry the extra state separately to claim its recovery.

## 3. Byte conventions

These definitions also fix the octet interpretation of the shared operations in Profile U §U.3. Concatenation is written by adjacency or `||`. Numbers in fixed byte layouts and tag columns are hexadecimal. Ordinary counts, limits and arithmetic are decimal. Fields have no alignment, padding or terminators unless specified. Byte ranges are half open. An asterisk means zero or more and plus means one or more. Brackets around an element denote an optional element. `X[n]` means exactly n instances. Every enclosing byte slice MUST be consumed exactly.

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

```
H      = 49 53 4f 54 00 02 mode 00
mode   = 00 / 01 / 02
R      = kind:octet key:U codec:octet rawLength:U stored:B
```

The magic is ASCII `ISOT`. Bytes 4 and 5 select exactly wire revision `00 02`. Byte 6 is Archive `00`, Stream `01` or Compact `02`. R applies to Archive and Stream only. Compact uses §7.2. An explicit mismatch between a requested mode and byte 6 fails `E_MODE`. Byte 7 is reserved and MUST be zero. No version probing or downgrade is permitted. The `stored:B` field is `U(payload length) || payload`. The codec applies only to payload. `rawLength` counts uncompressed octets. No second stored length is inserted. A record's **extent** is the length of R from its kind through the last stored byte, including both lengths. Digests outside R are excluded.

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

The set is closed. The suffix `.body` designates the exact uncompressed payload of the named record. Validate placement, key, extent, physical integrity, declared bounds, decoded length, payload grammar and semantic constraints. Never skip an unknown record on a complete read. A digest matching malformed data does not make it valid.

### 4.1 Compression

| Codec | Stored bytes |
|---|---|
| `00` | Exactly rawLength uncompressed bytes |
| `01` | One independent regular Zstandard frame without an external dictionary |
| `02` | One independent regular Zstandard frame using the active raw-content dictionary |

PRIOR, RESET, MAP and END MUST use `00`. PAGE, PART and TABLEPART allow only `00` or `01`. All remaining kinds accept all three, subject to the prior requirement. There is no implicit compression history across records. For `01` and `02` apply [RFC 8878] with standard magic `28 b5 2f fd`, zero unused and reserved header bits, absent Dictionary_ID field, explicit Frame_Content_Size equal to rawLength and exactly one decoded result of that length. Validate a present content checksum. Reject a skippable frame, concatenation or surplus bytes. Require the declared window to fit the receiver's stated ceiling before decompression. Codec `02` requires a nonempty active dictionary even if the frame would decompress without it.

### 4.2 Priors

```
PRIOR.body = 00 package / 01 id:octet[32]
package    = zdict:B terms:Dictionary
id         = hash(ASCII("ISOT-P1") || package)
```

An inline package occupies the entire remaining record. For a reference, retrieve exact package bytes only from the caller's approved store keyed by the full id, recompute the id and require equality before use. No online resolution, short-hash substitution, profile execution or guessing is allowed. A missing or mismatched package fails `E_PRIOR`. The store does not persist across trust boundaries by implication. A sender MUST use external form only with specific evidence the recipient offers that id, or explicit caller instruction for a dependent artifact. The result MUST be labelled dependent and list all required ids.

The raw-content zdict is empty or 8 through 131,072 bytes. It MUST NOT start with `37 a4 30 ec`, the formatted dictionary magic. Treat it as history bytes per [RFC 8878], never as a formatted dictionary. The term prelude MAY interleave tags `00`, `05` and `07` from §5.1 in any order. Other tags are forbidden. Assign IDs in physical entry order. The prelude consumes the first IDs of the current table. It supplies no facts, context expansion, shapes or entailment. One prior is permitted before any regular dictionary work per archive or stream epoch. A new epoch clears both prior components. Without a prior both begin empty.

### 4.3 Adaptive writer policy

A Binary Writer can use any permitted encoding that preserves the requested object. No adaptive choice adds a decoder tag. A Binary Writer claiming the optional policy `size-v1` MUST meet all following requirements.

1. Fix the caller's admissible modes, equality, dependency policy, access constraints and search budget. Record the candidates attempted and exclusions. Include an ordinary self-contained candidate whenever feasible. Within the budget, compare raw and independent Zstandard records where both are legal. For CSV compare an eligible TABLE with a complete ASSET, retaining spellings and validating both. Reject a failed trial without committing output.
2. Compare byte counts of **complete** candidates. Charge headers, lengths, directory, integrity fields, residuals, bindings, maps, empty buckets and dependencies. Price any required external package missing from the stated initial cache in full once per authorized reuse scope. Price inline bytes where transmitted. Report cold and cached costs separately. No cache assumption grants permission to use a prior.
3. Choose the least total among successful measured candidates satisfying the same constraints. For equal costs prefer fewer dependencies, then the lexicographically least complete unit as unsigned octets. If a search changes IDs, remap all dependent references including graph declarations and triple terms. Never reorder source occurrences or asset slots. For each emitted solution verify equality under the requested contract.
4. Report the policy, search budget, individual wire costs and selected dependency cost. A finite search establishes only the best of those trials. Writers optimizing access latency, CPU or another objective MUST describe their different policy explicitly if reporting optimization results.

No rANS, FSST, ALP or formatted trained-dictionary payload is assigned a wire code. A writer can prepare training history for §4.2 or use different ordering, packing and independent frame decisions. It MUST NOT label an experimental payload as a defined vector or codec.

## 5. Term tables, declarations and vectors

### 5.1 Dictionary

```
Dictionary = n:U Term[n]
Graphs     = n:U nameId:U[n]
```

DICT and GRAPH bodies are respectively Dictionary and Graphs. A Dictionary appends terms in sequence. Validate every entry against §2.2, even if no quad uses it. IDs start at 1 and advance by one per entry, including equal terms and prelude entries. The table persists across DICT records or across BATCH records in an epoch. A reference inside a term MUST resolve to an earlier entry of the current table, ruling out cycles and forward references. A reference elsewhere MUST already exist. ID 0 is legal only for the default graph in GROUP or a quad graph position, including a Compact row. A Graphs list adds named graphs without asserting triples. Each ID in it MUST be nonzero and resolve to an admitted name.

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

## 6. Archive mode · `itp-a`

### 6.1 Layout and directory

```
Archive   = H Records D L root ASCII("IEND")
Records   = (Global / PAGE+) AssetUnit*
Global    = [PRIOR] DICT* GRAPH* (GROUP COLUMN+)*
D         = count:U Entry[count]
Entry     = kind:octet key:U extent:U digest:octet[32]
L         = L64(byteLength(D))
root      = hash(H || D || L || ASCII("IEND"))
digest    = hash(R)
```

This grammar uses H with mode `00`. Each record name denotes one R. AssetUnit expands as in §9.2. COLUMN count is fixed by its immediately preceding GROUP. The final 44 bytes are L, the 32-octet root and `IEND`. For a file of length F, the directory starts at `F − 44 − L.value`, at or after offset 8. A minimal archive is 53 bytes. Verify header, trailer, bounds and root before trusting D. The first extent starts at 8. Each next record starts at the previous start plus its extent. The list MUST tile the entire record region exactly in physical order. Each extent MUST contain one complete R whose kind and key match D. Each digest MUST match the actual R bytes. Zero entries are valid only with an empty record region.

The root commits to the physical header, ordered directory and through it the encoded records. It does not name a canonical RDF dataset. Dictionary numbering, record boundaries, ordering and compression can change the root while preserving a unit. External prior identifiers commit to required inputs, which may still be unavailable.

### 6.2 Groups and columns

```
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

### 6.5 predicate-1 · Numeric access to an immutable dataset

A reasoner can load term IDs once, scan only selected relation columns and keep derived facts separately. This layout is an additional **predicate-1** agreement within Archive. It uses the ordinary header and existing record kinds. Select it out of band by this exact name and wire revision. An ordinary Archive reader sees a normal unit. No author may infer this layout merely from a digest or one matching group.

1. Use the global prefix with no prior. Emit exactly two DICT records even if one is empty. The first contains all dictionary entries denoting IRIs, including every datatype referenced by ID and every predicate and graph IRI. Datatype IRIs implicit in tags `03`, `06` and `07` need no separate entry unless otherwise referenced. The second contains every other term, with dependencies before use. All IRI front codes start from the local DICT prefix state. Require exactly one numeric ID per RDF term under §2.2, including equal terms reached through different encodings. Blank identity remains unit-wide. Do not collapse lexical or nested distinctions.
2. Use GRAPH declarations as needed for graph existence. For every nonempty pair (graph ID, predicate ID) in the explicit dataset emit exactly one GROUP containing only that predicate and its one COLUMN. Cover every subject having that predicate in that graph exactly once. Use the ordinary subject order and object degree and ordering rules. A pair with no rows has no GROUP. The normal asset suffix MAY follow.
3. On full validation, build or verify a mapping of these pairs to their two record extents, the identifier ranges of both dictionaries and the graph catalogue. Index by the exact Archive root and file revision. A receiver MAY retain this information out of band. A query for an IRI predicate can also find candidate COLUMN keys in D and inspect the adjacent GROUP headers. Validate the entire layout before asserting unique coverage, including duplicate terms encoded by different tags. Reject a claimed layout violation as `E_LAYOUT`. The bytes can still be an ordinary legal Archive under a separate request.
4. For a predicate lookup, resolve the requested IRIs through the first DICT, then obtain all required pairs for the graph selection under §6.3. With verified unique IDs a join of identical terms within one root can compare integer IDs directly. The second DICT is needed to interpret non-IRI results and for operations such as value comparisons and triple-term decomposition unless an equivalent verified index is available. An ID larger than the first dictionary's range only establishes that the term is not an IRI. It cannot distinguish a blank, literal or triple term. A predicate match alone never asserts a quoted triple.
5. Never compare IDs across roots, mutable snapshots, separate archives or Stream epochs without an explicit checked mapping. Bind external indexes, caches and derived results to the exact root and relevant graph, rule and visibility policy. A trusted validation of the full layout for that root permits a completeness claim only for the specified explicit relations. Omitted generated graphs, additional rule consequences, whole-unit validation and arbitrary query completeness require their own checks. Repacking can invalidate every old numeric ID.

This profile fixes physical locality and the preconditions for term-identity joins. Memory mapping, representation of decoded buffers, inference algorithms, interning across runs and processor-specific acceleration remain implementation choices.

## 7. Stream mode · `itp-s`

```
Stream     = H (RESET [PRIOR] BATCH+)* AssetUnit* END
framed(R)  = R chain[i]
chain[-1]  = hash(H)
chain[i]   = hash(chain[i−1] || R)
BATCH.body = Dictionary Graphs n:U graph:V(n) subject:V(n) predicate:V(n) object:V(n)
```

This grammar uses H with mode `01`. Every individual record in Stream, including every MAP, part and END, is emitted as `framed(R)`. Record indices start at zero. The previous chain value is 32 raw bytes. Neither the header nor any chain value is an R. RESET and END have zero stored and raw lengths. An empty stream unit has only H and a framed END. An assets-only unit needs no RESET. There is no implicit initial epoch.

1. A RESET starts a new numbered epoch. Drop term IDs and the active prior. Retain the dataset, blank-node scope and previous chain value. At least one BATCH MUST follow before the next RESET, AssetUnit or END, allowing one intervening PRIOR immediately after RESET.
2. Validate each BATCH against a tentative state. Append new terms, then apply graph declarations. Process equal positions in its four vectors as quads in the shown order. n may be zero. Graph ID 0 selects the default. A nonzero graph declares its name. Do not reference any discarded ID. Redefining a previous blank number in this epoch recovers the same node.
3. Commit the record to the running state only after its chain value, grammar, references, counts and roles validate. After the first AssetUnit only more AssetUnits or END may follow. A MAP and all its parts form one such unit. Each is a separately chained R. The last epoch's compression dictionary, if any, remains available only for eligible records. A later binding can invalidate a provisional result.
4. END plus its valid chain value closes the unit. A complete standalone read also requires exhaustion of the input. A premature boundary, trailing data, missing batch or bad digest fails the unit. Any caller-supplied expected final commitment MUST match.

A transport chunk can split any field at any octet, including a multibyte integer, UTF-8 sequence or digest. A Binary Reader MUST wait for more input unless the boundary is final or a violation is already decidable. Verified intermediate events are provisional with respect to the whole unit. A consumer accepting them MUST receive a distinct commit or abort and MUST NOT publish an aborted result as complete. A fatal error poisons the current unit. Do not scan for an apparent RESET inside failed input.

### 7.1 Live channels and restart

A **sequence** is an explicitly selected outer transport of zero or more complete Stream units concatenated without separators. Only a sequence receiver consumes a new H after a verified END. Each unit has a fresh table, blank scope and chain. A receiver emits one commit per verified unit, preserving unit order and empty units. It MUST NOT union them implicitly. End of input between units closes a sequence. Failure stops the sequence at the last committed boundary and aborts the current unit. An endless channel SHOULD bound each unit by a time or work budget so completed units remain consumable.

Within a unit, restart at a RESET requires the preceding verified chain, expected epoch number, blank scope, prior output and accumulated budget state from a trusted checkpoint. Without them the reader MUST replay from H or label the operation partial. RESET is neither a unit boundary nor a deletion. Inserting or deleting whole valid units in a sequence cannot be detected by their independent chains. Bind sequence identifiers, ordering and replay protection in an authenticated transport when required.

Stream records convey additions and declarations. Duplicates collapse. It has no delete, patch, timestamp, arbitrary update or event-count semantics. An event requiring its own identity needs a separate unit or explicit RDF representation. Bounding the term table by emitting RESET does not bound the storage needed by an in-memory union, event history, blank-node interning or uncommitted output. A streaming reader may derive stable blank handles from scope and number and deliver events to a transactional sink.

### 7.2 Compact mode · `itp-c`

Compact (mode `02`) carries a standalone, self-contained RDF dataset with no assets. It uses one integrity commitment, a fresh empty term table and one blank-node scope. It supports §2 in full within the following size bounds. There is no prior, R wrapper, directory, RESET or END.

```
Compact    = H encoded:B commitment:octet[32]
commitment = hash(H || encoded)
Payload    = empty / 00 Rows / 01 BATCH.body / 02 CompressedRows / 03 CompressedBatch
Rows       = Dictionary Graphs n:U Row[n]
Row        = g:U s:U p:U o:U
CompressedRows  = rawLength:U frame
CompressedBatch = rawLength:U frame
```

In the commitment calculation, encoded includes the minimal U length of the B followed by its contents. Payload names those contents alone. The payload MUST have at most 65,536 bytes, including its selector and any internal length. The uncompressed Rows or BATCH.body MUST independently have at most 65,536 bytes. A wire value exactly at the payload ceiling has 65,579 bytes. Reject either excess with `E_LIMIT` before allocating for that length. A writer exceeding either limit MUST select a fitting alternative or refuse. It may use a different mode only if the caller offered it.

The zero-length payload denotes an empty dataset and gives a 41-byte unit. For every nonempty payload consume one selector byte. Selector `00` carries Rows directly. Selector `01` carries the unframed BATCH body from §7. Selectors `02` and `03` carry the same respective bodies compressed as one standard codec-`01` Zstandard frame under §4.1. The frame fills the remaining payload, without an extra stored-length field. Its content size and actual decoded length MUST equal rawLength. Reject unknown selectors and invalid compressed framing with `E_CODEC`, and length disagreement with `E_LENGTH`.

Validate the dictionary and named graph declarations, then interpret each row in graph, subject, predicate, object order with exactly the reference, position and set rules of §7. Declarations can preserve empty named graphs with zero rows. A nonempty body representing an empty dataset is permitted. The mode has no state across units. Exactly exhaust the chosen body and standalone input. Verify the commitment (`E_HASH` on mismatch) before accepting a unit. A truncated field fails with `E_EOF` and surplus bytes fail with `E_TRAILING`. No prefix may commit. A Compact unit is not a Stream sequence member. Grouping multiple units or replacing their commitments requires a separately defined outer protocol.

### 7.3 Radio-1 · Externally framed telemetry

**Use case.** A fixed sensor publishes one small record at a time to a collector that already knows its schema. Sending graph IRIs or 32 bytes of commitment per observation would dominate the message. Radio-1 assigns the interpretation once, requires independently protected datagram boundaries and sends exact, bounded values in the remaining bits. The radio and collector can be implemented independently of file support.

`radio-1` is a separately negotiated binary datagram profile, version 1. Its packets have **no** ISOT header, R, length, dictionary, previous-packet dependency or internal digest. They are never parsed as standalone `.itp` files, members of a Stream sequence or fragments of a Compact unit. The receiver MUST know the selected protocol before parsing. Never probe failed input for an alternative mode.

#### 7.3.1 Provisioned interpretation

Before enabling a slot, agree on one exact UTF-8 JSON context document under Profile U §U.4.3 lexical rules. It is the following eight-element array. S denotes the exact schema text under Profile U §U.6. An implementation MAY compile this document into constants before deployment.

```text
["radio-1", device, flow, epoch, slot, units, schemaHash, S]
```

- `device` and `flow` are absolute IRIs for the device and logical data flow. `epoch` is a nonempty issuer-assigned string, distinct whenever assignments change. `slot` is `dec(k)` for 0 ≤ k < 64, as a string. These four fields together select one immutable assignment. Compare strings without normalization.
- `units` is an array of one nonempty string per field. The literal `1` means dimensionless. Other codes MUST have one agreed meaning within the flow, including calibration and reference system where relevant. Any change in meaning requires a fresh flow or epoch. No automatic conversion of units is permitted.
- `schemaHash` is `hex(hash(UTF8(S)))`. Pin the **context** separately as `hex(hash(contextBytes))`, including all JSON punctuation, whitespace and escaping. Bind this pin to the authorized (device, flow, epoch, slot) tuple independently of the packet. A schema pin by itself cannot detect reassigned units or devices.
- Before interpreting data, verify the context, its pin, schema, permitted field ranges and the maximum available application payload. A precompiled implementation MAY discharge this check at provisioning when its build or loading procedure verifies the same association. It MUST preserve the ability to identify the installed assignment. A node can carry a single fixed assignment. Supporting all slots simultaneously is unnecessary.
- A receiver MUST be given the correct device, flow and epoch for each datagram by the bearer or an unambiguous, trusted channel binding. The packet supplies only the slot. Reject an absent, expired, mismatched or ambiguous association with `E_CONTEXT`. Never recycle an assignment within an epoch. During transition distinguish old and new traffic or quiesce delivery. A delayed packet MUST NOT inherit the latest mapping by arrival time. A packet has no way to detect a host that supplies a plausible but wrong context.

#### 7.3.2 Finite records

S MUST declare one Profile U §U.6 record of 1 through 32 required, distinct fields in declaration order. Use only the four domains below. Do not infer a sentinel, coerce an invalid reading or insert a default. Model a status explicitly. For range and scaled fields require −2³¹ ≤ L ≤ H ≤ 2³²−1 and H − L ≤ 2³²−1. For scaled fields also require 0 ≤ f ≤ 9. Use mathematical integer arithmetic or checked operations that give the same result. Apply no floating-point rounding.

| GPD expression | Unsigned code for a value | Inclusive maximum M |
|---|---|---:|
| `["boolean"]` | false → 0, true → 1 | 1 |
| `["enum",…]` | Zero-based label index in declaration order | Label count − 1, at most 2³²−1 |
| `["range",L,H]` | Integer minus L | H − L |
| `["scaled",f,L,H]` | Exact coefficient c minus L, where value = c × 10^(−f) | H − L |

Each width w equals the bit length of M. For M = 0 the field occupies zero bits and its only permitted code is zero. Reject unsupported declarations as `E_SCHEMA` and values outside the declared bounds as `E_TYPE`. On decode restore the exact typed tree, including factor, declaration and labels. The node need only compute unsigned offsets when the caller enforces the agreed mapping. An offset codec alone cannot claim schema or bearer validation.

#### 7.3.3 Packet grammar and failure boundary

```text
Packet = slotOctet sequenceOctet payload:octet[ceil(W/8)]
W      = sum(w[i]) for all fields in declaration order
```

1. The two most significant bits of slotOctet MUST be zero (`E_FLAGS`). The six least significant bits select the active slot. The second octet is an unsigned diagnostic sequence number. A sender initially chooses a number and advances by one modulo 256 per new emitted observation on that assignment. Retransmissions retain the same bytes. Counter wrap, restart, loss and reordering do not change decoding. A sequence number alone cannot establish freshness, time, unique event identity or replay protection.
2. The first field starts at bit zero of the payload. Field i starts at `sum(w[j] for j < i)`. Bit b of a field code, counted from the least significant end, occupies bit `(start+b) mod 8` of byte `floor((start+b)/8)`, also counted from the least significant end. There is no alignment between fields. Unused high bits of the final octet MUST be zero (`E_PADDING`). Reject every code above M even if it fits the width (`E_TYPE`).
3. Require exactly `2 + ceil(W/8)` bytes (`E_LENGTH`). The application payload ranges from 2 to 130 bytes. A zero-bit record carries only predetermined field values. Reject a schema exceeding the negotiated link budget after the link's overhead (`E_LIMIT`). There is no fragmentation, truncation or implicit profile fallback.
4. Require a complete datagram with bearer-provided error detection over every application byte and a trustworthy length, or refuse with `E_BEARER`. Check the association before exposing values. Where protection against deliberate modification or replay is required, the surrounding system MUST also authenticate the packet and its association and enforce a freshness policy. Error detection alone supplies no such protection. Never claim a self-verifying packet. A changed bit can encode another legal value.
5. Check the entire packet before making a record visible or replacing any output buffer. A failed datagram leaves prior accepted observations unchanged. Subsequent independently framed packets can still be read. Do not synthesize records to fill sequence gaps.

This profile minimizes field widths for independently addressed, fixed-width fields. It makes no claim about the shortest possible code across combinations, the best packing under a statistical distribution, or energy per delivered observation.

#### 7.3.4 Gateway to Archive and Stream

The named route `radio-collect-1` takes one accepted packet to `itp-a` or `itp-s`. Its inverse `radio-emit-1` accepts the following exact logical form and requires caller authorization for emission. A collector MUST use the received values and known context. It MUST NOT infer a timestamp, carrier identity, trust level, signature or geographical position.

1. Start an empty explicit dataset. Construct the representative JSON record at asset 1 and the profile 04 binding at asset 2 by Profile U §U.6.4 using the context's exact S. Verify the schema pin. The representative is a new serialization of the observation.
2. Add profile 01 asset 3, media `application/json`, containing the three-string array `["radio-meta-1",contextText,dec(sequence)]`. Here contextText is the entire context decoded as UTF-8. The sequence string represents an integer 0 through 255. Preserve the exact context bytes upon UTF-8 re-encoding. The context is part of the public observation. The sequence supplies supplementary recovery information. Neither grants receiving authority.
3. For inverse use, require exactly these three profiles in order and no explicit graphs or statements. Require schema text and digest agreement between assets 2 and 3, validate the typed record, reverify the independent pin and authorized flow, then encode with the supplied slot and sequence. Verify exact round-trip packet bytes when claiming packet recovery. Reproduction of bytes does not authorize retransmission. A fresh emission is a new operation with an appropriate counter.
4. For a Core conversion, use scope `observation` and `requested=typed`. Equality includes the exact context in addition to the typed value for this route. For both directions use format `radio-1` on the packet side and `itp-a` or `itp-s` on the file side. Require the one dependency `context:<hex>` for the externally authorized context bytes and `pins` with key `"1"` equal to schemaHash for the unit's target asset, including on emission. The per-operation report is out of band.

   - For `radio-collect-1` require `recover=wire` and method `residual`. Compare the public typed record and context with the provisioned interpretation independently of the sequence. Report one embedded witness, role `residual`, format `radio-sequence-1`. Parse the third string of asset 3 as canonical unsigned decimal in 0 through 255. Commit to the **single binary octet** with that value. Reconstruct slot and payload from the primary observation and insert this sequence. Require equality of the entire packet. For this mapping the method is defined over the full record family, even if a particular provisioned record has only one possible value.
   - For `radio-emit-1` require `recover=typed`, method `intrinsic` and no witness. Use the validated context to decode the emitted packet, then compare typed observation and context. Disclose the exclusions of `source-bytes` for all three assets and `wire` for the file. A historical packet reconstruction and a new authorized emission have different sequence obligations under §§7.3.3–4. A fresh transmission MUST use an authorized sequence that meets §7.3.3. The record comparison excludes that counter.

5. When grouping readings for efficiency a gateway MAY offer a separate, versioned aggregation route. It MUST define a membership and ordering inverse, distinguish source metadata from gateway metadata and identify every changed commitment boundary. The one-observation mapping above is the required reference route for the Radio Gateway claim.

#### 7.3.5 Known answers

These are entire application datagrams in hex. M and code vectors are shown after schema compilation. The vectors specify field coding independently of any particular physical link.

| Slot | Sequence | M vector | Codes | W | Packet |
|---:|---:|---|---|---:|---|
| 5 | 42 | 1650, 1000, 6000, 3, 1 | 734, 850, 3310, 2, 1 | 37 | `05 2a de 92 da 9d 19` |
| 0 | 255 | 1, 3, 255 | 1, 2, 19 | 11 | `00 ff 9d 00` |
| 63 | 0 | 0 | 0 | 0 | `3f 00` |

The complete context for the first vector is the following single line, without a line ending. Its context digest is `c953f01b4b09a8a73af7a6a52dc556062f97fe7b3f6690ecaa9063a2f1542195`.

```json
["radio-1","urn:device:11","urn:flow:env","7","5",["Cel","%","mV","1","1"],"fb788de489c0f3461f891a225bd745ee476504a5faa974fda7198014dbedfe91","[\"record\",[\"temperature\",\"!\",[\"scaled\",\"1\",\"-400\",\"1250\"]],[\"humidity\",\"!\",[\"scaled\",\"1\",\"0\",\"1000\"]],[\"battery\",\"!\",[\"range\",\"0\",\"6000\"]],[\"state\",\"!\",[\"enum\",\"idle\",\"ok\",\"alert\",\"service\"]],[\"active\",\"!\",[\"boolean\"]]]"]
```

Under that assignment the first vector represents 33.4 degrees Celsius, 85.0 percent humidity, 3,310 millivolts, the state `alert` and true. The 420-byte context is a provisioning cost. The seven-byte measurement excludes that cost, device addressing, error detection and every other bearer field.

## 8. Transcoding and physical identity

An Archive-to-Stream writer MUST preserve graph existence even when a name has no quads. It MAY issue terms and graph declarations in zero-row batches. It MUST reintroduce any referenced terms after each reset in dependency order, remapping IDs and maintaining blank numbers or one consistent renaming. A Stream-to-Archive writer resolves each epoch's references before releasing it, retains every graph declaration, interns terms under dataset equality and emits groups or eligible pages followed by assets. This operation can require spooling or multiple passes.

On all paths, preserve the asset sequence and every source byte, and regenerate physical digests. If prior dependencies are removed, materialize every required term and recompress any dependent frame. Do not copy references against a new dictionary without verifying their bindings. A successful `unit` transcode satisfies §2.1 even when its record hashes differ. For a separately selected Profile T route, reconstruct the same logical assets and explicit RDF before producing or after consuming T5 rows.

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

### 8.1 Negotiated binary routes

The following named mappings bind the separate fidelity contract to file operations. A Core Converter advertising a route MUST publish its exact ordered format pair and implement Core §§1–8 for that pair. A file reader can validate a received unit without a report. No operation appends a report to an ISOT file. A request, response or companion sent beside it has its own boundary.

| Route | Selection and expected result | Refusal condition |
|---|---|---|
| `itp-repack-1` | Between any explicitly offered pair from `itp-a`, `itp-s` and `itp-c`. Scope `unit`, `requested=unit`, `recover=unit`, intrinsic given the stated target decoding dependencies. Resolve all local term tables and validate assets and external pins. | No representation under the requested mode, unsupported dependency or failed unit comparison |
| `itp-copy-1` | Same file format on both ends. Scope `file`, `requested=wire`, `recover=wire`, intrinsic. Validate the unit and compare the entire original encoding with the delivered copy. | Any changed byte or inability to validate the encoded input |
| `itp-extract-1` | Archive or Stream to `asset-00` through `asset-04` for the selected `asset/k`. Both equalities `source`. Emit exactly that asset's bytes. Report profile, media and scope exclusions. Treat the extracted binding of profile 04 as declaration bytes, with no standalone typed assertion. | Missing key, profile mismatch, invalid complete unit or request to retain unselected material in the primary file |
| `itp-lift-1` | One native `asset-00` through `asset-03` to Archive or Stream, `asset/1`, both equalities `source`. Require `parameters.media` matching the selected profile. Empty D. Reopen and verify the source and generated graph. | Unrecognized profile, invalid source, wrong media or unsupported capture request |

For these source operations the public asset bytes are part of the target value. Extraction and lifting are intrinsic for that selected object. A TABLE may use spelling exceptions internally and an ASSET may contain every original byte. This difference in storage strategy cannot change the promised equality. In contrast, exporting only a native matrix and expecting the old file to be restored from a retained original is archival recovery under Core §3. Native views require their own mappings.

### 8.2 Implementation boundary

Applications MAY expose any language or host interface. A binary library presenting a common entry point SHOULD allow discovery by profile and direction, incremental decoding, writing to a bounded sink and selection of an Archive access policy. If a sink stages output, await acceptance or backpressure before reusing its buffers. Commit or abort once only. Never retry a refused Compact conversion as another mode without authorization. A request for a live sequence identifies the outer sequence explicitly. A request for a datagram identifies the trusted context separately. Neither can be guessed from data.

Compression, restart and index placement depend on workload. Report the metrics and constraints for any claim about optimality. Minimize transferred bytes under a declared cache and access contract, bound the time or work to the next Stream commit, or satisfy a stated datagram size. Comparing different success, trust or verification boundaries as equivalent is invalid.

## 9. Physical representations of assets

### 9.1 ASSET and admission

```
ASSET.body = profile:octet media:T source:B
```

ASSET carries one complete source, including any original terminator. The source is the contents of B, excluding its length. The profile and media are part of the logical asset. Profile codes outside `00` through `04` fail `E_PROFILE`. Media MUST match the entire ASCII pattern `[a-z0-9][a-z0-9.+_-]*/[a-z0-9][a-z0-9.+_-]*` with no parameters. The media string selects no program. Remote blob substitution is forbidden.

The following table summarizes the physical choices. Apply all the admission, validation and graph rules of Profile U §§U.4 and U.6, even if the caller requested no graph expansion. The MAP layouts are defined in §9.2.

| Code | Media | Source and required interpretation | Permitted representation |
|---|---|---|---|
| `00` | Any admitted media string | Opaque octets, including empty | ASSET or MAP layout `00` |
| `01` | `application/json` | One UTF-8 JSON value. Preserve duplicate members, occurrence order and exact numeric tokens. Reject initial BOM and unpaired surrogate escapes. | ASSET or MAP layout `00` |
| `02` | `text/csv` | Rectangular UTF-8 CSV with no initial BOM. All rows are data. Preserve field strings, quoting, line endings and the distinction between no rows and a row with an empty field. | ASSET, TABLE or MAP layout `00` or `01` |
| `03` | `text/plain` or `text/markdown` | Strict UTF-8. Partition immediately after every LF, retain every byte including an initial U+FEFF and include any final nonempty tail. | ASSET or MAP layout `00` or `02` |
| `04` | `application/json` | A type binding for one earlier profile `01` or `02` asset | ASSET only |

A key identifies one logical asset even when that asset uses multiple records. In particular, a MAP has one key and a TABLEPART has no independent entry in the asset list. Empty sources cannot use MAP.

**Ownership.** For key k reconstruct the exact source and let `h = hex(hash(source))`. Its asset IRI is `https://isotrip.dev/0.2/a/` followed by `dec(k)`, `/` and h. Appending `/view` gives its generated graph name. Reject a conflicting explicit graph name with `E_OWNERSHIP`, even if the explicit graph is empty. A Binary Reader MAY generate the statements lazily if it enforces identical validation, ownership and work limits. A writer lifting a supplied expansion MUST recompute every owned graph from its source, require exact agreement and remove exactly the owned graphs before encoding the remaining explicit dataset (Profile U §U.4.6). A digest alone cannot establish graph equality. A new source attachment generates its own view. Ordinary binary processing carries an `anchor-v1` comparison as explicit RDF. Acting on a comparison requires the authorization and recomputation in Profile U §U.5.

**Type binding.** For profile `04`, parse the complete six-string source under Profile U §U.6.1. Check the `gpd-2007-v1` token, earlier target key, actual target profile and media, SHA-256 of its reconstructed source, SHA-256 of the exact UTF-8 bytes of the decoded schema string, and the schema itself. A target may have at most one binding. Validate all declarations and all target values under Profile U §§U.6.2–U.6.5, including every required external pin, before commit. Emit the binding's own generated facts without changing its target's graph. Preserve both sources byte for byte. A physical column tag, a field name or an unrelated RDF statement cannot confer type authority. A missing or mismatched binding for a typed request is a refusal. An untyped request does not waive validation of a binding that is present.

### 9.2 MAP, PART and TABLEPART · Independent source chunks

```
AssetUnit = ASSET / TABLE / (MAP (PART / TABLEPART)+)
MAP.body  = profile:octet media:T layout:octet sourceBytes:U digest:octet[32]
            width:U count:U PartSpec[count]
PartSpec  = size:U items:U
PART.body = octet[size]
TABLEPART.body = TABLE.body
```

The top-level records ASSET, TABLE and MAP each take the next asset key, starting at 1. A MAP MUST be immediately followed by exactly count parts in manifest order, without other records. Each part repeats that MAP's key. No other part occurrence is legal. A MAP with no parts or a part with zero reconstructed bytes is invalid. For an empty source use ASSET or an eligible TABLE. Profile 04 requires ASSET. MAP admits profiles 00–03 with their original media restrictions.

MAP is uncompressed. Decode each part independently without a prior. PART supplies its uncompressed body verbatim. TABLEPART uses all of §9.3, including its local source length and digest. It contributes the reconstructed CSV bytes. It is allowed only in layout `01`. Parts may mix these two encodings there. Check each resulting size against its PartSpec and require their sum to equal sourceBytes. Concatenate without separators, verify SHA-256 against digest, then validate the complete profile. Implementations MAY do this incrementally. Both part and aggregate counts require checked arithmetic. Source length, sum of items and all prefix sums MUST fit U.

| Layout | Permitted profile and metadata | Mandatory boundary and count checks |
|---|---|---|
| `00` | Any admitted MAP profile. width and each items are zero | Arbitrary source byte slices, including cuts inside UTF-8, escapes, quoted fields and CRLF. Apply text parsing to the reassembled stream. |
| `01` | CSV 02. width is positive | Each part contains exactly items > 0 complete Profile U §U.4.4 records of that width. Every nonfinal part ends at a record terminator outside quotes. A part-local opening U+FEFF after the start of the source is ordinary content in PART. TABLEPART independently satisfies Profile U §U.4.4. |
| `02` | Lines 03. width is zero | Each part contains exactly items > 0 complete Profile U §U.4.5 slices. Every nonfinal part ends immediately after LF. |

The address of byte offset x lies in the unique half-open interval of cumulative sizes containing x. For layout 01 or 02, use cumulative item counts the same way for a global row or line ordinal. Local indices subtract the preceding total. A cell additionally requires a column ordinal below width. To obtain a span `[x,y)`, verify 0 ≤ x ≤ y ≤ sourceBytes, retrieve precisely the intersecting parts as needed, and trim to the selected bytes. Empty spans return no bytes. A text API MUST check requested Unicode boundaries. The graph always uses the complete asset digest and global indices and offsets. No graph or new asset key is generated for a part. Never reset a document's identity at a chunk boundary.

For Archive partial access follow §6.3. Validate the header, directory, MAP and chosen parts, including directory adjacency, kinds and keys, size and item ranges, codec, record digests and local grammar where defined. A raw span alone confers no text, row, type or document validity. Without a prior full validation of the same committed archive, cumulative counts, placement and the claimed whole-source digest remain assertions by the writer. Disclose those dependencies and the omitted parts. A Stream chain supplies no independent random access.

Misplaced, missing, extra or wrongly keyed records fail `E_ORDER`. Layout, boundary, length-sum, width and item-count violations fail `E_MAP`. A wrong digest fails `E_HASH`. Preserve more specific primitive, table and complete-source errors.

### 9.3 TABLE · Reversible CSV columns

TABLE (kind `33`) represents one asset with implicit profile `02` and media `text/csv`. It consumes exactly one ordinary asset key and may replace an ASSET in either Archive or Stream. Apply the enclosing record codec once to the entire body. No profile octet, media string or second copy of the CSV follows.

```
TABLE.body = sourceBytes:U digest:octet[32] n:U m:U endings:octet[n] columns:B[m]
Column     = quoted:octet[ceil(n/8)] Values
Values     = 00 T[n] / 01 Fixed / 02 Fixed
Fixed      = scale:octet width:octet codes:U[n] count:U Override[count]
Override   = row:U spelling:T
```

The m length-delimited column bodies appear in left-to-right order. Each B contains exactly one Column. Its values run top to bottom. Row count n and column count m MUST both be zero or both positive. Check dimensions, their product, reconstructed bytes and expansion against limits before committing resources. The endings vector runs in row order. Each ending is `01` for LF or `02` for CRLF. Only the final row MAY use `00` for no ending. Bit `i mod 8` of quoted byte `floor(i/8)` is 1 for a quoted field at row i and 0 for an unquoted field, least significant bit first. Unused high bits MUST be zero.

- `00` stores the decoded string of every field directly.
- For `01` and `02`, decode each entry of codes as a signed 64-bit integer using the zigzag rule of §5.1 tag `06`. For `01`, these integers are coefficients. For `02`, each integer is the difference from the preceding coefficient, starting from zero. Each addition MUST fit signed 64 bits. No wrap or saturation is allowed.
- The scale s is 0 through 18 and minimum integral width w is 1 through 255. A coefficient c represents exactly `c × 10^(−s)`. Predict a string by padding the decimal digits of the magnitude of c with leading zeroes to at least w + s digits. For positive s insert a full stop before the last s digits. Prefix a minus sign only for negative c. Compute the magnitude of the minimum signed value without signed overflow.
- Require at most n overrides in strictly increasing zero-based row order within bounds. Each spelling MUST differ from its prediction, match the entire ASCII pattern `[+-]?[0-9]+(?:\.[0-9]+)?` and equal the same numeric value exactly. Compare in decimal without rounding. Use that spelling as the decoded field. For example, coefficient 120 at scale 2 and width 1 predicts `1.20`. The spelling `+01.2` is valid, `1.21` is invalid.

Reconstruct each field in UTF-8. A flagged field doubles internal double quotes and encloses the result in double quotes. An unflagged field MUST exclude double quote, comma, CR and LF. Join fields with one comma and append the exact ending per row. Require the whole result to match sourceBytes and the SHA-256 digest, then require Profile U §U.4.4 parsing to reproduce the same dimensions and strings. In particular, zero bytes cannot represent one unquoted empty field in an unterminated row. The generated graph and, when selected, the Profile T asset row use the reconstructed source exactly as for ASSET.

Use `E_TABLE` for malformed dimensions, endings, flags, column tags, numeric fields, overrides, coefficient overflow and illegal unquoted fields. Primitive encoding and limit errors retain their usual codes. Use `E_LENGTH` for source length disagreement, `E_HASH` for digest mismatch and `E_PROFILE` for CSV admission or reparse failure.

Numeric columns are a storage choice. A physical coefficient conveys no authority to change a cell's RDF datatype, interpret an identifier as a measurement, treat a first row as a header or infer nulls. Use text for a column whose values cannot all be represented exactly. Empty strings, the literal text `null` and the text `NULL` remain distinct as specified by Profile U §U.4.4. A column length permits skipping other columns **after** decoding its enclosing record. A selected column alone cannot establish full source recovery.

## 10. Files and HTTP negotiation

### 10.1 Binding selection

The suggested suffix is `.itp` for all standalone modes. Use `application/octet-stream` for unregistered deployments by agreement. A filename, HTTP field or asset media type never overrides the parsed header. An explicit mode mismatch fails `E_MODE`. A sequence endpoint requires separate agreement, including its unit count or open-ended status.

### 10.2 HTTP field conventions

These experimental bilateral conventions apply only to endpoints negotiating this binary protocol. They introduce no fields into H, R or the logical unit. An endpoint implementing this negotiation MUST apply the following rules.

| Request field | Selection |
|---|---|
| `Isotrip-Mode: archive` | One `itp-a` representation |
| `Isotrip-Mode: stream` | One `itp-s` representation |
| `Isotrip-Mode: compact` | One `itp-c` representation |
| No `Isotrip-Mode` | Sender's self-contained default |

The response MUST identify the selected mode in `Isotrip-Mode`. An unsupported requested mode yields HTTP 406. The optional request field `Isotrip-Priors` contains a comma-separated list of 64-character lowercase hex prior IDs with optional surrounding spaces or horizontal tabs per element. A malformed list yields HTTP 400. Absence permits no external dependencies. A sender MAY choose a self-contained representation regardless of the list. It MUST NOT select an unoffered external dependency. Use `Vary: Isotrip-Mode, Isotrip-Priors` for shared cacheable negotiated responses, adding other selecting fields as applicable.

### 10.3 Archive ranges

Use a representation whose byte ranges map to the encoded Archive without additional content coding. Retrieve the header, final 44 bytes and directory before deriving record ranges. Verify response status, `Content-Range` and complete length. Bind requests to one immutable version with a strong validator, a trusted root plus consistent length and verified extents, or both. Never splice different representations. A full response to a Range request MUST be processed as a fresh full read within bounds or refused. Partial results obey §6.3. HTTP byte ranges use inclusive end positions. For an internal nonempty half-open interval `[x,y)`, the final requested byte is `y−1`.

## 11. Limits and trust boundaries

### 11.1 Resource accounting

Publish ceilings for stored bytes, raw bytes per record and per unit, Zstandard window, directory length, record count, active terms and expanded term bytes, vector length, emitted row and graph events, triple depth, asset count and bytes, document nesting, MAP parts, matrix cells, page count, schema bytes, constructor depth, numeric digits, typed nodes, generated statements, output bytes and total working memory. Enforce ceilings on all paths. Exhaustion of a declared resource ceiling fails `E_LIMIT`. Resource limits cannot relax Compact's protocol bounds.

Count occurrences before set deduplication, including repeated declarations. Charge logical expansion even for zero-width vectors, repeated prefixes and nested references. Retain cumulative work charges across page and epoch resets. Check cancellation even when there is no output. Document how memory, intermediate copies and staged results are counted. No universal allocation size is assumed.

### 11.2 Input, integrity and compression contexts

Treat input as untrusted data. Receipt of an IRI, media type, profile, context or embedded payload MUST NOT trigger execution, rendering, ambient file access or network access. Use only dependencies explicitly supplied or authorized for the operation. Never decompress into unchecked sizes or expose sensitive content through diagnostic logs. Archive requests under §10.3 require an explicitly selected transport operation.

An integrity check can establish that bytes agree with a commitment. Authenticity requires an independently trusted commitment or channel. A consumer relying on a separately supplied expected root, chain, Compact commitment or file digest MUST require agreement before making the corresponding claim. A selected extent also requires its decoding context and an authenticated relationship to the chosen unit (§6.3).

Encoders MUST isolate private data from unrelated principals when building reusable priors, and MUST NOT publish a trained prior without authorization to disclose its contents. A host that exposes encoded lengths across trust boundaries SHOULD isolate secret and untrusted inputs into separate units with separate compression histories. A shared dictionary can reveal training fragments. A content identifier can reveal that a party already holds a particular object. Treat prior advertisements and access logs accordingly. See [RFC 8878 §8](https://www.rfc-editor.org/rfc/rfc8878#section-8) and [RFC 9110 §17.6](https://www.rfc-editor.org/rfc/rfc9110#section-17.6).

## 12. Diagnostics and results

Apply Core §7. Binary implementations MUST expose the applicable code. Report the first established fatal defect for independent simultaneous errors. A reader need not decompress corrupt input to find a deeper error. A missing required prior is a dependency refusal with the specific code `E_PRIOR`. Unknown critical input and malformed fields are fatal. No corrupt prefix can count as a committed unit.

| Code | Binary condition |
|---|---|
| `E_MAGIC`, `E_VERSION`, `E_MODE`, `E_FLAGS` | Invalid magic, wire revision, mode or reserved header respectively |
| `E_EOF`, `E_END`, `E_TRAILING` | Truncated field, Stream ending between records without END, or unconsumed body or standalone input bytes |
| `E_VARINT`, `E_LENGTH`, `E_UTF8` | Invalid U, inconsistent decoded length, or malformed T |
| `E_INDEX`, `E_ROOT`, `E_HASH` | Invalid directory, extents or trailer, Archive root mismatch, or record, chain, source, Compact or expected commitment mismatch |
| `E_ORDER` | Unknown kind, invalid placement, key, group dimensions, order, missing prescribed column or invalid epoch transition |
| `E_CODEC`, `E_PRIOR` | Unsupported or invalid compression framing or Compact selector, or invalid, missing or mismatched prior |
| `E_TERM`, `E_REF` | Invalid tag, components, role or prefix, or absent, forbidden zero, forward or discarded ID |
| `E_VECTOR` | Unsupported vector encoding or COLUMN form, invalid width, padding, degree or arithmetic overflow in a vector |
| `E_PROFILE`, `E_OWNERSHIP`, `E_TABLE` | Invalid asset profile, media or source grammar, owned-graph conflict, or malformed TABLE or TABLEPART body |
| `E_PAGE`, `E_MAP` | Page assignment or graph placement failure, or source-part manifest disagreement |
| `E_SCHEMA`, `E_BIND`, `E_TYPE` | Invalid schema, binding integrity or association failure, or value outside the declaration |
| `E_LAYOUT` | A separately claimed Archive layout fails its invariant |
| `E_CONTEXT`, `E_BEARER`, `E_PADDING` | Missing or stale Radio assignment, unavailable transport guarantee or invalid trailing field bits |
| `E_ROUTE`, `E_SELECTION`, `E_LOSS` | Unavailable mapping, missing or invalid selection, or unauthorized loss |
| `E_LIMIT`, `E_CANCEL`, `E_IO`, `E_PARTIAL` | Resource refusal, cancellation, host or sink failure, or incomplete inspection |

Use the more specific condition in the applicable grammar. For example, an invalid U inside a TABLE is `E_VARINT`, a row-count disagreement with a MAP is `E_MAP` and a malformed CSV after TABLE reconstruction is `E_PROFILE`. Report zero-based record and wire-byte positions where known. A Compact input has no R index. A partial result MUST disclose the verified scope, dependencies and omissions. An operation aborted after provisional events MUST be distinguishable from a refusal before any events.

For routes under Core §§4–6 use the format tokens in the opening table for files and `radio-1` for datagrams. Report external prior dependencies as `prior:<hex>`, with the full lowercase package ID. For byte output, distinguish the complete file digest from all inner commitments (§8). Include type checks and their pin status whenever bindings are offered or required. Reports are out of band. They MUST NOT add statements to the unit.

## 13. Conformance and evidence

A claim names the document edition, file revision or datagram profile, role, supported optional operations, limits and implementation configuration. Apply Core §8. Publish the build, platform, route and counts of discovered, applicable, attempted, passed, refused as expected, refused for resource limits, failed and skipped cases. State whether counts overlap. Unsupported cases cannot count as positive passes. A named test suite is evidence only about cases actually exercised.

The following evidence is required for the applicable role or option. A Binary Reader exercises every admissible representation, including optimizations. A Binary Writer demonstrates its mandatory outputs and every choice it offers, with independent decoding and comparison against the input. A `wire` claim compares the exact output bytes with the particular input bytes being preserved. An implementation claiming both roles demonstrates cross-mode repacking. The evidence labels below are local to this specification.

| ID | Required evidence |
|---|---|
| B01 | Exercise all three empty units, one-quad examples, two encodings of one dataset and a named graph with zero quads. Detect wrong magic, version, mode and reserved bits. |
| B02 | Reuse a blank across graphs and resets. Compare nested terms, an unasserted outer triple, multiple reifiers, duplicate rows, unknown datatypes, direction and distinct lexical forms. |
| B03 | Exercise vector encodings, non-byte alignment, widths 0 and 64, all codecs, term preloads, inline and external priors. Reject mutated references, padding, lengths, order and digests. Include missing and substituted packages. |
| B04 | Exercise every two-chunk split of small valid Streams and truncation at every byte. Test missing END, swapped records, stale IDs and interleaved cancellation. For sequence handling include an invalid second unit and an empty sequence. |
| B05 | Repack Archive → Stream → Archive and Stream → Archive → Stream with different IDs and record boundaries. Compare §2.1 unit equality and all source bytes. |
| B06 | Verify generated graphs against independent expected triples. Exercise conflicting graph ownership, duplicate JSON member names, ragged CSV, line endings, BOM policy, impossible edits and exact extraction. |
| B07 | Exercise every Compact selector, zero payload, empty graph, exact ceilings and overflows. Test every truncated prefix, a changed selector and a bad commitment. Repack an eligible dataset across all three modes. |
| B08 | Mix ASSET, TABLE and mapped parts in both eligible modes. Verify cell and document locations, all one-cut splits of small sources, embedded LF, quotes, UTF-8 cuts, sizes, counts, illegal part placement, damaged selected and unselected parts. |
| B09 | Reconstruct text, absolute and delta TABLE columns with fractional overrides, negative zero, minimum integer, overflow and invalid quote flags. Compare the source and every generated statement with ASSET. |
| B10 | Compare PAGE with global groups. Test local ID resets, cross-page blanks, empty buckets, globally empty graphs, a wrong bucket with recomputed digests and partial query disclosure. |
| B11 | For profile `04`, test every constructor, empty sources, UTF-8 pin bytes, duplicate members, late mismatches, type substitution, absent versus null, integer precision, exact scale, bad Base64 and malformed bounds. Require refusal when a required external pin is missing. |
| B12 | For range access, test stale ranges, a corrupt leaf, unavailable prior, extraction, independent verification and disclosure of omitted scope. For HTTP negotiation, test mode selection, self-contained defaults and malformed or unoffered prior IDs. |
| B13 | For `size-v1`, independently price every declared trial with raw, compressed and dependency costs. Show a winning and a losing trial for storage alternatives. |
| B14 | For predicate-1, validate both dictionaries, duplicate-term and duplicate-pair refusals, graph catalogue and selected numeric joins against term comparison. Check rejection of indexes from a different root. |
| B15 | For Radio Field Codec, exercise every width from 0 to 32, non-aligned fields, zero-width constants, full slot range, 130-byte upper bound, spare codes, padding, truncation and surplus. Verify unchanged output on failure. |
| B16 | For a Radio Endpoint add missing or wrong context, schema, units, stale epoch, failed bearer protection and insufficient budget. Demonstrate independent handling across loss and sequence wrap. |
| B17 | For a Radio Gateway verify both packet → Archive → identical packet and packet → Stream → identical packet with no sender cache. Reject tampered metadata, extra claims and an untrusted assignment. Confirm that recovering bytes never triggers transmission. |
| B18 | For each negotiated file route demonstrate Core reports, an independent accept and refusal, no silent mode fallback, changed wire but equal unit on repack and recovery using only declared artifacts. |

## 14. References

The following references fix the interpretation of this edition. Changes to external publications do not automatically change the wire revision.

- [isotrip interchange and fidelity contract, edition 0.3](../fidelity/isotrip-fidelity-0.3.md). Core §§1–8 and Profile U are normative. Profile T governs separately selected T5 operations.
- BCP 14, [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) and [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174).
- [RDF 1.2 Concepts and Abstract Data Model, 16 November 2026](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/), especially §§2–4. [RFC 3987 · IRIs](https://www.rfc-editor.org/rfc/rfc3987) and [BCP 47 · Language tags](https://www.rfc-editor.org/rfc/rfc5646).
- [RFC 3629 · UTF-8](https://www.rfc-editor.org/rfc/rfc3629) and [FIPS 180-4 · Secure Hash Standard](https://csrc.nist.gov/pubs/fips/180-4/upd1/final).
- [RFC 8878 · Zstandard](https://www.rfc-editor.org/rfc/rfc8878) with [RFC 9659 · Window sizing update](https://www.rfc-editor.org/rfc/rfc9659).
- [RFC 9110 · HTTP Semantics](https://www.rfc-editor.org/rfc/rfc9110) for the optional HTTP binding.
- [TriG 1.2, 26 November 2026](https://www.w3.org/TR/2026/WD-rdf12-trig-20261126/), informative notation for the final example.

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

### 15.1 An annotated and typed Archive, byte by byte

The kit's `wire-00-02/query/annotated.itp` is a 1,601-byte file with one explicit review and two assets. The following half-open ranges account for every byte. The stored count excludes R framing for records. No expanded graph or sidecar is included.

| Byte range | Object | Stored payload | Extent |
|---|---|---:|---:|
| [0,8) | Header | — | 8 |
| [8,165) | DICT for the three review terms | 150 | 157 |
| [165,177) | GROUP, default graph | 7 | 12 |
| [177,186) | COLUMN, review literal | 4 | 9 |
| [186,1065) | TABLE, key 1 | 871 | 879 |
| [1065,1378) | ASSET, key 2, profile 04 | 306 | 313 |
| [1378,1557) | Directory of five entries | — | 179 |
| [1557,1601) | Directory length, root and IEND | — | 44 |

The TABLE decompresses to a 21,376-byte body and reconstructs 27,136 original CSV bytes. The second record carrying an asset decompresses to a 451-byte ASSET body. The 431-byte declaration pins a schema for the CSV. The independent review is about the first cell of row 42. Read its object from the explicit dataset and recover the text `0011` from the generated view. Removing the review while retaining both sources changes the unit.

The `itp-repack-1` exercise changed this Archive to a 3,238-byte Stream using a source ASSET and back to a 3,298-byte Archive with fresh IDs. The unit survived. None of the three file digests matched. The two external reports in `examples/` bind these handoffs. The outer request and report in `chain/` bind their order and the final comparison under Core §5.2. A receiver requesting `wire` needs the original encoded bytes.

*End of working draft 0.3 · Binary wire revision `00 02`.*
