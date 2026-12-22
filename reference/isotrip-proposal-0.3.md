# isotrip 0.3 · One library for data exchange

**Proposal · 22 December 2026**  
[Binary protocol](isotrip-specification-0.3.md) · [Interchange and fidelity contract](isotrip-fidelity-0.3.md) · [Project home](https://isotrip.dev/)

**Include isotrip in your software. Read and write the formats your users already have. When you control the exchange, use isotrip’s binary protocol to stream a feed, query a compact archive or send a few bytes from a sensor.**

The engineering target is **48 external formats, each readable and writable**. One library should expose the same choices to an application developer, a command-line tool and an agent. A developer can ask for the exact file, a usable native table, a checked typed value or a graph. The library tells the caller what will survive and refuses a handoff it cannot honour. Section 8 gives a release test for each of the 96 directions. That is a plan for adapters. The kit implements a narrower set of experiments.

The binary protocol is the centre of this proposal. It is where we can control the cost of representing terms, values, source spellings, dictionaries and evidence. The fidelity contract explains how to judge the result, including when the user wants a different file format at each end. Keeping these specifications separate lets an independent tool verify the conversion and lets an embedded device implement only the wire operations it needs.

## 1. The developer experience

A station sends a measurement. A gateway keeps it with its declaration. An analyst opens a table, a reviewer attaches a finding to one observation, and a reasoning engine asks which rules mention the affected concept. These activities have different cost constraints. A single global choice of representation would penalize at least one of them.

| Job | Binary choice | Optimise for | What the caller pays for |
|---|---|---|---|
| Embed a large ontology | Archive with `predicate-1` | Narrow scans, integer joins, deferred literal decoding | Validate the layout once per root and manage its indexes |
| Publish long-lived evidence | Self-contained Archive, reversible columns or source assets | Exact extraction, source links and full document size | Directory, declarations, integrity and recovery information |
| Fetch by subject, row or span | Archive PAGE or independent source parts | Verified range bytes at the expected access pattern | Repeated local metadata and more requests |
| Send an ongoing feed | Stream, often a sequence of independently closed units | Short time to commit, bounded active tables, restart | More frequent boundaries cost bytes and change identity scope |
| Pass one self-contained RDF message | Compact | Low standalone framing cost | Bounded body, no external dependencies and no assets |
| Transmit a fixed sensor record | Radio-1 datagram | Application payload and simple integer operations | Prearranged schema, units, identity and bearer guarantees |

**A plausible call site.** The following Rust-style pseudocode sketches the intended library surface. The method names are illustrative. A first release should expose the same request and evidence objects through a native command line.

```rust
let trip = isotrip::library(build_features);
let route = trip.plan("csv-matrix-1", "csv-rect", "json-matrix")?
    .select(Document)
    .require(View)
    .recover(Source, [Intrinsic, Residual])
    .allow_loss([]);
let receipt = trip.convert(route, source, transaction)?;
receipt.require_committed()?;

let graph = trip.archive(logic_file).validate("predicate-1", expected_root)?;
let classes = graph.subjects(sub_class_of, failure)?;
let categories = graph.subjects(rdf_type, category)?;
let result = graph.resolve_iris(classes.intersection(categories))?;
```

For the first call a developer gets a native JSON array. If the original CSV contained bare fields or mixed endings, the caller also receives a shape witness. An application unable to deliver the witness can ask for intrinsic recovery only and get a precise refusal. The second call works over the stored graph. Both use the same library. Neither requires a service account, an online registry or persisting an intermediate file.

### What ships together

Build a Rust library with a shared value and validation layer, binary readers and writers, an adapter registry and a bounded planning interface. Offer a full distribution, a build with selected adapters and a small field-codec package. Feature selection should remove unused libraries and publish the resulting capabilities. Keep a stable C interface for hosts that cannot embed Rust directly. A Python surface can reuse the same checks. A codec compiled for one sensor can consist of a range table and integer operations.

The registry describes directional contracts. It can connect readers and writers through a small set of well-defined models, including ordered trees, typed records, matrices, graphs, binary arrays and source-bearing units. A conversion between models needs an explicit mapping. An XML document does not acquire a unique relational schema because both adapters are installed. Of the 2,256 possible ordered pairs of different formats in a 48-format distribution, only those with a checked path should be advertised for a given request.

Price a plan using declared limits and the caller’s objective. Filter for correctness, dependency policy, maximum payload, latency and memory first. Among admissible plans compare total bytes for storage, first committed byte and steady cost for a feed, or verified extents plus request count for a lookup. Publish the candidates examined. Calling a selection optimal is defensible only relative to a stated cost function and candidate set.

### The edition boundary

This is a **0.3 document revision**. The existing standalone grammar still begins `49 53 4f 54 00 02`. Changing a header or renaming an asset would break references while adding no capability. Archive adds a checked layout composed of existing records. Radio-1 is a new, explicitly provisioned datagram grammar. There is no fourth file mode and no magic-byte guessing on a radio link. Earlier valid 0.2 files, generated IRIs, type pins and tests stay useful. The old combined implementation roles have been split. A past conformance claim needs fresh evidence for the new roles.

| Implementer | Start here |
|---|---|
| Reader or writer | Binary §§1–5 and the relevant mode in §§6–7, then assets, limits and conformance. Binary §15 contains complete bytes. |
| Reasoner | Binary §§6.3 and 6.5, then the measured queries below. |
| Device or gateway | Binary §7.3 and the C99 implementation in `radio/`. |
| Adapter or independent verifier | Fidelity §§1–8, then just the profiles that the selected mapping invokes. |
| Type system developer | Fidelity §U.6 for the bounded ISO/IEC 11404:2007 mapping, including both directions and errors. |

## 2. The first demanding consumer · GMEOW’s reasoning engine

An ontology tends to put short, repeatedly used predicates and long descriptive literals in the same document. A rule matcher needs the former on nearly every pass. It may need the latter only to explain a result. That makes **the number of bytes the reasoner can leave unread** a more useful design target than the shortest possible download alone.

Start from a frozen ontology snapshot. Validate the entire Archive, check uniqueness of term IDs and complete coverage of each graph and predicate, then keep the root with its graph catalogue and index. Resolve query constants once. Intersect subject and object IDs on the relevant columns. Decode human-readable terms as late as possible. Quoted triples remain terms even when their components look like executable rules.

The experiment used one real module, [GMEOW Logic](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/cc42928d4ef8335449d0c545a01138d4794b6d0d/slices/grounding/logic/module.ttl), © 2026 Blackcat Informatics® Inc., [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) under the [ontology terms](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/cc42928d4ef8335449d0c545a01138d4794b6d0d/LICENSE-ontology). The kit retains the original Turtle, a fixture-specific extraction and the derived graphs and binaries. The measurements cover this module alone. The verified input to the binary trials is the extracted graph.

### Full GMEOW Logic module · What does the recipient recover?

The complete module yielded **25,171 distinct triples**, 5,092 subjects and 152 predicates in the default graph. The test retained all 221 triple-term object occurrences and 1,987 distinct blank nodes. The fixture-specific extraction in `extract.py` temporarily expands the 221 matched reification objects for a Turtle parser and restores the quoted terms after parsing. This establishes a reproducible input for a binary round trip. It supplies no general Turtle 1.2 parser conformance result.

| Delivered representation | Bytes | What the receiver can recover directly |
|---|---:|---|
| Original Turtle | 2,573,226 | Exact source, with RDF available by parsing |
| Original Turtle in one Zstandard level 6 frame | 411,726 | Exact source after decompression |
| Archive with one opaque Turtle asset | 411,927 | Exact source. The explicit default graph is empty. |
| Archive with the explicit RDF graph | **417,950** | All 25,171 triples. Original comments, prefixes and formatting are outside the claim. |
| Archive with explicit graph and opaque Turtle asset | 829,824 | Both the explicit dataset and the exact source |

The smallest explicit graph Archive was **6,224 bytes larger** than compressed Turtle, a 1.51% premium on this module. When the recipient can parse the file and needs the original, compressed Turtle is a strong baseline. Choose the explicit graph when the receiver needs a directly decodable RDF dataset. Carrying both independently nearly doubles the cost. A future Turtle source profile would need a pinned parser, base, blank-node policy and a checked graph reconstruction before a writer could omit the explicit copy.

| Dictionary order | One group per predicate | Group subjects by identical predicate set |
|---|---:|---:|
| Sorted IRIs, literals by first encounter | **417,950** | 466,310 |
| Sorted IRIs, literals by datatype or language and spelling | 434,496 | 483,024 |
| Predicate IRIs first, literals in predicate-column order | 433,735 | 479,403 |

Each trial uses prefix encoding where shorter, compares admissible varint, packed and gap vectors, then prices complete raw and Zstandard level 6 records including directory entries. The first layout's 305 records required 10,945 bytes for header, directory and trailer. Grouping subjects by predicate set grew that overhead to 53,225 bytes across 1,499 records with the same dictionary. The best Archive spent 369,496 bytes on its dictionary alone, 88.4% of the file. This leaves relatively little room for savings from better numeric ID packing alone.

Run `python3 whole.py` in the kit's `ontology` directory. Python writes the candidates using wire revision `00 02`. The separate Node decoder compares the entire default-graph set, including literal spelling, nested terms and the same fixture blank numbers, against `full.json`. It also checks the absence of named graphs and compares all extracted Turtle bytes in the two asset trials. All eight checks passed. The kit retains `whole.itp` and the per-candidate wire costs and hashes in `whole-results.json`. These are file sizes. The experiment measures neither resident memory nor query latency.

### GMEOW Logic · Numeric queries over the full graph

The `predicate-1` trial keeps all 25,171 default-graph triples, including 1,987 distinct blank nodes and 221 triple terms. Splitting off the 3,331 IRIs adds **1,774 bytes** to the 417,950-byte single-dictionary Archive. The resulting 419,724-byte Archive has 306 records, including one GROUP and COLUMN pair for each of 152 predicates. Its first DICT takes 18,661 bytes. Its second takes 352,572 bytes. The header, directory and trailer take 10,982 bytes.

| Query for distinct IRI subjects | Results | Cold bytes | Directory and IRIs cached | Directory and both dictionaries cached |
|---|---:|---:|---:|---:|
| Direct `logic:subClassOf logic:LogicConformanceFailure` | 24 | 30,162 | 519 | 519 |
| Also require `rdf:type logic:Category` | 5 | 32,650 | 3,007 | 3,007 |
| Has both `logic:head` and `logic:body` | 53 | 30,040 | 397 | 397 |
| Also require a reified head whose predicate is `logic:entryLabel` | 16 | 382,757 | 353,114 | 542 |

Each row includes all patterns it requires. The first selection scans 212 numeric subject and object pairs. The join intersects the matching subject IDs with those selected from 4,157 type assertions. The rule query intersects subjects from 53 head and 167 body links. It then follows head objects through 221 `rdf:reifies` pairs and examines the predicate component of the associated triple terms. It neither asserts their contents nor executes the rules.

The rule filter exposes a limit of this layout. The reader can compare IDs of blank nodes for equality within one verified root. Without a retained index, inspecting triple components requires the second dictionary, which also contains the documentation literals. With both dictionaries cached, the same three predicate pairs cost only 542 bytes.

A second run of the rule filter used a local map built during full validation. The 221 entries record each triple term ID followed by its three component IDs as unsigned varints. The serialized map took **1,797 bytes** including the Archive header, root and entry count. A separately retained SHA-256 digest added 32 bytes. With this verified map already available, the same 16 results required 30,185 Archive bytes, or 542 with the directory and IRIs cached. These counts exclude the cost of initially building the map. This is a local cache experiment. It adds no wire fields.

Run `python3 engine.py` in the kit's `ontology` directory. Python and Node each reconstruct the entire graph and compare it against `full.json`. The test verifies the layout before using the archive root for a separate range-read simulation. It checks both query paths against the original RDF terms. The scan and join operate on numeric IDs. Input constants and returned IRIs use the first dictionary. See `engine.json` for results, digests and the exact extents read from `engine.itp`.

Small controls reuse one predicate in the default graph and a nonempty named graph and preserve a separate empty named graph. Three ordinary Archives passed the Node decoder but failed the additional layout checks with `E_LAYOUT`. One repeated an IRI with a front code, another repeated a string via an explicit datatype, and the third split a graph and predicate pair across groups with disjoint subjects. Reusing the verified triple map at another Archive root was also refused.

Cold reads assume a known file size and a previously validated layout at the pinned root. Each fetched record is verified. Cache columns subtract the stated metadata and dictionary extents. These counts exclude the initial whole-file validation, network overhead and cache setup. The large fixture covers a single default graph. Measurements are wire and serialized cache bytes. Query time, memory use, inference and deployment performance remain unmeasured.

### What the engine should retain

The proposed first build is a read-only ontology snapshot plus a separately managed store for assertions, derived facts, rule state and provenance. Bind all local indexes to the exact root. Keep the small triple decomposition map when the workload uses quoted terms. Keep query results scoped to their graph selection and rule revision. For updates, validate a new root before switching readers, and invalidate or explicitly rebuild dependent indexes. Equality of integer IDs across roots has no meaning.

The separate 19,541-triple projection in `ontology/README.md` removed every statement containing blanks or quoted terms. It was useful for comparing PAGE, predicate columns and predicate-set grouping. The same two-pattern query fell from 390,788 to 30,829 cold bytes for 1,138 extra stored bytes when IRIs were separated. The full graph experiment above is the stronger test. It reveals exactly the cost the smaller projection hides.

**Next engine decision.** Test the complete ontology and imports with a real rule workload before standardizing another index. Compare parse and compile time, time to first answer, steady queries per second, peak resident memory, allocations, bytes touched and total memory after inference against the same engine loading compressed Turtle and its own snapshot. Check answer sets and derivations. Include a query that actually reads definitions and a snapshot replacement. A small file can still expand dramatically when the engine builds its own term store. The local decomposition map earns an implementation trial now. Its wire standardization can wait.

## 3. Seven bytes from the field

The station uses a prearranged five-field record. Offsets are unsigned integers. The declared ranges fix their widths and the receiver validates every unused code. Exact scaled coefficients avoid a floating-point conversion on the node.

| Field | Admitted values | Example | Code | Bits |
|---|---|---:|---:|---:|
| Temperature | −40.0 to 125.0 °C in tenths | 33.4 | 734 | 11 |
| Relative humidity | 0.0 to 100.0% in tenths | 85.0 | 850 | 10 |
| Battery | 0 to 6,000 mV | 3,310 | 3,310 | 13 |
| State | idle, ok, alert, service | alert | 2 | 2 |
| Active | false or true | true | 1 | 1 |

The **complete application datagram** is `05 2a de 92 da 9d 19`. The first two bytes select slot 5 and sequence 42. The remaining 37 data bits and three zero padding bits take five bytes. The same typed observation has an 81-byte representative JSON encoding. That comparison describes two different delivery agreements.

The 420-byte context binds device, flow, assignment epoch, slot, units and exact schema. A node can compile that information into its firmware. A receiver needs the trusted association before it sees a packet. At 1,000 readings the application uses 7,000 packet bytes plus 420 bytes if one context delivery is charged. Link headers, acknowledgements, integrity protection, failed transmissions and context authentication are extra. A one-off unprovisioned recipient needs a self-contained representation.

**The gateway is the point where the costs change.** The test recovered the original packet from both a self-describing 859-byte Archive and an 840-byte Stream. Each contains a representative observation, its typed binding and the context and sequence needed for byte recovery. This reference mapping is deliberately one observation at a time. A production gateway should batch if its deadline permits, with an explicit inverse for sequence, order, membership and changes of context. Never infer an observation time from an eight-bit counter.

The heap-free C99 field codec and a Python implementation agreed on 2,048 generated cases. The gateway exercised ten refusals. It also rejected 18 mismatches in the separately delivered evidence. The sequence byte is the embedded residual for wire recovery. It can change in a fresh, authorized transmission of the same typed observation. One packet bit change yielded another legal reading when the test falsely reported link integrity. That is why the protocol requires the surrounding bearer to provide error detection and an unambiguous context. The field codec alone cannot authenticate the sender or reject a replay.

On x86-64 with GCC 14.2 and `-Os` the codec object used 773 bytes of code and no initialized or zero-filled static data. This excludes the schema, buffers, caller and bearer. There was no microcontroller or over-the-air trial. The next comparison should use the intended MCU, radio and payload budget. Record flash, stack, wake time, retransmissions and energy per accepted reading alongside a hand-packed implementation, CBOR and a schema-dependent message encoding.

## 4. Archive and Stream costs

A reviewer singles out one cell in a 512-row station log. Station `0011` occurs 32 times. Protecting that identifier and the exact occurrence matters as much as protecting the measurement. We tested the cost of handing someone the CSV, the binding and the review together.

| Delivery | 512 rows | One reviewed row |
|---|---:|---:|
| isotrip TABLE | **1,601** | 833 |
| isotrip ASSET | 3,298 | 788 |
| ZIP with Deflate and SHA256SUMS | 3,756 | 1,008 |
| ZIP with Deflate, external pin only | 3,498 | 750 |
| USTAR with SHA256SUMS, one Zstd frame | 3,177 | 616 |
| Fixed order, three hashes, one Zstd frame | 3,076 | **545** |

For 512 rows, replacing a CSV ASSET with a reversible TABLE saves 1,697 bytes in the same container. The plain ASSET delivery is 121 bytes larger than the compressed tar. With one row, TABLE costs 45 bytes more than ASSET, and even ASSET exceeds the compressed tar by 172 bytes. For a small transfer where the parties already agree on a layout, a simple bundle can be smaller.

The 512-row source is 27,136 bytes. The contract is 431 bytes and the review is a 154-byte N-Quads statement. All twelve deliveries recovered their respective source and contract, reproduced the same review within each case and checked the typed fields. Every trial assumed an independently trusted 32-byte package digest whose cost is excluded equally. The ZIP and tar manifests add per-file digests. The fixed-order control assumes three agreed file roles. These choices give different access and integrity properties. `binary-study/README.md` documents the envelopes and error checks.

### A trip that preserves the unit and changes the file

The kit sent the 1,601-byte TABLE Archive through a 3,238-byte Stream, then wrote a 3,298-byte Archive with a different dictionary and ordinary source asset. The typed station data, source bytes, declaration, reviewed cell, explicit statement and ordered asset list survived. The encoded files changed. Both steps pass `unit` and the final result fails `wire`. The outer request and report in `chain/` bind the steps in order. The checker reopened all three files and rejected five altered or incomplete chains. This is deliberate. The file digest, directory root, record identifier and logical comparison answer different questions.

The first file spends 8 bytes on the header, 178 on the explicit review records, 879 on the reversible table, 313 on the binding, 179 on the directory and 44 on the trailer. Binary §15.1 gives the absolute offsets. The alternative representations let a receiver rebuild the same evidence even if it has a different encoder.

### Stream study · When can a receiver commit?

At 64 observations per BATCH the first complete batch arrives after **476 bytes** in all three layouts. Sharing one term table keeps the entire unit to 4,899 bytes. Resetting the table every batch cuts peak active terms from 1,126 to 129, but still leaves the entire unit provisional until byte 7,686. Sending 16 separate units gives the first commit at byte 513 and costs 8,361 bytes in total.

**A RESET bounds the active dictionary. Only a verified END can close a unit.** The separate-unit rows use the sequence transport in Binary §7.1. They have independent integrity chains, blank-node scopes and outcomes. The receiver preserves each unit separately. An application choosing these rows gives up a single all-or-nothing commit across the 1,024 observations.

| Batch | Epoch | Units | Total bytes | First batch | First commit | Peak terms | Rows retained after cut |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1,024 | 1 | 69,259 | 126 | 69,259 | 1,126 | 0 |
| 1 | 1 | 1 | 122,144 | 126 | 122,144 | 3 | 0 |
| 1 | 1 | 1,024 | 167,282 | 126 | 163 | 3 | 1,023 |
| 16 | 1,024 | 1 | 8,805 | 226 | 8,805 | 1,126 | 0 |
| 16 | 16 | 1 | 14,151 | 226 | 14,151 | 33 | 0 |
| 16 | 16 | 64 | 16,986 | 226 | 263 | 33 | 1,008 |
| 64 | 1,024 | 1 | 4,899 | 476 | 4,899 | 1,126 | 0 |
| 64 | 64 | 1 | 7,686 | 476 | 7,686 | 129 | 0 |
| 64 | 64 | 16 | 8,361 | 476 | 513 | 129 | 960 |
| 256 | 1,024 | 1 | 3,351 | 1,056 | 3,351 | 1,126 | 0 |
| 256 | 256 | 1 | 4,234 | 1,056 | 4,234 | 358 | 0 |
| 256 | 256 | 4 | 4,369 | 1,056 | 1,093 | 358 | 768 |
| 1,024 | 1,024 | 1 | 2,812 | 2,775 | 2,812 | 1,126 | 0 |

#### Measurement

- The input is 1,024 distinct default-graph triples. For observation i from 0 through 1,023 the subject is `urn:obs:` plus four decimal digits, the predicate is `urn:reading` and the object is an `xsd:integer` equal to i modulo 101. Repeated values exercise term reuse. There are no assets, blank nodes, named graphs or priors.
- Batch and epoch columns count observations per BATCH and per RESET interval. All units in a row have equal observation counts. Each epoch starts with an empty table. The writer interns distinct terms in encounter order, uses ordinary IRI entries, integer tag `06` and packed vectors, and selects the shorter complete raw or Zstandard level 6 BATCH record, preferring raw on a tie. Total bytes include all headers, records, chain digests and END records.
- First batch and first commit count bytes received from the start through the first BATCH chain value and the first END chain value respectively. They mark the earliest complete provisional batch and first complete unit on valid input. They measure wire boundaries. They do not measure latency, time to collect samples, or when a buffering implementation actually emits events.
- An independent Node scan derives the boundaries from record lengths, checks the chains, and counts appended term IDs until RESET. Peak terms count active dictionary entries, excluding accumulated statements and other receiver memory. The existing Node reader validates each complete unit against the expected RDF set for its interval.
- For each layout a second run removes the final octet of the final END digest. The last unit fails with `E_EOF`. Retained rows count observations in earlier, independently committed units only. Losing a complete trailing unit is a different failure. Its absence needs external sequence information to detect.

## 5. What the fidelity contract buys

A CSV reader can turn `0011` into `11`. A dictionary can collapse two JSON keys with the same spelling. A graph-only export can lose an empty named graph without losing a single triple. A file hash will happily identify every one of those outputs. The consumer needs two further answers. Did the native output preserve the requested distinctions? What must accompany it to get the original selection back?

### A native conversion with no binary file

The test source is `"\"0011\",+01.2\r\n7,\"a,b\"\n"` in escaped notation. All successful variants produce the same JSON primary, `[["0011","+01.2"],["7","a,b"]]`. This is a string matrix. The second field only becomes a number if a separate declaration says so.

| Requested path | What the recipient gets | Result |
|---|---|---|
| Intrinsic on the canonical, quote-all CRLF variant | Matrix alone | Recreate the canonical input bytes exactly. |
| Residual on the mixed input | Matrix and `["csv-shape-1",[["10","crlf"],["01","lf"]]]` | Recreate the original quotes and endings using the bits and ending tokens. |
| Archival on the mixed input | Matrix and original CSV | Recompute the matrix from the copy and check both. |
| Irreversible with explicit permission for `csv-syntax` | Matrix alone | Verify the strings. Report that spelling recovery was waived. |
| Intrinsic only on the mixed input | A refusal | `E_LOSS`. No file is committed. |

The mixed source is only 22 bytes. Its human-readable shape file takes 102 bytes. The residual proves the method and costs more than retaining this particular source. A writer can compare compressed alternatives when policy permits both. The test also rejected a changed request, edited primary, changed shape and missing shape. Running `python3 exercise.py --native` uses the standard library alone.

A later JSON-to-CSV export cannot turn the fourth row into the first. The path must be checked from the original request to the actual final products. Reports bind every input, output and witness by digest. A receiving application can distinguish a reversible handoff, a deliberate projection and a refusal. The report stays outside the data and outside a sensor packet.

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

### Where this earns adoption

The best first external use is a file that changes hands more than once. Think of a lab sharing a result with a reviewer, a field programme submitting corrected observations, or an agent preparing a table and a human checking the original. Identifiers, source locations and decisions must survive the trip. For a clean local table with no return requirement, the analyst’s existing tools may already suffice.

Use [CSVW](https://www.w3.org/TR/tabular-data-model/) and [CSV to RDF](https://www.w3.org/TR/csv2rdf/) where an existing table interpretation suffices. Bind [Table Schema](https://datapackage.org/standard/table-schema/) where the declared vocabulary matches. A research handoff may already use [RO-Crate](https://www.researchobject.org/ro-crate/specification/1.2/introduction.html) to describe the package. Offer a checked mapping into the recipient’s workflow. Test what is gained when the same binary delivers a compact source, an addressable review and a checked return, compared with the team’s existing bundle.

## 6. What carries forward from the file experiments

The following six studies describe the five original enhancements and the datatype work that runs through them. Their complete fixtures remain in `wire-00-02/`. The earlier tests use the same file grammar as 0.3. The ISO mapping applies wherever a full unit contains a declaration. The small field codec consumes only its provisioned offsets.

### 6.1 Reversible columnar lifting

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

#### A real file exposed a useful boundary

The [Vega Seattle weather data](https://vega.github.io/vega-datasets/datasets/seattle_weather/) is a 48,219-byte teaching dataset with 1,461 observations plus one header record. The labels prevent whole-column numeric prediction. Dropping that row would change both the source and the position of every observation.

| Same original file | Archive bytes |
|---|---:|
| One ordinary source record | 11,633 |
| Two ordinary parts, first record isolated | 11,734 |
| Transposed whole table | 9,295 |
| First record as PART, observations as TABLEPART | **7,333** |

Merely splitting the file cost 101 bytes. Allowing the two regions to use different encodings saved 37.0% overall. Every byte, including the first record, came back. The file still has 1,462 rows in the CSV profile. A declaration of numeric observations would have to identify a separate headerless source or a future explicit header-aware mapping.

#### Query the same cell two ways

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

A query can exploit the same separation. Recover a column, calculate matching occurrence IRIs, then ask the explicit dataset for claims. A column may be skipped after decoding the enclosing record. Independent network reads require chunking. The next two source-specific candidates are ordered JSON token columns with exact escape and whitespace evidence, and Markdown source spans with explicit overlap exceptions. Both need their own inverse tests before they earn new tags.

### 6.2 Independent reads

#### From a cell or span to bytes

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

#### Reading an RDF subject by range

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

#### Can a second directory level reduce cold reads?

The flat directory costs 9,347 bytes at 256 PAGEs, even for a one-station query. A prototype grouped its exact entries into leaves and added a small top directory. The experiment replaced the trailer marker to keep this layout outside 0.2. It left every PAGE byte and offset unchanged.

| PAGEs | Entries per leaf | Stored bytes | Cold median | Cold p95 | Ranges |
|---:|---:|---:|---:|---:|---:|
| 64 | Flat | 223,224 | 5,801 | 6,284 | 4 |
| 64 | 8 | 223,543 | 4,104 | 4,587 | 5 |
| 256 | Flat | 286,832 | 10,524 | 10,681 | 4 |
| 256 | 16 | 287,471 | 2,399 | 2,556 | 5 |

The table shows the lowest cold median among widths 4, 8, 16, 32 and 64 for each archive. With 256 PAGEs and width 16 the top directory used 641 bytes. Counts took three bytes, offsets to the first PAGE and leaf plus leaf lengths took 126, and 16 SHA-256 digests took 512. A cold reader fetched the eight-byte header, 44-byte trailer, top directory, one 576–592 byte leaf and the requested PAGE. A trusted root bound the header, top directory, its length and the experimental marker. The selected leaf supplied the PAGE digest and lengths needed to reach the record from its group’s first offset.

The test read each distinct PAGE cold and matched its quads against the source, weighting byte counts by the 8,192 station queries. Across ten two-level layouts, all 30 single-bit mutations in the top directory, selected leaf or selected PAGE were rejected. With directories fully cached, both layouts read identical PAGE bytes.

At 256 PAGEs, an extra 639 stored bytes saved 8,125 bytes per median cold lookup. A single leaf spanning all 64 PAGEs added 39 bytes to both storage and cold reads. The extra dependent range could outweigh the savings on high-latency links. Keep the existing flat directory and measure end-to-end latency before adding a second layout.

### 6.3 Compression strategy

Every new codec imposes a cost on all decoders. The experiments favour more careful encoding choices first. Start with an ordinary admissible result, try alternatives within explicit work and memory budgets, and compare their actual transmitted sizes. Count prior distribution, spelling evidence and directory costs.

#### Adaptive encoding

Preserve the ordinary candidate. For each trial dictionary order, price unsigned varints, bit packing and, on nondecreasing vectors, gaps. Try every combination within the record, both raw and Zstd level 6. Include the complete record, its directory entry and the lengths of those fields. Compare the complete winning archives across orders to account for changes in term reuse, prefix length, ID widths and framing.

| Synthetic graph | Quads | Fixed bytes | Priced, natural order | Best including reorder | Winning order |
|---|---:|---:|---:|---:|---|
| Periodic strings | 16,384 | 674 | 672 | 672 | Natural, tied |
| Unique strings | 16,384 | 320,582 | 296,023 | 296,023 | Natural |
| Irregular communities | 19,001 | 32,215 | 31,999 | 31,999 | Natural |
| Shared hubs | 36,864 | 12,483 | 11,930 | 9,293 | By hub |

Fixed uses front-coded IRIs, subject and predicate gaps, packed objects and, when needed, packed excess degrees. Every record uses Zstd level 6. All graphs have 4,096 subjects. The first two repeat the 0.1 workloads (35,165 and 368,844 bytes as one Zstandard-compressed N-Quads file respectively), with literal IDs allocated in column order. Sorting the literal dictionary, reversing those IDs and ordering subjects by their values were separate trials. Unique object IDs were already consecutive in each column. Gaps made those columns highly compressible. Sorting subjects by values hurt IRI prefixes and turned the periodic case into 5,495 bytes.

The two graph workloads permute subject IRIs into 64 communities. The irregular graph mixes local neighbours, a common hub and occasional cross-links. In the shared-hub graph all members of a community link to its same eight destinations and designated hub. We also tried ordering by predicate set, hub and breadth-first traversal of the first predicate. Breadth-first traversal grew the irregular graph to 36,082 bytes. Grouping by hub saved 25.6% against fixed on the deliberately hub-heavy case. The independent Node reader checked the complete decoded ground quad sets for all 20 archive trials against expected source sets. The search minimizes bytes among the tried options. CPU, peak memory and query costs require separate measurement.

#### When a trained prior pays

Train once with [Zstandard FastCover](https://python-zstandard.readthedocs.io/en/latest/dictionaries.html#training-dictionaries) on 256 synthetic station JSON asset bodies. Remove the formatted dictionary header with `ZDICT_getDictHeaderSize`. The raw history is 3,969 bytes, the package 3,972. For each of two separate test families, send 64 documents from unseen sequence numbers as 64 standalone archives. The shifted family replaces the station schema with unrelated digest strings.

| Bytes for 64 complete units | No prior | Already cached | Inline first, then cached | Inline every unit |
|---|---:|---:|---:|---:|
| Same schema | 21,087 | 15,029 | 18,972 | 267,381 |
| Changed schema | 23,637 | 26,973 | 30,916 | 279,325 |

The no-prior comparison chooses the smaller of raw and ordinary Zstd for each document. Warm runs include the external reference and its directory entry every time. Cold reuse assumes the recipient accepts, retains and offers the first inline package for later units. Transport negotiation traffic is excluded. The first cumulative cold saving arrived at document **42** for this sequence. All 64 shifted documents lost even with a cached prior. Check both availability and the expected cost of reuse, and decline a prior when its reference plus payload loses. The reader checked the asset digest and profile for all 384 encodings.

#### Isolated rANS experiment

A single-state, order-zero byte rANS implementation with 4,096 frequency slots round-tripped ten inputs. Costs below include a U element count for every method. rANS includes the complete sparse frequency table and four-byte terminal state. These are payload comparisons, excluding the enclosing archive.

| 16,384 symbols, bytes | Raw | Zstd | Packed | Packed + Zstd | rANS |
|---|---:|---:|---:|---:|---:|
| Eight periodic symbols | 16,387 | 106 | 6,150 | 88 | 6,175 |
| Eight symbols, about 90% zero | 16,387 | 2,423 | 6,150 | 2,213 | 1,556 |
| Pseudorandom bytes | 16,387 | 16,397 | 16,390 | 16,400 | 16,884 |

The skewed input shows a promising use for rANS. The periodic input rewards sequence prediction far more. Keep rANS experimental pending tests on real columns, a second implementation and target-platform cost measurements. The archive results above use existing vector and compression tags exclusively.

#### FSST and ALP on actual columns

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

**Decision.** The normative `size-v1` policy compares complete legal candidates. The codec experiments are deliberately separate from the protocol registry. A new decoder should earn inclusion through wins on independent corpora at equal fidelity, a second decoder, bounded failure tests and measured decoder cost.

### 6.4 Small messages

A Stream with one nonempty epoch spends 82 bytes on the header, RESET and END before adding a batch. An experimental single-batch wrapper would have cost 76 bytes on the simplest example. Compact improves on it by eliminating the general-purpose record wrapper and choosing between rows and vectors inside a single committed payload. One header, one length and one SHA-256 commitment cost 41 bytes at minimum. A sender cannot use Compact for assets, external dependencies or unbounded messages.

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

### 6.5 Persistent identity under edits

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

### 6.6 Strong ISO/IEC 11404 support

[ISO/IEC 11404:2007](https://www.iso.org/standard/39479.html) distinguishes value domains, structure and implementation. The published edition is the baseline. The [third-edition project](https://www.iso.org/standard/85324.html) is outside the current binding. Give any later mapping its own identifier after review. The project targets the indirect mapping approach of clause 4.2. The [public project editor's draft](https://www.open-std.org/jtc1/sc22/wg11/docs/n506.pdf) also explains why inward, outward and reverse-inward mappings have different obligations.

**The strongest useful rule is that declaring a type creates a validation obligation.** It costs nothing to omit a contract on a genuinely untyped file. A reader encountering a contract must validate it before committing the unit. A caller expecting a pin must reject its removal. All declared types have a specified inverse on their admitted value space. The mapping is bounded and auditable. ISO-wide conformance would require a separate review.

| Layer | Station example | Check |
|---|---|---|
| Conceptual | Identifier as text, temperature as Scaled(10,2), humidity as an integer in 0…100 | Correct repertoire, exact coefficient, inclusive range |
| Structural | Ordered sequence of records with five required fields | Field alignment, cardinality, choice and presence |
| Physical | CSV, fixed or delta integer, UTF-8, Zstandard | Exact spelling, padding, quoting, termination, digest |
| Evidence | Original source and binding as separate assets | Target key, profile and source digest, exact schema bytes, external pin if negotiated |

Profile 04 adds one ordinary asset. Its six strings name the mapping, target slot, profile, source digest, schema digest and schema text. The binding is visible through RDF. Repacking can change every physical representation without changing either asset. A late invalid field aborts the transaction. This keeps the usual RDF path open for unrecognized or ill-typed literals. A reader has no licence to canonicalize them.

The first mapping includes Boolean, Integer, bounded Integer, Scaled, Rational, text, state labels, octets, UTC seconds, Sequence, Record, Choice and nullable values. Optional membership and nullable contents use different discriminants. Exact integers and scaled coefficients travel as strings in the typed tree. A typed inverse emits a representative JSON object with the same declaration. Byte recovery remains available from the original asset.

#### What broke in practice

- The JavaScript native number path read `9007199254740993` as `9007199254740992`. Reading the exact token, carrying the integer as a decimal string and using BigInt recovered it, as well as the maximum unsigned 64-bit value.
- `+01.2` and `1.20` gave coefficient `120`. `-0.00` and `0` gave coefficient `0`. The reviewed ID `0011` retained all four characters. These findings explain the distinction between value and source equality.
- A missing optional field, a present null and empty text became `[]`, `[null]` and `[""]`. Escaped duplicate field names were rejected by the typed record route while remaining admissible as ordered JSON.
- An external pin rejected both a replacement and an omitted declaration. A self-declared hash can detect disagreement. Independent authority has to come from the caller.

| Fixture | Compressed ASSET | TABLE or original | With binding on that representation | Binding cost |
|---|---:|---:|---:|---:|
| 512 station records | 2,665 | 968 | 1,317 | 349 |
| Three mixed JSON records | 268 | 268 | 616 | 348 |
| Four spelling examples | 149 | 180 | 443 | 263 |

The ordinary ASSET with its binding took only 412 bytes on the four-row example. Pay attention to schema overhead in short messages. A negotiated external schema store could amortize that cost in future. Standalone files use the self-contained binding. The separately provisioned Radio-1 path can amortize its context across observations.

The semantic pass checked 31 negative cases, including stale sources, conflicting bindings and exact-scale violations. Six T5 round trips recovered source, schema and binding bytes. All three JSON representative inverses recovered identical typed views. A separate JavaScript checker exercised 519 records and 42 negative typed-view cases. These are different test sets. No ISO certification or full cross-language mapping suite is claimed.

#### A concrete contract for the Blackcat stack

[PurRDF #1860](https://github.com/Blackcat-Informatics/purrdf/issues/1860) calls for a pinned schema, an explicit ISO mapping and fidelity at the MVHP boundary. In a future adapter, advertise the exact mapping and schema digest, verify the caller's expected pin, then validate the instance. Preserve the difference between [RDF term identity and XSD value comparison](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/xsd/README.md#L20-L49).

[GTS v2 P12](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P12.md#L60-L104) separates schema and physical layout. A gateway can encode a bounded Scaled coefficient as an integer only when the agreed range fits and factor, units and presence survive. Keep the SHA-256 of the exact schema, its GTS P4 name, and the state layout agreement separate. A typed value alone grants no update or execution authority.

## 7. PurRDF, GMEOW and GTS

### PurRDF as a prospective RDF implementation

If PurRDF adopts isotrip, use the [Rust dataset interface](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf-core/README.md#L22-L50) as the integration point. Bridge to the [flat RDF view](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf/src/native_quads.rs#L128-L200), retaining graph declarations alongside quads. Test empty graphs, multiple reifiers, cross-graph blank nodes and distinct lexical spellings at this boundary. PurRDF's [dataset-state digest](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/docs/DATASET-STATE-DIGEST.md) covers distinctions beyond an RDF set. A separate full-state mapping would be needed to preserve all of those.

There are already two strong candidates for richer source profiles.

- [PurRDF Markdown §11.3](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/markdown/SPEC.md#L1286-L1354) reconstructs a complete byte cover and permits a specific agreement-checked overlap with a strictly earlier named continuation piece. A length-only cumulative sum cannot describe all legal spans. A promising compact representation stores source once, predicts ordinary offsets, and emits explicit references and offset exceptions for continuations. Recreate the exact original node IRIs, validate overlap and rerun the pinned projector. The 0.2 line profile makes no Markdown parser claim.
- [PurRDF JSON](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/json/SPEC.md#L119-L145) imposes different ownership and occurrence checks. Its full graph has to survive a reparse including its structural constraints. Give that adapter its own pinned identity. The small isotrip JSON view deliberately keeps its own vocabulary and occurrence numbering.

### GMEOW supplies evidence about what a mapping preserves

Model each adapter direction as a versioned [correspondence](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/cc42928d4ef8335449d0c545a01138d4794b6d0d/slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md#L33-L80). Record its input domain, target profile, context, known exclusions, recovery witness and exact test corpus. Associate a preservation claim with that mapping and evidence. The claim is stronger when the associated source and complement have actually been checked.

The most useful existing distinction is GMEOW's [SectionLaw versus edit laws](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/cc42928d4ef8335449d0c545a01138d4794b6d0d/slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md#L397-L425). Recovering the original from the generated view and its actual complement is one property. Handling an independently edited view is another. A user changing a JSON key after import may invalidate a span, introduce a duplicate or alter a downstream interpretation. Evidence that unedited round trips pass does not authorize a policy for that edit.

A future isotrip registry could publish this information as RDF using `gmeow:ProjectionMapping`, `logic:Correspondence` and `logic:LawClaim`. Record known loss explicitly and keep test evidence bounded to the exercised corpus. SHACL can check the presence and shape of claims. It cannot by itself establish a total inverse over arbitrary file bytes. Core readers need no reasoner to unpack data.

### GTS supplies durable packaging and distribution

The simplest deployment stores an isotrip unit in an existing [GTS v2 P4 blob](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P4.md#L62-L85), using chunk recipes where useful. The caller selects and reconstructs it, then invokes isotrip. The reverse use case is equally reasonable. Preserve an entire GTS artifact as an opaque asset when the exact original is needed.

For native RDF import, use [P3 §10a](https://github.com/Blackcat-Informatics/gmeow-gts/blob/d07e378cbfb3b5300c22466585dcc2c69da0a5de/docs/v2/P3.md#L1887-L2018) with a deliberate visible or whole selection. Import the quad set and empty-graph names, check admission to RDF 1.2 and account for every fold-only distinction. Keep a GTS digest, isotrip record digest and RDF equality result as separate evidence.

GTS remains the place for durable multi-object distribution, signing policy, catalogues and related material. A portable isotrip file remains independently decodable. This path can be prototyped with the existing GTS vocabulary and carriage rules. No new frame code is assumed.

### MVHP and agent handoffs

An application can advertise a specific route, direction, equality, available methods, limits and required pins during capability selection. Check those parameters before invocation and again against the delivered report. Preserve the caller’s authorization separately from the evidence that bytes survived. An agent can safely stop on an unsupported mapping without deciding for the user that a projected result will do. No protocol endpoint or negotiation service is required for local files.

### Where the competition sets the bar

- [Jelly-RDF 1.2](https://jelly-rdf.github.io/dev/specification/serialization/) already uses column batches, lookup tables, runs, triple terms and message boundaries. Compare like-for-like messages, restarts, memory and time to first committed result. Use [HDT](https://www.w3.org/submissions/HDT/) for static graphs on its eligible domain.
- [Arrow](https://arrow.apache.org/docs/format/Columnar.html) defines memory layouts and IPC, including IPC compression. A packed term ID still needs resolution to produce an Arrow array of RDF literals. Report borrowed buffers, decoded buffers and bytes copied separately. A borrowed view needs compatible alignment, endianness, offsets, null representation and a stable lifetime across memory growth.
- [Vortex](https://docs.vortex.dev/concepts/file-format), [Lance](https://lance.org/format/) and [Parquet page indexes](https://parquet.apache.org/docs/file-format/pageindex/) make column pruning and point reads credible baselines. Compare actual range requests and output materialization. A short file can still be expensive to query.
- [IPLD DAG-CBOR](https://ipld.io/specs/codecs/dag-cbor/spec/) and [CARv1](https://ipld.io/specs/transport/car/carv1/) make verification and traversal part of interchange. A raw CID can identify an opaque isotrip file. It will not make internal references automatically traversable. A future DAG manifest would have to link records and their dictionary dependencies using defined IPLD semantics.

## 8. A plan for 48 native readers and 48 native writers

**This is the proposed adapter programme.** A developer should be able to include isotrip, inspect available routes, read a native file and write a useful native result. A local CSV-to-JSON conversion can run entirely in memory. The application can also save an `.itp` unit when the recipient needs the source, declarations or review history. Both paths work locally.

The plan counts **48 external formats, with 48 readers and 48 writers**. Each row names the first useful exchange model and one difficult admission test in each direction. These are engineering targets. The count excludes isotrip itself, its three modes, T5 variants, alternate editions, compression wrappers, schema dialects and language bindings. Copying an opaque file can satisfy source recovery and earns no native adapter credit.

A programme of this size needs a practical definition of “supported”. For each row publish the edition, admitted features, dependencies, limits, equality and implementation status by direction. Require the reader to accept independent fixtures, preserve the named distinctions and reject or disclose unsupported features. Require the writer to construct a native artifact from the model, then validate it using an independent consumer. Test an ambiguous or lossy case in each direction. Record exact bytes only where the recipient can recover them. A completed row earns two capabilities. A specific conversion between rows still needs a mapping and evidence for its requested equality.

### Baseline · Six native formats

These exercise the two common starting points for the library, files of observations and RDF graphs. Use the same observations with a zero-padded station ID, an integer above the JavaScript safe range, two equal values and a review attached to only one occurrence.

| # | Format | First exchange model | Reader test | Writer test |
|---:|---|---|---|---|
| 1 | CSV | Ordered matrix of strings | Parse quoted line breaks and distinguish empty cells from missing columns | Reproduce the matrix with leading zeroes. Refuse ragged rows under the rectangular contract. |
| 2 | JSON | Ordered tree of value occurrences | Retain duplicate keys and exact number tokens | Emit repeated members in order. Reject an exact route through a key-collapsing target. |
| 3 | TriG | RDF dataset | Track empty graph declarations and document-wide blank identity | Reopen a dataset containing an empty graph, nested terms and shared blanks |
| 4 | Turtle | RDF graph | Resolve relative terms using the supplied base | Preserve lexical forms. Refuse a whole dataset containing named graphs. |
| 5 | N-Triples | RDF graph | Decode escapes without changing literal identity | Reparse difficult Unicode and language-tagged literals under the selected edition |
| 6 | N-Quads | RDF dataset represented by statements | Preserve a blank shared by two graph names or positions | Check graph membership and refuse an empty named graph under dataset equality |

### Wave 1 · Everyday interchange and analytics

Prioritize direct CSV, JSON, spreadsheet and database handoffs. Then check typed columns across independently implemented analytical readers. A table of amounts should expose exact decimals to the recipient, with the original spelling separately recoverable when requested.

| # | Format | First exchange model | Reader test | Writer test |
|---:|---|---|---|---|
| 7 | XML | Ordered, namespace-aware node tree | Separate expanded names, attributes and mixed content without external resolution | Preserve content order and namespace identity. Reject unsupported characters. |
| 8 | YAML | Tagged node graph | Retain shared aliases and non-string keys under a pinned resolver | Reconstruct sharing. Reject unsupported cyclic references before emission. |
| 9 | TOML | Typed configuration tree | Distinguish local times, offsets and strings | Reopen arrays of tables without key collisions or invented time zones |
| 10 | CBOR | Tagged binary values | Preserve byte strings, text strings, tags and non-text keys | Reparse large integers and tagged values under the selected tag rules |
| 11 | MessagePack | Binary value tree | Distinguish binary, string and extension payloads | Preserve extension codes and bytes. Refuse unsupported integer ranges. |
| 12 | BSON | Ordered typed document | Separate object identifiers, dates, binary subtypes and decimal values | Preserve type tags and reject keys outside the admitted grammar |
| 13 | Apache Avro | Schema-bound record stream | Resolve the exact writer schema and selected union branch | Write the intended branch and verify a second reader's schema resolution |
| 14 | Protocol Buffers | Descriptor-bound messages | Retain explicit presence, repeated values and unknown field evidence | Check field numbers, active alternatives and unknown-field recovery where claimed |
| 15 | Apache Arrow IPC | Typed record batches | Preserve schema, null masks and dictionary values across batches | Read back empty batches, nested values and declared decimal scales |
| 16 | Apache Parquet | Typed columnar table | Distinguish null, empty list and list containing null across row groups | Check nested values, decimal precision and timestamps in an independent engine |
| 17 | XLSX | Ordered worksheets and addressed cells | Separate formulas, cached values and literal strings without evaluation | Write identifiers as text. Reopen dates under the selected workbook epoch. |
| 18 | SQLite | Relational snapshot | Inspect actual value classes and retain keys without relying on scan order | Build a fresh database and compare keyed rows, nulls and constraints in a transaction |

Schedule two additional **semantic mappings** alongside Wave 1. A JSON-LD reader should pin context inputs and a writer should re-expand its output to compare the chosen RDF dataset. An RDF/XML reader should preserve base and language scope, and a writer should reject terms outside its admitted graph syntax. Both need their own capability entries and negative tests. Their addition does not increase the 48-format planning count.

### Wave 2 · Graphs, exchange packages and schema-driven applications

Begin with graph routes that could reuse PurRDF and GTS. Keep explicit RDF, ordered events, property graphs and addressed blocks distinct. A route between any two needs to explain where the extra information goes.

| # | Format | First exchange model | Reader test | Writer test |
|---:|---|---|---|---|
| 19 | Notation3 | Scoped formulae and variables | Resolve variable scope across nested formulae without evaluating rules | Retain quotation and bindings. Refuse an asserted-only projection for formula equality. |
| 20 | Jelly RDF | Ordered RDF stream | Retain dataset boundaries and blank scopes across frames | Reopen consecutive messages without merging scopes or losing declarations |
| 21 | HDT | Indexed RDF graph | Resolve term identities across dictionary roles | Rebuild a searchable graph and compare wildcard and bound lookup results |
| 22 | GMEOW-GTS | Selected RDF projection and named content | Check visibility selection, empty graphs and requested blob reconstruction | Rebuild selected statements and blobs. Require separate evidence for full native state. |
| 23 | GraphML | Attributed multigraph | Retain parallel edge IDs, direction and key defaults | Reopen self-loops and parallel edges with their distinct attributes |
| 24 | GEXF | Graph with time-varying attributes | Interpret time intervals and hierarchy under explicit rules | Compare snapshots at interval boundaries. Refuse unrepresented temporal changes. |
| 25 | IPLD CAR | Ordered roots and addressed blocks | Verify the selected block identifiers and report unavailable linked content | Reopen the archive, resolve roots and compare the required reachable blocks |
| 26 | Apache ORC | Typed stripe-based table | Preserve nested collections, nulls and timestamp semantics across stripes | Compare typed rows after independent reads of individual stripes |
| 27 | FlatBuffers | Schema-bound tables and structs | Distinguish absent fields and schema defaults where observable | Resolve root and union types. Refuse unrepresentable presence distinctions. |
| 28 | Cap’n Proto | Schema-bound message tree | Resolve segmented structures with bounded traversal | Reopen discriminated unions and lists. Exclude live capabilities. |
| 29 | Apache Thrift | IDL-bound structures | Retain field IDs, optional members and unknown-field evidence in the selected encoding | Check required fields, alternatives and integer widths against generated bindings |
| 30 | ASN.1 BER | Typed values under a supplied module | Apply tagging and distinguish alternatives within nesting limits | Reopen through an independent decoder. Test explicit and implicit tag combinations. |

### Wave 3 · Documents, spatial and scientific data

These routes need separate comparison models for document structure, coordinates, physical units and arrays. Start with a small corpus from the team that will consume each result.

| # | Format | First exchange model | Reader test | Writer test |
|---:|---|---|---|---|
| 31 | Markdown | CommonMark tree with source spans | Trace escaped text, references and code blocks to original intervals | Reparse equivalent structure. Retain source evidence for exact punctuation or whitespace. |
| 32 | HTML | Inert document tree | Parse without loading resources or running embedded code | Reparse mixed content and attributes. Report changes caused by parser repair. |
| 33 | OpenDocument Spreadsheet | Sheets and typed cells | Expand repeated ranges within limits and retain formula text | Verify typed values, merged cells and formula references after reopening |
| 34 | dBASE DBF | Fixed-width records | Apply the declared code page and track deleted rows | Reject truncation and verify numeric widths, padding and deletion status |
| 35 | NumPy NPY | Dense typed array | Retain shape, byte order, element type and traversal order | Compare element bits by coordinate. Exclude executable object payloads. |
| 36 | FITS | Ordered headers, images and tables | Preserve repeated cards and distinguish stored samples from scaled values | Reopen selected data units and check null markers and axis orientation |
| 37 | HDF5 | Linked groups, datasets and attributes | Retain shared objects, shapes and fill values within a bounded link policy | Check alias identity and typed array slices. Reject unavailable filters. |
| 38 | NetCDF | Dimensioned variables and attributes | Begin with classic files and identify shared and extensible dimensions | Reopen coordinate arrays and verify missing values and record growth |
| 39 | TIFF | Multiband raster with optional spatial metadata | Inspect sample type, orientation, nodata convention and declared georeferencing | Compare pixel coordinates, sample bits and spatial transforms in an independent viewer |
| 40 | ESRI Shapefile | Geometry and keyed attributes across companion files | Verify row alignment, missing parts and coordinate-system evidence | Emit a consistent file set and check geometry orientation and field-width loss |

Add GeoJSON for feature collections and GeoParquet for typed geometry columns under the existing JSON and Parquet work. Test empty geometries, axis order, coordinate reference system assumptions and feature identity in both directions. Count each underlying adapter once.

### Wave 4 · Partner-led exchange

Require a receiving application and a partner-supplied corpus before scheduling one of these adapters. A successful syntax round trip establishes only the published data contract. Business acceptance, clinical meaning and authorization to act require separate decisions.

| # | Format | First exchange model | Reader test | Writer test |
|---:|---|---|---|---|
| 41 | vCard | Contact properties and parameters | Retain repeated properties, labels and language alternatives | Verify grouping and Unicode after line folding and unfolding |
| 42 | iCalendar | Calendar components and recurrence | Distinguish floating, local and UTC times and retain exclusions | Compare recurrence instances over an agreed interval, including time-zone transitions |
| 43 | Internet message with MIME | Ordered headers and multipart body tree | Retain duplicate headers, content IDs and attachment boundaries without rendering | Compare decoded parts and references. Require original bytes for a byte-signed message. |
| 44 | X12 EDI | Partner-defined transaction sets | Read envelope identifiers and distinguish missing and empty elements | Verify control references, segment counts and required elements against the partner guide |
| 45 | UN/EDIFACT | Directory-bound messages | Apply declared separators and release characters to composite elements | Validate service segments, message counts and qualified values with the partner parser |
| 46 | HL7 v2 | Versioned message and segment groups | Retain message delimiters, repeating fields and explicit nulls | Verify group order, presence states and local segments against the agreed message definition |
| 47 | DICOM | Selected imaging objects and metadata | Bind transfer syntax and dictionary, retaining private elements and fragment boundaries | Reopen with an independent toolkit and compare identifiers, frame order and sample values |
| 48 | MARC 21 | Ordered bibliographic records | Retain control fields, repeated subfields, indicators and declared character coding | Rebuild the record directory and verify field offsets and ordering in a second cataloguing tool |

### How a route earns a release

Test the handoff with only the promised output, declared dependencies and permitted companions. Have the receiver open the result with its ordinary tools, then ask it to reproduce the specific equality claimed. Include one case where the right answer is refusal. For example, transporting a workbook as bytes can preserve every formula, while a CSV export of calculated values needs a narrower, explicitly approved claim. Both are useful when the caller can tell which one happened.

Publish a directional matrix by release and build. Show the native input, native output, selected mapping, required evidence, limitations and last independently checked example. A format can be readable before it is writable. Credit a bidirectional entry only when both have passed. Keep the next wave conditional on recurring handoffs and independently demonstrated need.

## 9. Adoption and release decisions

The first release needs to prove that a developer will keep isotrip in an application and that someone else will accept its output. A small, repeatable exchange with a named recipient gives much better evidence than a catalogue of parsers.

| Gate | What to ship or test | Decision criterion |
|---|---|---|
| 1 · Useful on installation | A native library and CLI. Exercise CSV, JSON, Arrow IPC, Parquet, TriG and Turtle on the same reviewed data. Include N-Triples and N-Quads in the RDF tests. | A user can inspect a route, obtain a native output, return the source with the declared witnesses, and understand a refused conversion. Count repeat voluntary use. |
| 2 · Useful between teams | Exchange a field log and a corrected research dataset. Let the receiver use their own tools. Compare against a ZIP containing the original, schema, review and manifest. | Publish total delivery cost, manual steps, recovery success, review placement, silent errors and time to first checked result. Keep the binary workflow where the recipient chooses it for a second exchange. |
| 3 · Useful inside GMEOW | Load a frozen ontology directly, evaluate representative joins, quoted heads and rules, then replace the snapshot. | Match expected facts and provenance. Measure actual memory, startup and query costs against the engine's current input. Keep a small private index until a second consumer needs to exchange it. |
| 4 · Useful on a link | Run the same record on an MCU and gateway with packet loss, duplication, counter wrap and context rotation. | Reject stale associations, round-trip every accepted packet, report link bytes, measured energy and memory. Test how an operator reprovisions a lost node. |
| 5 · Independently implementable | Give the dated documents and vectors to a team with an independent codebase. Exchange both ways on each claimed route. | Resolve every conflicting acceptance, refusal or equality result. Publish denominators and limits by role. Only then consider freezing the relevant grammar. |

For external partners, start with a difficult recurring export. Request the file as delivered, the format the recipient actually consumes and one example of a mistake the recipient cares about. Publish minimized fixtures with permission. A format earns a claim when independent software can open the emitted artifact and an operator can reproduce the advertised return using only the delivered evidence. If a team wants only the native conversion, that is still a successful use of the library.

### isotrip.dev and optional PurRDF integration

The site should let someone drop in a local file, select a native target and a recovery requirement, see size and known exclusions, and run the return check. Show exactly what another application sees and which additional files the recipient needs. Offer a downloadable example for every supported direction. Keep the original local by default. Make any external dependency request explicit. Provide a direct link from each reported loss to a failing example.

**Browser use is a deployment goal of isotrip.dev.** The protocol specifies no JavaScript interface, WebAssembly target, browser memory ceiling, Worker API or browser conformance class. If PurRDF adopts isotrip, its existing Wasm programme can supply the browser implementation under its own build, release and testing practices. The native binary library, firmware codec and third-party readers are independently deployable.

The existing [Wasm API](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf-wasm/js/index.d.ts#L750-L840) includes parsing, GTS operations, serialization to a sink and realized loss reporting. The RDF/XML behaviour of the writer and the loss-reporting route differs for triple terms. Select by tested function and edition. Its synchronous sink boundary needs a bounded, explicitly backpressured bridge to a browser WritableStream. The [existing deployment notes](https://github.com/Blackcat-Informatics/purrdf/blob/f2a7c7e5e6ba8587ebac89af7389a16f527165f7/crates/rdf-wasm/js/README.md#L38-L49) also matter. A non-SIMD baseline may require a separate build for wider site coverage.

For the site, budget decompressed bytes, generated quads, typed digits, witnesses, retained source, output and scratch independently. Test slow sinks, cancellation, limited memory, scalar and accelerated builds in Chromium, Firefox and WebKit. Publish download size, peak linear and host memory, first verified answer, bytes copied and time to commit. A future benchmark can compare the task of querying an existing analytical file with a purpose-built local engine such as DuckDB-Wasm. Include what it takes to recover the reviewed source as a separate operation.

The earlier demonstrator in `wire-00-02/web/` compares a 65-byte Compact message with a 150-byte Stream. Its JavaScript framing and Wasm vector kernel were exercised under Node. The historical run covered nine valid examples, ten expected refusals, 215 truncated prefixes and 1,060 kernel cases. The UI has no cross-browser result here. This prototype remains useful evidence for the site team.

## 10. What to implement first

1. **Deliver the binary core and the public library together.** Start with the unit and type validators, Archive and Stream, the Compact selector, the tested radio subset and one request/report interface. Reuse the protocol’s reference bytes. Give each feature build an inspectable list of capabilities.
2. **Use GMEOW Logic as a regression fixture from day one.** Test direct ID joins and quoted-term access before introducing a decoded object graph into the hot path. Compare against compressed Turtle and a native engine snapshot. Keep source fidelity as a separate, explicit cost.
3. **Give prospective users a handoff they can try.** Start with the reviewed log, the 17-digit identifier and a late schema failure. Let an independent recipient verify an exact round trip from a different program. Publish failures alongside successes.
4. **Expand the adapter set and freeze by evidence.** Grow the distribution in response to recurring handoffs. Keep experimental dictionaries, entropy coders, additional indexes and aggregated telemetry out of the wire registry until equivalent-domain tests justify their complexity.

### How to read the kit

The kit includes executable prototypes and frozen fixtures. Run `python3 -B check.py` for the short checks or `python3 -B check.py --full` for the larger laboratory rebuild. The root README lists versions, entry points, provenance and omissions. Byte counts include framing unless a table identifies a payload, column or range. The reader checks and comparison studies are evidence about those cases. They do not constitute a complete implementation, a certification or an independent deployment.

*End of proposal 0.3.*

