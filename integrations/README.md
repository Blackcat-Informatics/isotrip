<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# RDF and ontology integration

## Logical units

Use [`Unit`](../crates/isotrip-model/src/unit.rs) for the explicit and
expanded views in [Profile U](../spec/fidelity/isotrip-fidelity-0.3.md).
An asset carries an exact media string, a profile octet and the original
bytes. Profiles 00 through 03 cover opaque bytes, ordered JSON, rectangular
CSV and UTF-8 lines. Profile 04 binds an earlier JSON or CSV source to
an [exact declaration](../spec/datatypes/README.md). Each binding adds
five statements to its own graph. Validation checks all bindings even
when the caller only requests the explicit view.

Use `UnitOptions` to require independent schema pins by source key and
set numeric and depth limits. Passing `Limits` alone selects default
type limits without an external pin. Keep the source commitment separate.
The model divides no text into lines itself. A caller that admits a unit
with a source of profile 03 supplies the operation in `UnitOptions.lines`,
for example an `isotrip_convert::LineReader` over the plan of a definition
of lines. Without it the source is refused as a missing operation, which
`Limits` alone never supplies. The ceilings of the operation are the input
bounds of the unit: its octets, and its items for the count of lines.
After admission, `Unit::typed(1)` selects the checked value for the first
source if bound. Use `gpd::Engine::write_view` to serialize it and
`Unit::from_typed` to construct a new JSON source and binding. Recover
exact original bytes from the original assets or a verified complement.

- Use `Unit::validate` to check the sources and graph names without
  assembling a combined view. Use `Unit::attach` to build both views.
  A protected name conflicts even if its graph is empty.
- Use `Unit::lift` for an asserted expansion. It regenerates the exact
  graph names and assertions and removes only verified graphs. An overlay
  can quote generated triples and use their identifiers in other graphs.
- Keep one builder per imported unit. Call `intern_unit_blank` with the
  same positive key across dictionary resets. Use `merge_expanded` to
  give each import a fresh scope and reject incompatible witnesses
  at the same path.
- Use `asset(1)` for the first witness. Compare `source` for byte equality,
  the whole asset to include profile and media, or `units_equal` to check
  every slot in order and compare the explicit datasets.

Admission charges each asset, generated assertion, input term, declaration
and RDF row against the item limit. The byte limit covers media, source
and the input RDF payload. Unit comparison charges both asset lists before
spending the remaining allowance on dataset comparison.

## Dataset comparison

The Rust comparator uses PurRDF's
[dataset types and view interface](https://github.com/Blackcat-Informatics/purrdf/blob/3eecdb7b8ef53205e08354b0dac9ddb4c23539df/crates/rdf-core/README.md).
Pass two stable, complete views to [`datasets_equal`](../crates/isotrip-model/src/lib.rs)
for [Profile U §U.2](../spec/fidelity/isotrip-fidelity-0.3.md). Give independent
imports fresh blank scopes before combining them in a view.

The comparator copies named graph declarations and folds ordinary,
reifier and annotation rows into one assertion set per input. It prefixes
every non-language datatype in these private copies so that composite
literal text stays opaque. PurRDF labels blanks consistently across graph
names, ordinary terms and nested triple terms. Compare the complete
canonical line sequences. Empty named graphs have a line but no N-Quads
spelling. Neither copy escapes.

Set limits for the combined visits, UTF-8 bytes, canonical line weight
and labelling credit across both views. Count each graph declaration, row and term visit,
including nested terms and datatype IRIs. Charge repeated text each time.
These logical bounds exclude provider I/O and physical memory. Set backend
limits separately. A failed read, cancellation or refusal yields an error.
Only a completed comparison can establish inequality.

## Acceptance at the RDF boundary

Compare resident and archive-backed reads on empty graphs, shared blank
nodes, an unasserted triple term, multiple reifiers, literal direction
and distinct lexical spellings. Verify generated graph ownership against
the complete source projection. Numeric joins over a validated archive
must agree with term-based joins under the same graph selection.

[PurRDF state identity](https://github.com/Blackcat-Informatics/purrdf/blob/3eecdb7b8ef53205e08354b0dac9ddb4c23539df/docs/DATASET-STATE-DIGEST.md)
can distinguish internal roles beyond the dataset equality of Profile U.
Require a separate mapping and checks before promising that stronger return.

## Interpretation and transport

Use the [GMEOW correspondence laws](https://github.com/Blackcat-Informatics/gmeow-ontology/blob/9ae49a55d843d7b51b9352b6d84b7033316392f0/slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md)
to distinguish source recovery with a complement from updating a prior
state. Keep evidence scoped to the exercised law and inputs. A profile
can travel separately from its execution engine.

When packaging a unit through another transport, verify the outer delivery
and the inner unit independently. See the [proposal](../spec/isotrip-proposal-0.3.md)
for the GTS example.

## Document conversion

`isotrip::convert::Engine` accepts a frozen RDF dataset, an existing
`Unit`, or document bytes. The standalone `isotrip-convert` package
exposes the same API. `Engine::value` admits Rust values implementing
`isotrip_value::Encode`. Derive `isotrip_value::Model` for records and
select an installed or supplied tree registration through
`Engine::endpoint`. Its write plan must have a matching reader.
Use `Engine::convert_value` to select the initial codec from the target
and return a product with its loss ledger. Other targets use a JSON cover.
The selected tree binding projects a flat object or a sequence of objects
with the same ordered, unique keys to named records. The selected matrix
writer emits the header and cells. A tree without a record projection
uses the RDF assertion view. A text matrix asset retains the fixed grammar
of Profile 02.

The `transcode` host operation accepts `from`, `to` and a lowercase
hexadecimal `source`. Optional `roots` and `store` members declare the
bindings of a typed file, as the
[typed file contract](../docs/capabilities/README.md#typed-files)
describes. The file CLI uses the same operation on raw bytes and
declares no binding. The receiver checks the source length before
selecting a route. The default input ceiling is 1 MiB for every format.
Set `authority.limits.Input` in a command or pass `--limit Input=COUNT`
to the file CLI to change the ceiling in bytes.
Run these examples from the repository root with fresh output paths.

```sh
cargo run --manifest-path bindings/Cargo.toml -p isotrip-cli -- convert trig csv+sidecar data.trig data.csv losses.json
cargo run --manifest-path bindings/Cargo.toml -p isotrip-cli -- convert parquet csv.gz data.parquet data.csv.gz losses.trig
cargo run --manifest-path bindings/Cargo.toml -p isotrip-cli -- convert bytes bytes.gz input.bin output.bin.gz
```

| Target suffix | Primary and recovery |
| --- | --- |
| `+useful` or absent | Return a checked projection and report its losses. |
| `+strict` | Refuse a projection with any realized loss. |
| `+sidecar` | Include a checked source archive when the projection loses information. |
| `+archive` | Include the archive even for exact projections. |

Append `.gz` once per gzip layer before the tradeoff suffix. The suffix
of any other registered definition of opaque octets names a layer in the
same way, and `.bytes` names one that changes no octet. A witness
uses the output path with `.itp` appended. The CLI prints a summary on
stderr. The optional last argument names a JSON ledger or a TriG report
in the interchange vocabulary, both defined by the
[conversion report contract](../docs/capabilities/README.md#conversion-reports).
Every successful operation returns a ledger, including exact conversions.
Each step records the permitted losses, the prediction, the observed
occurrences and the occurrences remaining after recovery.

Opaque octets and every layer run from definitions that the registry
selects by name: `bytes`, `gzip` and its spelling `gz`. Each reads and writes
under the ceilings of the request. The command line starts at 1 MiB for
`Input`, `Decoded` and `Product`. Raise a ceiling with `--limit Quantity=COUNT`
once per quantity, or with the member `limits` of the action `format` and of
`authority` in the command `transcode`, which maps a quantity name to a
canonical decimal string. A cut or damaged member is refused with `E_TYPE`,
a ceiling with `E_LIMIT`, a feature that the definition excludes with
`E_EXCLUDED` and an operation that the registry lacks with `E_CAPABILITY`.
A host that links its own registry with `isotrip::physical` joins
`isotrip_octets::registry()` first, or these names answer `E_CAPABILITY`.
A definition of lines that a request supplies in `authority.storage` is
read by `transcode` from an `itp` archive, under the bounds of the unit
that `portable_limits()` states. The file routes run the installed
definition. The [format exchange guide](../examples/format-exchange.md)
shows how to supply a definition.

A conversion is refused when its observation exceeds its contract, its
prediction or its policy, or when the target cannot hold the selection. A
refused conversion has no primary and no witness. The `transcode` reply
then has the status `refused`, an `error` object and the `ledger` of the
refusal:

| Member of `error` | Content |
| --- | --- |
| `code` | `E_LOSS` or `E_EVIDENCE`. |
| `loss` | The refused loss code, or the name of what the target lacks. |
| `step` | The ordinal of the refused step in the ledger. |
| `occurrence` | The first offending occurrence. |
| `reason` | What was refused. |
| `record`, `offset` | `null`, because a refusal has no byte position. |

The `ledger` is the refused JSON report: the evidence gathered before the
refusal, the refused step included. Given a ledger path, the CLI writes the
refused report in the form that the path names and then exits with the
failure, which it prints as one line with the code, the reason, the loss,
the step and the occurrence. The reason, the loss and the occurrence each
show at most 160 characters, with control characters written as escapes
and an ellipsis in place of the rest, so a long or odd column name cannot
lengthen or break the line. The ledger keeps the exact text. When the
ledger cannot be written, that line also names the reason. A request
whose `roots` and `store` are refused before the conversion replies with
the status `error` and the code that the
[typed file contract](../docs/capabilities/README.md#typed-files) gives
the refusal. An unavailable physical direction returns `E_CAPABILITY`.
Physical failures keep their specific codes, including `E_TYPE` for
malformed data, `E_EXCLUDED` for an excluded feature and `E_LIMIT` for
an exhausted allowance. A conversion that fails in an operation of
octets or of lines replies with the code of that failure, as the
paragraph on opaque octets states. Other conversion errors, including
unknown routes, return `E_ROUTE`.

A reply holds at most 64 MiB. A conversion whose
[report](../docs/capabilities/README.md#report-size) does not fit replies
with the code `E_LIMIT`. A refusal whose evidence does not fit still
replies with its `error` and the status `refused`, and its `ledger` is
`null`.

For RDF 1.2 select an endpoint from the advertised
[dataset definitions](../spec/formats/README.md#dataset-documents).
The ordinary CSV and JSON
exports produce one record per distinct assertion, including reifier and
annotation assertions. Each record names the graph, subject, predicate
and readable object. Empty graphs have no record. `Engine::mapped`
instead takes an ordered target field declaration and a `Resolution`.
Each field reads its bound predicate, or else the predicate equal to its
property. A selected inference resolves the remaining fields, and the
[field mapping contract](../docs/capabilities/README.md#field-mappings)
states its limits. Ambiguous matches and repeated field values fail.
Use `recover_mapped` with the same declarations to verify recovery. To run
one mapping over many inputs, prepare it once with `Engine::prepare` and
run the plan with `Engine::execute` for each input, as the
[prepared mapping contract](../docs/capabilities/README.md#prepared-mappings)
states.

A host that lowers and authenticates its own mapping program supplies the
selected bindings and lets isotrip evaluate them. Make the engine with
`Engine::shared`, so that its cancellation reaches the evaluator, fill in
one `SuppliedBinding` for each selected binding, and prepare them once:

```rust
let stop = Arc::new(Cancellation::default());
let engine = Engine::shared(&stop);
let binding = SuppliedBinding {
    id: "title".into(),
    order: 1,
    source: "SELECT ?s ?t WHERE { ?s <urn:title> ?t }".into(),
    base: None,
    template: "CONSTRUCT { ?s <urn:title> ?t }".into(),
    terms: RecordTerms::default(),
    selected: vec![Selected {
        field: "title".into(),
        subject: "s".into(),
        value: "t".into(),
    }],
    drops: vec![],
    residue: vec![],
    proofs: vec![],
    diagnostics: vec![],
};
let plan = engine.prepare_supplied(&Supplied {
    bindings: &[binding],
    schema: &Schema::of(unit.expanded()),
    selection: View::Expanded,
    dependencies: &[],
    target: &Format::matrix().into(),
    preset: Preset::Useful,
    limits: portable_limits().0,
    ceilings: QueryLimits { fuel: 1_000_000, answers: 10_000, cells: 1_000_000 },
    flow: Flow::Forward,
})?;
let execution = engine.execute(&plan, &Carrier::unit(&unit, View::Expanded), Preset::Useful)?;
```

isotrip needs no solver for this path. To write Parquet or Arrow, make the
engine with `isotrip::shared_engine(&stop, limits)` and declare the binding of the
target with `Engine::with_binding`. The
[supplied binding contract](../docs/capabilities/README.md#supplied-bindings)
lists what preparation and a run refuse.

Resolve a document endpoint with `engine.endpoint(name)`. Its registered
reader determines the structure and checks the source cover.
The `itp` route carries the source and its projection together. Matching
document exports verify the cover and recover the original bytes.
`isotrip::table::describe` reads column names, types and presence from
the physical schema. `isotrip::engine` reads and writes Parquet and Arrow
IPC. `Engine::new` has no physical function. An embedding host passes its
functions to `with_physical` and declares a binding with `with_binding`.
The [typed file contract](../docs/capabilities/README.md#typed-files)
lists the operations and refusals. The reader accepts self-contained uncompressed
PLAIN V1 and V2 data pages with the columnar binding's text, decimal, UTC and
nullable text list types. The readable view uses empty fields for
nulls and joins list values with a comma and space. The original file
remains available as the first asset. Record export verifies the cached
CSV against that file. Loss locations for nulls and lists use one-based
cell numbers in row order, excluding the header.
