# isotrip · What should survive a trip through another format?

**Design proposal and experiment report · 22 December 2026**  
Companion to the [isotrip 0.1 working draft](isotrip-specification-0.1.md) · Proposed project home [isotrip.dev](https://isotrip.dev/)

## The case for building it

A field technician exports a spreadsheet. A reviewer wants to attach a finding to station `0011`, preserve exactly what was originally supplied, send it over a poor connection and let someone else investigate the finding in a browser. The spreadsheet operator wants CSV back. A knowledge graph wants an addressable cell, its provenance and the finding. A data scientist wants a column. Nobody benefits from making the sender transmit three independent copies of the same information.

**Store the source once. Give its parts stable, defined addresses for this revision. Encode the additional claims explicitly. Generate the predictable RDF when someone asks for it.** The protocol has to say precisely which parts can be regenerated and which bytes remain indispensable.

The accompanying experiment applies that rule to 512 synthetic CSV rows. The archive occupies **2,949 bytes**, including an explicit review on one cell. The CSV compressed alone occupies 2,545 bytes. An independent decoder recovered every one of the original 27,136 bytes, including leading zeroes, quoted commas and CRLF. The profile makes 8,198 additional RDF statements available. This is a useful starting result. It is a single small workload.

I would build isotrip around three promises.

1. **The sender specifies what has to survive.** A parser can preserve an RDF dataset and still change the file. Exact source recovery, semantic interchange, a useful native view and copying the encoded bytes are distinct promises.
2. **A receiver can determine the price of a conversion before committing it.** The result might be a native file, a reversible transport table, or an explicit refusal for a distinction the target cannot express.
3. **An ordinary browser can do the work locally.** One Rust codec targets native applications and WebAssembly workers. The browser should be a first-class independent implementation target, including offline operation and realistic memory limits.

The proposal deliberately separates the meaning of the data from the bytes used to move it. The name *isotrip* is a useful reminder to ask which equality should hold when the data comes back.

## 1. The idea worth keeping

Let the explicit RDF dataset be D. Each asset contains the source bytes B, a media type and a deterministic projection p. Its generated graph is Fₚ(B), with the key and media understood. The expanded dataset is

$$
D_{expanded} = D \,\cup\, \bigcup_i F_{p_i}(B_i).
$$

The generated graphs have disjoint ownership. D can contain arbitrary statements about nodes in those graphs. For the example, one can query the review and the corresponding cell across the explicit default graph and generated named graph.

```sparql
PREFIX it: <https://isotrip.dev/0.1/v#>
SELECT ?station ?note
WHERE {
  ?cell <urn:review> ?note .
  GRAPH ?source {
    ?cell it:parent ?row ;
          it:index 0 ;
          it:value ?station .
    ?row it:index 42 .
  }
}
```

The expected answer is `"0011"` and `"Keep leading zeros in station ID"`. A storage engine can parse as far as the requested cell and test its value. Enumerating thousands of intermediate triples is unnecessary for that plan. The fixture checks the facts needed by the query. It does not time or execute this SPARQL query.

### Four different trips

| Requested trip | What the recipient gets | What can be compared |
|---|---|---|
| CSV → isotrip → extract | The exact CSV file | All source bytes. The review stays in the unit. |
| CSV → isotrip → native JSON matrix | Rows of string cells | Dimensions, order and every decoded cell. CSV quoting and record endings live in the retained source. |
| CSV plus review → isotrip → TriG | A named graph for the source and the explicit review | RDF dataset isomorphism of the expanded view. Source syntax recovery is a separate operation. |
| Unit → T5 CSV or JSON → unit | The complete exchange value, including assets and overlay | Dataset isomorphism, asset order, media, profile codes and exact source bytes. Encoding choices may change. |

The distinction between **native projection** and **structured carriage** is fundamental. A T5 CSV is useful for moving an arbitrary RDF dataset through a table-only system. Handing that file to the technician who requested their source CSV would be a conversion error. Conversely, returning the original spreadsheet alone to a researcher who requested the annotated unit would lose the review.

### Two ways to lift a profile

**Source first**, specified now. Carry the original compressed source and generate its RDF view. This works well for exact recovery, arbitrary source trivia and sparse annotations. For a large CSV it still requires parsing before most analytical operations. For a Markdown document, the base profile only defines byte-addressable lines.

**Columns first**, proposed next. Store native typed columns or a structured syntax tree as the primary representation plus the smallest complement needed to recover the source. Predict the source from those columns, then encode a residual that corrects the prediction. Verify regeneration against the full source digest and profile-owned graph. Avoid carrying a full second copy when the residual is small.

For a CSV integer column, a candidate encoder might predict the characters `11`. If its source contains `"0011"`, the complement must recover both the leading zeroes and the quoting. It must also distinguish the final field followed by CRLF from the same field at end of file. A bitmap for ordinary cases, run lengths for repeated patterns and literal exceptions are plausible. A hard case is a sequence of dates where both offset spelling and fractional precision vary. The raw spelling is always a valid escape.

The decision can be made per chunk by costing complete representations.

$$
C_{source} = |Z(B)| + |D_{wire}| + |M_s|,\qquad
C_{columns} = |C(V)| + |Z(R)| + |D_{wire}| + |M_c|.
$$

Here V is the typed view, R the recovery residual, Z a byte compressor, C the chosen column codec, and M all metadata, integrity and index overhead. The first candidate always exists. Admit the second only if its inverse succeeds and its bytes or access cost justify it. A reversible transform redistributes information. No universal ratio follows from the number of virtual triples.

## 2. What changed from the original sketch

| Original intuition | Working decision | Reason |
|---|---|---|
| Two different compression regimes | Give archives and streams different physical grammars and shared term semantics. | Global reordering and bounded incremental delivery optimize different costs. Neither mode changes the promised RDF. |
| Drop redundant blank nodes or infer omitted facts | Keep every explicit assertion and one dataset-wide blank scope. | Entailment equivalence can destroy graph isomorphism, provenance and the distinction between asserted and derivable. |
| Binary typed literals everywhere | Use reversible shortcuts when they reconstruct the exact lexical form. Always allow the original lexical spelling. | `"01"^^xsd:integer` and `"1"^^xsd:integer` denote the same value but are distinct RDF terms. |
| One reification bit | Intern triple terms bottom-up and encode every assertion and reifier explicitly. | The same nested term can be unasserted, reified twice and mentioned in several graphs. A single bit cannot choose those relationships. |
| Shared prior identified by a short hash | Define an inline term prelude and optional raw Zstd dictionary. External reuse requires a full verified ID and agreement. | The decoder can tell whether all required knowledge is present. A dictionary is data, with no authority to rewrite assertions. |
| A per-block semantic hash | Commit to physical records, a directory or a stream chain. Keep semantic comparison separate. | A blank in several blocks needs one global renaming. Local canonicalization can erase that relationship. |
| Automatic lossless conversion to any format | Offer native routes on declared domains, a reversible table and opaque preservation. | A carrier can store a file even when its native meaning has no inverse in another format. |

[RDF 1.2 Concepts §§3–4](https://www.w3.org/TR/2026/CRD-rdf12-concepts-20261116/) supplies the equality rules. [RDFC-1.0](https://www.w3.org/TR/2024/REC-rdf-canon-20240521/) specifies a normalization algorithm for an earlier RDF model. Treating it as an identity for every RDF 1.2 term and empty named graph would overstate its domain. Even a future semantic digest would answer a different question from whether these exact source bytes arrived.

## 3. Two modes, one decoder vocabulary

### Archive

A writer can spend time finding useful IDs. Sort IRIs by prefix, cluster comparable literals, intern nested terms after their components, then group subjects by graph and exact predicate set. Every predicate column stores a sequence of object IDs, with degrees only when needed. A reader can fetch a predicate column without fetching its neighbours. The directory identifies dependencies only partially. At present a reader may need to walk the full term table before it can interpret a single returned ID.

Each record can use raw bytes, Zstandard or Zstandard with a prior. Raw bit packing allows direct extraction of selected IDs. A compressed record is the unit of decompression. An experiment can therefore leave frequently selected columns packed and compress cold dictionaries heavily. The protocol never requires an encoder to pass every column through one entropy coder.

A useful optimizer compares the encoded sizes of raw varints, gaps and packed offsets, then compares each with independent Zstd frames including their headers. Node reordering, characteristic-set discovery and cost models are encoder techniques. They do not need their own protocol tags. More complex entropy coding earns a tag only after a portable decoder, independent vectors and a workload-specific win.

### Stream

Append terms within an epoch, send microbatches of graph, subject, predicate and object vectors, then reset the dictionary explicitly. Blank numbers survive a reset. The next independently committed unit starts a fresh blank scope. This lets a live connection carry a sequence of small datasets without maintaining a globally growing identity map.

An encoder can begin trials at 1,024 statements per batch and flush on either a latency deadline or a memory threshold. These are knobs. A bounded codec can still feed an unbounded store. An application requiring all-or-nothing output must provide staging or choose smaller independently committable units. The [RDF Messages community draft](https://w3c-cg.github.io/rsp/spec/messages) is a useful model for preserving message order and independent dataset scope. That alignment is conceptual until a tested binding exists.

### A concrete defect the next design should address

A 24-byte N-Quads example becomes a **150-byte stream** or **201-byte archive**. In the stream the header, RESET and END cost 82 bytes together. One BATCH adds a five-byte record header and another 32-byte digest before its 31-byte body. This is a poor fit for a one-reading message.

The next experiment should compare that 150-byte encoding with a single self-contained batch, an implicit empty starting dictionary and one final integrity commitment. Under the simple hypothetical layout `H + R(batch) + hash`, the same example costs **76 bytes**. That is arithmetic on a candidate layout. It is not an accepted 0.1 encoding. A second experiment should amortize the cost across messages without changing blank scopes or commit boundaries. Compare both to compressed text and Jelly at the same delivery deadline.

## 4. What we measured

All measurements are deterministic byte counts on synthetic fixtures using Zstandard 1.5.7, level 6, no shared compression dictionary. They include the isotrip header, directory or chain, and all local dictionaries. The text baselines are actual UTF-8 N-Quads bytes. They carry no extra signed manifest, index or integrity directory. There are no throughput, energy or population-level performance claims.

### Graph workloads

The kit includes a reproducible generator, a separate wire reader and a small browser example. The browser example uses WebAssembly for packed offsets, Web Crypto for SHA-256 and JavaScript for the remaining subset. Its decoding function was exercised under Node. The browser UI and the complete Web role remain unverified.

Each large dataset has 4,096 subjects, four predicates, one string value per coordinate and 16,384 distinct default-graph statements. The subject IRIs have long common prefixes and the input is subject-major. The repeated case has eight distinct strings with deterministic periodic patterns. The unique case uses 32 hex characters from a different digest at each coordinate. Both are deliberately favourable to uniform predicate sets.

| Complete representation, bytes | Periodic values | Unique values |
|---|---:|---:|
| UTF-8 N-Quads | 1,212,416 | 1,720,320 |
| N-Quads, one Zstd frame | 35,165 | 368,844 |
| Archive, packed with raw records | 27,512 | 602,978 |
| Archive, Zstd per record | **674** | **320,582** |
| N-Quads, independent Zstd frames per 1,024 statements | 35,839 | 374,908 |
| Stream, one epoch per 1,024 statements, Zstd batches | **30,821** | **374,692** |

The periodic case is nearly a generated sequence. Its striking result is evidence of how a transposition can expose a repeating pattern to a compressor. The harder result is more instructive. Unique-value archives saved 48,262 bytes, about 13.1%, against the single-frame compressed text. Streaming saved just **216 bytes**, about 0.06%, against equally reset text. Ordinary whole-file Zstd beat that stream. A universal compression multiplier would be misleading.

The raw archive's GROUP and COLUMN records alone cost 10,310 bytes for periodic values and 28,743 bytes for unique values. Accounting for terms and framing changes those totals to 27,512 and 602,978 bytes. If reporting bits per statement, always give the complete numerator and denominator alongside any topology-only figure. The reader checks counts and physical integrity. A separate check regenerates expected terms and compares all 98,304 decoded quads across the six large encodings. The smaller examples have explicit expected terms, names and assertions.

### Source plus independent review

| Representation | Bytes | Preserved content |
|---|---:|---|
| CSV input | 27,136 | File alone |
| Zstd CSV | 2,545 | File alone |
| Zstd CSV and a separately compressed review line | 2,687 | Both pieces, with external pairing |
| Archive with CSV profile and explicit review | **2,949** | Both pieces, deterministic projection, directory and integrity |
| Materialized, byte-sorted N-Quads plus review | 2,411,944 | Expanded statements, no original CSV |
| Same N-Quads compressed | 27,735 | Expanded statements, no original CSV |

A fair comparison charges the protocol **262 bytes** over two separately compressed pieces. In exchange the recipient has a specified way of addressing the cell, verifying the unit and recreating the graph. The materialized comparison measures the avoidable cost of writing out a particular RDF view. It does not establish superiority over a general RDF compressor. The same idea should be tested on real Markdown, messy spreadsheets and annotated JSON before standardizing an additional codec.

## 5. How this fits the three projects

### PurRDF supplies the RDF implementation and adapters

Use the [Rust dataset interface](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf-core/README.md#L22-L50) as the integration point. Bridge to the [flat RDF view](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf/src/native_quads.rs#L128-L200), retaining graph declarations alongside quads. Test empty graphs, multiple reifiers, cross-graph blank nodes and distinct lexical spellings at this boundary. PurRDF's [dataset-state digest](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/docs/DATASET-STATE-DIGEST.md) covers distinctions beyond an RDF set. A separate full-state mapping would be needed to preserve all of those.

There are already two strong candidates for richer source profiles.

- [PurRDF Markdown §11.3](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/markdown/SPEC.md#L1286-L1354) reconstructs a complete byte cover and permits a specific agreement-checked overlap with a strictly earlier named continuation piece. A length-only cumulative sum cannot describe all legal spans. A promising compact representation stores source once, predicts ordinary offsets, and emits explicit references and offset exceptions for continuations. Recreate the exact original node IRIs, validate overlap and rerun the pinned projector. The 0.1 line profile makes no Markdown parser claim.
- [PurRDF JSON](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/json/SPEC.md#L119-L145) imposes different ownership and occurrence checks. Its full graph has to survive a reparse including its structural constraints. Give that adapter its own pinned identity. The small isotrip JSON view deliberately keeps its own vocabulary and occurrence numbering.

The existing [Wasm API](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf-wasm/js/index.d.ts#L750-L840) includes parsing, GTS operations, serialization to a sink and realized loss reporting. The RDF/XML behaviour of the writer and the loss-reporting route differs for triple terms. Select by tested function and edition. Its synchronous sink boundary needs a bounded, explicitly backpressured bridge to a browser WritableStream. The [existing deployment notes](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf-wasm/js/README.md#L38-L49) also matter. A non-SIMD baseline may require a separate build before claiming isotrip Web.

### GMEOW supplies evidence about what a mapping preserves

Model each adapter direction as a versioned [correspondence](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/cc42928d4ef8335449d0c545a01138d4794b6d0d/slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md#L33-L80). Record its input domain, target profile, context, known exclusions, recovery witness and exact test corpus. Associate a preservation claim with that mapping and evidence. The claim is stronger when the associated source and complement have actually been checked.

The most useful existing distinction is GMEOW's [SectionLaw versus edit laws](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/cc42928d4ef8335449d0c545a01138d4794b6d0d/slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md#L397-L425). Recovering the original from the generated view and its actual complement is one property. Handling an independently edited view is another. A user changing a JSON key after import may invalidate a span, introduce a duplicate or alter a downstream interpretation. Evidence that unedited round trips pass does not authorize a policy for that edit.

A future isotrip registry could publish this information as RDF using `gmeow:ProjectionMapping`, `logic:Correspondence` and `logic:LawClaim`. Record known loss explicitly and keep test evidence bounded to the exercised corpus. SHACL can check the presence and shape of claims. It cannot by itself establish a total inverse over arbitrary file bytes. Core readers need no reasoner to unpack data.

### GTS supplies durable packaging and distribution

The simplest deployment stores an isotrip unit in an existing [GTS v2 P4 blob](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P4.md#L62-L85), using chunk recipes where useful. The caller selects and reconstructs it, then invokes isotrip. The reverse use case is equally reasonable. Preserve an entire GTS artifact as an opaque asset when the exact original is needed.

For native RDF import, use [P3 §10a](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P3.md#L1887-L2018) with a deliberate visible or whole selection. Import the quad set and empty-graph names, check admission to RDF 1.2 and account for every fold-only distinction. Keep a GTS digest, isotrip record digest and RDF equality result as separate evidence.

GTS remains the place for durable multi-object distribution, signing policy, catalogues and related material. A portable isotrip file remains independently decodable. This path can be prototyped with the existing GTS vocabulary and carriage rules. No new frame code is assumed.

## 6. Interoperability programme

The following is an implementation plan. It distinguishes defined contracts from existing code and future mappings.

| Family | Useful native route | Complete recovery path | Work still required |
|---|---|---|---|
| TriG, Turtle, N-Triples, N-Quads | PurRDF full RDF 1.2 reader and writer, with target checks | TriG for dataset, source asset for exact syntax, T5 for the whole unit | Build the shared adapter, preserve graph-start events, run pinned W3C cases |
| RDF/XML, JSON-LD, YAML-LD, TriX, HexTuples | Select an exact edition and expressible subset | Full unit retained or source captured | Separate native extensions such as triple terms from older standards. Pin loader behaviour and test readback. |
| Jelly, HDT, RDF Thrift | Stream or static exchange for supported models | Explicit carrier for unsupported distinctions | Implement version-specific adapters and measure against equivalent domains |
| CSV, TSV, JSON, JSON Lines | String matrix, ordered occurrence tree and per-record variants | Source profile plus annotations | CSV and JSON have 0.1 examples. TSV and multi-document boundaries need their own grammars. |
| Markdown, HTML, XML, YAML, TOML, MIME | Syntax-aware documents with spans and structure | Original bytes plus profile-specific structural evidence | Start with PurRDF Markdown and JSON. Preserve namespaces, comments, anchors, aliases, multipart boundaries and overlap where applicable. |
| CBOR, MessagePack, Avro, Protobuf | Schema-aware tree or message mapping | Original bytes, exact schema and unresolved fields | Distinguish bytes from text, preserve key types, tags, repeated occurrences, unknown fields and numeric bit patterns |
| Arrow IPC, Parquet, SQL, DuckDB | T5, string matrix or independently specified native schema | Unit through T5, or a typed view with a proven complement | Test physical/schema preservation separately. [PurRDF columnar v1](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/docs/COLUMNAR.md#L68-L135) has its own five-table contract. |
| GraphML, LPG, Neo4j CSV, Cypher | Directed multigraph profile with stable edge IDs | Mapping residue for unsupported roles, names and properties | Reuse [PurRDF projection carriers](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf-wasm/js/README.md#L142-L192). Keep export-only routes explicit. |
| GeoJSON, GeoParquet, raster or tensor data | Geometry, axes, units, shape and metadata | Native bytes or typed buffers with exact metadata | Model CRS, missing values, endianness, NaN payloads and element order |
| IPLD, CAR, GTS | Addressed blocks and container references | Retain bytes and validate identifiers in their own systems | Prototype an existing raw-block CAR path, document its limits, then assess a traversable DAG mapping |

Opaque carriage can already describe the preservation requirement for arbitrary files. It gives no evidence of conversion quality. Every native format added should ship with a pair of examples that look equivalent to a casual reader but require distinct answers from the converter.

### Where the competition sets the bar

- [Jelly-RDF 1.2](https://jelly-rdf.github.io/dev/specification/serialization/) already uses column batches, lookup tables, runs, triple terms and message boundaries. Compare like-for-like messages, restarts, memory and time to first committed result. Use [HDT](https://www.w3.org/submissions/HDT/) for static graphs on its eligible domain.
- [Arrow](https://arrow.apache.org/docs/format/Columnar.html) defines memory layouts and IPC, including IPC compression. A packed vector of term IDs is not directly an Arrow array of RDF literals. Report borrowed buffers, decoded buffers and bytes copied separately. A borrowed view needs compatible alignment, endianness, offsets, null representation and a stable lifetime across Wasm memory growth.
- [Vortex](https://docs.vortex.dev/concepts/file-format), [Lance](https://lance.org/format/) and [Parquet page indexes](https://parquet.apache.org/docs/file-format/pageindex/) make column pruning and point reads credible baselines. Compare actual range requests and output materialization. A short file can still be expensive to query.
- [IPLD DAG-CBOR](https://ipld.io/specs/codecs/dag-cbor/spec/) and [CARv1](https://ipld.io/specs/transport/car/carv1/) make verification and traversal part of interchange. A raw CID can identify an opaque isotrip file. It will not make internal references automatically traversable. A future DAG manifest would have to link records and their dictionary dependencies using defined IPLD semantics.

## 7. What to change before freezing the protocol

These are open engineering decisions. The 0.1 draft chooses exact behaviours so experiments can disagree in measurable ways.

| Priority | Present choice and risk | Proposed experiment and decision criterion |
|---|---|---|
| 1 | A single ASSET contains the whole source. A monolithic compressed CSV is expensive to seek. | Add independently decodable source chunks and a manifest of byte ranges, lengths and profile checkpoints. Reconstruct the identical source and generated graph across every split, including split UTF-8, quotes, embedded newlines and JSON escapes. Measure first-row and random-row reads. |
| 2 | A source digest and position occur in node IRIs. An early edit can rename every cell. Two profiles can interpret one byte string differently. | Compare immutable revision IRIs against persistent document IDs plus revision-scoped anchors. Require explicit old-to-new correspondence with ambiguity reporting for insertions, reordered rows and duplicate keys. Never transfer a review by coincidental position. |
| 3 | An archive has a flat authenticated directory. The reader may fetch every dictionary before a single point lookup. | Add paged dictionary ranges, explicit dependency sets and a two-level authenticated directory. Compare fetched bytes and requests for one cell, two predicates and one entity across 4, 16, 64 and 256 KiB pages. Count the directory. |
| 4 | Three integrity records dominate a short stream. RESET can be expensive. | Compare the single-batch candidate, longer epochs, a shared term prelude and Jelly. Preserve independent commits and report cold and warm costs. |
| 5 | Source-first lifting gives excellent recovery but weak compute access. | Implement the column-first CSV residual, then JSON and Markdown. Check byte equality on malformed-looking yet valid spellings. Include inverse cost and peak memory alongside size. |
| 6 | A term dictionary can dominate irregular or high-cardinality data. | Try separate role dictionaries, characteristic-set versus predicate partitioning, numeric columns with lexical exceptions, FSST, ALP and rANS on isolated streams. Keep only techniques with an independent decoder and a demonstrated advantage on held-out inputs. |
| 7 | Header and hash conventions are provisional. Directory metadata can be substantial. | Compare SHA-256 and alternative established digest libraries on scalar Wasm, accelerated Wasm and native builds. Test an authenticated paged tree for small proofs. Define every byte of the commitment before assigning a new revision. |
| 8 | There is no edit protocol or semantic patch in 0.1. | Begin with physical record reuse, guarded by root and dependency checks. Specify an RDF patch separately, including base identity, conflict, blank scope, graph creation, deletion, idempotence and replay semantics. |

A particularly useful optimization is to give a generated view **virtual columns**. The matrix profile already fixes the value and identity of every cell. A query for one station column should project a typed or string array, calculate the matching row positions and join the sparse RDF overlay only for those positions. This is a meaningful way to compete with analytical systems. It also gives each adapter a testable obligation. The optimized query must produce the same bindings as the full RDF expansion, including multiplicities required by the query algebra.

## 8. Build order and release evidence

### First implementation

1. Create a small Rust core for byte primitives, checked bounds, SHA-256, prior selection, vector kernels, terms, both state machines and event emission. Keep network access and file resolution in the host. Implement native and `wasm32-unknown-unknown` builds with the same wire tests.
2. Bridge the event interface to PurRDF through graph declarations, quads and explicit dataset scope. Use the pinned TriG grammar as the human-readable comparison route. Handle source extraction without materializing RDF when its profile can be validated incrementally.
3. Implement the native JSON/CSV views and T5 transport. Add typed reports and source verification. Run exact and refusal tests in both directions before adding further formats.
4. Build a self-contained Worker, initially scalar Wasm. Bound input queues, support cancellation, stage output transactionally and test slow consumers. Add optional SIMD only after identical results on the scalar corpus.
5. Add GTS blob carriage and RDF projection as two independent integration tests. Publish profile evidence with GMEOW mappings, then revisit the physical format with measured costs.

### Suggested public experience on isotrip.dev

Open a file locally and show three operations in ordinary language. **Recover original** reports the source digest and byte count. **Convert** offers only meaningful native targets for the selected scope, with explicit reasons for refusal. **Carry everything** offers a complete unit or T5 table. A fourth, technical view shows the actual profile, generated and explicit statement counts, bytes by record, dependencies and verification result.

A good public demonstration starts with the station CSV. Highlight cell `0011`, show the review, expose the equivalent RDF query, and offer the original file. The second example should deliberately fail. Export a dataset with an empty named graph to N-Quads, explain the exact missing feature, then offer TriG or the structured table. This is where users can see the difference between a format converter and a reliable interchange contract.

Publish a dated draft, readable examples, a machine-readable route catalogue, conformance manifests and reproducible benchmark inputs together. A “works offline” claim should be backed by a test with the network disabled after initial load. No domain publication, repository changes or media registrations accompany this proposal.

### What would justify a 1.0 decision

- Two independent readers exchange archives and streams, including rejection vectors. At least one implementation runs entirely in a browser worker. Run the full relevant W3C test sets against named syntax editions and disclose discovered, attempted, passed, expected refusal and skipped counts.
- Exercise native Rust and current Chromium, Firefox and WebKit builds, recording hardware, build flags, download size, cold initialization, peak Wasm and host memory, first provisional and first committed output, p50/p95 latency, throughput and cancellations. Verify transfers across memory growth and sink failure.
- Add public, versioned corpora for dense and sparse RDF, changing predicate sets, multilingual direction, nested provenance, realistic personal knowledge graphs, telemetry, source documents, irregular JSON, tabular data and largely incompressible payloads. Include small messages and larger-than-memory inputs. Separate training data from evaluation for any trained prior.
- Compare with raw and Zstd text, Jelly, HDT, native source compression, Arrow IPC, Parquet and appropriate IPLD or GTS packaging. Include cold prior delivery, complete manifests, range traffic, recovery sidecars and all fidelity exclusions. On disjoint input domains report separate results. A lossy route does not enter a lossless comparison.
- Publish failed cases as readily as successes. Revisit each open decision against the same corpus before freezing a new wire revision.

**Recommendation.** Keep the equality rules, the distinction between archive and stream, and the ability to derive a complete view from a compact source plus explicit claims. Put chunked source access and typed columns with reversible residuals at the front of the next experiments. They address the largest gap between the current proof of concept and a genuinely useful browser interchange system.
