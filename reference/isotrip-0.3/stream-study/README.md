# Stream study · When can a receiver commit?

At 64 observations per BATCH the first complete batch arrives after **476 bytes** in all three layouts. Sharing one term table keeps the entire unit to 4,899 bytes. Resetting the table every batch cuts peak active terms from 1,126 to 129, but still leaves the entire unit provisional until byte 7,686. Sending 16 separate units gives the first commit at byte 513 and costs 8,361 bytes in total.

**A RESET bounds the active dictionary. Only a verified END can close a unit.** The separate-unit rows use the sequence transport in §7.1. They have independent integrity chains, blank-node scopes and outcomes. The receiver preserves each unit separately. An application choosing these rows gives up a single all-or-nothing commit across the 1,024 observations.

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

## Measurement

- The input is 1,024 distinct default-graph triples. For observation i from 0 through 1,023 the subject is `urn:obs:` plus four decimal digits, the predicate is `urn:reading` and the object is an `xsd:integer` equal to i modulo 101. Repeated values exercise term reuse. There are no assets, blank nodes, named graphs or priors.
- Batch and epoch columns count observations per BATCH and per RESET interval. All units in a row have equal observation counts. Each epoch starts with an empty table. The writer interns distinct terms in encounter order, uses ordinary IRI entries, integer tag `06` and packed vectors, and selects the shorter complete raw or Zstandard level 6 BATCH record, preferring raw on a tie. Total bytes include all headers, records, chain digests and END records.
- First batch and first commit count bytes received from the start through the first BATCH chain value and the first END chain value respectively. They mark the earliest complete provisional batch and first complete unit on valid input. They measure wire boundaries. They do not measure latency, time to collect samples, or when a buffering implementation actually emits events.
- An independent Node scan derives the boundaries from record lengths, checks the chains, and counts appended term IDs until RESET. Peak terms count active dictionary entries, excluding accumulated statements and other receiver memory. The existing Node reader validates each complete unit against the expected RDF set for its interval.
- For each layout a second run removes the final octet of the final END digest. The last unit fails with `E_EOF`. Retained rows count observations in earlier, independently committed units only. Losing a complete trailing unit is a different failure. Its absence needs external sequence information to detect.

Run `python3 stream-study/run.py` from the kit root. This replaces only `stream-study/results.json`. The study uses Python 3.11+, zstandard 0.25.0 with libzstd 1.5.7, Node 24+ and the bundled wire kit. Compression results depend on the workload and versions.
