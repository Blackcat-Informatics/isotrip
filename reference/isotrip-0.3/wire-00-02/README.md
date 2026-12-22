# isotrip 0.2 · Implementation and experiment kit

22 December 2026 · Draft protocol · Trusted fixtures only

Start with the [proposal and findings](isotrip-proposal-0.2.md) and the [normative working draft](isotrip-specification-0.2.md). The specification is authoritative. This directory contains experiments, reference fragments and frozen test cases. It makes no complete Reader, Writer, Converter, Web or ISO conformance claim.

**Start with the [annotated station archive](query/annotated.itp).** Its [source](gpd/station.csv), [schema](gpd/station.schema.json), [binding](gpd/station.contract.json), [typed view](gpd/station.values.json) and [query results](query/results.json) show the same 512 observations. Run `python3 query.py` to reconstruct the 1,601-byte archive and compare the reviewed cell through three paths. This is a direct evaluation of that example's query pattern. No external SPARQL engine runs.

## Reproduce the release

Use a fresh extraction. Tested on Linux x86-64, Python 3.12.16, python-zstandard 0.25.0 with libzstd 1.5.7, Node.js 24.24.0 and g++ 14.2.0. Install the Python dependency once. JavaScript uses Node built-ins. Native sources are included. From the extracted directory, run the following commands.

```sh
python3 -m pip install -r requirements.txt
python3 check.py
```

The check validates SHA256SUMS, compares the four wire examples and station schema with the spec, runs the independent checks and builds all measured outputs in a clean temporary directory. It compares generated files byte for byte. No network, browser, Rust toolchain or external service is needed after installation. Do not disable Python assertions. The byte check is intentionally stricter than the protocol. Different compressor versions or platforms can produce other valid encodings. The native probe uses scalar C++20 on a little-endian machine. Set `CXX` to choose a compatible compiler. Use `python3 check.py --skip-native` to skip compilation and reproduction of the eight FSST/ALP measurements. The frozen native results remain in the checksum list.

Most individual Python generators overwrite their own frozen outputs if run directly. Use `check.py` for an isolated rebuild. On systems lacking the libzstd dictionary-header API, the training check uses the included raw suffix to locate the cut in the freshly regenerated dictionary. All expected results are local.

## Coverage by experiment

| Files or command | What was exercised |
|---|---|
| `node verify.mjs` and [manifest](manifest.json) | 44 wire cases, including 19 positives and 25 intended failures, plus inline, external, missing and substituted priors |
| `node test-new.mjs` | 91 additional files, 55 accepted and 36 refused as expected. Also 65 Compact prefixes, 28 source admissions and 30 composed wire tests. Four Stream controls are in the Compact folder. |
| `node test-sizes.mjs` | 98,304 comparisons across six generated graph fixtures from the [size lab](sizes.json) |
| `python3 views.py --test` and `python3 bridge.py --test` | 28 asset-view cases and 26 T5 round trips. [Examples](bridge/) use CSV and JSON. |
| [CSV columns](columns/results.json) and `table.mjs` | Twelve source cases, three layouts, spelling checks and 1,500 seeded Python round trips. The independent Node decoder exercises the frozen TABLE corpus. |
| [Chunk reads](chunks/results.json) and `chunks.py` | Seattle split header, exhaustive one-cut tests on three strings, 1,024 random queries over eight layouts, seven error cases |
| [Subject pages](neighbourhood/results.json) and [directory probe](proofs/results.json) | 51,153 quads at five page counts, comparison with packed GROUP, two-level experimental directories and corruptions |
| [Adaptive](adaptive/results.json) and [native](native/results.json) | Twenty graph trials, 384 checks on 128 held-out prior inputs, ten rANS round trips, four string and four double columns |
| [Compact](compact/results.json) and [fixtures](compact/manifest.json) | Rows, vectors, compressed variants, ceilings, RDF 1.2, and a separate shared-commitment experiment |
| [Anchors](identity/results.json), `identity.py` | Twenty-four revision pairs, two issuer policy counterexamples, JSON and CSV comparison graphs |
| [GPD](gpd/results.json), `test-gpd.py` | 13 constructors, 31 intended failures, six T5 round trips and three typed representative inverses. The caller-pin and removed-contract specimens require the external pins in results.json. |
| `node test-gpd.mjs` and `python3 gpd-limits.py` | Three schema pins, 519 records, 42 JavaScript refusals and separate 1,024-digit edge checks with eight Python round trips and seven limit refusals |
| `node test-packed.mjs` and `node web/test-web.mjs` | Real Wasm packed-vector kernel, 1,060 checks. Worker logic in Node on nine positive inputs, ten negative inputs and 215 truncated prefixes |

Counts overlap. Never add different test families into a conformance score. The 0.1 kit remains under [baseline](baseline/README.md) with its own checksum file. Use its independent tests from that directory. No reader should auto-downgrade between revisions.

## Traceability to §14

| Evidence | Available | Missing from a full claim |
|---|---|---|
| C01–C03 | Wire examples, blank and graph identities, terms, vectors, integrity, priors | Full IRI and language grammar, large-scale differential testing |
| C04–C05 | Prefixes, cross-mode fixtures, T5 reconstruction | Every transport split with transactional cancellation and arbitrary mode repacking |
| C06–C07 | Frozen views, source recovery, positive T5 trips | General lifting of an edited expansion, complete hostile T5 input checks |
| C08–C10 | Worked graph syntax, subset worker, local range selection | Production syntax adapters, real browser memory and cancellation tests, HTTP and GTS round trips |
| C11–C14 | Compact, TABLE, MAP, PAGE, composition and negative inputs | General incremental reader, independent semantics for every profile, deployment limits |
| C15–C16 | Cost tables, held-out priors, trusted and deliberately broken key policies | Exhaustive production policy reporting and actual issuer integration |
| C17–C18 | Source-bound typed trees, exact schema, representatives, T5, negative values and pins | Cross-runtime negotiation, general transaction failure tests, standards-level assessment |

`verify.mjs` materializes trusted fixtures. Its IRI and language checks are partial. For profile 04 it checks the JSON carrier, while `gpd.py` checks the schema, pins and source projection. `test-gpd.mjs` independently checks the typed tree for known inputs. No single module implements the whole normative grammar. The bridge is a demonstration on trusted fixtures. Do not use any of these probes as a validator for untrusted uploads. The experimental rANS, native, aggregate and two-level directory results allocate no new protocol codes.

## Local browser demonstrator

```sh
python3 -m http.server 8000 --bind 127.0.0.1
```

From this kit directory, open [the inspector](http://127.0.0.1:8000/web/) and choose **Compare one triple**. The Worker accepts the documented uncompressed Stream and Compact subset. JavaScript handles framing, Web Crypto checks digests and WebAssembly unpacks vectors. The full Archive, typed station example and compressed units require the command-line lab. Worker logic passed in Node. The actual browser UI and the full Wasm codec remain unverified.

## Inputs and upstream notices

- [Vega Datasets Seattle weather](https://vega.github.io/vega-datasets/datasets/seattle_weather/) from [pinned CSV](https://github.com/vega/vega-datasets/blob/26a83be04c055de257b9807d189a8ee409a14935/data/seattle-weather.csv). Daily NOAA-derived educational data, transformed by Vega. SHA-256 `0845078a290b48e3149ab8639966824110a251db4e06fc144c06ebb534af23be`. Other experimental workloads are synthetic.
- [FSST](https://github.com/cwida/fsst/tree/e638d4cf8c26129d73c242a4127b42b975de5b63), selected MIT-licensed files under `native/vendor/fsst/` with the original copyright and permission notices in the sources.
- [ALP](https://github.com/cwida/ALP/tree/31ca0ed11c93c99d3f5b5c30e01a3e1c3832d3ce), selected headers and [original MIT licence](native/vendor/ALP/LICENSE). The test container and scalar packing are local to the experiment.
- The [ISO catalogue entry](https://www.iso.org/standard/39479.html) identifies the published GPD edition. No ISO text or official ISO test suite is distributed in this kit.

