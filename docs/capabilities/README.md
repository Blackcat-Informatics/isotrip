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

## Borrowed dataset views

A `Carrier` in [`isotrip-convert`](../../crates/isotrip-convert/src/carrier.rs)
lends one immutable `PurRDF` view to an export: a frozen dataset, a pack
reader, a composite or another `FallibleDatasetView`. It holds four parts
apart: the graph selection, the ordered assets, the names of the graphs
that the assets own in the expanded view, and the identifiers of the
packages that the source requires.

| Entry point | Reads | Frozen copy of the view |
| --- | --- | --- |
| `Engine::export_view` to an RDF syntax | The unit the carrier holds, otherwise the view | Only for declared assets or an `Archive` witness |
| `Engine::export_view` to another format | The frozen unit | One for each carrier |
| `Engine::mapped_view` | The frozen unit | One for each carrier |
| `Engine::freeze` | The view | One for each carrier |

A frozen copy is charged to the portable model limits and kept in the
carrier. From then on no target of the same carrier reads a row of the
view, an RDF target included. `Carrier::frozen` returns it. A carrier that declares assets is frozen
before its first target, because the assets are verified against the
view. `Engine::export` and `Engine::mapped` carry the expanded view of a
unit through the same path and never copy the unit.

Only a native RDF target fills `Product::exclusions`. It names the other
selection and, when the carrier has assets, their count. A carrier without
assets has one dataset, so the other selection holds the same data. Every
other target leaves the list empty and states its losses in the ledger.
`Product::dependencies` keeps the declared package identifiers, and the
product embeds none of those packages. Recovery replays the export under
the same selection and compares the primary bytes. The witness renumbers
blank labels, so a native RDF product whose dataset holds a blank node can
fail to recover. A product of a unit that was read from an archive recovers.

`Adapter::write` in [`isotrip-rdf`](../../crates/isotrip-rdf/src/write.rs)
takes any `FallibleDatasetView`. It admits the view, refuses graphs that the
target syntax cannot carry, stages the bytes, reopens them and compares
them with the view. It samples the status of the view before the first
read and after the comparison. When either sample has failed, it returns
`Error::Read` and no bytes. This catches a view that stops yielding rows
after a fault. A view that cannot enumerate its graph declarations, such
as a triple-only read, is refused with `ComparisonError::GraphsUnavailable`,
because an equality claim would ignore them.

A direct export builds no dataset from the view. Admission keeps one entry
for each term identifier it reaches. The comparison reads the view through
canonical labelling and charges the comparison limits as it reads. The
transient copies are the serializer's model of the view, with its own text
of every distinct term and every row, the staged bytes, the dataset
reopened from them and the labelling state of both sides: their constants
and canonical lines. The serializer reserves table capacity for every term
the view reports, including terms that no row of a selection reaches. Size
`RdfLimits` for those.

A direct export builds no dataset of the input, and its peak is still above
that of a freeze. Beside the staged output it holds three transient copies
of the text, each for a part of the export: the serializer's model, the
output read back, and the labelling state of each side of the comparison.
The [allocation probe](../../benchmarks/README.md#conversion-allocations)
packs 1,024 rows with 1,048,576 bytes of literal text. A direct `TriG`
export of that pack view peaks at 8,274,589 bytes while it reads the output
back, and a freeze of the same view peaks at 1,234,585 bytes.

### Migrate callers of the native writer

`Adapter::write` is generic, and a call with `&RdfDataset` or
`&Arc<RdfDataset>` compiles unchanged. A `match` on `isotrip_rdf::Error`
without a wildcard needs an arm for `Error::Read`. Admission charges the
terms that rows and graph declarations reach, in place of every term in
the dictionary of a frozen dataset.

## Typed resources

[`isotrip_rdf::resource`](../../crates/isotrip-rdf/src/resource.rs) reads
and writes a typed record as one resource in one RDF graph. The caller
supplies the vocabulary and the identity. A `Mapping` names the class and
one `Field` for each property: its predicate, its `Cardinality` and the
`ValueKind` of an object. A `ResourceRef` names the subject and one exact
graph.

| Entry point | Result |
| --- | --- |
| `read_resource` | The typed value and its `StatementLayer`, or no resource when the graph does not assert the class for the subject |
| `write_resource` | A new frozen dataset. A refusal publishes no dataset and changes no existing one |
| `open_resource_edit` | A `ResourceEdit` bound to the facts that it read. `ResourceEditPlan::apply` refuses when the class assertion is gone or when a field that the edit changes no longer has the facts that were read. It does not refuse a change to another field, and a plan without a change checks nothing |
| `LayoutBinding` | The canonical term of a field in an [`isotrip_value::layout`](../../crates/isotrip-value/src/layout.rs) image, and the stored value of a term |

Only ordinary assertions in the selected graph feed the fields and the RDF
list spines. A reference keeps its graph and its class, and only
`ResourceRef::follow` reads its target. Reifiers and annotations stay in
the statement layer, with the assertion state of each quoted statement. A
field of type `String`, `char`, `bool`, an integer, a float or `Bytes`
holds a canonical XSD literal, and `ModelLiteral` holds one for another
scalar of the typed model. A field holds the original term through
`NativeTerm` or `TermValue` where the lexical form, the language, the
direction, the scope of a blank node or a triple term must survive.

A type implements `ResourceModel` by hand or derives it. The derive names
the module.

```rust
#[derive(::isotrip_value::Model)]
#[model(crate = ::isotrip_value, resource = ::isotrip_rdf::resource)]
pub struct Entry {
    label: String,
}
```

A `PurRDF` shapes generator that takes the paths of the derive, the model
crate and the resource module is given the same three for the types that
it writes: `::isotrip_value::Model`, `::isotrip_value` and
`::isotrip_rdf::resource`.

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
