# isotrip 0.2 · What should survive a trip through another format?

**Design proposal and experimental findings · 22 December 2026**  
Proposed home [isotrip.dev](https://isotrip.dev/) · Companion to *isotrip 0.2 · Interchange protocol* · Working draft for implementers

A field technician sends a CSV. Station `0011` appears 32 times. A reviewer has attached a finding to one particular observation. A data scientist wants a numeric column. A graph client needs to address the exact cell. The recipient may have only a browser, an unreliable link and permission to process the file locally.

**Keep the evidence needed to reconstruct the source, store independent claims explicitly and generate predictable RDF on demand.** Let the caller choose which equality must survive. When a proposed conversion breaks that promise, give the caller the reason before committing anything.

On the 512-row example the original CSV takes 27,136 bytes. A complete 0.2 columnar archive takes **968 bytes**. Adding a pinned datatype schema brings it to **1,317 bytes**. With the actual review attached the combined archive takes **1,601 bytes**. The comparison is against 2,665 bytes for an archive storing the compressed source alone. This is a deliberately regular synthetic table. The same columnar approach made our tiny CSV bigger.

## 1. Decisions for this revision

| Question | Decision | Evidence that changed the design |
|---|---|---|
| Can columns replace the original file? | Adopt reversible CSV TABLE with explicit spelling, quoting and terminator information. Keep raw source available as a competing encoding. | Seattle weather went from 11,633 to 7,333 archive bytes with a separate first record. A tiny table grew from 123 to 150. |
| How much should a reader fetch? | Adopt independent source parts and a separate subject-bucket layout for RDF. Keep the flat directory for now. | 16 KiB parts won both cold source probes. For graph subjects a 90% cut in cold bytes cost 3.79× the storage. |
| Which compressors deserve protocol support? | Require only raw and Zstandard paths plus the existing vector repertoire. Specify how an adaptive writer can price its choices. | Reordering, residuals and prior training all had losses as well as wins. New entropy and numeric codecs stay in the lab. |
| How small can a self-contained message be? | Adopt Compact, a third mode with a single commitment and a bounded body. | The simple triple took 65 bytes, down from the original Stream's 150. Plain N-Quads still took just 24. |
| Can reviews follow edits? | Keep immutable occurrences and add a checked correspondence graph when the issuer guarantees key and generation semantics. | A position-only rule made 1,406 unsafe matches. The issuer promise was essential. |
| What does strong typing mean? | Require the ISO/IEC 11404:2007 mapping in every implementation for declared bindings. Keep undeclared sources admissible. | Native JavaScript parsing changed a 17-digit identifier. A typed route recovered the original value, declaration and presence states. |

The first five rows are the proposed enhancements. The sixth cuts across the other five. Column compression works below the type system. A stored integer can encode the *text* `0011`. A number in a JSON file can require an integer wider than the host supports. An RDF literal can be valuable precisely because its original lexical form was wrong. These are separate obligations.

### The value that travels

One unit carries an explicit RDF 1.2 dataset D and an ordered sequence of source assets A. Each asset has an exact byte sequence, media type, profile and slot. A deterministic function F generates its owned RDF graph. At read time the expanded dataset is

$$
D_{\mathrm{expanded}} = D \cup \bigcup_{i=1}^{|A|} F(p_i, i, m_i, B_i).
$$

A compressed or reconstructed asset can stand in for its graph only when every generated statement is known. Claims about that graph live in D. Compare the full graph before eliding a supplied expansion. A changed view is an edit requiring a policy. A signed source, an asserted finding and a computed interpretation can therefore remain distinguishable.

| Contract | What comes back | Example |
|---|---|---|
| `wire` | Identical encoded file | Retrieve the exact blob from GTS |
| `unit` | Isomorphic D, all assets, bindings, media and bytes in order | Archive → T5 CSV → Stream |
| `dataset` | Explicit or expanded RDF, including empty named graphs | Export validated TriG 1.2 |
| `source` | Exact bytes of a selected asset | Original quoted CSV with mixed line endings |
| `typed` | Same pinned declaration and typed value | CSV amounts → typed tree → a new JSON representative |
| `view` | Only a named projection with declared exclusions | String matrix → spreadsheet |

T5 is the five-field transport table `op,g,s,p,o`. It carries graph declarations, explicit quads and complete asset rows. Use it for unit recovery across limited formats. A scientist asking for a matrix or an Arrow column needs a different route. The conversion report says which route ran and what survived.

### Three modes, one RDF model

**Archive** trades planning time for compression or selective reads. Its ordinary form groups subjects by predicate set and stores columns of object IDs. Its PAGE alternative repeats local dictionaries to isolate outgoing subject queries. **Stream** sends additive batches in resettable epochs. A reset forgets terms but preserves dataset-wide blank identity. Only a verified END commits the unit. **Compact** commits one small, asset-free dataset. Choosing one of these changes storage, dependencies and verification boundaries. It cannot change graph membership, reifiers, triple terms, direction, spelling, or blank-node sharing.

Readers support all three. A writer may choose the cheapest admitted form under the caller's constraints. An Archive file, a live Stream and a request for an independently verifiable notification are different workloads. There is no single compression scoreboard for them.

### How the drafts fit together

The accompanying *isotrip-specification-0.2.md* defines the wire and conformance requirements. §§4–8 specify the bytes and the three modes. §9 covers lifting, source parts, identity and types. §§10–11 define T5 and the refusal protocol. §§12–14 set browser, transport and conformance obligations. The kit’s README identifies which portions the examples actually exercise. The 0.1 files remain available under `baseline/` in the kit. A 0.2 reader refuses the old wire version. Migration is an explicit operation because generated IRIs also changed.

### How to read the evidence

The kit contains Python writers, independent Node decoding checks, a Wasm vector kernel, a small Worker inspector and native codec probes. Measurements use complete encoded byte counts unless a table explicitly says **payload**, **column** or **response**. Zstandard uses level 6 and libzstd 1.5.7. Priors are absent except in the named experiment. Cold range counts include required metadata. Warm counts assume that metadata has been verified and cached. The range server is an instrumented local byte store. These measurements establish sizes and exercised behaviour. They do not establish browser latency, throughput, peak memory, corpus-wide superiority or production readiness.

## 2. Reversible columnar lifting

A CSV file contains two kinds of information. Its decoded matrix carries most of the value. The source also says which fields were quoted, where records ended, how quotes were doubled and how the author wrote each number. Store the matrix in columns, predict the spelling where possible and retain enough information to reproduce the exact source. No second copy of the CSV is needed.

For a column of amounts the coefficient 120 at scale 2 predicts `1.20`. A spelling exception `+01.2` is valid. An exception `1.21` would change the amount and must fail even if the file's outer digest is valid. Minimum width predicts many leading zeroes without storing a spelling per row. Per-row quote bits, line-ending codes and an unterminated-final-row case preserve the rest. The reader checks the reconstructed length, source digest and the parsed cell matrix.

| Input | Source ASSET | All eligible columns absolute | Best TABLE tried | Writer's lesson |
|---|---:|---:|---:|---|
| Seattle weather including first row | 11,633 | 9,295 | 9,295 | Text transposition alone helps |
| 512 station readings | 2,665 | 1,309 | 968 | Delta coding helps |
| Regular synthetic numeric | 21,336 | 12,732 | 270 | Predictability dominates this fixture |
| Mixed synthetic | 18,216 | 7,535 | 5,496 | Choose per column |
| Quoted with irregular spellings | 5,607 | 7,352 | 4,315 | Choose text even on numeric-looking data |
| High entropy | 141,516 | 140,868 | 140,868 | A marginal saving can be expensive to find |
| Tiny table | 123 | 150 | 150 | Keep ASSET |

These are **archive bytes** using Zstandard on each candidate. The lab explored text, fixed-point and delta candidates, enumerating up to 243 per-column combinations before falling back to three complete layouts. The twelve source cases round-tripped as bytes and generated RDF. The kit checks 19 positive and 15 negative TABLE files plus 500 seeded CSV inputs in three column layouts. Physical fixed-point support is bounded to signed 64-bit coefficients. A larger exact number can always use text.

### A real file exposed a useful boundary

The [Vega Seattle weather data](https://vega.github.io/vega-datasets/datasets/seattle_weather/) is a 48,219-byte teaching dataset with 1,461 observations plus one header record. The labels prevent whole-column numeric prediction. Dropping that row would change both the source and the position of every observation.

| Same original file | Archive bytes |
|---|---:|
| One ordinary source record | 11,633 |
| Two ordinary parts, first record isolated | 11,734 |
| Transposed whole table | 9,295 |
| First record as PART, observations as TABLEPART | **7,333** |

Merely splitting the file cost 101 bytes. Allowing the two regions to use different encodings saved 37.0% overall. Every byte, including the first record, came back. The file still has 1,462 rows in the CSV profile. A declaration of numeric observations would have to identify a separate headerless source or a future explicit header-aware mapping.

### Query the same cell two ways

The 512-row CSV generates 8,198 quads. Storing that expansion alongside one review as sorted N-Quads used 2,411,944 bytes, or 27,735 compressed, while omitting the original CSV syntax. The 0.1-style source-plus-review archive costs 2,949 bytes. The combined 0.2 example adds a checked datatype binding and performs the following logical join.

```sparql
PREFIX it: <https://isotrip.dev/0.2/v#>
SELECT ?cell ?note WHERE {
  GRAPH ?source {
    ?cell it:index 0 .
    ?cell it:value "0011" .
    ?cell it:parent ?row .
  }
  OPTIONAL { ?cell <urn:review> ?note }
}
```

The kit evaluated this pattern with direct lookups, without a SPARQL engine. A source scan, lookup in the generated RDF and a typed projection all identified the same 32 matches. Exactly one carried the review, on zero-based row 42, column 0. It was a reading at 00:10 UTC with a temperature coefficient of 1,440 at scale 2 and 85% humidity. The check compared all 2,560 cells. Both T5 CSV and JSON preserved the one explicit quad and both complete assets. The 8,198 CSV and nine binding quads remain virtual in the 1,601-byte archive.

This is the useful division of labour for a browser. Recover a column, calculate matching occurrence IRIs, then ask the explicit dataset for claims. A column may be skipped after decoding the enclosing record. Independent network reads require chunking. The next two source-specific candidates are ordered JSON token columns with exact escape and whitespace evidence, and Markdown source spans with explicit overlap exceptions. Both need their own inverse tests before they earn new tags.

## 3. Independent reads

### From a cell or span to bytes

For a logical asset, MAP gives the whole digest, source length, part sizes and optional row or line counts. Sum the counts to find a row or sum lengths for byte positions. Fetch the intersecting parts with their directory entries. The byte layout allows any split, including inside UTF-8 and escaped tokens. The row and line layouts supply locally parseable boundaries for point queries. All addresses remain relative to the full source.

The lab checked all 105 possible nonempty two-way cuts across three small CSV, JSON and text inputs, including an embedded CRLF, split Unicode scalars and JSON escapes. Seven damaged cases exercised counts, boundaries, lengths, digest, part placement, an altered part and root integrity. The first row of a file with a corrupted second part remained readable. That example is why the result of a partial read has a distinct verification status.

| Target part size | CSV archive | CSV cold median | CSV warm median | Text archive | Span cold median | Span warm median |
|---|---:|---:|---:|---:|---:|---:|
| 4 KiB | 351,973 | 15,670 | **899** | 348,567 | 14,867 | **949** |
| 16 KiB | 301,607 | **7,077** | 3,173 | 317,743 | **7,269** | 3,561 |
| 64 KiB | 305,455 | 14,164 | 13,036 | 336,270 | 16,307 | 15,256 |
| 256 KiB | 297,124 | 51,159 | 50,766 | 321,292 | 58,369 | 57,971 |

All numbers after the first column are bytes. The CSV had 18,000 rows and 1,529,899 source bytes. The text had 18,000 lines and 1,440,000 bytes. Each layout answered 128 deterministic random first-cell queries or 256-byte spans. The source-chunk experiment used ordinary parts so that column packing did not confound the comparison. Median cold reads used five ranges including four metadata reads. One-piece Zstandard archives took 303,771 and 340,905 bytes respectively.

Start at 16 KiB for cold access to similar files. At 4 KiB the directory and MAP alone cost 14,771 bytes for CSV. When cached, smaller chunks become attractive immediately. Keep part size a workload decision.

### Reading an RDF subject by range

The test graph has 51,153 explicit quads from 8,192 synthetic monitoring stations. It includes variable neighbour counts, references to other stations, a default graph, three named graphs including an empty one, and a blank node used both as a graph name and as an object across pages. The query asks for every outgoing assertion about one station in every graph.

| Layout | Archive bytes | Cold median | Cold p95 | Median with directory cached |
|---|---:|---:|---:|---:|
| Shared dictionary and GROUP | 58,933 | 58,911 | 58,923 | — |
| 1 PAGE | 125,236 | 125,236 | 125,236 | 125,146 |
| 4 PAGEs | 176,558 | 44,216 | 45,005 | 44,015 |
| 16 PAGEs | 192,492 | 12,653 | 13,733 | 12,024 |
| 64 PAGEs | 223,224 | **5,801** | 6,284 | 3,444 |
| 256 PAGEs | 286,832 | 10,524 | 10,681 | **1,125** |

Each record uses the shorter of raw and Zstd level 6. The GROUP estimate counts the global dictionary, graph declarations, all GROUP headers and the complete predicate columns of groups containing the requested subject. PAGE assigns subjects to buckets using their exact IRI bytes. Each bucket carries local IDs and every outgoing quad for its subjects. Page numbers are consecutive. Retaining empty buckets keeps every address computable from the directory.

Cold costs include the eight-byte header, 44-byte trailer, complete directory and selected records. Known file length is assumed. Counts are calculated over all 8,192 possible station queries, with nearest-rank p95. At each page count a four-range read also recovered the seven quads for station 00042. Python checked every page's record hash, directory root, assignment and dataset content, including a rehashed wrong-bucket rejection. An independent Node decoder also checked the packed reference, the 64-page file and the sparse and misplaced-page fixtures. These are wire-byte counts without network headers or latency measurements.

For this graph, 64 pages cut median cold bytes by about 90% at 3.79 times the packed footprint. At 256 pages the cold metadata alone grew to 9,399 bytes. Select this layout for repeated outgoing-subject reads when the extra storage is justified. For bulk transfers, shared dictionaries and predicate columns remain preferable.

A verified leaf establishes inclusion in the selected archive. Claiming all outgoing quads have been found requires a trusted validation of the whole layout at that root. An unchecked writer could have put a matching statement in a different bucket. Incoming links, generated asset graphs and complete graph catalogues are outside this single-page guarantee.

### Can a second directory level reduce cold reads?

The flat directory costs 9,347 bytes at 256 PAGEs, even for a one-station query. A prototype grouped its exact entries into leaves and added a small top directory. The experiment replaced the trailer marker to keep this layout outside 0.2. It left every PAGE byte and offset unchanged.

| PAGEs | Entries per leaf | Stored bytes | Cold median | Cold p95 | Ranges |
|---:|---:|---:|---:|---:|---:|
| 64 | Flat | 223,224 | 5,801 | 6,284 | 4 |
| 64 | 8 | 223,543 | 4,104 | 4,587 | 5 |
| 256 | Flat | 286,832 | 10,524 | 10,681 | 4 |
| 256 | 16 | 287,471 | 2,399 | 2,556 | 5 |

The table shows the lowest cold median among widths 4, 8, 16, 32 and 64 for each archive. With 256 PAGEs and width 16 the top directory used 641 bytes. Counts took three bytes, offsets to the first PAGE and leaf plus leaf lengths took 126, and 16 SHA-256 digests took 512. A cold reader fetched the eight-byte header, 44-byte trailer, top directory, one 576–592 byte leaf and the requested PAGE. A trusted root bound the header, top directory, its length and the experimental marker. The selected leaf supplied the PAGE digest and lengths needed to reach the record from its group’s first offset.

The test read each distinct PAGE cold and matched its quads against the source, weighting byte counts by the 8,192 station queries. Across ten two-level layouts, all 30 single-bit mutations in the top directory, selected leaf or selected PAGE were rejected. With directories fully cached, both layouts read identical PAGE bytes.

At 256 PAGEs, an extra 639 stored bytes saved 8,125 bytes per median cold lookup. A single leaf spanning all 64 PAGEs added 39 bytes to both storage and cold reads. The extra dependent range could outweigh the savings on high-latency links. Keep the flat directory in 0.2 and measure end-to-end latency before adding a second layout.

## 4. Compression strategy

A small decoder is central to browser interchange. The evidence supports spending more effort in the encoder before shipping a new decode path to every browser. Start with an ordinary admissible result, try alternatives within explicit work and memory budgets, and compare their actual transmitted sizes. Count prior distribution, spelling evidence and directory costs.

### Adaptive encoding

Preserve the ordinary candidate. For each trial dictionary order, price unsigned varints, bit packing and, on nondecreasing vectors, gaps. Try every combination within the record, both raw and Zstd level 6. Include the complete record, its directory entry and the lengths of those fields. Compare the complete winning archives across orders to account for changes in term reuse, prefix length, ID widths and framing.

| Synthetic graph | Quads | Fixed bytes | Priced, natural order | Best including reorder | Winning order |
|---|---:|---:|---:|---:|---|
| Periodic strings | 16,384 | 674 | 672 | 672 | Natural, tied |
| Unique strings | 16,384 | 320,582 | 296,023 | 296,023 | Natural |
| Irregular communities | 19,001 | 32,215 | 31,999 | 31,999 | Natural |
| Shared hubs | 36,864 | 12,483 | 11,930 | 9,293 | By hub |

Fixed uses front-coded IRIs, subject and predicate gaps, packed objects and, when needed, packed excess degrees. Every record uses Zstd level 6. All graphs have 4,096 subjects. The first two repeat the 0.1 workloads (35,165 and 368,844 bytes as one Zstandard-compressed N-Quads file respectively), with literal IDs allocated in column order. Sorting the literal dictionary, reversing those IDs and ordering subjects by their values were separate trials. Unique object IDs were already consecutive in each column. Gaps made those columns highly compressible. Sorting subjects by values hurt IRI prefixes and turned the periodic case into 5,495 bytes.

The two graph workloads permute subject IRIs into 64 communities. The irregular graph mixes local neighbours, a common hub and occasional cross-links. In the shared-hub graph all members of a community link to its same eight destinations and designated hub. We also tried ordering by predicate set, hub and breadth-first traversal of the first predicate. Breadth-first traversal grew the irregular graph to 36,082 bytes. Grouping by hub saved 25.6% against fixed on the deliberately hub-heavy case. The independent Node reader checked the complete decoded ground quad sets for all 20 archive trials against expected source sets. The search minimizes bytes among the tried options. CPU, peak memory and query costs require separate measurement.

### When a trained prior pays

Train once with [Zstandard FastCover](https://python-zstandard.readthedocs.io/en/latest/dictionaries.html#training-dictionaries) on 256 synthetic station JSON asset bodies. Remove the formatted dictionary header with `ZDICT_getDictHeaderSize`. The raw history is 3,969 bytes, the package 3,972. For each of two separate test families, send 64 documents from unseen sequence numbers as 64 standalone archives. The shifted family replaces the station schema with unrelated digest strings.

| Bytes for 64 complete units | No prior | Already cached | Inline first, then cached | Inline every unit |
|---|---:|---:|---:|---:|
| Same schema | 21,087 | 15,029 | 18,972 | 267,381 |
| Changed schema | 23,637 | 26,973 | 30,916 | 279,325 |

The no-prior comparison chooses the smaller of raw and ordinary Zstd for each document. Warm runs include the external reference and its directory entry every time. Cold reuse assumes the recipient accepts, retains and offers the first inline package for later units. Transport negotiation traffic is excluded. The first cumulative cold saving arrived at document **42** for this sequence. All 64 shifted documents lost even with a cached prior. Check both availability and the expected cost of reuse, and decline a prior when its reference plus payload loses. The reader checked the asset digest and profile for all 384 encodings.

### Isolated rANS experiment

A single-state, order-zero byte rANS implementation with 4,096 frequency slots round-tripped ten inputs. Costs below include a U element count for every method. rANS includes the complete sparse frequency table and four-byte terminal state. These are payload comparisons, excluding the enclosing archive.

| 16,384 symbols, bytes | Raw | Zstd | Packed | Packed + Zstd | rANS |
|---|---:|---:|---:|---:|---:|
| Eight periodic symbols | 16,387 | 106 | 6,150 | 88 | 6,175 |
| Eight symbols, about 90% zero | 16,387 | 2,423 | 6,150 | 2,213 | 1,556 |
| Pseudorandom bytes | 16,387 | 16,397 | 16,390 | 16,400 | 16,884 |

The skewed input shows a promising use for rANS. The periodic input rewards sequence prediction far more. Keep rANS experimental pending tests on real columns, a second implementation and browser cost measurements. The archive results above use existing vector and compression tags exclusively.

### FSST and ALP on actual columns

The lab compiled selected upstream [FSST](https://github.com/cwida/fsst/tree/e638d4cf8c26129d73c242a4127b42b975de5b63) and [ALP](https://github.com/cwida/ALP/tree/31ca0ed11c93c99d3f5b5c30e01a3e1c3832d3ce) code. The harness verified recovery of the strings and binary64 bit patterns. These are isolated **column bytes**, each with its own count and necessary decoding information. An indexed form and a sequential form offer different access properties.

| String column | Sequential strings + Zstd | FSST with 32-bit offsets | Sequential FSST | Sequential FSST + Zstd |
|---|---:|---:|---:|---:|
| 1,461 Seattle weather labels | 648 | 7,360 | 2,968 | **524** |
| 8,192 synthetic IRIs | **24,909** | 127,708 | 103,124 | 29,747 |
| 8,192 synthetic labels | **39,258** | 122,159 | 97,575 | 41,346 |
| 8,192 random hex strings | **142,856** | 170,865 | 146,281 | 146,296 |

The offset table alone cost 5,848 bytes on the weather labels. A sequential recoding exchanges those offsets for variable lengths. FSST can have a point-access advantage in its indexed form. These measurements establish the storage trade only.

| Binary64 input | Raw doubles + Zstd | ALP family | Encoding chosen |
|---|---:|---:|---|
| First 1,024 Seattle daily maxima | 1,661 | **1,170** | ALP |
| 8,192 centi-unit readings | 27,301 | **16,493** | ALP |
| 8,192 periodic values | **173** | 12,397 | ALP |
| 8,192 high-precision values | 61,038 | **53,276** | ALP-RD |

The ALP measurement uses the upstream model with local scalar frame-of-reference packing and exception storage. It measures this container, with no claim about FastLanes performance. Even perfect binary64 recovery cannot reconstruct a decimal source spelling or an exact decimal that was rounded on import. ALP merits another experiment on explicitly binary floating-point data. It has no authority to change a declared Scaled type.

**Decision.** The normative `size-v1` policy compares complete legal candidates. The codec experiments are deliberately separate from the protocol registry. A new decoder should earn inclusion through wins on independent corpora at equal fidelity, a second decoder, bounded failure tests and measured Wasm cost.

## 5. Small messages

The original Stream grammar spends 82 bytes on the header, RESET and END before adding a batch. The proposed single-batch wrapper would have cost 76 bytes on the simplest example. Compact improves on it by eliminating the general-purpose record wrapper and choosing between rows and vectors inside a single committed payload. One header, one length and one SHA-256 commitment cost 41 bytes at minimum. A sender cannot use Compact for assets, external dependencies or unbounded messages.

| Complete dataset | N-Quads | N-Quads + Zstd | Original packed Stream | Priced Stream | Compact |
|---|---:|---:|---:|---:|---:|
| Empty | 0 | 9 | 45 | 45 | 41 |
| One simple statement | 24 | 33 | 150 | 146 | **65** |
| Five RDF 1.2 quads plus an empty named graph | — | — | 298 | 282 | **206** |
| Four short readings | 160 | 76 | 198 | 198 | **121** |
| 64 short readings | 2,560 | 213 | 901 | 338 | **262** |
| 1,024 short readings | 40,960 | 1,582 | 7,695 | 698 | **622** |
| 1,024 unique strings | 69,632 | 22,622 | 41,749 | 19,204 | **19,128** |

N-Quads omits empty named graphs and has no matching integrity field in this comparison. The last input fits because the limit applies to the internal body and stored payload independently. A single short statement preferred rows. Four short readings preferred uncompressed columns. Larger examples often preferred Zstandard-compressed columns. Price all four selectors when latency permits. The 65-byte result still has a substantial fixed cost beside plain text.

For 1,024 separately scoped short messages, independent Compact files totalled 82,944 bytes. Zstandard around that sequence used 36,549. A separate lab envelope with one shared commitment used just 1,664 and recovered all 1,024 boundaries. It delayed independent verification and changed the commitment contract. It stays outside the grammar. A batch that collapses all observations into one dataset is yet another service. Measure at equal delivery deadlines before choosing between them.

## 6. Persistent identity under edits

A cell address contains the asset slot, digest and position. Changing the source invalidates that revision's address as a locator in the new file. The old review still says something about what the reviewer saw. The protocol should preserve that history even when the user interface can show a useful correspondence.

The additional route `anchor-v1` issues a persistent IRI from the authorized document IRI, profile, record key and generation. A comparison graph names the particular ordered pair of revisions and records the outcome. A moved row with unchanged fields can obtain a new occurrence link. Editing its value or context preserves the entity anchor but withholds that link. A new generation means replacement. Duplicate, missing or unusable keys trigger ambiguity or abstention. Recompute the entire comparison before using it.

| Rule | Proposed matches | Correct | Unsafe | Recall of eligible matches |
|---|---:|---:|---:|---:|
| Position | 3,008 | 1,602 | 1,406 | 56.89% |
| Unique target-value digest | 1,440 | 1,376 | 64 | 48.86% |
| Unique complete-row digest | 2,624 | 2,624 | 0 | **93.18%** |
| Key, generation and full witness | 2,560 | 2,560 | 0 | 90.91% |

Twenty-four transitions applied twelve operations to CSV and JSON with 128 old rows each. Hidden identity labels gave 3,072 opportunities and 2,816 matches where the original entity, value and context still qualified. The operations covered formatting, reversal, rotation, insert, removal, edits to value or context, identical twins, duplicate or missing keys, missing generation and key recycling. A wrong proposal counts as unsafe even when the target looks identical.

The whole-row digest found **64 more correct matches**. Use it to suggest candidates when a stable key contract is unavailable. It cannot establish persistent identity across edits. Anchors explicitly accounted for 2,560 unchanged, 128 changed, 128 ambiguous, 128 unresolved, 64 absent and 64 replaced rows. Two additional trials deliberately reassigned the same key and generation to a different entity with identical evidence. Both yielded an unsafe match. This limitation is fundamental to the evidence supplied. Require a trusted issuer policy and keep the review on its original occurrence in every case.

## 7. Strong ISO/IEC 11404 support

[ISO/IEC 11404:2007](https://www.iso.org/standard/39479.html) distinguishes value domains, structure and implementation. The published edition is the baseline. The [third edition](https://www.iso.org/standard/85324.html) is at Final Draft International Standard stage. Give any later mapping its own identifier after review. The project targets the indirect mapping approach of clause 4.2. The [public project editor's draft](https://www.open-std.org/jtc1/sc22/wg11/docs/n506.pdf) also explains why inward, outward and reverse-inward mappings have different obligations.

**The strongest useful rule is that declaring a type creates a validation obligation.** It costs nothing to omit a contract on a genuinely untyped file. A reader encountering a contract must validate it before committing the unit. A caller expecting a pin must reject its removal. All declared types have a specified inverse on their admitted value space. The mapping is bounded and auditable. ISO-wide conformance would require a separate review.

| Layer | Station example | Check |
|---|---|---|
| Conceptual | Identifier as text, temperature as Scaled(10,2), humidity as an integer in 0…100 | Correct repertoire, exact coefficient, inclusive range |
| Structural | Ordered sequence of records with five required fields | Field alignment, cardinality, choice and presence |
| Physical | CSV, fixed or delta integer, UTF-8, Zstandard | Exact spelling, padding, quoting, termination, digest |
| Evidence | Original source and binding as separate assets | Target key, profile and source digest, exact schema bytes, external pin if negotiated |

Profile 04 adds one ordinary asset. Its six strings name the mapping, target slot, profile, source digest, schema digest and schema text. The binding is visible through RDF. Repacking can change every physical representation without changing either asset. A late invalid field aborts the transaction. This keeps the usual RDF path open for unrecognized or ill-typed literals. A reader has no licence to canonicalize them.

The first mapping includes Boolean, Integer, bounded Integer, Scaled, Rational, text, state labels, octets, UTC seconds, Sequence, Record, Choice and nullable values. Optional membership and nullable contents use different discriminants. Exact integers and scaled coefficients travel as strings in the typed tree. A typed inverse emits a representative JSON object with the same declaration. Byte recovery remains available from the original asset.

### What broke in practice

- The JavaScript native number path read `9007199254740993` as `9007199254740992`. Reading the exact token, carrying the integer as a decimal string and using BigInt recovered it, as well as the maximum unsigned 64-bit value.
- `+01.2` and `1.20` gave coefficient `120`. `-0.00` and `0` gave coefficient `0`. The reviewed ID `0011` retained all four characters. These findings explain the distinction between value and source equality.
- A missing optional field, a present null and empty text became `[]`, `[null]` and `[""]`. Escaped duplicate field names were rejected by the typed record route while remaining admissible as ordered JSON.
- An external pin rejected both a replacement and an omitted declaration. A self-declared hash can detect disagreement. Independent authority has to come from the caller.

| Fixture | Compressed ASSET | TABLE or original | With binding on that representation | Binding cost |
|---|---:|---:|---:|---:|
| 512 station records | 2,665 | 968 | 1,317 | 349 |
| Three mixed JSON records | 268 | 268 | 616 | 348 |
| Four spelling examples | 149 | 180 | 443 | 263 |

The ordinary ASSET with its binding took only 412 bytes on the four-row example. Pay attention to schema overhead in short messages. A negotiated external schema store could amortize that cost in future. The self-contained form is the only schema carriage in 0.2.

The semantic pass checked 31 negative cases, including stale sources, conflicting bindings and exact-scale violations. Six T5 round trips recovered source, schema and binding bytes. All three JSON representative inverses recovered identical typed views. A separate JavaScript checker exercised 519 records and 42 negative typed-view cases. These are different test sets. No ISO certification or full cross-language mapping suite is claimed.

### A concrete contract for the Blackcat stack

[PurRDF #1860](https://github.com/Blackcat-Informatics/purrdf/issues/1860) calls for a pinned schema, an explicit ISO mapping and fidelity at the MVHP boundary. In a future adapter, advertise the exact mapping and schema digest, verify the caller's expected pin, then validate the instance. Preserve the difference between [RDF term identity and XSD value comparison](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/xsd/README.md#L20-L49).

[GTS v2 P12](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P12.md#L60-L104) separates schema and physical layout. A gateway can encode a bounded Scaled coefficient as an integer only when the agreed range fits and factor, units and presence survive. Keep the SHA-256 of the exact schema, its GTS P4 name, and the state layout agreement separate. A typed value alone grants no update or execution authority.

## 8. How this fits the three projects

### PurRDF supplies the RDF implementation and adapters

Use the [Rust dataset interface](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf-core/README.md#L22-L50) as the integration point. Bridge to the [flat RDF view](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf/src/native_quads.rs#L128-L200), retaining graph declarations alongside quads. Test empty graphs, multiple reifiers, cross-graph blank nodes and distinct lexical spellings at this boundary. PurRDF's [dataset-state digest](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/docs/DATASET-STATE-DIGEST.md) covers distinctions beyond an RDF set. A separate full-state mapping would be needed to preserve all of those.

There are already two strong candidates for richer source profiles.

- [PurRDF Markdown §11.3](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/markdown/SPEC.md#L1286-L1354) reconstructs a complete byte cover and permits a specific agreement-checked overlap with a strictly earlier named continuation piece. A length-only cumulative sum cannot describe all legal spans. A promising compact representation stores source once, predicts ordinary offsets, and emits explicit references and offset exceptions for continuations. Recreate the exact original node IRIs, validate overlap and rerun the pinned projector. The 0.2 line profile makes no Markdown parser claim.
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

## 9. Interoperability programme

The following is an implementation plan. It distinguishes defined contracts from existing code and future mappings.

| Family | Useful native route | Complete recovery path | Work still required |
|---|---|---|---|
| TriG, Turtle, N-Triples, N-Quads | PurRDF full RDF 1.2 reader and writer, with target checks | TriG for dataset, source asset for exact syntax, T5 for the whole unit | Build the shared adapter, preserve graph-start events, run pinned W3C cases |
| RDF/XML, JSON-LD, YAML-LD, TriX, HexTuples | Select an exact edition and expressible subset | Full unit retained or source captured | Separate native extensions such as triple terms from older standards. Pin loader behaviour and test readback. |
| Jelly, HDT, RDF Thrift | Stream or static exchange for supported models | Explicit carrier for unsupported distinctions | Implement version-specific adapters and measure against equivalent domains |
| CSV, TSV, JSON, JSON Lines | String matrix, ordered occurrence tree and per-record variants | Source profile plus annotations | CSV and JSON have 0.2 examples. TSV and multi-document boundaries need their own grammars. |
| Markdown, HTML, XML, YAML, TOML, MIME | Syntax-aware documents with spans and structure | Original bytes plus profile-specific structural evidence | Start with PurRDF Markdown and JSON. Preserve namespaces, comments, anchors, aliases, multipart boundaries and overlap where applicable. |
| CBOR, MessagePack, Avro, Protobuf | Schema-aware tree or message mapping | Original bytes, exact schema and unresolved fields | Distinguish bytes from text, preserve key types, tags, repeated occurrences, unknown fields and numeric bit patterns |
| Arrow IPC, Parquet, SQL, DuckDB | T5, string matrix or independently specified native schema | Unit through T5, or a typed view with a proven complement | Test physical/schema preservation separately. [PurRDF columnar v1](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/docs/COLUMNAR.md#L68-L135) has its own five-table contract. |
| GraphML, LPG, Neo4j CSV, Cypher | Directed multigraph profile with stable edge IDs | Mapping residue for unsupported roles, names and properties | Reuse [PurRDF projection carriers](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf-wasm/js/README.md#L142-L192). Keep export-only routes explicit. |
| GeoJSON, GeoParquet, raster or tensor data | Geometry, axes, units, shape and metadata | Native bytes or typed buffers with exact metadata | Model CRS, missing values, endianness, NaN payloads and element order |
| IPLD, CAR, GTS | Addressed blocks and container references | Retain bytes and validate identifiers in their own systems | Prototype an existing raw-block CAR path, document its limits, then assess a traversable DAG mapping |

Opaque carriage can already describe the preservation requirement for arbitrary files. It gives no evidence of conversion quality. Every native format added should ship with a pair of examples that look equivalent to a casual reader but require distinct answers from the converter.

### Where the competition sets the bar

- [Jelly-RDF 1.2](https://jelly-rdf.github.io/dev/specification/serialization/) already uses column batches, lookup tables, runs, triple terms and message boundaries. Compare like-for-like messages, restarts, memory and time to first committed result. Use [HDT](https://www.w3.org/submissions/HDT/) for static graphs on its eligible domain.
- [Arrow](https://arrow.apache.org/docs/format/Columnar.html) defines memory layouts and IPC, including IPC compression. A packed term ID still needs resolution to produce an Arrow array of RDF literals. Report borrowed buffers, decoded buffers and bytes copied separately. A borrowed view needs compatible alignment, endianness, offsets, null representation and a stable lifetime across Wasm memory growth.
- [Vortex](https://docs.vortex.dev/concepts/file-format), [Lance](https://lance.org/format/) and [Parquet page indexes](https://parquet.apache.org/docs/file-format/pageindex/) make column pruning and point reads credible baselines. Compare actual range requests and output materialization. A short file can still be expensive to query.
- [IPLD DAG-CBOR](https://ipld.io/specs/codecs/dag-cbor/spec/) and [CARv1](https://ipld.io/specs/transport/car/carv1/) make verification and traversal part of interchange. A raw CID can identify an opaque isotrip file. It will not make internal references automatically traversable. A future DAG manifest would have to link records and their dictionary dependencies using defined IPLD semantics.

## 10. Implementation and release gates

### Browser-first implementation

Build the canonical unit codec in Rust with a bounded reader and a transactional output interface. Share it across native and Wasm builds. Use PurRDF for admitted RDF syntax routes through an adapter that preserves named graph creation and blank-node scope. Compile schema expressions to checked validators and view iterators. Keep wire handling independent of any reasoner. Let GMEOW describe a mapping's preservation evidence, and let GTS carry finished units and related evidence.

On [isotrip.dev](https://isotrip.dev/), the first screen should offer a local file, target, and the question **What must survive?** Show the original, typed value and RDF occurrence alongside one another. A preview of `0011` should show why exporting through an inferred numeric column would be wrong. Show the selected route, dependencies, measured size and a concrete witness to any refusal. Make byte recovery and comparison available before users download. Process data locally by default.

The included inspector compares the 65- and 150-byte messages and shows their equivalent RDF. JavaScript handles framing and the Wasm kernel decodes packed offsets. Node executed the Worker code on nine valid instances, ten expected refusals and 215 truncated prefixes. The Wasm kernel passed 1,060 tests. The UI was not tested in a browser. This is a demonstrator of the byte contract. A complete Web implementation still needs the codec itself in Wasm, the mandatory converters, staged output and full cross-engine tests.

### Before freezing a wire revision

1. **Prove two independent implementations agree.** Implement the Rust path and compare against the kit on the same raw bytes, recovered assets, graph declarations, declarations of type, counts and refusals. Track the §14 matrix per role. The kit is partial evidence.
2. **Measure end-to-end costs.** Test Chromium, Firefox and WebKit with scalar builds, workers, memory growth, cancellations and slow sinks under W64. Publish cold module download, peak linear and host memory, throughput, time to first verified result and bytes copied. Compare with native Rust.
3. **Separate retrieval and compression objectives.** Test two-level directory variants with real connections and caches. Add incoming-edge and two-predicate workloads. Benchmark Jelly, HDT, Arrow, Parquet and CAR only on equivalent input domains and delivery guarantees.
4. **Broaden the corpus before adding codecs.** Include diverse public tabular, document, irregular RDF and nested triple-term workloads. Separate training, tuning and evaluation sources. Record encoder work and all dependencies. Keep negative results.
5. **Audit the GPD mapping.** Review the complete published clauses, repertoire identifiers, excluded parameterizations and preservation of characterizing operations. Test a second implementation and actual PurRDF/GTS consumers. Treat a new ISO edition as a new mapping decision.

The practical next milestone is a locally running browser that opens the annotated station example, reproduces its bytes, answers the same query through RDF and a direct column path, and refuses a numeric conversion that would corrupt the identifier. That demonstration exercises the core proposition more directly than another compression ratio.
