<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Running a comparison

## Select a claim

| Role | Procedure and scope |
| --- | --- |
| Binary Reader, Writer and predicate access | [File qualification](../crates/README.md#binary-qualification) |
| Radio Field Codec | [Field comparisons](../crates/isotrip-radio/README.md) |
| Native RDF | [Syntax pairs](../adapters/README.md#native-rdf-12) |
| Arrow IPC and Parquet | [Columnar readers and writers](../adapters/columnar.md#reproduce-the-checks) |
| Typed file conversion | [PyArrow observer of conversion](#observe-typed-file-conversion) |
| Converter and verifier | [Operations and counts](../docs/capabilities/README.md#measured-exchange-coverage) |
| Host parity and the C ABI | [Package checks](../bindings/README.md) |
| Semantic preservation | [Profiled exchange and climate evidence](../examples/profile-exchange.md) |

## Compare document identities

The [identity comparison](identity/tests/identity.rs) sends the same inputs
through each document crate and through the published PurRDF crate it
replaces. Profile and document identities, projections, attachments, claims
and layout pins must be equal. The package also runs the tests of the typed
model against `isotrip-value`:
[`formats`](identity/tests/formats.rs), [`layout`](identity/tests/layout.rs),
[`stream`](identity/tests/stream.rs), [`typed_xml`](identity/tests/typed_xml.rs)
and [`typed_yaml`](identity/tests/typed_yaml.rs). `make test` runs them all.
To run them alone, use this command.

```sh
cargo test --locked --release --manifest-path conformance/identity/Cargo.toml --target-dir target/identity
```

The other side is PurRDF 5.1.3 from the registry. The package pins those
crates exactly, and the pins do not move with the PurRDF requirement of the
libraries. A PurRDF release whose document crates build on the isotrip
crates would compare isotrip with itself.

The package is never published. It is a separate workspace with its own
lockfile, so the libraries never depend on the PurRDF document crates.
The lockfile records the version of each isotrip document crate. It also
holds `purrdf-testkit`, which the tests of the typed model use, and
`wasm-bindgen`, which `purrdf-testkit` brings. Refresh it when the release
version changes.

## Observe typed file conversion

The [conversion observer](conversion.py) writes a Parquet file and an
Arrow IPC stream with PyArrow, and a TriG source. It runs the
[producer example](../crates/isotrip/examples/typed_conversion.rs) on
them and reads every product with PyArrow or Python alone. It compares
values, their order, the restored Parquet file and the loss cells of each
ledger. Run it by hand from the repository root.

```sh
cargo build --locked --release -p isotrip --example typed_conversion
uv run --script conformance/conversion.py target/release/examples/typed_conversion
```

The [typed file contract](../docs/capabilities/README.md#typed-files)
states what it checks.

## Run the gate

From the repository root, install the [pinned dependencies](requirements.txt)
in a Python 3.11 or later virtual environment and use the [Rust toolchain](../README.md#build-and-check-the-rust-library).

```sh
python3 -m pip install --only-binary=:all: -r conformance/requirements.txt
make conformance
```

The gate checks the grader, runs both dataset observers, reconstructs
the [wire cases](../vectors/README.md#physical-envelope-cases) and
[cross-reads the columnar files](../adapters/columnar.md#reproduce-the-checks)
with PyArrow. It fails if a pinned package is missing or has another
version. To capture the dataset JSON report, run the script directly. Use trusted local fixtures. The
manifest controls comparison work after parsing. It imposes no parser
memory or time limit.

```sh
python3 -B conformance/run.py --manifest vectors/dataset/1.0.0.toml > report.json
```

Select `--observer rust` or `--observer independent` to run one observer.
The Rust path requires Git, Cargo and the Python standard library. The
independent path runs without Rust. Both read the same
[manifest and table](../vectors/README.md#profile-u-dataset-cases).

| Observer | Evidence |
| --- | --- |
| Rust | The [file adapter](../crates/isotrip-model/examples/observe.rs) receives documents and controls without expected outcomes. It uses PurRDF for parsing and calls the public `datasets_equal` operation. |
| Independent | PyOxigraph parses the listed ground N-Triples pairs. Compare sets of quads directly. This excludes empty graph declarations, blank nodes, triple terms and Rust resource controls. |

The observers share the inputs, manifest reader and grader. They share
no RDF parser, decoder or generated comparison logic. Exit status 0 means
all selected expectations matched. Status 1 preserves disagreements in
the report. Status 2 indicates a runner or input failure such as a missing
fixture, digest mismatch, unknown expectation or incomplete result batch.

Each coverage group identifies the clause, role, direction and observer.
`passed` counts matching boolean verdicts only. Expected refusals, expected
errors and failures complete the attempted count. Resource refusals overlap
expected refusals or failures. Skipped cases fall outside the selected
observer's scope. These results cover a subset of one [claim](../spec/conformance/README.md).

## Record observations

Select the role, edition, revision, direction, scope, feature build,
platform, dependency policy and limits. Capture the actual result, including
the final visible event, diagnostics, omitted scope, evidence and product
commitments. Compare against the declared expectation. A resource refusal
cannot count as a successful conversion.

Publish discovered, applicable, attempted, passed, expected refusals,
resource refusals, failures and skipped cases. State overlaps, missing
observations and reasons. Record shared implementation dependencies.

## Publish three separate results

| Result | Comparison |
| --- | --- |
| Specification conformance | Each claimed role against applicable requirements and adverse examples |
| Binding parity | The same operation through each actual host surface, including the public Rust API |
| Interoperability | Outputs produced independently and reopened by a different implementation in each claimed direction |

A language wrapper adds host coverage. Record the engine behind it so
readers can assess independence. Preserve disagreements with the case
identity, actual observations and expected comparator intact.
