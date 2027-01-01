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
| `rdf-csv export` | 17,587 | 3,119,046 | 1,523,583 | 1,957,167 |
| `rdf-csv ledger` | 86,261 | 12,668,897 | 1,048,576 | 2,330,590 |
| `rdf-json export` | 32,993 | 7,004,553 | 1,625,997 | 2,059,581 |
| `rdf-json ledger` | 86,261 | 12,670,975 | 1,048,576 | 2,332,654 |
| `csv-json export` | 18,700 | 6,629,424 | 73,495 | 1,428,447 |
| `csv-json ledger` | 143 | 33,310 | 2,048 | 9,681 |
| `parquet-csv export` | 323 | 51,611 | 13,537 | 15,842 |
| `parquet-csv ledger` | 484 | 87,854 | 8,192 | 22,419 |
| `parquet-two-outputs export` | 808 | 137,173 | 192 | 37,317 |
| `view-trig export` | 30,133 | 27,826,555 | 2,087,749 | 8,277,634 |
| `view-trig freeze` | 29 | 1,380,751 | 1,153,742 | 1,234,585 |
| `view-trig reopen` | 17,665 | 16,034,745 | 1,153,742 | 6,190,029 |
| `view-trig compare` | 10,358 | 5,997,354 | 0 | 5,000,900 |

The windows exclude initial parsing, warm-up, probe output and digest
comparison. Requested bytes include repeated allocations. Use the peak and
retained counts for working memory. These measurements say nothing about
elapsed time or throughput on larger Parquet files.

The export from the view reaches its peak while it reads the staged output
back. No phase holds a dataset built from the view.

## Limits of the taken suites

Three cases of the suites taken from PurRDF assert less here than in their
donor files, as [Provenance](../PROVENANCE.md#conformance-suites) states. A
probe holds each limit that its case does not assert. A probe is an example
of the package that runs the case. It makes the donor's check with the
donor's inputs, bounds and expected refusals, prints one line with what it
measured, and ends with a failure status when the limit does not hold.
`authoring_peak` and `refusal_allocations` count with the allocator of
`thin-rust-alloc-probe`. `caller_limits` counts no memory: it checks sizes
and refusals. A probe is no test: it has no `#[test]` and no test target.

```sh
make limits
```

Run it from the repository root. The command builds the three probes in the
release profile with `-D warnings`, runs them in the order of the table and
stops at the first failure. Each probe also runs alone:

```sh
cargo run --locked --release -p isotrip-markdown --example authoring_peak
cargo run --locked --release -p isotrip-mime --example caller_limits
cargo run --locked --release --manifest-path conformance/identity/Cargo.toml \
    --target-dir target/identity --example refusal_allocations
```

| Probe | Question | Wall time | Peak resident memory |
| --- | --- | ---: | ---: |
| [`authoring_peak`](../crates/isotrip-markdown/examples/authoring_peak.rs) | For each of two body units, does the peak of working bytes of `authoring` for a document of 1,048,564 bytes with a heading of 60 KiB stay within the peak for a document of 987,125 bytes with a heading of 1 byte, plus four times the long heading, plus 64 KiB? | 0.77 s | 47.6 MiB |
| [`caller_limits`](../crates/isotrip-mime/examples/caller_limits.rs) | Does `analyze` admit a source of 2^24 + 129 bytes and 65,537 headers under absent maxima, and refuse them under maxima of 16,777,344 source bytes, 16,777,215 line bytes and 65,536 headers? Then the reader has no limit of its own at 2^24 bytes or at 2^16 headers. | 0.09 s | 48.2 MiB |
| [`refusal_allocations`](../conformance/identity/examples/refusal_allocations.rs) | Does reading the structured record of the refusal of an integer beyond `u8` through a reused buffer of 16 events make no allocation? | 0.003 s | 2.6 MiB |

Each figure is one run of the built release probe on an x86-64 Linux host
that other builds shared, so the time is an order of magnitude and not a
rate. The wall time is that of the whole program, and the peak resident
memory is the largest resident set of the process, read by a small parent
process under which `/bin/true` reads 1.6 MiB. Linux carries the resident
peak of the parent into the figure of its child, so a larger parent hides a
smaller program. `authoring_peak` reports counted peaks of 31,457,808 and
54,395,136 working bytes for its two units, which are the figures that it
compares with the allowance. A counted peak can exceed the resident peak:
the count holds every requested byte, and the resident set holds only the
pages that the program touched.
`caller_limits` holds a source of 16 MiB and the model of its analysis.
`refusal_allocations` reports zero allocations and zero requested bytes in
its window.

### Where it runs

The hosted `check` job runs `make limits` after the tests: its `make` line is
`make portable test limits`, so a change that breaks one of the three limits
fails its pull request. The commit hook runs `make precommit`, which does not
run it, and `make check` and `make test` do not run it. The statement above
that no hosted job runs `make allocations` holds for that command alone.

The testing rules of this repository bar a test that asserts a memory figure
and limit the data of one test to 16 MiB. `authoring_peak` and
`refusal_allocations` assert a memory figure, and `caller_limits` holds more
than 16 MiB, which no test of this repository does. These three probes are
the named exception, for these reasons:

- Each holds a limit that a suite taken from PurRDF asserted there.
- No result depends on the load of the host. The allocator of the two
  counting probes counts by thread, and `caller_limits` compares sizes and
  refusals.
- The hosted runner carries the cost.

The manifests of `isotrip-markdown` and `isotrip-mime` leave `/examples` out
of their packages, and `conformance/identity` is not published.
