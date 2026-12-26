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

```sh
make allocations
```

The command builds the
[probe](../crates/isotrip/examples/conversion_allocations.rs) with the
settings below, runs it and compares every window with the table. It fails
on a difference. Under another compiler or target it refuses and compares
nothing. It is a measurement: no commit hook, merge gate or hosted job runs
it, and a [release](../docs/releases.md#rehearse) runs it first.

The compiler is the one that `RUSTC` names, or `rustc` on the path, and the
target is the host of that compiler. The command gives Cargo the compiler,
the target and the flags by name and removes `CARGO_ENCODED_RUSTFLAGS`, so
a target, a compiler or flags that the environment or a Cargo configuration
selects do not reach the build.

After a change that moves a figure, `make allocations-refresh` measures
under the installed compiler and writes the settings and the table. State
the cause of each moved figure in that change.

To keep the output of one run, give the probe a new path.

```sh
unset CARGO_ENCODED_RUSTFLAGS
export RUSTFLAGS="-D warnings"
cargo run --release --locked --target x86_64-unknown-linux-gnu \
    -p isotrip --example conversion_allocations -- allocations.txt
```

The probe builds 1,024 language-tagged assertions and 1,024 CSV records, and
reads a three-row Parquet fixture. The useful projection includes forward
verification, loss accounting and the primary digest. Each `export` window
measures one projection, and its `ledger` window measures serialization of
that ledger. Each output must equal the warm run. Compare both SHA-256
digests across builds before comparing figures.

Next, the probe admits the same Parquet fixture once through counting
physical functions and exports it as CSV and as JSON in the
`parquet-two-outputs export` window. Each export reopens the source file to
check the cached records. The run makes one decode for admission and one for
each output, and the probe fails on another count.

The probe then packs 1,024 rows, each with a distinct 1,024-byte literal,
and measures the `view-trig` windows on that pack view. `export` is a native
`TriG` export through `Engine::export_view`, and `freeze` copies the same
view through `Adapter::freeze`. `reopen` and `compare` repeat the last two
phases of the export on their own: the read of the staged output, and the
comparison of the view with the dataset read back.

The figures hold for one compiler, one target and one value of `RUSTFLAGS`.
No `-C target-cpu` flag is set, so the code is that of the default CPU of
the target. On the x86-64 Linux host of the measurement, the probe writes
the same output with `-C target-cpu=native`.

```text
compiler: rustc 1.103.0-nightly (47a8f579a)
target: x86_64-unknown-linux-gnu
flags: -D warnings
```

| Window | Allocation calls | Requested bytes | Retained bytes | Peak working bytes |
| --- | ---: | ---: | ---: | ---: |
| `rdf-csv export` | 15,446 | 3,248,647 | 1,505,000 | 1,987,776 |
| `rdf-csv ledger` | 137 | 8,747,782 | 2,482,060 | 3,669,428 |
| `rdf-json export` | 23,645 | 4,923,802 | 1,605,354 | 2,088,130 |
| `rdf-json ledger` | 137 | 8,760,110 | 2,490,274 | 3,673,535 |
| `csv-json export` | 18,620 | 4,808,743 | 69,284 | 1,424,711 |
| `csv-json ledger` | 40 | 10,788 | 3,510 | 3,905 |
| `parquet-csv export` | 235 | 47,518 | 9,234 | 10,914 |
| `parquet-csv ledger` | 108 | 45,158 | 14,538 | 16,755 |
| `parquet-two-outputs export` | 667 | 127,080 | 192 | 27,947 |
| `view-trig export` | 55,002 | 37,603,320 | 2,085,464 | 8,274,829 |
| `view-trig freeze` | 29 | 1,380,751 | 1,153,742 | 1,234,585 |
| `view-trig reopen` | 17,665 | 16,034,745 | 1,153,742 | 6,190,029 |
| `view-trig compare` | 35,248 | 15,777,280 | 0 | 5,000,900 |

The windows exclude initial parsing, warm-up, probe output and digest
comparison. Requested bytes include repeated allocations. Use the peak and
retained counts for working memory. These measurements say nothing about
elapsed time or throughput on larger Parquet files.

The export from the view reaches its peak while it reads the staged output
back. No phase holds a dataset built from the view.
