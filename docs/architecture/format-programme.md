<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# The programme of 48 formats checked against the format rule

The format rule states that a format is a definition and that code names no
format. This document checks the boundaries of that rule on paper against all
48 rows of the adapter programme in
[section 8 of the proposal](../../spec/isotrip-proposal-0.3.md), so that the
design does not fit only the formats that exist today. For each row it states
what a definition declares for the reader and for the writer, what stays code
and where a boundary does not reach. It writes no reader or writer and
proposes no code.

## The rule and the boundaries under test

A format is a definition. Code names no format. An algorithm stays code, as a
typed operation with bounded operands. Every choice and every composition is
declared.

The check tests six boundaries. The closing section cites them as boundary 1
to boundary 6.

1. **Definition.** A definition declares every choice and composition: the
   envelope and its parts, their order and extents; what is read, skipped or
   refused; the encodings admitted and the one the writer produces; presence
   and nesting; the mapping of physical values to typed values. An algorithm
   stays code as an operation with bounded operands.
2. **Models.** The list of models is open. A model states its order, its
   identity and scope, its coordinates and its components.
3. **Parts.** A source or a product is a bounded named set of parts. One part
   is the simple case.
4. **Comparison.** Each claim names the comparison it needs.
5. **Mapping.** A conversion between two formats needs a checked mapping. No
   universal representation in memory is required.
6. **Refusal and limits.** A refusal of an unsupported feature comes from the
   definition, which does not admit it, or from the registry, which holds no
   operation for it. An operation rejects a corrupt length, offset, structure
   or arithmetic result, stops for cancellation and enforces the budget of
   the caller. Limits come from the caller.

## How to read the tables

Each wave of section 8 has one table with one row for each format of that
wave. The columns are the number and the format as section 8 names them, then:

- **Model.** The model with its order, identity, scope and coordinates or
  components, where they matter.
- **Parts.** The parts of a source or product that is more than one file or
  stream. `One` means one primary part and no dependency.
- **Reader declares.** What a definition declares for the reader, beyond the
  envelope, to pass the reader test of section 8.
- **Writer declares.** The same for the writer test.
- **Stays code.** The operations, named plainly.
- **Gap.** A distinction that the model cannot carry, or a case that the
  boundaries do not cover. A gap cites the change of the closing section that
  it requires, as C1 to C12. `None` means that the row was checked and no gap
  was found.

Every row also declares its envelope, its order and extents, the encodings
admitted and the one a request selects, and its limits. The limits come from
the caller. The cells list only what lies beyond that.

The comparison names are those of the
[fidelity contract](../../spec/fidelity/isotrip-fidelity-0.3.md): `wire`,
`source`, `unit`, `dataset`, `typed` and `view`. A `view` names the comparator
of its model in the claim. Profile U.6 of the fidelity contract defines the typed
values that a mapping targets. It holds booleans, integers, ranges, scaled
decimals, rationals, text, enumerations, octets, a UTC second-precision
instant, sequences, records, choices and nullable values.

A fact about a format is stated only as far as its published specification
makes it certain. `Unsure` marks a statement that the published
specification, as read here, does not settle. Where a row names a feature of
a format, the edition of the format is part of the definition.

| Term | Meaning in this document |
| --- | --- |
| Part | A named, bounded set of octets of a source or a product: a file, a stream, an archive member, a named blob or a fragment. A part has a role: primary, companion, dependency or witness. |
| Dependency | A part that interprets another part and is bound by a digest: a schema, a dictionary, a message definition, zone data, a context. |
| Bound value | A value supplied by the source or by the request that fixes a choice: a delimiter, a version, a transfer syntax, a codec. |
| Identity | One of four kinds: by value (an IRI, a literal, a formula), by label in a scope (a blank node, an anchor, a key, an identifier), by occurrence (a position in an order) and by content address. |
| Scope | The extent in which a label denotes one thing. A scope can nest and can hold state that later content updates. |
| Coordinates | A point, a run, a range, a rectangle or a set of intervals that locates a component. |
| Presence | The states of a slot: missing, empty, null or valued. A format can add a stored default. |
| Sentinel | A value inside the data that stands for a missing value. |
| Atom | The smallest value that has an equality of its own: a bit pattern, a number, a calendar value, a text. |
| Comparator | The equality of a model, named by a `view` claim. |
| Derived component | A component computed from others under a definition or a dependency. |
| Window | A finite extent over which a claim about an unbounded description holds. |

## Baseline: six native formats

| # and format | Model | Parts | Reader declares | Writer declares | Stays code | Gap |
| --- | --- | --- | --- | --- | --- | --- |
| 1 CSV | Matrix of strings, rows of independent length. Order: row, then cell. Identity: occurrence. Scope: document. Coordinates: row and cell. | One | Delimiter, quote and line-end forms; doubled quote; encoding and mark; every cell a string; an empty cell and a missing cell stay distinct; no header inferred. | One form: quoting rule, line end, final terminator. A ragged row is refused under a rectangular route. No padding is invented. | Record splitter with quote state; quoting; rebuild of the spelling witness. | The rectangular matrix of the route cannot carry a missing cell. Rows keep their own length, and rectangular is an admission that the route states (C9). Spelling travels as the shape witness. |
| 2 JSON | Ordered tree of value occurrences. Order: member and element order. Identity: occurrence. Scope: document. Coordinates: path of positions. | One | Duplicate members kept as separate occurrences; number token kept as spelled; escapes decoded; typed reading of a token, such as a 17-digit integer, declared. | Members in model order; number token as stored; an exact route into a target that collapses keys is refused. | Tokenizer; escape decode and encode; UTF-8 check. | None. Checked duplicates, number spelling and lone surrogate escapes. A lone surrogate stays as spelling and is refused at the text mapping. The key-collapsing refusal belongs to the mapping (C9). |
| 3 TriG | RDF dataset: quads and a set of graph names. Order: none. Identity: terms by value; blank nodes by label in scope. Scope: document. | One | Syntax edition, with triple terms and the reifier and annotation forms; base and prefix directives and their extent; graph block forms; an empty block declares a graph; blank labels shared across the document; literal spelling and tag direction kept. | A block for every declared graph, empty ones included; shared blank labels; prefix policy; nested triple terms. | Tokenizer; IRI resolution; escape decode; label allocation; collection expansion. | None. Prefixes, whitespace and statement order lie outside the dataset and need source capture. |
| 4 Turtle | RDF graph. Order: none. Identity: terms by value; blank nodes by label. Scope: document. | One | Base supplied by the caller and replaced by a directive from that point on; relative IRIs resolved under it; a relative IRI with no base is a refusal; the grammar admits no graph block. | Lexical forms kept. A whole dataset with a named graph is refused because no mapping covers it, only a selected graph. | Tokenizer; IRI resolution; escape decode. | None. |
| 5 N-Triples | RDF graph. Order: line order, not significant. Identity: terms by value; blank nodes by label. Scope: document. | One | Line grammar; escapes decode to the scalar they name; tag case lowered; edition selects triple terms and direction. | Escape set produced; one statement per line; reparse of difficult Unicode and tagged literals under the edition. | Line splitter; escape decode; scalar check. | None. An escaped and a raw spelling of one character differ only as source spelling. |
| 6 N-Quads | Set of quads with no set of graph names. Order: none. Identity: terms by value; blank nodes by label. Scope: document, across graph and statement positions. | One | Document-wide blank labels, one node in every position; default graph by omission; edition. | Graph membership of every quad. An empty named graph is refused under dataset equality. | As N-Triples; label allocation. | A graph name exists only through a quad. The mapping from a dataset is partial and states its domain: no empty named graph (C9). |

## Wave 1: everyday interchange and analytics

| # and format | Model | Parts | Reader declares | Writer declares | Stays code | Gap |
| --- | --- | --- | --- | --- | --- | --- |
| 7 XML | Namespace-aware node tree. Order: children in document order, text segments between elements. Identity: occurrence; names by namespace and local name. Scope: namespace bindings by element subtree. Coordinates: path of child positions. | One. External entities and subsets are not loaded. | Edition; encoding rule; DOCTYPE admitted or refused; internal entities expanded under a budget; attributes keyed by expanded name; text segmentation and whitespace rule; comments and instructions kept or skipped with disclosure. | Content order; one prefix per namespace by policy; characters outside the XML character set refused; escape set; encoding. | Namespace stack; entity expansion; line-end and attribute-value normalization; character class check; encoding detection. | Mixed content: the comparator states how adjacent text segments, whitespace-only text and CDATA spelling compare (C5). Prefixes, attribute order and comments lie outside identity and are disclosed (C8). |
| 8 YAML | Tagged node graph. Order: sequence order; mapping pairs as spelled, not significant. Identity: node, by anchor label. Scope: document, within a stream of documents. Coordinates: path from the root, alias edges. | One stream of documents; each is a scope. | Edition by directive; tag resolver table pinned; non-string keys kept as nodes; an alias binds to the nearest earlier anchor of its label; merge key rule by edition; cycles admitted in the model. | Anchor names by policy; sharing reproduced; a cyclic graph lies outside the admitted scope and is refused before emission; scalar style and document markers. | Scalar canonical form per tag; node equality for keys; alias expansion under a budget; cycle test; indentation scanner. | `typed` equality sees no sharing, so the claim needs a node-graph comparator (C4, C5). A non-string key has no place in a map-shaped target, and the mapping refuses it (C9). |
| 9 TOML | Typed configuration tree. Order: array order; table keys unordered. Identity: key within table. Scope: document. Coordinates: key path, array index. | One | Edition pinned, because 1.0.0 and 1.1.0 differ; offset date-time, local date-time, local date and local time kept apart; 64-bit signed integers; float specials; dotted keys and implied tables; duplicates refused. | Scalars before sub-table headers; arrays of tables as repeated headers; no zone added to a local value; inline form by policy. | Key path assembly; date and time field checks; number conversion. | A local date or time has no instant, and an offset value has a spelled offset. The `utc` atom of Profile U.6 holds neither (C5). |
| 10 CBOR | Data items. Order: array order; map pairs in encoded order. Identity: occurrence. Scope: one item or a sequence. Coordinates: path with key items. | One | Well-formed and valid kept apart; byte and text strings; any item as map key; duplicate keys kept or refused; tag table with admitted tags, content rule and typed mapping; an unknown tag kept as number and item, or refused; indefinite forms; simple values; float widths. | One serialization from the admitted set, preferred or deterministic, with the declared map key order (bytewise and length-first are both published); bignum tags only outside the 64-bit range. | Integer width coding; float width conversion; bignum arithmetic under a digit budget; UTF-8 check; key sort. | Floats, `undefined` and simple values have no atom in Profile U.6, and one integer has several encodings. `typed` hides distinctions that the reader test names (C5). |
| 11 MessagePack | Value tree. Order: array order; map pairs in encoded order, duplicates kept. Identity: occurrence. Scope: one value or a sequence of values. Coordinates: path with key values. | One | Type families: nil, boolean, integer, float widths, string, binary, array, map, extension. Extension table: code and bytes kept, the timestamp code decoded in its forms. Edition, because the revised format splits string from binary. | Integer width rule; extension code and bytes as stored; string or binary by model kind; an integer beyond the target range is refused. | Width coding; float conversion; timestamp field check, with nanoseconds below one billion. | One integer has several encodings, and the unsigned 64-bit range exceeds signed targets. The claim names `view` or `source` (C5, C9). Unsure: how a sequence of top-level values is delimited, because the format has no framing. |
| 12 BSON | Ordered typed document. Order: element order, duplicates kept. Identity: occurrence. Scope: document; nested documents and arrays own their element lists. Coordinates: key path. | One | Element type table; length prefix equals the bytes consumed; key is NUL-free text; binary subtype table, including the legacy subtype that carries an inner length; object identifier bytes; date as signed milliseconds; `decimal128` forms; deprecated types refused or kept opaque. | Type tag kept; a key with a NUL is refused; decimal and date ranges checked; one binary form per subtype. | Length-prefixed walker; `decimal128` codec; date range check. | The `decimal128` type carries NaN, infinities, signed zero and non-canonical forms that the scaled atom cannot hold (C5). The legacy binary subtype repeats its length inside the payload, and an operation checks the repeat. |
| 13 Apache Avro | Schema-bound record stream. Order: block order, record order. Identity: occurrence; union branch by index and name. Scope: one writer schema per container. Coordinates: block and record. | Container file with a header that holds the schema, blocks and a sync marker; or one datum with the schema bound by fingerprint or supplied. The schema is a part. | Three envelopes admitted: container, single object, raw. Schema JSON read by a definition of its own: admitted subset, names, aliases, logical-type annotations. Writer and reader schema resolution. Codec from the header. An unknown logical type is read as its underlying type, with disclosure. | The intended branch by index; codec; sync marker; schema embedded or fingerprinted; logical types only where admitted. | Zigzag varint; block walker; codecs; schema resolution; canonical form and 64-bit fingerprint; decimal conversion. | The schema is a dependency that can sit in the source or outside it (C1, C3). Codec and envelope are bound by the header (C2). The skip of an unknown annotation needs a disclosure (C8). |
| 14 Protocol Buffers | Descriptor-bound message. Order: repeated elements in wire order; field order not significant. Identity: field number. Scope: message; one descriptor set. Coordinates: field-number path. | Serialized message; descriptor set as dependency. | Descriptor edition, which fixes presence, enum openness and string validation; packed and unpacked repeated fields; a later singular field wins and embedded messages merge; the last oneof member wins; map entries; unknown fields kept as number, wire type and bytes when claimed. | Field order rule; packing; explicit-presence fields written; unknown fields re-emitted when claimed; the active oneof member. | Varint and zigzag; wire-type walker; group skip; UTF-8 check; merge fold. | The fold of repeated records loses duplicates and interleaving, and serialization is not canonical, so `wire` and `source` need the bytes (C10). An implicit-presence scalar equal to its default is unobservable (C7). The descriptor is a dependency (C3). |
| 15 Apache Arrow IPC | Typed record batches. Order: batch, column, row. Identity: occurrence; dictionary by id. Scope: one schema; dictionary state per stream. Coordinates: batch, column, row. | One stream, or one file with a footer. | Stream and file as two envelopes; metadata version; schema and field metadata; type table with nested, union and decimal precision and scale; validity bitmap or none; dictionary batches that replace or extend; body compression; endianness. | The chosen envelope; empty batches; decimals at the declared scale; dictionary delta or replacement; alignment and padding. | Bitmap codec; offset buffer checks; buffer decompression; metadata verifier; decimal conversion. | Dictionary values persist across batches, so scope holds state that messages update (C4). Bytes under a null slot are undefined, so `wire` and `typed` differ (C5). The writer's envelope is chosen by the request (C2). |
| 16 Apache Parquet | Typed columnar table. Order: row group, row; columns in schema order. Identity: occurrence. Scope: file schema. Coordinates: row group, column chunk, row. | One file with a footer. A partitioned dataset carries values in part names and lies outside the row. | Footer read from its Thrift compact encoding; physical type and logical annotation table; levels that keep null, empty list and list holding null apart, with legacy list shapes by declared rules; page versions; encodings; compression table; decimal precision; timestamp unit and UTC flag; an unknown annotation refused, or read as its physical type with disclosure. | One list shape; levels; page version and encodings by request; statistics as derived. | Level codec; run-length and bit-packing hybrid; delta and dictionary codecs; page decompression; Thrift compact walker. | A list slot has three presence states (C7). The refusal of an unknown annotation is a declared choice and not an adapter decision (C8). A timestamp with and without UTC adjustment needs two atoms (C5). |
| 17 XLSX | Ordered worksheets of addressed cells. Order: sheet order; cells by address. Identity: cell by sheet, row and column. Scope: workbook. Coordinates: address; range for a merge or a shared formula. | ZIP package of named parts: workbook, sheets, shared strings, styles, relationships, content types. | Package rules: part names, relationship types, content types; duplicate ZIP entry names refused; encrypted and macro parts refused or excluded. Cell type table. Formulas kept as text and never evaluated, with shared ranges and the cached value apart. Strings from the shared table or inline. The style chain decides whether a number is a date; epoch flag. | Identifiers as strings; chosen epoch; string policy; date styles; formulas as text, with a cached value by declaration. | ZIP directory and inflate; address parse; shared formula translation; serial date conversion with the 1900 leap-year quirk; format code classifier. | A cell's meaning comes from other parts through declared references (C1). The cached value is the producer's claim and compares apart from the formula (C5). An empty styled cell differs from an absent cell (C7). |
| 18 SQLite | Relational snapshot. Order: none for rows; columns as declared. Identity: row by key within table. Scope: database. Coordinates: table, key, column. | Main file; the write-ahead log and shared-memory file when the database is in log mode. | Header: page size, text encoding. Record serial types. Value class per value (null, integer, real, text, blob) apart from the declared column type. Schema text read by a definition of its SQL subset. Key rule: row id, primary key, tables without row id. Views, triggers and virtual tables skipped or refused as declared. Log frames applied or refused. | Fresh database in one transaction; generated declarations with type names and constraints; value classes kept; explicit keys. | Varint; B-tree walk with cycle check; overflow and free lists; text re-encoding; log replay with checksums. | The log is a second part that changes the snapshot (C1). Constraint and generated-column expressions are SQL text, so their comparison is text under a tokenization and never semantic (C5). |

Two semantic mappings run beside Wave 1 and add no row to the count of 48.

| Mapping | Model | Parts | Reader declares | Writer declares | Stays code | Gap |
| --- | --- | --- | --- | --- | --- | --- |
| JSON-LD | RDF dataset reached from a JSON tree by a pinned procedure. Order: none. Identity: terms by value; blank nodes by label. Scope: document. | Document; pinned context documents as dependencies. | Contexts supplied and pinned, none fetched; processing mode, base and options; generalized RDF off; direction handling; unsupported terms refused. | Re-expand the output and compare the dataset; no native number coercion; language directions, triple terms and empty named graphs refused where the target cannot hold them. | Expansion and RDF conversion procedure; IRI resolution. | The definition is a procedure (C11). The contexts are dependencies (C3). |
| RDF/XML | RDF graph. Order: none. Identity: terms by value; blank nodes by label. Scope: base and language by element subtree. | One | Base and language inherited down the subtree; node and property element forms; reserved names. | Terms that cannot split into a valid XML name and namespace are refused; triple terms and direction follow the support of the writer. | XML tree reading; IRI resolution; name splitting. | Scope nests by subtree (C4). |

## Wave 2: graphs, exchange packages and schema-driven applications

| # and format | Model | Parts | Reader declares | Writer declares | Stays code | Gap |
| --- | --- | --- | --- | --- | --- | --- |
| 19 Notation3 | Scoped formulae and variables. Order: none within a formula. Identity: terms by value; a formula by its content; variables and blank nodes by label in the enclosing formula. Scope: formula nesting. Coordinates: formula path. | One | Edition pinned; quantifier forms and the scope each gives (unsure: the default scope of a quick variable differs between published editions); formula as a term; list terms; implication as an ordinary predicate, never evaluated. | Braces and quantifiers at the right scope; quotation kept; a flat projection is refused when formula equality is requested. | Scope stack; bounded isomorphism of formula content; IRI resolution. | A formula is a term identified by its content, with a scope of its own. The comparator is nested isomorphism with quantifier placement (C4, C5). The flat refusal comes from the declared comparisons of the mapping (C9). |
| 20 Jelly RDF | Ordered RDF stream. Order: frame, row. Identity: terms by value; blank nodes by label in the scope that the definition states. Scope: stream and frame, with lookup state per stream. Coordinates: frame and row. | One stream of frames, or several streams in sequence. | Stream options: physical and logical type, lookup sizes, version, and flags for generalized statements and quoted triples, admitted or refused. Frame rows and graph start and end rows. Lookup tables updated by rows. Repeat coding. The scope rule for blank labels (unsure whether it is per frame, per stream or an option). | Frame size by request; table updates; fresh labels so that scopes do not merge; graph start and end rows, empty graphs included, under a graph-carrying logical type. | Protobuf walker; lookup table with entry ids and eviction; delta and repeat coding; label allocation. | `dataset` equality drops frame boundaries and scope. The claim names a `view` over the frame sequence with a scope map (C4, C5). |
| 21 HDT | Indexed RDF graph. Order: triples in the declared index order, not significant. Identity: terms by value; ids are a role and a number. Scope: file. Coordinates: ids per role. | Data file; an optional separate index file. | Control records; header triples as RDF text; dictionary kind with four sections (shared, subjects, objects, predicates) and separate id ranges; front-coded sections with a block size; term string form; triples kind and order; checksums; RDF 1.2 terms not admitted. | Dictionary sorted by the declared order; ids by role; shared section for terms in both roles; triples index; header; checksums; index file by request. | Front coding; variable-length and bit-packed arrays; bitmaps with rank and select; CRC; sort and merge under a memory budget; pattern search. | Numeric ids mean nothing outside the file and differ by role, so comparison is by term (C4). The index file is a companion of derived content (C1). |
| 22 GMEOW-GTS | Selected RDF projection and named blobs. Order: none; blobs by name. Identity: terms by value; blob by qualified name and digest. Scope: the selection, visible or whole. Components: dataset and blobs. | One artifact that holds statements and blobs; chunk blobs referenced by digest. | Selection bound by the request; graph declarations, empty graphs included; blob recipe and digests; an unavailable chunk is a refusal or a partial result by declared rule; native state excluded with disclosure. | Selected statements and blobs; separate evidence for full native state. | Recipe assembly; digest; projection of lines to quads; blank mapping. | Logical parts inside one file (C1). The selection hides state, so each claim names it (C8). Unsure: any rule of the format beyond the mapping text of the fidelity contract. |
| 23 GraphML | Attributed multigraph. Order: document order kept. Identity: node by id; edge by id when present, otherwise by occurrence. Scope: document; a nested graph inside a node. Components: keys, data, defaults. | One XML document. | The XML definition reused with the GraphML vocabulary; key declarations with domain, name, type and default; lexical forms of types; direction from the edge or the graph default; ports, hyperedges and nested graphs admitted or refused; extension content in data kept opaque or disclosed; locators not followed. | Every edge once with its own id; self-loops; parallel edges with their attributes; defaults materialized or kept, as declared. | Id uniqueness over the document; type parse; XML operations. | Parallel edges without ids differ only by occurrence, so the comparator is a multiset (C4, C5). A default is absent data with an effective value (C7). |
| 24 GEXF | Graph with time-varying attributes. Order: none. Identity: node and edge by id. Scope: graph; hierarchy by parent. Coordinates: time, as instant or interval. | One XML document. | Edition; time format (integer, double, date, date-time) and representation (interval or timestamp); interval end rule; static and dynamic attributes; hierarchy by nesting or parent reference; edge kind; extension namespaces disclosed; overlapping spells for one attribute refused or merged by declared rule. | Spells per attribute; closed or open ends; a temporal change that the target cannot express is refused. | Interval normalization: merge, split, order; time parse. | Values vary over a continuous coordinate. The comparator is snapshot equality at every boundary of both operands and inside each gap (C5, C6). Unsure: the attributes that mark open ends differ between editions. |
| 25 IPLD CAR | Ordered roots and addressed blocks. Order: roots ordered; blocks in file order, not significant. Identity: content address. Scope: archive; links can leave it. | One stream. The second edition adds a pragma, a header and an optional index. | Header of version and roots, read as DAG-CBOR; block frame of length, address and bytes; address layout tables; a hash function with no operation leaves the block unverifiable, refused or reported as declared; links extracted by the codec in the address; unavailable linked blocks reported. | The closure of blocks reachable from the roots under a traversal budget; root order; block order rule. | Unsigned varint; hash functions; link extraction through CBOR; reachability traversal. | Identity derives from the bytes, so a mapping that rewrites a block changes every parent. A mapping out of CAR needs `source` for blocks (C4). The codec is selected by a value inside the address (C2). |
| 26 Apache ORC | Typed stripe-based table. Order: stripe, row group, row; columns by type tree. Identity: occurrence. Scope: file schema; parameters bound per stripe. Coordinates: stripe, row group, row. | One file read from its tail: postscript, footer, metadata, stripes. | Postscript, footer and stripe footers as protobuf messages; version and compression kind with chunk headers; type table with nested and union; presence stream per column; column encodings (direct, dictionary, run-length versions); timestamp as local seconds with a writer zone per stripe; decimal; char and varchar lengths. | Stripe size rule; encodings by request; nulls; nested lists and maps; independent read of single stripes. | Run-length decoders; chunk reader and codecs; bit and byte streams; protobuf walker; timestamp arithmetic; zone rule lookup. | A timestamp is local seconds plus a stripe-scoped zone. An instant needs zone data as a dependency (C3), otherwise the model keeps local fields and the zone name (C5). The zone is bound at stripe scope (C2). |
| 27 FlatBuffers | Schema-bound tables and structs. Order: field declaration order. Identity: field by slot id. Scope: buffer. Components: tables, structs, vectors, unions, strings. | Buffer; schema, text or binary, as dependency; optional file identifier and size prefix. | Root offset; an absent vtable slot means the default; a stored value equal to the default is visible in the bytes; union by type field and value; identifier check; sharing of strings and tables by offset; offset bounds. | Presence policy, omit or store defaults, by request; optional scalars; union members; refusal when the requested presence distinction cannot be produced. | Offset resolution with bounds and alignment; vtable lookup; verifier with a depth and table budget. | Three physical presence states against two semantic ones: the definition declares the collapse (C7). Shared offsets make a DAG, and the tree view duplicates it, which is accounting (C12). The schema is a dependency (C3). |
| 28 Cap’n Proto | Schema-bound message tree. Order: field ordinal. Identity: field by ordinal. Scope: message. Coordinates: segment and word. | Message with a segment table; schema as dependency; an optional packed form. | Segment table; pointer kinds (struct, list, far, capability); struct sizes in the pointer, so missing fields read as default; XOR with the schema default; union discriminant; text and data forms; capability pointers refused; packed form as an admitted encoding; traversal budget counts each visit. | Canonical form, one segment in preorder, when requested; union members; lists; live capabilities refused. | Pointer decode with bounds; far pointer resolution; unpacker; XOR default; budget accounting. | Aliasing pointers are legal, so a message is a DAG and a tree reading can multiply work: accounting from the caller (C12). An absent primitive equals its default (C7). The schema is a dependency (C3). |
| 29 Apache Thrift | IDL-bound structures. Order: list order; field order on the wire not significant. Identity: field id. Scope: struct. Components: structs, unions, containers. | Encoded value; IDL as dependency; transport framing. | Encoding (binary, compact, JSON) bound by the request or by a leading marker (unsure for every transport); field id and type; requiredness table; unknown fields skipped by type and kept when claimed; container size sanity; a union holds one member. | Encoding by request; declaration field order; integer widths checked against the type; required fields present. | Zigzag varint; type-directed skip with a depth budget; double byte order; size check. | Keeping unknown fields is not part of the published encoding. It is a declared reader choice with disclosure (C8). The IDL is a dependency (C3). The writer's encoding is chosen by the request (C2). |
| 30 ASN.1 BER | Typed values under a supplied module. Order: SEQUENCE order; SET OF order as encoded. Identity: occurrence. Scope: module. Coordinates: tag path. | Encoded value; module as dependency, itself a source in the module notation. | Admitted subset of the module notation; tag class and number; explicit, implicit and automatic tagging; CHOICE; extension markers; open types by selector value; length forms, indefinite included; constructed string forms; nesting budget; constraints as checks. | Definite length and one canonical form, DER-like, or plain BER; SET OF order rule; tag combinations. | Identifier and length codec; two's complement integers; object identifier arithmetic; time string parse; tag resolution from the module. | The module is a schema language that a definition reads. The admitted subset is declared, and the definition refuses the rest (C3). BER has several encodings of one value, so `source` needs the bytes (C5). The writer's canonical form is chosen by the request (C2). |

## Wave 3: documents, spatial and scientific data

| # and format | Model | Parts | Reader declares | Writer declares | Stays code | Gap |
| --- | --- | --- | --- | --- | --- | --- |
| 31 Markdown | CommonMark tree with source spans. Order: document order. Identity: occurrence. Scope: document, for reference labels. Coordinates: byte intervals of the source; one node can map to several intervals. | Source and tree, as a source-bearing unit. | Edition and extension set named; raw HTML inert; entity table; reference definitions collected across the document with label normalization; escapes decoded with their span mapping; tab stops; line end forms. | Escapes so that a reparse gives an equal structure; source kept as a part for exact punctuation and whitespace; a tree that cannot be written equivalently is refused. | Block structure and inline delimiter procedures; case folding for labels; entity decode. | Spans are interval sets and can overlap an earlier named piece, so a partition cannot describe all legal spans (C6). The definition is a procedure (C11). |
| 32 HTML | Inert document tree. Order: document order. Identity: occurrence. Scope: document; template content is a separate fragment; foreign namespaces. Coordinates: path; source offsets for repairs. | One; encoding from the caller or by sniffing. | Snapshot of the living standard named; scripting off; encoding inputs; every input yields a tree and a list of parse errors; template, foreign content and shadow root forms; nothing loaded or run; entity table; script and style as raw text. | Fragment serialization; reparse and compare; report where repair changed structure; attribute order; content that reparses differently is refused when the claim is exact. | Tokenizer; tree construction with insertion modes and formatting elements; serializer; encoding sniffing. | Parsing is total, so a refusal comes only from the claim and the reparse check (C9). The product is the tree plus the repair list (C8). The definition is a procedure (C11). |
| 33 OpenDocument Spreadsheet | Sheets of typed cells. Order: sheet, row, cell. Identity: cell by position. Scope: workbook. Coordinates: cell; run, by repeat count; range, for a merge. | ZIP package with a type marker entry, manifest, content, styles, meta and settings; or one flat XML document. | Package rules; manifest part table; encrypted entries refused; value type table; value attribute over display text; repeat counts kept as runs and expanded within a caller limit; covered cells under a merge; formula text with its namespace prefix, unevaluated; whitespace rule of string text. | Runs written compactly; merges with covered cells; typed values; formula text and references checked after reopening. | ZIP and inflate; run expansion under a budget; reference parse inside formulas; date and duration parse. | Runs are coordinates (C6). Two value forms, attribute and text, need a declared authority (C8). A trailing repeat of empty rows can reach the grid size (C12). |
| 34 dBASE DBF | Fixed-width records. Order: record order. Identity: occurrence, by position. Scope: file. Components: field descriptors, deletion flag. | Table file; optional memo file; optional code page file; indexes ignored with disclosure. | Header layout; version byte table; field descriptors; code page byte table or a code page from the caller, an unknown page refused; deletion flag kept per record; field type table; blank handling; record count against file length; terminator. | Widths; names limited in the encoded code page; truncation refused; numbers right-aligned with declared decimals; deletion flag; end mark. | Code page decode and encode; fixed-width number and date parse and format. | Blank padding conflates empty, null and trailing spaces, and the target needs a declared collapse (C7). The memo is a companion part (C1). The code page table is a dependency (C3). |
| 35 NumPy NPY | Dense typed array. Order: logical index order; storage order is a physical component. Identity: element by coordinate. Scope: one array. Coordinates: index tuple in shape order. | One file with a header and data. | Magic and version; header length width by version; header as a small literal grammar, never evaluated; element type table with kind, size and byte order, and structured and sub-array forms; object kind refused; shape product against data size. | Header with declared key order and padding; storage order and byte order chosen; element kinds that cannot be represented refused. | Header literal parser; checked product of dimensions; strided copy between storage orders; byte swap. | Bit equality is the equality of the atom, and Profile U.6 has no float atom. Padding between structured fields lies outside the compared bits (C5). Coordinates are index tuples, and storage order is not one (C6). |
| 36 FITS | HDUs with ordered cards, images and tables. Order: HDU order; card order. Identity: HDU by position or by name and version. Scope: file. Coordinates: image axes, first fastest; table row and column. | One file in 2880-byte blocks; selected HDUs. | Card layout and value forms; long-string and hierarchical-key conventions; repeated cards kept; data unit size from header keywords; storage type table; scale and zero keywords, stored against physical; unsigned convention by zero offset; null markers (blank keyword, NaN, per column); tile-compressed images held in a table; checksum cards. | Header and unit padding; stored values with the scale and zero as given; null marker; axis order. | Card parse and format; data size arithmetic; checksum; scaling; tile codecs. | The mapping parameters sit in the header that governs the data (C2). A null marker is a sentinel (C7). Exact card values need the token retained (C5). |
| 37 HDF5 | Linked groups, datasets and attributes. Order: links by name, or by creation order when tracked. Identity: object, not path. Scope: file. Coordinates: link-name path; index tuples and hyperslabs. | One file, which a user block can precede. External storage files, external links and virtual dataset sources are other parts. | Superblock version and the widths it binds; object header versions and message table; link kinds (hard, soft, external) followed or recorded under a declared policy; datatype table with byte order per datatype; dataspace; fill rule; layout kinds; filter table; shared messages; checksums. | Layout, chunking and filters by request; hard links reproduce alias identity; attributes; a filter with no operation is refused. | B-tree and heap walkers with bounds and cycle checks; filters; checksums; datatype conversion; hyperslab copy. | Sharing and cycles: identity is the object, and the comparator is a rooted labelled graph (C4). External parts (C1). Atom equality of dataset contents (C5). Layout, chunking and filters are chosen by the request (C2). |
| 38 NetCDF | Dimensioned variables and attributes. Order: variable order; record order. Identity: dimension, variable and attribute by name in scope. Scope: file, with groups in the later form. Coordinates: index tuples; record index. | One file in the classic forms. The HDF5-based form is another envelope. | Magic selects classic, 64-bit offset or 64-bit data form; widths; dimension list with the unlimited marker; type table, extended in the 64-bit data form; record variables interleaved by record; padding; fill rule; conventions such as a coordinate variable by name, or packing, declared when used. | Form by request; record count updated on growth; fill for unwritten regions; names; offsets. | Big-endian codec; offset arithmetic; record interleave; padding. | A dimension is an entity shared by variables, so its identity is not its length (C4). Unwritten data equals fill (C7). The form is bound by the magic (C2). |
| 39 TIFF | Multiband raster with optional spatial metadata. Order: band, row, column; pages in directory order. Identity: pixel by coordinate. Scope: image directory. Coordinates: band, row, column, and a transform to model space. | One file; pages for overviews and masks; sidecar files. | Byte order mark; classic or big form; entry types; sample format and bits per band; photometric table; orientation; planar or chunky; strips or tiles; compression and predictor tables; palette; nodata convention, a private tag by common practice; spatial keys kept as keys with no database lookup. | Layout and compression by request; orientation; transform written with the pixel reference rule; nodata; check in a viewer. | Directory walker with loop check; predictor; decompression; unpacking of odd sample widths; byte swap. | Pixel-is-area and pixel-is-point differ by half a pixel in the transform (C6). Nodata is a sentinel (C7). Coordinate system codes stay identifiers or need a database (C3). Layout and compression are chosen by the request (C2). |
| 40 ESRI Shapefile | Geometry and keyed attributes. Order: record order. Identity: record by number. Scope: file set. Coordinates: vertices, part index, Z and M. | Main file, index, attribute table, projection text and code page; spatial indexes ignored. | Suffix table of the part set and the required parts; header codes and box; shape type table; record headers; part and point arrays; ring role by orientation and hole assignment; M sentinel; null shape; row i with record i; the DBF definition reused for attributes; a missing projection disclosed. | A consistent set: counts, index offsets, word lengths and box; ring orientation; field-width loss refused or disclosed; one shape type per file. | Record walker; box; signed area; containment test; DBF operations. | Part set and positional alignment (C1). Holes are derived by containment (C10). The M no-data value is a sentinel (C7). |

Section 8 adds two mappings under the existing JSON and Parquet work. They
add no row to the count.

| Mapping | Model | Parts | Reader declares | Writer declares | Stays code | Gap |
| --- | --- | --- | --- | --- | --- | --- |
| GeoJSON | Feature collection. Order: feature order kept. Identity: feature by its id when present, otherwise by occurrence. Scope: document. Coordinates: positions, longitude then latitude, with optional altitude. | One | The JSON definition reused; geometry type table; an empty geometry is distinct from a null geometry; the coordinate reference system and axis order that the pinned edition fixes; foreign members kept or disclosed. | Axis order; empty and null geometry written apart; feature ids; refusal of a coordinate reference system that the edition does not carry. | Ring closure check; coordinate range check. | Empty and null geometry are two presence states (C7). A reference system outside the format is refused by the mapping (C9). Unsure: how an earlier edition's named reference member is handled in practice. |
| GeoParquet | Typed table with geometry columns. Order and scope as Parquet. Identity: occurrence. Coordinates: geometry vertices in the declared axis order. | One file. | The Parquet definition reused; file-level metadata read by a definition (geometry columns, encoding, geometry types, reference system, box); geometry as encoded octets decoded by a geometry codec; the default reference system when none is stated (unsure of its wording across editions). | Metadata written with the column; encoding by request; empty and null geometry written apart. | Geometry codec; box computation. | A reference system database is a dependency (C3). Empty and null geometry are two states (C7). |

## Wave 4: partner-led exchange

| # and format | Model | Parts | Reader declares | Writer declares | Stays code | Gap |
| --- | --- | --- | --- | --- | --- | --- |
| 41 vCard | Contact properties and parameters. Order: property order kept. Identity: occurrence; alternatives by identifier; groups by prefix. Scope: card. Components: group, name, parameters, value. | One or several cards in a stream. | The version property selects the grammar (2.1, 3.0, 4.0); content lines; folding by octet limit without splitting a character; quoted-printable in the older forms; value type per property (structured, list, escapes); parameter table; groups; alternative sets; embedded binary by URI; extension properties kept. | Fold at the limit on a character boundary; escapes; group prefix; property order; the version produced. | Fold and unfold; escape; base64; partial date parse. | The version is bound from the source (C2). A partial date, with the year or the day omitted, has no atom (C5). |
| 42 iCalendar | Calendar components and recurrence. Order: component and property order kept. Identity: component by UID; an override by UID and recurrence id. Scope: calendar object; zone ids local to it. | One object with zone definitions inside, or an outside zone database. | The content-line grammar as in vCard; component nesting table; time forms (floating, local with a zone id, UTC, date); recurrence rule parts; exclusion dates; overrides; zone components with rules; duration and period forms. | One definition per zone id used; instances over an agreed window compared; nonexistent or ambiguous local times by declared rule. | Fold and unfold; recurrence expansion under a window and a budget; zone rule evaluation; local to instant conversion. | Three time kinds (C5). A recurrence set is a finite description of a possibly infinite set, so comparison holds only over a stated window (C5, C6). Zone data is a dependency (C3). |
| 43 Internet message with MIME | Ordered headers and multipart body tree. Order: header order, part order. Identity: occurrence; part by content id where present. Scope: message; a nested message is a new scope. Components: header field with name and raw body; body octets. | One message; external-body references are not fetched. | Header grammar with the obsolete forms accepted; folding; encoded words; parameter continuation; content type table; boundary; preamble and epilogue; transfer layer, then charset layer; duplicate headers; an unknown charset keeps the octets with disclosure; no rendering. | Strict grammar subset; a fresh boundary found in no part; transfer encoding per part; a signed part kept from its original bytes. | Unfold; encoded word decode; quoted-printable and base64; charset decode; boundary search; date parse. | The raw, transfer-decoded and text layers have separate comparators (C5). Charset tables are dependencies (C3). The reader accepts forms that the writer never produces, which the split of boundary 1 already allows. |
| 44 X12 EDI | Partner-defined transaction sets. Order: segment, element. Identity: occurrence; control numbers. Scope: interchange, group and transaction; a control number is unique within a trading relationship, which the file does not carry (inference). Components: segment, element, composite, repetition. | One or more interchanges; implementation guide as dependency. | Fixed-width interchange header; delimiters read from fixed positions; version codes; envelope nesting and trailers; element states absent, empty and valued; implied decimals by type; format qualifiers that fix the form of a sibling value; loops and usage by the guide. | Counts and control numbers computed; delimiters chosen so that none occurs in data, because the syntax has no escape and the writer otherwise refuses; guide conformance; implied-decimal types. | Delimiter extraction; counting; control comparison; number format conversion. | Delimiters are bound from the source (C2). Three element states (C7). The guide is a dependency (C3). Control numbers have a scope that the file cannot verify (C4). |
| 45 UN/EDIFACT | Directory-bound messages. Order: segment, element. Identity: occurrence; reference numbers. Scope: interchange, group and message. | Interchange; directory by version, release and agency as dependency. | Optional service string advice sets separators and the release character, with defaults when it is absent; the syntax identifier selects the character set (unsure of its full table); the message header names the directory; composites and components; qualifiers select the meaning of sibling elements; counts in trailers. | Service string; release escapes; counts; directory conformance; qualified values. | Release-character handling; counting; code list and length checks per directory. | An element whose meaning depends on a sibling is a selection by a value read inside a segment (C2). The directory release is a dependency (C3). |
| 46 HL7 v2 | Versioned message and segment groups. Order: segment, repetition, component. Identity: occurrence. Scope: message. Components: segment, field, repetition, component, subcomponent. | Message; message definition, a conformance profile, as dependency; framing belongs to the transport. | Field separator and encoding characters read from the header segment, and the version; escape sequences; field states missing, empty, explicit null (two quote marks) and valued; repetitions; data type table by version; groups inferred from segment order under the definition; local `Z` segments per agreement; character set field. | Group order per definition; each presence state written distinctly; local segments; version; segment terminator. | Delimiter read; escape codec; group matcher against a structure; partial-precision date-time parse. | Presence states: see the case below (C7). Delimiters and version are bound (C2). The group tree is derived (C10). Partial-precision date-times have no atom (C5). The message definition is a dependency (C3). |
| 47 DICOM | Datasets of data elements. Order: tag order, item order, frame order. Identity: element by group and element; private element by creator and offset. Scope: dataset; sequence items nest; private block per group. Coordinates: tag path; frame; row, column and sample. | One file with a preamble, a meta group and a dataset; pixel data fragments; dictionary as dependency; a file-set directory for several files. | Meta group in a fixed syntax; the transfer syntax selects explicit or implicit form, byte order, a deflated dataset and the pixel data form; dictionary for implicit form; value representation table with length forms; undefined lengths; private creator rule; character set inherited into items, with code extension; pixel data native, or encapsulated with an offset table and fragments. | Transfer syntax from the admitted set by request; lengths recomputed; group length policy; even padding; fragments kept for compressed data unless a codec exists; frame order. | Element walker; text decode per character set; pixel unpack by bits allocated and stored; codecs; deflate; padding. | Selection by a value read (C2). Dictionary (C3). Private scope (C4). Fragments are parts below the file (C1). Samples compare by `view` after decoding, and fragments by `source` (C5). See the case below. |
| 48 MARC 21 | Ordered bibliographic records. Order: record, field, subfield. Identity: occurrence; field by tag. Scope: record. Components: leader, control field, data field with tag, indicators and subfields. | One file of records. | Leader layout; lengths in decimal digits; directory entries; field and record terminators; delimiters; indicators; the coding byte, MARC-8 or Unicode; MARC-8 table switching and combining order; fixed field positions by record type; a corrupt record length refused. | Character coding by request; directory and base address rebuilt from field lengths in octets of that coding; field order rule; a record beyond the five-digit length or a field beyond four digits refused; leader recomputed. | Directory build and parse; offset arithmetic; MARC-8 state machine with tables; UTF-8. | The code tables are dependencies (C3). Fixed field positions depend on the leader type (C2). The numeric widths are format invariants and stay in the operation (C12). |

## The ten required cases

| Case | Row | Verdict |
| --- | --- | --- |
| Frame and blank node scopes | 20 Jelly RDF | Holds with C4, C5 |
| Formula scope | 19 Notation3 | Holds with C4, C5, C9 |
| Parallel edges | 23 GraphML | Holds with C4, C5, C7 |
| Aliases | 8 YAML | Holds with C4, C5 |
| Coordinates and bit equality | 35 NumPy NPY | Holds with C5, C6 |
| Shared objects | 37 HDF5 | Holds with C1, C4, C5 |
| Mixed content | 7 XML | Holds with C5, C8 |
| Companion files | 40 ESRI Shapefile | Holds with C1, C7, C10 |
| Fragments and transfer syntax | 47 DICOM | Holds with C1, C2, C3, C4, C5 |
| Missing, empty and explicit null | 46 HL7 v2 | Holds with C2, C7, C10 |

`Holds with Cn` means that the boundary covers the case once the change Cn of
the closing section is made.

### Frame and blank node scopes of Jelly RDF

- **Declares.** The frame sequence as the order of the model. The scope in
  which a blank label denotes one node: the stream, the frame or an option of
  the stream (unsure which rule the published specification gives). The events
  that open, close or reset a scope. The lookup state that rows update and its
  reset. The logical type that gives a frame the meaning of a graph or a
  dataset. The admitted options.
- **Stays code.** The lookup table with its eviction, repeat coding, label
  allocation on write and the protobuf walk. If the scope is the stream, a
  writer that joins two datasets relabels blank nodes, and that stays an
  operation. If the scope is the frame, the writer repeats a label inside a
  frame by a declared rule.
- **Comparison.** `dataset` over the union of the frames cannot see boundaries
  or scope. The reader test needs a `view`: the sequence of frames, a dataset
  for each, and a map from labels to scopes. The writer test applies the same
  `view` to the reopened stream, and `dataset` to each frame.
- **Verdict.** Holds with C4 and C5. Without a scope tree whose events the
  definition declares, a model can state the scope of a label only for a whole
  document.

### Formula scope of Notation3

- **Declares.** A formula as a term and its content as its identity. The
  quantifier forms and the scope of each. The blank node scope, which is the
  enclosing formula (unsure for an explicit label in every edition). The nesting. Implication as data.
- **Stays code.** A scope stack, and a bounded isomorphism of formula content
  under the budget of the caller. No operation takes a rule as an operand, so
  nothing is evaluated.
- **Comparison.** A `view` whose comparator is nested isomorphism with
  quantifier placement. `dataset` over asserted statements drops formulas, so
  a request for formula equality is refused from the comparisons that the
  mapping declares.
- **Verdict.** Holds with C4, C5 and C9. A composite term identified by its
  content, with a scope of its own, is identity by value, and the boundary
  gives it no comparator.

### Parallel edges of GraphML

- **Declares.** The identity of an edge: its id when present, otherwise its
  occurrence in its graph. The key defaults. The direction rule, in which an
  edge attribute overrides the graph default. The admission of nesting and
  hyperedges. The handling of extension content.
- **Stays code.** Id uniqueness over the document, the typed parse of
  attribute values and the XML operations.
- **Comparison.** A `view`. Nodes match by id. Edges with ids match by id.
  Edges without ids compare as a multiset of endpoints, direction and
  attributes. The endpoints of an undirected edge compare as an unordered
  pair.
- **Verdict.** Holds with C4, C5 and C7. The identity by occurrence needs a
  multiset comparator, and a key default needs a presence state that is absent
  data with an effective value.

### Aliases of YAML

- **Declares.** Node identity by anchor label within the document, with
  rebinding by document order. An alias is the same node and never a copy.
  Tags by the pinned resolver. Cycles admitted in the model and refused by the
  admitted scope of the writer. The merge key rule by edition. The unit of
  account: node expansions.
- **Stays code.** Alias resolution, scalar canonical form per tag, node
  equality for the detection of duplicate keys, cycle detection and the
  expansion counter.
- **Comparison.** A `view` whose comparator is isomorphism of the rooted node
  graph with sharing preserved. `typed` applies only when the claim says that
  sharing is expanded, and then the expansion budget applies.
- **Verdict.** Holds with C4 and C5. The writer refusal of a cycle comes from
  the admitted scope of the definition, so it is not an adapter decision.

### Coordinates and bit equality of NPY

- **Declares.** The shape as a tuple. The element kind, size and byte order.
  The storage order as a physical component. Element equality as octet
  equality under the declared byte order. The bits that the comparison leaves
  out, which are the padding between structured fields. The refusal of the
  object kind. The admitted subset of the header grammar.
- **Stays code.** The header parse, the checked product of dimensions, the
  strided copy between storage orders and the byte swap.
- **Comparison.** A `view` with the comparator: for every coordinate, the
  element octets are equal under the declared byte order. Storage order and
  byte order do not enter it. Two NaN values with different payloads differ,
  and a negative zero differs from a positive zero. `typed` is unavailable
  because Profile U.6 has no float atom, unless a further typed bridge adds
  one.
- **Verdict.** Holds with C5 and C6. Equality belongs to the atom, and a
  coordinate is an index tuple in logical axis order. A boolean octet other
  than zero or one stays as an octet or is refused, as declared. The trailing
  NUL units of fixed-width text cannot be told from padding.

### Shared objects of HDF5

- **Declares.** Object identity by object header and never by path. Links as
  labelled edges with a name, a kind and an order rule. A link policy: hard
  links followed, soft links recorded as paths, external links recorded and
  not opened, virtual dataset sources recorded. The unit of account: links
  followed and objects visited. The filter table. The widths that the
  superblock binds.
- **Stays code.** The structure walkers with bounds and cycle checks, the
  filters, the checksums and the hyperslab copy.
- **Comparison.** A `view`: a rooted graph with labelled edges. Link names are
  unique within a group, so a simultaneous traversal by name numbers objects by
  first visit, and two files agree when the labelled structure and the
  relation of paths that reach one object agree. This is an inference from the
  uniqueness of names and takes linear work. Dataset contents compare by
  coordinate under the equality of the atom.
- **Verdict.** Holds with C1, C4 and C5. External targets are parts. The
  refusal of an unavailable filter comes from the registry, which holds no
  operation for it.

### Mixed content of XML

- **Declares.** A child sequence that includes text segments. The rule that
  merges adjacent text. The rule for whitespace-only text. The fact that CDATA
  and entity spelling are not model. The normalization of line ends at read.
  Attributes keyed by expanded name. Namespace binding by subtree. The prefix
  policy of the writer. The treatment of comments and instructions.
- **Stays code.** The namespace stack, the entity expansion under a budget and
  the character class check.
- **Comparison.** A `view`: expanded names, attributes as a set, children in
  order with adjacent text coalesced and whitespace kept. Prefix and attribute
  order do not enter it.
- **Verdict.** Holds with C5 and C8. Each normalization that the comparator
  hides is disclosed.

### Companion files of a Shapefile

- **Declares.** The part set by suffix table, with the role of each part and
  which are required. The definition reused for the attribute part. The
  cross-part rule: the row at position i belongs to the record at position i,
  and the counts agree. A missing required part is a refusal. A missing
  projection part is disclosed as an unknown reference system. The ring role
  by orientation. The M sentinel. The fields of the header that the writer
  recomputes.
- **Stays code.** The record walker, signed area, the containment test that
  assigns holes to outer rings, the box and the word-length arithmetic.
- **Comparison.** A `view`: records in order with shape type, parts as vertex
  sequences and attributes under the comparator of the attribute definition.
  A claim about polygons names either the ring list (structural) or the point
  set (topological).
- **Verdict.** Holds with C1, C7 and C10. The part names come from the
  definition and not from the host. The assignment of holes is derived, and the
  claim says whether it compares the derived form.

### Fragments and transfer syntax of DICOM

- **Declares.** The meta group syntax, which is fixed. The transfer syntax as
  a selector: the admitted values and what each selects, which is the explicit
  or implicit form, the byte order, a deflated dataset and the pixel data
  form. The dictionary as a dependency. The private creator scope. The
  inheritance of the character set into sequence items. Native pixel data by
  bits allocated and stored. Encapsulated pixel data as an ordered list of
  fragments with their extents and an offset table that maps frames to
  fragments.
- **Stays code.** The element walker, the codecs of the admitted compressed
  syntaxes, deflate, bit unpacking and padding. A syntax with no codec in the
  registry is refused from the registry.
- **Comparison.** For a lossless syntax, a `view` on samples by frame, row,
  column and sample after decoding. For a lossy or passed-through syntax, the
  fragments as octets under `source`. The claim names which. Identifiers
  compare as text.
- **Verdict.** Holds with C1 to C5. The boundary on definitions names
  the encodings admitted and the one the writer produces, but not a choice that
  the source makes before the rest can be read. A fragment list is a bounded
  set of octet parts below one element.

### Missing, empty and explicit null in HL7 v2

- **Declares.** Four presence states: missing, which is a field beyond the end
  of its segment; empty, which is separators with no content; explicit null,
  which is two quote marks; and valued. The delimiters and the version, read
  from the header segment. The data type table by version. The group structure
  as a dependency.
- **Stays code.** Delimiter extraction, the escape codec and the group matcher.
- **Comparison.** The typed slot of Profile U.6 carries the first three
  states: absent, present empty text and present null. HL7 itself gives a
  trailing missing field and an empty field the same meaning, because a sender
  can truncate trailing empty fields. A `view` claim states whether missing
  equals empty. An exact claim uses `source`.
- **Verdict.** Holds with C2, C7 and C10. The boundary on presence suffices
  once it states that presence has more than two states. The delimiters and
  the version are bound values, and the group tree exists only under the
  message definition.

## Further cases raised by the rows

| Case | Rows | What the boundaries must carry | Verdict |
| --- | --- | --- | --- |
| Empty cell against missing column | 1 | Rows of independent length; rectangular as an admission | Holds with C9 |
| Duplicate members and exact number tokens through a key-collapsing target | 2, 8, 9, 12 | Occurrences in the model; refusal in the domain of the mapping | Holds with C9 |
| Empty graph; blank labels in graph and statement positions | 3, 6 | The set of graph names apart from quads; document-wide labels | Holds with C9 |
| Base supplied by the caller and changed by a directive | 4 | A caller parameter and the extent of a directive | Holds |
| Local, offset and zone-less times | 9, 16, 26, 41, 42, 46 | Atoms beyond the UTC instant | Holds with C5 |
| Several encodings of one value: integer widths, indefinite length, BER forms | 10, 11, 30 | `source` needs the bytes or a width witness; `typed` ignores the encoding | Holds with C5 |
| Schema supplied apart from data; union branch; unknown fields | 13, 14, 27, 28, 29, 30 | A dependency slot with a digest; a schema read by a definition | Holds with C3 |
| Null, empty list and list holding null; dictionary state; null masks | 15, 16, 26 | Presence states; state carried by the scope | Holds with C4, C7 |
| Refusal of an unsupported annotation, or a read as the underlying type | 13, 16 | A declared choice with its disclosure | Holds with C8 |
| Formulas and cached values; number formats that decide dates; epochs; repeated ranges | 17, 33 | References across parts; runs as coordinates | Holds with C1, C6 |
| Value classes in a dynamically typed column; keys not order; a log part | 18 | Class per value; identity by key; a second part | Holds with C1 |
| Dictionary roles with separate id ranges | 21 | Identity as role and number, compared by term | Holds with C4 |
| Visibility selection and named blobs | 22 | A selection in the claim; logical parts | Holds with C1, C8 |
| Snapshots at interval boundaries; temporal change the target cannot hold | 24 | Time as a coordinate; an interval comparator | Holds with C5, C6 |
| Content addresses; unavailable linked content | 25 | Identity by address; a report of absent targets | Holds with C4 |
| Source spans and overlap | 31 | Interval sets that can overlap | Holds with C6 |
| Parser repair and the reparse check | 32 | The repair list as part of the product; a procedure | Holds with C8, C11 |
| Code page, deleted rows and blank padding | 34 | A code page dependency; a flag; a collapse | Holds with C1, C3, C7 |
| Repeated cards; scaled and stored values; null markers | 36 | Parameters in the header; a sentinel; token spelling | Holds with C2, C5, C7 |
| Shared and unlimited dimensions; fill | 38 | A dimension as an entity; unwritten equals fill | Holds with C4, C7 |
| Pixel reference, orientation and nodata | 39 | The half-pixel rule in the transform; a sentinel | Holds with C6, C7 |
| Three time kinds; recurrence over a window; zone data | 42 | Atoms; a window; a dependency | Holds with C3, C5, C6 |
| Duplicate headers; layers of one part; a signed part | 43 | A comparator for each layer; `source` for a signed part | Holds with C5 |
| Delimiters in the source; counts; a syntax with no escape | 44, 45 | Bound values; computed counts; a refusal from the definition | Holds with C2 |
| Qualified values | 44, 45 | A selection by a sibling value within a segment | Holds with C2 |
| Fixed fields that depend on a record type; widths of lengths in digits | 48 | Selection by a value read; invariants in the operation | Holds with C2, C12 |
| Stateful character codings: MARC-8, ISO 2022 in DICOM, the charset field of HL7, charsets of MIME | 34, 43, 46, 47, 48 | A code table as a dependency; a registry with no operation for a missing table | Holds with C3 |
| A writer with several admitted outputs: Arrow stream or file, Thrift protocols, BER or DER, TIFF layouts, HDF5 layouts, DICOM syntaxes, NetCDF forms, MARC coding | 15, 29, 30, 37, 38, 39, 47, 48 | The request selects one from a declared set, with a declared default | Holds with C2 |
| Amplification: aliases, entities, repeat runs, pointer traversals, inflate, link hops, nesting | 7, 8, 17, 28, 30, 33, 37 | The unit of account in the definition and the amount from the caller | Holds with C12 |
| JSON-LD pinned contexts and expansion; RDF/XML base and language scope | JSON-LD, RDF/XML | Dependencies; a procedure; nested scope | Holds with C3, C4, C11 |
| GeoJSON and GeoParquet: empty geometry, axis order, reference system, feature identity | GeoJSON, GeoParquet | Presence states; a reference system dependency; identity by id or occurrence | Holds with C3, C7, C9 |

## What the check requires

### Changes to the boundaries

The first six changes extend the text of a boundary, because it does not reach
a case. The last six make explicit what a boundary reaches only when it is
read in a particular way. Each change lists the rows whose gap cell cites it.

- **C1. Parts have roles and names.** A part is any named, bounded,
  octet-valued member of a source or a product: a file, a stream, an archive
  member, a named blob or a fragment. A part has a role: primary, companion,
  dependency or witness. Its name comes from the name table of the definition
  and not from the host. The definition declares each reference across parts: a
  shared string index, a style chain, a relationship, a record position.
  Boundary 3. Rows 13, 17, 18, 21, 22, 34, 37, 40 and 47.
- **C2. A choice is bound to the source or to the request.** A reader choice
  can be bound to a value read from the source: a delimiter, a version, a
  transfer syntax, a codec, a record type, a qualifier. A writer choice is
  bound to a parameter of the request. The definition names the field or the
  parameter, the admitted values, what each selects, a refusal for any other
  value and a declared default for a request that names none. A bound value is
  read before what it governs. Boundary 1. Rows 13, 25, 26, 36, 38, 41 and 44
  to 48 for the source, and rows 15, 29, 30, 37 to 39, 47 and 48 for the
  request.
- **C3. Dependencies form an open list of kinds.** A schema, a descriptor, a
  module, a dictionary, a directory, a message definition, a guide, zone data,
  a code table, a context and a coordinate reference database are dependencies.
  Each is a part with a digest, and the definition refuses when it is absent.
  A schema is read by a definition of its own, with an admitted subset.
  Boundaries 1 and 3. Rows 13, 14, 26 to 30, 34, 39, 42 to 48, JSON-LD and
  GeoParquet.
- **C4. Identity has four kinds, and scope is a tree.** Identity is by value,
  by label in a scope, by occurrence or by content address. A scope is a tree
  whose events of opening, closing and reset the definition declares, and it can
  hold state that later content updates. A composite term identified by its
  content carries a comparator that is an isomorphism with a bound. Boundary 2.
  Rows 8, 15, 19 to 21, 23, 25, 37, 38, 44, 47 and RDF/XML.
- **C5. Equality belongs to the atom and to the model, and atoms are an open
  list.** A model states the equality of each atom (bit pattern, number,
  calendar value, text under a normalization) and the comparator of each
  structure. Profile U.6 has no float, fraction of a second, offset, local
  time, partial date or duration atom. A claim about such a value names `view`
  with its comparator, or a further typed bridge. Boundaries 2 and 4. Rows 7 to
  12, 15 to 20, 23, 24, 26, 30, 35 to 37, 41 to 43, 46 and 47.
- **C6. Coordinates are points, runs, ranges, rectangles or interval sets.** A
  model states the kind, and whether ranges can overlap or must partition. An
  index tuple is a coordinate and a storage order is not. Boundary 2. Rows 24,
  31, 33, 35, 39 and 42.
- **C7. Presence has more than two states.** A slot can be missing, empty,
  null or valued, and for some formats it has a stored default. A sentinel
  that stands for a missing value is declared, with the comparison of its bits.
  A mapping to a model with fewer states is a declared collapse. Boundary 1.
  Rows 14, 16, 17, 23, 27, 28, 34, 36, 38 to 40, 44, 46, GeoJSON and
  GeoParquet.
- **C8. Every skip, collapse and repair names its disclosure.** A definition
  that skips, collapses or repairs names the feature that the report uses to
  disclose it. Boundary 1. Rows 7, 13, 16, 22, 29, 32 and 33.
- **C9. A mapping states its domain and the comparisons it achieves.** A mapping
  is a definition. It states its domain as a predicate over the source model.
  A request outside the domain, or for a comparison above those achieved, is
  refused from that statement. The refusal rests with the definition of the
  mapping and never with an adapter alone. Boundaries 5 and 6. Rows 1, 2, 6, 8,
  11, 19, 32 and GeoJSON.
- **C10. A derived component is declared derived.** The definition names the
  operation, its operands and the dependency that makes the component exist,
  and a claim says whether it compares the derived or the physical form.
  Boundary 2. Rows 14, 40 and 46.
- **C11. An operation can implement a procedure.** A format whose published
  definition is a procedure, such as tree construction, block and inline
  parsing, an expansion algorithm or a character table switch, is implemented
  by an operation. The operation can carry the name of its format inside its own
  package, as the scope of the register allows. The definition names the
  operation and its edition and passes the choices and tables as operands. Code
  never selects it by a format name. Boundary 1. Rows 31 and 32, and JSON-LD.
- **C12. A definition names the unit of account and never the amount.** A
  format maximum that protects the structure or fixes the width of a field
  stays an invariant of its operation. For a construct that amplifies work, the
  definition names what is counted: alias expansions, entity expansions, repeat
  runs, pointer traversals, link hops, nesting. The caller supplies the amount.
  Boundary 6. Rows 27, 28, 33 and 48 cite it. The budgets in the reader cells
  of rows 7, 8, 17, 30 and 37 already follow it.

### Boundaries that held for all 48

- **H1. Operations stay code with bounded operands (boundary 1).** Every
  operation in the tables is a typed function of octets, declared tables and
  declared parameters. None takes a format name as an operand, and none reads a
  definition at run time. The split between what a reader admits and what a
  writer produces held in every row that has one, including the obsolete
  message forms, the repair of HTML, the indefinite forms of CBOR and BER and
  the several widths of an integer.
- **H2. No universal representation is required (boundary 5).** Every
  comparison in the 96 tests is stated on the model of one end, on a named
  projection or on both ends under a mapping. No row needs a third
  representation in memory.
- **H3. The list of models is open and sufficient (boundary 2).** The rows use
  more than thirty distinct models, among them matrices, trees, node graphs,
  record batches, relational snapshots, scoped formulae, streams, dense arrays,
  linked objects, dimensioned variables, rasters, calendars, message trees and
  datasets of data elements. No row forces a closed list, and none fits another
  model without a mapping.
- **H4. Each claim can name its comparison (boundary 4).** The distinctions
  that the reader and writer tests ask for are comparisons of three kinds:
  bytes or spelling (`wire`, `source`), RDF datasets (`dataset`) and a named
  component of a model (`typed` or `view`). No test needs a seventh name. The
  comparators that a `view` needs are the content of C4 and C5.
- **H5. Every refusal has a source outside the adapter (boundary 6).** Each
  refusal that section 8 names comes from the definition of a format or of a
  mapping, or from the registry. The definition does not admit the feature: a
  named graph in Turtle, an empty graph in N-Quads, an object payload in NPY, a
  ragged row under the rectangular route, a flat projection for formula
  equality. The registry holds no operation: a filter in HDF5, a codec in
  DICOM, a hash function in CAR, a code table in MARC.
- **H6. Corruption stays in the operation (boundary 6).** Each row has corrupt
  length, offset or arithmetic cases that an operation rejects whatever a
  definition declares, such as the directory of MARC, the record count of DBF,
  the addresses of HDF5, the pointers of Cap’n Proto, the lengths of BER and
  the directory chains of TIFF. No row needs a definition to make an invalid
  envelope valid. The recovery that HTML specifies belongs to its accepted
  grammar, and every repair is reported.
- **H7. Limits come from the caller (boundary 6).** No row needs a value fixed
  by a definition that the caller cannot set. Format maxima are invariants, and
  amplification is accounting under C12.
