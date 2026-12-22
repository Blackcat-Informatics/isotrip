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

Cold costs include the eight-byte header, 44-byte trailer, complete directory and selected records. Known file length is assumed. Counts are calculated over all 8,192 possible station queries, with nearest-rank p95. At each page count a four-range read also recovered the seven quads for station 00042. Python checked every page's record hash, directory root, assignment and dataset content, including a rehashed wrong-bucket rejection. An independent Node decoder checked the packed reference. These are wire-byte counts without network headers or latency measurements.

For this graph, 64 pages cut median cold bytes by about 90% at 3.79 times the packed footprint. At 256 pages the cold metadata alone grew to 9,399 bytes. Select this layout for repeated outgoing-subject reads when the extra storage is justified. For bulk transfers, shared dictionaries and predicate columns remain preferable.

A verified leaf establishes inclusion in the selected archive. Claiming all outgoing quads have been found requires a trusted validation of the whole layout at that root. An unchecked writer could have put a matching statement in a different bucket. Incoming links, generated asset graphs and complete graph catalogues are outside this single-page guarantee.
