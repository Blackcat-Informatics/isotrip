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
