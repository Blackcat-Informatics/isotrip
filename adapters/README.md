<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Format adapters

An adapter reads or writes a physical format. A [profile](../spec/profiles/README.md)
supplies the interpretation. Advertise each direction against an exact
edition, admitted shape and resource budget. Installing two codecs does
not define a conversion between their models.

The [format rule](../spec/formats/README.md) gives each choice of
representation to a definition. The [columnar directions](columnar.md)
and the [delimited projection](../examples/format-exchange.md) compile
these choices before reading the source. The
[register](../docs/architecture/format-register/README.md) lists the
remaining decisions in code.

## Boundary checks

Given source bytes and an authorized context, expose occurrences, values
and the evidence needed by the selected mapping. Preserve duplicate
members and number spelling for ordered JSON. A typed record binding
rejects duplicate decoded keys. Selecting the correct profile determines
which behavior applies.

For output, supply the native artifact, required witnesses and diagnostics
to the [transaction](../docs/capabilities/README.md). Reopen with an
independent reader where available. Supply an example that distinguishes
the promised equality from a weaker one. A [CSV string matrix](../examples/csv.md)
tests this boundary without an intermediate binary file.

See [columnar exchange](columnar.md) for Arrow IPC and Parquet operations,
physical limits and independent file checks.

## Native RDF 1.2

Use [`isotrip_rdf::Adapter`](../crates/isotrip-rdf/src/lib.rs) for
[`rdf-dataset-1`](../spec/fidelity/isotrip-fidelity-0.3.md#n3-native-rdf-bindings).
Select a syntax for each endpoint. All four support both directions.

| Route token | Syntax | Admitted graph structure |
| --- | --- | --- |
| `turtle12` | Turtle 1.2 | Default graph only |
| `trig12` | TriG 1.2 | Dataset including empty named graphs |
| `ntriples12` | N-Triples 1.2 | Default graph only |
| `nquads12` | N-Quads 1.2 | Every named graph must contain an assertion |

Use `read` and `write` for a dataset or `transcode` for two native
documents. Set `Source.base` to an absolute IRI when needed. Only Turtle
and TriG resolve relative references. Writers use absolute IRIs. Each
write stages a complete document, reopens it in the target grammar and
checks [dataset equality](../integrations/README.md#dataset-comparison).
An unrepresentable graph inventory fails with the affected graph count.

Use `import` to create an explicit dataset in a new unit. Pass the exact
media string to capture the original document as one opaque asset. Omit
it to exclude the spelling and receive the source byte count. Use
`export` with `View::Explicit` or `View::Expanded`. The result identifies
the unselected view and counts excluded assets. An expanded graph alone
does not guarantee exact recovery of a captured file.

Set `RdfLimits` per operation. Bound input including the base, output
including headers, each resident model and the return comparison. The
verification read uses the output byte limit. Turtle and TriG also
require a parser memory ceiling and progress allowance. The line readers
check cancellation on input reads and admit a complete model after
parsing. Their parser storage and the writer's temporary graph storage
are outside the Turtle and TriG parser ceiling. Budget those separately
from the dataset and staged output.

### Independent native evidence

Run both checks with the [test dependencies](../conformance/requirements.txt)
installed.

```sh
python3 -B -m unittest conformance.test_rdf
RUSTFLAGS=-Dwarnings cargo test --locked --release -p isotrip-rdf
```

The [Python check](../conformance/test_rdf.py) builds one directional
literal inside a triple term for each syntax. PyOxigraph emits the four
[revision 1.0.0 inputs](../vectors/rdf/1.0.0/) and independently reads
the four target documents. The [Rust checks](../crates/isotrip-rdf/src/tests.rs)
read each input and bind the actual output to those target bytes. The
byte match identifies the tested artifacts only. Both checks reject
malformed directions and distinguish a changed direction in each syntax.

Rust parsing and writing share [PurRDF](https://github.com/Blackcat-Informatics/purrdf/blob/3eecdb7b8ef53205e08354b0dac9ddb4c23539df/crates/rdf/README.md).
The Python observer shares the fixtures only. Empty graphs, cross-graph
blanks, nested terms, view selection, capture and resource refusals have
Rust evidence. These checks cover individual adapters. They supply no
independent verification of an operation report.
