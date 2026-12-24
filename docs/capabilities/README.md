<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Operation contracts

The [Rust library](../../crates/isotrip/src/lib.rs) supplies the shared
operations for the [host bindings](../../bindings/README.md). The normative operation rules
live in [Core §§1–7](../../spec/fidelity/isotrip-fidelity-0.3.md) and
[binary §§1, 6–8 and 12](../../spec/protocol/isotrip-specification-0.3.md).

| Operation | Inputs and observable result |
| --- | --- |
| Discover | A build identifies its roles, routes, directions, limits and required dependencies. |
| Inspect or open | Given bytes and an access policy, disclose what was checked, what was omitted and which commitments apply. |
| Plan | Given a scope, forward and return comparisons, permitted methods, pins and budget, identify feasible candidates, unresolved conditions and [projected losses](../../spec/loss-ledger/README.md). |
| Convert | Execute the selected direction. Return a status and report with any committed primary and witnesses. |
| Recover | Use only the declared products and authorized interpretation context to reconstruct the selected object. |
| Verify | Reopen actual artifacts from a separate invocation. Check the request, input, report, products, inverse, dependencies and claimed comparisons. |
| Project, extract or repack | Name the chosen view, the exact source asset or the complete unit respectively. Check the applicable equality and disclose exclusions. |

## Document conversions

The [transcode operation](../../integrations/README.md#document-conversion)
selects a policy for a document and an ordered stack of encodings. Its
ledger uses the shared Rust occurrence registry. Each step reports primary
losses separately from losses remaining after recovery. Use the exact
operation contract below for requests with explicit comparison and
verification controls.

## Field mappings

`Engine::mapped` in [`isotrip-convert`](../../crates/isotrip-convert/src/fields.rs)
writes one CSV or JSON record per subject and graph. Columns follow the
field declaration. A repeated cell is refused. A `Resolution` says how
each field finds its source predicate.

| Resolution | A field reads | Inference |
| --- | --- | --- |
| `Resolution::default()` | The predicate equal to its property | None |
| With `bindings` | The bound predicate only. An unbound field reads its exact predicate | None |
| With `inference` | As above. A field with neither reads the single inferred candidate | At most one run per call |

The complete declaration is validated first: names, IRIs, the bound of
1024 fields, predicates and bindings, and duplicates. An exact predicate
precedes inferred candidates. Several inferred candidates without one are
ambiguous. Schema statements in a named graph do not count.

Inference is an `Inference` implementation that the caller supplies with
a schema and `InferenceLimits`. It observes the engine's cancellation. A request
that is unavailable, cancelled or incomplete returns an `InferenceError`
and no product. `Engine::recover_mapped` needs the same fields and
resolution, and runs the inference again where the export did.

Depend on [`isotrip-rdfs`](../../crates/isotrip-rdfs/src/lib.rs) for RDFS
`subPropertyOf` inference through the `PurRDF` engine. Its answer is the
closure of the statements in the default graph of the schema. RDFS entails
two kinds of inclusion that the answer lacks, and a schema that needs one
states it:

- `rdfs:isDefinedBy` below `rdfs:seeAlso`. Every inclusion that follows from
  it is present.
- Every inclusion that depends on the axioms of a container membership
  property such as `rdf:_1`, unless the schema types the property as
  `rdfs:ContainerMembershipProperty`. For an untyped property the answer
  holds only the inclusions that the schema states or that follow from
  stated ones. A predicate that only an axiom relates to a field neither
  matches the field nor makes it ambiguous.

The closure covers the schema together with every document that it
imports. An import is an `owl:imports` statement about one of these nodes:
an ontology header, a SHACL shapes graph, a node whose `owl:versionIRI`
names one of the two, or the IRI under which a document is supplied. The
schema holds a document when it holds the `owl:Ontology` header, the shapes
graph declaration or the `owl:versionIRI` of that name, and `Rdfs::import`
supplies a document under its IRI. The evaluator reads no file and no
network location. An import of a document that neither holds gives an
incomplete inference: supply the document, merge it into the schema or
remove the import. A supplied document that the schema does not import is
refused. An `owl:imports` statement about any other node is data.
The evaluator holds the cancellation token of its engine as a shared
pointer, so the engine can stop a running closure. An engine with another
token needs its own evaluator.

### Migrate callers of schema mappings

`correspond`, `mapped` and `recover_mapped` take a `Resolution` in place
of a bare schema dataset. Declarations that name source predicates exactly
pass `Resolution::default()`. Declarations that rely on the schema add
`isotrip-rdfs` and pass this value.

```rust
let stop = Arc::new(Cancellation::default());
let engine = Engine::new(&stop);
let rdfs = isotrip_rdfs::Rdfs::new(Arc::clone(&stop));
let resolution = Resolution {
    bindings: &[],
    inference: Some(Semantics {
        operation: &rdfs,
        schema,
        limits: isotrip_rdfs::LIMITS,
    }),
};
let product = engine.mapped(&unit, &resolution, &fields, &target, preset)?;
engine.recover_mapped(&product, &resolution, &fields, &target)?;
```

`correspond` takes the resolution, the source predicates, the fields and
the cancellation token.

## Typed files

Parquet and Arrow IPC files cross the
[document engine](../../crates/isotrip-convert/src/columnar.rs) as typed
rows. A host supplies each direction of each codec as a separate function
of `Physical`. `reading` and `writing` work under a declared physical
binding. `inferring` also lets a read admit a file that carries its own
schema. That schema has no semantic authority and yields no RDF dataset.
`isotrip::engine` supplies all of them, with inference for Parquet only.
`Engine::new` supplies none.

A declared physical binding is a compiled, pinned profile given to
`Engine::with_binding`. An engine holds at most one for each codec. It
fixes the schema, the authorized directions and the limits. An Arrow IPC
read always needs one. `Engine::routes` lists each supplied direction,
whether it needs a binding and the pins of the binding the engine holds.

`isotrip::transcode` takes compiled bindings. The `transcode` command
declares them in two optional members in the shapes of the profile
command: `roots` lists the pins to compile, and `store` maps each pin to
its declaration in lowercase hexadecimal. Give both or neither. A pin
that does not match its declaration, an unknown pin or a second binding
for one codec refuses the request. The `columnar` member of discovery
lists each direction of the build and whether it needs a binding, which
a command supplies through these members.

| Request | Ledger operation | Result |
| --- | --- | --- |
| The admitted file's own format | `original` | The admitted bytes, after the file is reopened and its unit compares equal |
| CSV or JSON | `projection` | Readable records of the reopened rows |
| The other typed format, or `mapped` to a typed target | `typed` | A new file under the target binding, reopened and compared row by row |

Only `original` returns the source bytes. A new typed file never claims
them, however closely its table matches. Its step records the source file
and its readable records as asset losses, each assertion of the unit's
dataset as `unmapped-assertion` and each empty graph, as a readable
projection does. The sidecar and archive presets carry the source file,
so recovery returns it byte for byte.

Between two typed formats `convert` decodes the input once and writes the
target from its rows. No CSV or JSON document stands between the two
files. The sidecar and archive presets also spell the rows as readable
records, which the archive holds beside the source file. An export of an
admitted unit to the other typed format decodes the source file again and
refuses the unit unless the decoded rows spell its readable records
exactly.

The target binding must hold the source columns exactly: the same names
in the same order, each of the same kind and, for a decimal, the same
scale. Otherwise the request returns `Refusal::Schema` with the first
column that differs. Nullability, enumeration labels and decimal
intervals are checked value by value when the target file is written.
The target binding declares the meaning of its columns. The comparison
covers count, names, order, kind and scale, and does not compare the
predicate of a column.

An archive whose source asset is a typed file returns that file through
`original` without a binding for the write direction. Converting an
archive to the other typed format needs both directions.

A readable projection records the omitted schema once. It records each
null and each list at its one-based cell number in row order, excluding
the header. A null is an empty field, and list elements are joined with
a comma and a space. JSON records keep row order.

`mapped` to a typed target reads each value as the type of its column.
The field names and their order must equal the binding's columns. An
absent value is a null in a nullable column. A decimal whose spelling
differs from its column's spelling at the declared scale is recorded at
its cell as `decimal-spelling-normalized`. Fewer fractional digits than
the scale, extra leading zeros and a negative zero each differ. A value
the type cannot hold exactly refuses the file.

The isotrip loss profile, `isotrip_ledger::isotrip_profile`, registers
`decimal-spelling-normalized` and the losses of a typed file for the
pairs `unit` to `parquet` and `unit` to `arrow`, on top of the builtin
registry. The engine checks and renders every ledger in that profile.

These requests return an error and no product:

| Request | Error |
| --- | --- |
| A direction the host does not supply | `Refusal::Unsupplied`, before any physical file is decoded. An archive source is opened first |
| A direction that needs a binding and has none | `Refusal::Unbound` |
| A binding that does not authorize the direction | `Refusal::Incompatible` |
| A second binding for one codec | `Refusal::Duplicate` |
| Mapping fields that differ from the binding's columns | `Refusal::Fields` |
| Source columns that the target binding does not hold exactly | `Refusal::Schema` with the first column that differs |
| A value the target type cannot hold | `Refusal::Value` with its column and zero-based record |
| A typed target for a unit without a typed source file and without a field mapping, such as CSV to Arrow IPC | `Refusal::Cover` |
| A pin whose declaration has another digest | `Profile::compile` refuses the binding |
| A file schema, logical value, batch or limit that the binding refuses | The physical function's error |

A route between typed files calls no `Inference`. The workspace check
refuses a reasoner or a physical codec among the dependencies of the
document engine.

Run the PyArrow observer from the repository root to check these routes
independently of the Rust codecs.

```sh
cargo build --locked --release -p isotrip --example typed_conversion
uv run --script conformance/conversion.py target/release/examples/typed_conversion
```

The [observer](../../conformance/conversion.py) writes a Parquet file and
an Arrow IPC stream with a row group or batch for each row, and a TriG
source. It reads every product with PyArrow or Python alone. It compares
the values and their order. It compares the restored Parquet file byte for
byte, and checks the operation and loss cells of each ledger.

### Migrate callers of the Parquet hook

`ParquetReader`, `ParquetCell`, `Engine::with_parquet_reader` and
`Engine::parquet_records` are removed. A host that embeds the standalone
engine builds a `Physical` with `reading`, `inferring` and `writing`
functions that return `Typed` rows, and passes it to `with_physical`.
Admit a file with `Engine::read` and a typed format. A binding given to
`with_binding` replaces the dataset previously passed to `parquet_records`.

## Decision and commit boundaries

1. Discovery lists options. The caller selects an exact route and direction.
   Filter by authority, scope, permissions and resource ceilings before
   ranking eligible plans. State the objective and candidates considered.
2. Validate the whole required input, including late bindings. Apply the
   first feasible permitted method in Core §4 order. A failed verification
   ends the attempt. Never switch modes or weaken the request implicitly.
3. Stage the output, witnesses and report. Bound expansion, comparison,
   generated statements and scratch. Honor cancellation and wait for sink
   acceptance before reusing buffers. An irreversible sink needs staging.
4. Reopen the target to check the promised native value. For reversible
   claims, reconstruct first and use the original only as a comparator.
   Commit once after validation and sink acceptance. Keep reports outside
   the unit.

## Failure is observable

Refusal precedes provisional delivery. An abort invalidates provisional
results. A partial inspection lists verified scope and omissions. End of
input, cancellation and commit are distinct events. A late schema error
after rows have reached a provisional sink must leave no committed unit.

For a composed operation, verify the joins, step order, outer permissions,
delivered witnesses and both endpoint comparisons. A step that only copies
the intermediate bytes cannot undo an earlier loss. See the
[CSV exchange](../../examples/csv.md) for a concrete refusal.

## Calling the engine

Use `Context::portable` with a fresh cancellation token, a local prior
store, permitted methods and loss waivers. Narrow the public limits
before use. Calls return owned results. Keep each document byte for byte.
Stage the whole result before publishing it to another process. A caller
must discard an unsuccessful write.

The [byte interface](../../crates/isotrip/src/command.rs) takes one UTF-8
JSON object. Begin with `{"op":"discover"}`. Each route entry lists the
route, source and target tokens in that order. Use the exact edition 0.3
request as `control`. Encode it, the source and each separate artifact as
lowercase hexadecimal. An empty file is `""`. An absent product is null.

The `profile` member of discovery describes the separate
[profile exchange commands](../../examples/profile-exchange.md). Use
`op` equal to `profile` with their own contract, pins and permissions.

For the operations in the table below, set `methods` and `waivers` in
the command from local policy. For example, allow `["residual"]` and
`[]` for the [CSV case](../../examples/csv.md). Commands are trusted
host inputs. Never let a remote request set receiver permissions.
Optional `priors` maps approved package digests to hex bytes. Supply
the corresponding identifiers in the control. No digest triggers a fetch.

| Operation | Required documents | Result |
| --- | --- | --- |
| `inspect` | `control`, file `source` | Complete file admission, commitment, counts, assets, dependencies and type checks |
| `plan` | `control`, `source` | `contract`, `projection`, selected method or refusal |
| `convert` | `control`, `source` | `contract`, `projection`, `realization`, `report`, `primary`, `witness` |
| `recover` | `control`, `report`, `primary`, `witness` | Selected return value in `source` |
| `verify` | `control`, `source` and all six conversion results | Verified commitment or verified refusal |
| `compose` | Outer `control`, initial `source`, ordered `steps` | Conversion results and bound `triples` |
| `verifychain` | Initial `source`, `outer`, `steps`, `triples` | Verified composition |

Each step and `outer` contains `control` and the six conversion results.
Use `parameters.via` on the outer control. Supply either consecutive unit
repacks or alternating CSV and JSON matrix operations ending in JSON.
Only the first matrix conversion may require a witness or waive spelling.
Later steps require intrinsic return. Check the outer comparisons again
with a direct inverse. Recovery alone cannot establish the step history.

## Direction and evidence

Use the [binary file routes](../../spec/protocol/isotrip-specification-0.3.md)
and [native mappings](../../spec/fidelity/isotrip-fidelity-0.3.md).
A copy preserves the entire encoding. New binary products are self-contained.
Extraction returns just the selected asset. Typed export returns a checked
tree and recovers a new JSON representative with its binding. Native RDF
export returns the selected dataset in the target syntax. Import captures
source bytes only when requested. Never infer a base or an alternate mode.

Use `matrix-arrow` between `json-matrix` and `arrow-matrix-1` in either
direction. Request `document` scope, `view` for both comparisons and
intrinsic return. The [string matrix](../../adapters/columnar.md) retains
the sequence of cells across batch boundaries, including empty strings.

For `csv-matrix-1`, account for each cell and spelling gap under
[ledger §4](../../spec/loss-ledger/README.md). For the other operations
the single required feature has the comparator's name. It covers the
complete selection, including declared types for typed equality. Refuse
any in-scope gap. The control fixes the direction. Only CSV spelling
admits a waiver. Recompute the ledger from reopened products. Bind hashes
to the supplied serialization even when the JSON values compare equal.

The portable preset limits each document to 8 MiB, each JSON value count
to 250,000 and nesting to 64. The host command and reply each have a
64 MiB ceiling. Use the [preset](../../crates/isotrip/src/operations.rs)
for stage-specific limits. A precommit refusal retains evidence without
products. Unbound errors have status `error`, code, record and offset.

Run `cargo test --locked --release -p isotrip` for exact reports, composition,
recovery and negative controls. Run the cross-read exercise from the root
with Node 24 or later and Python assertions enabled.

```sh
cargo build --locked --release -p isotrip --example operation
uv run --no-project --with zstandard==0.25.0 --with pyarrow==27.0.0 --with-requirements conformance/requirements.txt python -B conformance/exchange.py target/release/examples/operation
```

The [observer](../../conformance/exchange.py) runs the release example
and uses a fresh process for each operation. The producer and verifier
share Rust implementations. PyArrow checks both matrix directions,
Python checks CSV and JSON values, PyOxigraph
checks native RDF and the frozen Node reader checks the file products.
The frozen Python writer frames the typed CSV and binding as a Stream.
The runner requires each advertised pair, a successful return for
reversible commits and refusal of a changed primary. Negative cases
exercise wrong scope, malformed syntax, graph loss and mode constraints.

## Measured exchange coverage

The release build of `isotrip` 0.1.0 ran on x86_64 Linux with rustc
1.103.0-nightly, Python 3.13.12 and Node 27.0.0-alpha.0.4.0. The
edition 0.3 cases use the portable preset above. The
[profile cases](../../examples/profile-exchange.md) use the separate
profile ceilings, PyArrow 27.0.0 and RDFLib 7.2.1.

| Conversion cases | Discovered, applicable and attempted | Committed | Expected refusal |
| --- | ---: | ---: | ---: |
| Core and native routes, including binary B18 | 98 | 83 | 15 |
| Profiled Arrow IPC and Parquet | 2 | 2 | 0 |
| Climate CSV projection | 3 | 2 | 1 |

All 78 directed Core and native pairs had a successful exchange. Cases
include different return methods for the same pair. Each verified commit
also had a separate negative verification with a changed primary. Both
climate returns rejected a missing witness. The climate refusal required
the observation method in the primary. No cases failed, exhausted their
budget or were skipped. The counts exclude negative verification calls,
unit tests and host parity checks.
