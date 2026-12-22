# Delivering an annotated CSV

The question is how many bytes it takes to deliver a recoverable CSV, its complete typed contract and a review of one cell. This study uses the existing 00 02 wire format. It adds no tags or requirements.

| Delivery | 512 rows | One reviewed row |
|---|---:|---:|
| isotrip TABLE | **1,601** | 833 |
| isotrip ASSET | 3,298 | 788 |
| ZIP with Deflate and SHA256SUMS | 3,756 | 1,008 |
| ZIP with Deflate, external pin only | 3,498 | 750 |
| USTAR with SHA256SUMS, one Zstd frame | 3,177 | 616 |
| Fixed order, three hashes, one Zstd frame | 3,076 | **545** |

For 512 rows, replacing a CSV ASSET with a reversible TABLE saves 1,697 bytes in the same container. The plain ASSET delivery is 121 bytes larger than the compressed tar. With one row, TABLE costs 45 bytes more than ASSET, and even ASSET exceeds the compressed tar by 172 bytes. For a small transfer where the parties already agree on a layout, a simple bundle can be smaller.

## Reproduce

Use Python 3.11 or newer, the wire kit's pinned zstandard 0.25.0 and Node 24.24 or newer. Run from the directory containing this README.

```sh
python3 -m pip install -r ../wire-00-02/requirements.txt
python3 compare.py ../wire-00-02
```

The optional path defaults to the neighbouring wire kit. The test reads local fixtures, builds deliveries in memory and rewrites only `results.json`. The JSON records byte counts, SHA-256 digests, codec versions and framing costs. Compressed bytes can vary with library versions.

## Test boundary

The large sample is the kit's exact `query/annotated.itp` with 512 synthetic monitoring observations. It carries a 27,136-byte CSV, a 431-byte contract including the schema and one default-graph review. The review occupies 154 bytes in N-Quads. The small sample keeps just the reviewed line, including its CRLF. The test recomputes the source digest and moves the review from zero-based row 42 to row 0. The schema, station ID `0011` and review text stay the same.

All six deliveries recover identical CSV and contract bytes within each case. The test checks the review against the same N-Quads statement, the station against the virtual RDF cell and every typed field against the pinned reference projection. The wire kit's Node decoder reads both isotrip encodings. The large TABLE archive must match the original byte for byte. Python reads the other four encodings. The review check covers this one string statement. General N-Quads parsing is outside the test.

Every delivery uses the same simulated trusted 32-byte SHA-256 pin over the complete package. Add 32 bytes to every entry if charging for the pin. The comparison assumes a trusted channel for that value and tests a one-bit delivery error before unpacking each result. These checks establish neither authorship nor a signature. Internal checks differ by container.

- isotrip stores a directory root and SHA-256 hashes of encoded records. In the large TABLE case, the review uses 178 bytes across three records, the source 879 and the contract 313. The directory costs 179 and the header and trailer together cost 52.
- ZIP and tar carry `data.csv`, `contract.json` and `review.nq` in that order. Their optional 231-byte `SHA256SUMS` lists each file's hex digest, two spaces, filename and LF. The cheaper ZIP omits this list and retains ZIP CRCs and the shared external pin.
- The compact control assumes the three file roles and their order out of band. Each payload follows a four-byte little-endian length and its 32-byte SHA-256 digest. It offers no generic file directory. It is a laboratory comparison only.

ZIP uses separate Deflate level 6 streams. Tar uses deterministic USTAR with standard Python padding. Tar and the fixed-order control each use one Zstd level 6 frame. The isotrip TABLE and contract records use Zstd level 6. The ASSET variant chooses the shorter of raw and Zstd for the CSV. All delivery totals include framing. Neither a materialized RDF view nor a second copy of the schema is charged. The same level number across codecs does not imply the same CPU cost.

These are full delivery costs for two related fixtures. No external dictionaries, shared caches, HTTP overhead, range requests, timing or browser measurements are involved. The smaller result on repetitive data supports testing reversible column layout on other inputs. It does not establish a general compression advantage.
