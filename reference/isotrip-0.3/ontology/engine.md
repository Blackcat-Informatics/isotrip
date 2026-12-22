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

Cold reads assume a known file size and a previously validated layout at the pinned root. Each fetched record is verified. Cache columns subtract the stated metadata and dictionary extents. These counts exclude the initial whole-file validation, network overhead and cache setup. The large fixture covers a single default graph. Measurements are wire and serialized cache bytes. Query time, memory use, inference and browser performance remain unmeasured.
