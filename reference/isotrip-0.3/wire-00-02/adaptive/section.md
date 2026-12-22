### Adaptive encoding

Preserve the ordinary candidate. For each trial dictionary order, price unsigned varints, bit packing and, on nondecreasing vectors, gaps. Try every combination within the record, both raw and Zstd level 6. Include the complete record, its directory entry and the lengths of those fields. Compare the complete winning archives across orders to account for changes in term reuse, prefix length, ID widths and framing.

| Synthetic graph | Quads | Fixed bytes | Priced, natural order | Best including reorder | Winning order |
|---|---:|---:|---:|---:|---|
| Periodic strings | 16,384 | 674 | 672 | 672 | Natural, tied |
| Unique strings | 16,384 | 320,582 | 296,023 | 296,023 | Natural |
| Irregular communities | 19,001 | 32,215 | 31,999 | 31,999 | Natural |
| Shared hubs | 36,864 | 12,483 | 11,930 | 9,293 | By hub |

Fixed uses front-coded IRIs, subject and predicate gaps, packed objects and, when needed, packed excess degrees. Every record uses Zstd level 6. All graphs have 4,096 subjects. The first two repeat the 0.1 workloads, with literal IDs allocated in column order. Sorting the literal dictionary, reversing those IDs and ordering subjects by their values were separate trials. Unique object IDs were already consecutive in each column. Gaps made those columns highly compressible. Sorting subjects by values hurt IRI prefixes and turned the periodic case into 5,495 bytes.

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
