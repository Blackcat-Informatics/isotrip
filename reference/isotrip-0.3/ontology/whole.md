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
