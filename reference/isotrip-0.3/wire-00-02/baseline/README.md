# isotrip 0.1 · Working draft kit

22 December 2026 · Private design and interoperability experiments

Start with the [design and measurements](isotrip-design-0.1.md), then the [normative working draft](isotrip-specification-0.1.md). The draft is the authority. The code is a collection of independent experiments on trusted local fixtures. It is incomplete as a production codec.

## Reproduce the results

Tested on Python 3.12.16, python-zstandard 0.25.0 with libzstd 1.5.7, and Node.js 24.24.0. The JavaScript tests use Node built-ins. The wire reader needs Node's Zstandard support, including dictionaries. From this directory, in a Python environment of your choice, run the following commands.

```sh
python3 -m pip install -r requirements.txt
python3 check.py
```

The check reads SHA256SUMS, compares three complete specification examples with the binary corpus, runs the tests and rebuilds the measured files in a temporary folder. A different compressor build can produce different valid compressed bytes. Exact fixture comparisons on a rebuild use the pinned version. Do not use Python optimization flags. No server or browser is needed for the checks.

| Command | What it checks |
|---|---|
| `node verify.mjs` | 44 manifest cases, 19 positive and 25 expected refusals, plus inline, external, missing and substituted prior cases |
| `node test-sizes.mjs` | 98,304 explicit quads in the six large graph fixtures, independently reconstructed from the source formula |
| `node test-packed.mjs` | 1,060 packed-vector Wasm checks including 1,040 deterministic comparisons at widths 0 through 64 |
| `node web/test-web.mjs` | The demo decoder on five valid cases, three refusals and 150 truncated prefixes |
| `python3 views.py --test` | 28 profile examples, including ten frozen positive graph expansions and 18 expected refusals |
| `python3 bridge.py --test` | 13 units through each of T5 CSV and JSON, then back to raw streams with a fresh dictionary |
| `python3 lifting.py` | Regenerates the 512-row sample, validates source extraction, its review and generated cell, and writes lifting/results.json |
| `python3 build.py` | Regenerates the primary binary corpus, priors, manifest and size measurements in place |

Prefer `check.py` for a read-only check of the release. The last two individual commands regenerate files in place. SHA256SUMS covers the frozen kit except itself. A matching file checksum alone does not identify a publisher.

## Inspect a sample in a browser

With this directory as the server root, run `python3 -m http.server 8000 --bind 127.0.0.1` and open [the local inspector](http://127.0.0.1:8000/web/). The included samples exercise one triple, nonzero bit widths and two batches with a named graph. Changing the final digest should withhold all RDF output. Stop the local server when finished.

The inspector is a bounded example of a single uncompressed Stream with at most one epoch. It uses Web Crypto for integrity, a Wasm kernel for packed offsets and JavaScript to read a strict subset of terms and construct TriG text. It has no full archive, asset, prior, general RDF parser or compression support. Its E_SUBSET result is local to the demo. The decoder function ran under Node. Interactive browser operation was not verified.

## Read the evidence

- `manifest.json` pairs each wire file with its length, digest, expected status and, where applicable, dataset facts. Term arrays use the T5 tags. The graph field of a decoded quad is null for the default graph. The harness fixes numeric blank names for comparison. A production repacker may rename blanks consistently.
- `vectors/a-rdf12.itp` and `vectors/s-rdf12.itp` represent the same dataset. Look for two reifiers, an unasserted outer triple, a repeated stream quad, a blank that names an empty graph, and distinct integer spellings. Section 15 gives a human-readable TriG rendering.
- `views/manifest.json` covers the source profiles separately. Some files are deliberately invalid JSON, CSV or UTF-8. Each valid input has byte-sorted N-Quads as an expected graph. Line sorting here is a comparison convenience.
- `bridge/` contains T5 CSV and JSON plus the rebuilt stream for the RDF and annotated-sheet cases. `priors/` includes a raw-content dictionary example with inline and reference-dependent variants.
- `sizes.json` and `lifting/results.json` contain the measured byte counts. All workloads are synthetic. The lab does not compare throughput or performance against third-party RDF implementations.

## Scope still open

The Node reader bounds fixture size, uses partial IRI and language-tag checks and treats asset sources as opaque at the framing layer. Profile validation is exercised separately. The Python scripts materialize data and assume the local fixtures are trusted. The bridge exercises tested positive inputs. It is not a general validator for user-supplied tables. No script implements the full Converter or Web role, full graph isomorphism, production streaming backpressure, a trust service or the complete negative matrix in §14. The documents identify the next experiments and remaining conformance work.
