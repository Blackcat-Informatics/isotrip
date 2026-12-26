<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Comparing physical strategies

Choose inputs and a named [comparison](../spec/fidelity/isotrip-fidelity-0.3.md)
before measuring. State the build, host, limits, cache state, trust boundary,
dependencies and verification work. Compare candidates that satisfy the
same request.

| Workload | Measure | Correctness check |
| --- | --- | --- |
| Ontology lookup | Bytes fetched, range count, peak memory and first verified answer | Compare numeric joins and quoted terms with ordinary RDF reads |
| Stream delivery | Time and work to the next commit, retained memory and cancellation cost | Truncated input cannot commit an incomplete unit |
| Native exchange | Primary, witness and dependency sizes, conversion and inverse time | Reopen the target and check the promised recovery |
| Field codec | Packet size, stack, code size and operation cost | Match known packets and reject invalid inputs |

Start with the frozen [ontology experiments](../reference/isotrip-0.3/ontology/README.md)
or [stream study](../reference/isotrip-0.3/stream-study/README.md).
Publish the input revision, trial set, measurements and exclusions. A
smaller partial read cannot demonstrate a faster full validation.

## Conversion allocations

Measure a warmed, single-threaded export and its JSON loss report separately.
Choose a new output path for each run.

```sh
export RUSTFLAGS="-D warnings -C target-cpu=native"
cargo run --release --locked -p isotrip --example conversion_allocations -- allocations.txt
```

The [probe](../crates/isotrip/examples/conversion_allocations.rs) builds
1,024 language-tagged assertions and 1,024 CSV records, and reads a three-row
Parquet fixture. The useful projection includes forward verification, loss
accounting and the primary digest. The report measures serialization of
that ledger. Each output must equal the warm run. Compare both SHA-256
digests across builds before comparing allocation counts.

These release measurements on Linux x86-64 use rustc 1.103.0-nightly
(`47a8f579a`), native CPU settings and the same inputs before and after the
engine reads validated CSV records in place and the allocation reductions on
the Parquet path and in the record writers. All eight digests agree.

| Operation | Allocation calls before | Allocation calls after | Requested bytes before | Requested bytes after |
| --- | ---: | ---: | ---: | ---: |
| RDF to CSV | 15,433 | 12,353 | 2,742,783 | 2,724,383 |
| RDF to JSON | 33,877 | 20,550 | 5,177,333 | 4,400,523 |
| CSV to JSON | 56,522 | 18,608 | 7,374,824 | 4,804,138 |
| Parquet to CSV | 306 | 217 | 33,579 | 29,098 |
| RDF to CSV report | 29 | 29 | 5,533,981 | 5,533,981 |
| RDF to JSON report | 29 | 29 | 5,552,420 | 5,552,420 |
| CSV to JSON report | 15 | 15 | 4,217 | 4,217 |
| Parquet to CSV report | 20 | 20 | 23,543 | 23,543 |

The probe then admits the same Parquet fixture once through counting
physical functions and exports it as CSV and as JSON in one window. Each
export reopens the source file to check the cached records. The run makes
one decode for admission and one for each output. A release build with
rustc 1.103.0-nightly (`47a8f579a`) and default CPU settings peaked at 27,947
working bytes, with 667 allocation calls and 127,080 requested bytes.

The windows exclude initial parsing, warm-up, probe output and digest
comparison. Requested bytes include repeated allocations. Use the separate
peak and retained counts for working memory. These measurements say nothing
about elapsed time or throughput on larger Parquet files.

The probe then packs 1,024 rows, each with a distinct 1,024-byte literal,
and measures the `view-trig` lines on that pack view. `export` is a native
`TriG` export through `Engine::export_view`, and `freeze` copies the same
view through `Adapter::freeze`. `reopen` and `compare` repeat the last two
phases of the export on their own: the read of the staged output, and the
comparison of the view with the dataset read back. The same compiler and
host, with native CPU settings, gave these figures.

| Operation | Peak working bytes | Retained bytes |
| --- | ---: | ---: |
| Native `TriG` export from the view | 8,274,589 | 2,085,144 |
| Freeze of the view | 1,234,585 | 1,153,742 |
| Read of the staged output | 6,190,029 | 1,153,742 |
| Comparison of the view with that dataset | 5,000,900 | 0 |

The export reaches its peak while it reads the staged output back. The
staged output occupies a buffer of 2,084,480 bytes, and with the parser's
working state the read holds 8,274,509 bytes. The comparison that follows
holds the staged output, the dataset read back and the labelling state of
both sides: 8,239,122 bytes. No phase holds a dataset built from the view.
