<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

<p align="center">
  <a href="./docs/social-preview.png">
    <img src="./docs/isotrip-logo.svg" alt="isotrip sharing card — a black cat holds two files linked by round-trip arrows" width="128" height="128">
  </a>
</p>

<h1 align="center">isotrip</h1>

**What survives a change of format?** isotrip lets a sender specify what
a conversion must preserve and a receiver check the result. Its binary
protocol carries RDF datasets, original files, or both.

For example, a JSON table can preserve every cell of a CSV file while losing
its quoting and line endings. The [native conversion example](reference/isotrip-0.3/examples/)
shows how to recover those bytes and when to refuse a conversion.

**Edition 0.3 is a working draft.** This repository contains specifications
and a reference kit for trusted test inputs. The Rust libraries implement
[Profile U logical units and dataset equality](integrations/README.md),
[typed interchange](spec/datatypes/README.md),
[semantic profile compilation and RDF recovery](profiles/README.md#run-the-compiler),
[Arrow IPC and Parquet](adapters/columnar.md) and
[complete binary files](crates/README.md#complete-binary-files).
Use the [operation library](docs/capabilities/README.md#calling-the-engine)
to plan a conversion, inspect losses and verify the delivered artifacts.

Use [document conversion](integrations/README.md#document-conversion)
to convert Rust values, RDF and files, choose a loss policy, or apply
gzip. Each successful conversion returns a ledger. For example,
`csv.gz+sidecar` requests a readable compressed CSV and a recovery
archive when information would otherwise be lost.

The typed model and its derive also serve a program that uses no RDF, such
as one that reads its settings from a TOML file into a derived structure.
The [foundations](docs/architecture/README.md#foundations) state how far
its dependencies are free of RDF today.

## Explore specifications

[Publish a specification](examples/format-spec/README.md) with Rust and
open the result in the standalone explorer. Use the [Blood library](blood/README.md)
to build a custom reader with the same search, byte ranges, references and
comparisons. The [publication contract](spec/formats/publication.md) keeps
these reading tools independent of the conversion engine.

## Explore the design

The design extends the draft toward computable profiles. A publisher can
describe what a field means, how to interpret it and which distinctions a
reader must preserve. The [CLI, Python, JavaScript and C packages](bindings/README.md)
expose the same Rust operations.

| Question | Start here |
| --- | --- |
| How do I build and compare the host packages? | [Binding installation and parity checks](bindings/README.md#build-and-install) |
| How do I rehearse and publish packages? | [Package releases](docs/releases.md) |
| Which native RDF documents can I exchange? | [RDF adapters](adapters/README.md#native-rdf-12) |
| How do logical values relate to physical storage? | [Architecture](docs/architecture/README.md) |
| What can a format publisher specify? | [Profile design](spec/profiles/README.md) and [publication](profiles/README.md) |
| How can a reader tell a measurement from an estimate? | [Climate example](examples/climate.md) and [carrier exchange](examples/profile-exchange.md) |
| What could be lost, and what was actually lost? | [Loss ledgers](spec/loss-ledger/README.md) and [CSV example](examples/csv.md) |
| What evidence supports an implementation claim? | [Conformance](spec/conformance/README.md) |
| Where does a change belong? | [Repository map](docs/architecture/README.md#repository-map) |

## Read the drafts

| Start here | What it covers |
| --- | --- |
| [Binary protocol](spec/protocol/isotrip-specification-0.3.md) | File layout, datagrams, validation and limits |
| [Interchange and fidelity contract](spec/fidelity/isotrip-fidelity-0.3.md) | Value recovery, conversion requests and reports |
| [Proposal](spec/isotrip-proposal-0.3.md) | Design rationale, measurements and planned adapters |

The first two documents define the requirements. The proposal is informative.
The [specification index](spec/README.md) distinguishes current requirements
from design work. The [reference kit](reference/README.md) preserves the
examples and the exact drafts used to produce them.

## Build and check the Rust library

Use rustup with the repository toolchain, Git, Make, Python 3.11 or later
and cargo-deny. Install the [independent observers](conformance/README.md)
in an active Python virtual environment for Census and the test gate. The local
commit hook also requires the Stage commands `text-check` and `prose-check`
on the search path.

```sh
git config core.hooksPath .githooks
cargo install cargo-raf-census --locked --version '=0.12.0'
python3 -m pip install --only-binary=:all: -r conformance/requirements.txt
make build
make check
make test
```

`make policy` and the commit hook import the pinned observers, so they need the
requirements above installed in the Python that runs them. A host without an
active virtual environment must install them into one and put its `bin`
directory first on `PATH`. `make census` requires the gate's pinned Census
release, which `tools/census.py` names; a different installed release fails.

Dependency guidance is reviewed in each workspace's `raf-skills.ttl`. Trusted
setup installs the approved copies for both clients with the same Census
release that `make census` pins, which provides `discovery-skills`.
Run `cargo raf-census discovery-skills --sync` in the root, `bindings` and
`conformance/identity` workspaces, passing a `--local` grant for each
path-dependent isotrip crate that the workspace uses. The copies under
`.agents/skills` and `.claude/skills` are generated and untracked. Each
workspace currently approves no skill, so setup installs only `raf-discovery`.

`make build` builds the release libraries. The hook runs `make precommit`
for staged prose, workspace policy, outside packages, formatting, dependency
sources and Census with production Clippy. `make check` adds all-target Clippy and a WebAssembly
compile check. That check, `make wasm`, covers the root workspace for
`wasm32-unknown-unknown`: every package but `isotrip-derive`, whose
procedural macros Cargo compiles for the host. Formatting and all-target Clippy cover the root workspace and the
`bindings` workspace. Hosted CI runs the portable checks, the tests and the
three limits with `make portable test limits`.
Its `minimum` job builds every package with the minimum supported Rust
version, which the three workspace manifests declare as `rust-version`.
Its `plan` job reads the paths that a pull request changes with
`python3 -B tools/plan.py`. A pull request that changes only Markdown that
no job reads builds nothing, and the `result` job reports the outcome of
every run. A push to `main` runs every job.
`make test` runs release tests, including the [dataset, datatype and wire cases](vectors/README.md)
and, through `sh bindings/test.sh`, the Rust tests of the C interface and the command.
Use `make conformance` for the dataset observers, wire fixture checks and
columnar cross-read.
For the Rust observer without the Python dependency, run
`python3 -B conformance/run.py --observer rust`.
`make allocations` compares the allocation probe with the
[stated figures](benchmarks/README.md#conversion-allocations). It is a
measurement: no hook, gate or hosted job runs it, and a release runs it
first. `make limits` runs the three [probes](benchmarks/README.md#limits-of-the-taken-suites)
that hold limits of the suites taken from PurRDF. The hosted `check` job runs it
after the tests, and the commit hook does not.

### Outside packages

An outside package belongs to none of PurRDF, thin-rust, EntailKit, GMEOW
Ontology and isotrip. [`deny.toml`](deny.toml) names every outside package
that `Cargo.lock`, `bindings/Cargo.lock` and
`conformance/identity/Cargo.lock` may hold. The entries are the `features`
list of `[bans]`. `make policy` runs the gate, and this command runs it
alone:

```sh
python3 -B tools/check.py outside
```

The gate reads the three lockfiles and, from the workspace manifests, the
name and version of each member. It reads no dependency table of a manifest.
It needs no network and no build. It checks all three workspaces.
`make policy` also runs `cargo deny --locked check bans sources` on the root
workspace and on `bindings`, but not on `conformance/identity`. The gate
fails on:

- an outside package without an entry, a path or Git package that has the
  name of one of ours included, and an entry that no lockfile holds;
- a member of a workspace that depends directly on an outside package, in a
  normal, build or development dependency, whose entry does not name the
  member under `chosen by`;
- a member under `chosen by`, or a package under `brought by`, that depends
  on the package in no lockfile, and a package under `brought by` that is
  not an outside package with an entry of the same mark;
- a `through` clause that differs from the set that the lockfiles give;
- a mark other than the three, an `inherited` entry with a `chosen by`
  clause or without a `through` clause, an entry marked `approved` or
  `due for removal` with neither a `chosen by` nor a `brought by` clause, and
  an entry with a key other than `crate` and `reason`;
- a dependency in a lockfile that names no one package of that lockfile.

Each failure names the lockfile or the entry and the package, and ends with
what to do. For a package without an entry it also gives the chain of
dependencies that brings it. The
[architecture](docs/architecture/README.md#every-outside-crate-needs-approval)
states the rule, how the gate recognizes our own packages and where that
recognition stops.

The reason of an entry has one form, with the clauses that hold and in this
order:

```text
MARK: chosen by NAME, NAME; brought by NAME, NAME; through NAME, NAME
```

`MARK` is `approved`, `due for removal` or `inherited`. Only `pyo3` and
`wasm-bindgen`, with the packages that they bring, are `approved`, and only
for `isotrip-python` and `isotrip-wasm`. An entry marked `due for removal` or
`inherited` is no approval. `chosen by` names the members that depend on the
package directly, `brought by` names outside packages with the same mark
that depend on it directly and need not name every one, and `through` names
our own published crates that bring it by a path of outside packages. The
architecture document defines the marks and the clauses.

A dependency that a manifest of `bindings` or of `conformance/identity` adds
is seen when its lockfile is updated, because the gate reads no dependency
table. In the root workspace, `make policy` refuses a manifest whose lockfile
is out of date, because `cargo tree --locked` in the workspace check and
`cargo deny --locked` fail on it.

A package enters the list in the pull request that adds it to a lockfile.
Add one entry with its name and its reason, and state the approval of the
package in the pull request. A member that takes a direct dependency on a
package that is already listed needs the same approval, and its name joins
`chosen by` in the entry. A package leaves the list in the change that
removes it from the last lockfile, and a name leaves a clause in the change
that removes the dependency or the package: the gate fails until the entry is
true again.

### Format register

A format is a definition, and code names no format. The
[format register](docs/architecture/format-register/README.md) lists the
places that break the rule and states what its search does not find. Its
first lines give the count. `make policy` runs the guard, and this command
runs it alone:

```sh
python3 -B tools/check.py formats
```

The guard needs no network and no build. It fails on:

- a format name in scanned code that no name row counts, a name row whose
  count differs from the code, and a count above the baseline;
- a row whose anchor does not occur in its file as often as the row states;
- a `baseline.toml` that does not hold exactly the rows and the name rows
  of the register with their states, paths, anchors and counts, or whose
  SHA-256 differs from `BASELINE_SHA256` in `tools/formats.py`;
- a baseline that holds a row, a name row or a count that the baseline of
  `HEAD` does not hold, or a bypass that was an annotation there, unless
  the file of that place is byte for byte as `HEAD` holds it;
- a row whose state changed in another way, unless a bypass came to run
  from a definition;
- a row with the state `definition` that names no behaviour case with the
  state `met`, and a row in another state that names a case;
- a row that left the register, or that names another place, while the
  text of its earlier anchor stands in the file that it named;
- a `scope.toml` that reads less than the one of `HEAD`;
- a generated `README.md` of the register that differs from its rows.

A change removes the rows of the path that it replaces and adds none for
code that it adds or alters. A place that the register missed gets its row
in a change that leaves the file of the place untouched. A row on an
operation that a declaration now selects takes the state `definition` and
names its behaviour case in `case`.
`python3 -B tools/formats.py since REVISION` prints each such row, and the
pull request lists it. After
a change of rows, run `python3 -B tools/formats.py names`,
`python3 -B tools/formats.py baseline --replace` and
`python3 -B tools/formats.py document`, and set `BASELINE_SHA256` to the
digest that the second command prints. The hosted `plan` job runs
`python3 -B tools/formats.py since REVISION`. The revision is the base of a
pull request, or the head that `main` had before a push.

`make test` also runs `python3 -B tools/behaviour.py` on the built command.
It supplies two definitions for the same Parquet file. The wide definition
must produce the expected delimited bytes and verify the inverse. The
narrow definition must refuse the version 2 page and identify the
definition. PyArrow and the standard library check both typed directions
and the delimited projections. A fresh catalog registers an independently
framed stream and changes the climate projection on the same binary.
The climate case checks the ledger and both recovery methods. Two definitions
of gzip members decide whether a file of two members converts, and two
definitions of lines decide whether an archive whose last line has no
separator is admitted. One case runs the `prepared_mapping` example of the
`isotrip` package. To run the script alone, first
build that example with
`cargo build --locked --release -p isotrip --example prepared_mapping`
and the command with `cargo build --locked --release -p isotrip-cli` in
`bindings/`. Set `CARGO_TARGET_DIR` to one absolute path for both builds and
for the script. The script needs `pyarrow`. The [public example](examples/format-exchange.md) shows how
to publish and supply the definitions.

### Duplicate code

The census compares what each package ships. `make census` reads copies of
the workspace in which each package holds what its manifest puts in its
package: an entry that `exclude` names is absent. The `tests` and `examples`
directories of the root packages are therefore outside the census. The
comparison of local function bodies reads test code inside `src`, and the
comparison with PurRDF reads no unit test. A target that a manifest declares
in a directory that it leaves out is an empty file in the copy, so each
manifest keeps its bytes. A manifest with `include` fails the check, because
Cargo then ignores `exclude`. `conformance/identity` holds tests only and is
in no copy.

`make census` runs RAF's detector tests, captures production Clippy evidence
in the workspace and checks a copy of the root workspace and of `bindings`
against the [helper ledger](helpers-ledger.ttl). RAF accepts the evidence
for the copy while the manifests, the lockfile, the configuration and every
production source keep their bytes. The minimum is one token. Each module
path must stay inside its package. The [local record](census-debt.ttl)
tracks duplicate function bodies and forwarding wrappers. The ledger leaves
the library and binary code of the separate host bindings out of these
groups.

The gate also checks for fragments copied into larger functions within
and between the shipped `isotrip-core` and `isotrip-radio` libraries.
Their [embedded debt record](tools/census-embedded-debt.ttl) allows no
copies. RAF's embedded scanner requires proof of every lexical binding.
Conditional modules, unexpanded macros and ambiguous imports prevent a
complete fragment check for the remaining packages. Their whole functions,
forwarding wrappers and shared constants stay in scope.

The gate also compares every shipping package with every direct, development
and transitive `purrdf-*` library in the root lockfile. Cargo resolves the
features. A temporary manifest gives RAF direct access to each locked archive
for checksum verification and requests each library with exactly those
features. Batches keep the index under RAF's memory limit.
No audit dependency enters a shipped package.

The [reference record](purrdf-copies.tsv) identifies each matching source
file, local symbol, normalized fingerprint or shared integer, and provider
symbol. Repeated rows count separately. Matches include small getters and
the ledger and model implementations shared during the PurRDF cutover.
Use the provider's API for new work. New matches fail even if another match
disappears. A match that moves with its code is not new. It keeps its
fingerprint or integer and its provider symbol, and its earlier file and
local symbol hold one occurrence fewer. After removing or moving copies, run
`make census-shrink` and review the changed rows. Missing records and
missing providers fail the check.

### thin-rust libraries

`isotrip-ledger` reports and inspects its errors through `thin-rust-error`,
and no other package uses it directly. `isotrip-value` computes its schema
and physical layout pins with `thin-rust-blake3`. It uses `thin-rust-frame`
for the domains and fields of the pins and for the eight-byte length in
`Framing::LengthPrefixed` streams. JSON, Markdown, MIME, Org, TOML and YAML
use the same framing library for their identities. The SHA-2 digests that isotrip
computes itself come from `thin-rust-sha2`, and the hexadecimal text that
it renders and reads itself comes from `thin-rust-hex`. The gzip layer of
a conversion endpoint, in `isotrip-octets`, comes from `thin-rust-deflate`.
The strict base64 of GPD octets and of MIME transfer bodies and encoded
words comes from `thin-rust-base64`. `isotrip-tree` decodes the escapes of
JSON strings with `thin-rust-json`, on an account of `thin-rust-allocation`.
The content digest
of the RDF model is `purrdf_core::ContentDigest`, and PurRDF computes it
and its hexadecimal text. One decode in `isotrip-mime` uses
`purrdf_hash::hex`, because `TransferFailure` holds its error as a cause.
[`deny.toml`](deny.toml) bans `anyhow`, `eyre`, `miette`, `snafu` and
`thiserror`, and `cargo deny --locked check bans sources` enforces the ban.
The ban covers the root workspace and `bindings`; `conformance/identity`
is outside it.

`make census` also compares the root workspace with every `thin-rust-*`
library in the root lockfile. The comparison covers the hash and framing
libraries, the JSON and allocation libraries,
`thin-rust-alloc-probe`, which only tests and examples use,
`thin-rust-crc32`, which enters only through `thin-rust-deflate`, and
`thin-rust-byte-search`, which enters only through `thin-rust-json`.
RAF seals the whole family, so the audit
manifest gives it each locked archive. Cargo resolves the features, and the
audit manifest requests exactly those. A body of seven tokens or more that
equals a `thin-rust-*` body fails the check, and no record holds it. So
does a forwarding wrapper whose wrapper print equals that of a
`thin-rust-*` wrapper. RAF gives a wrapper print only to a body that is one
call without `self` and has 6 to 29 tokens. Other shorter bodies, such as a
one-line field accessor or one call on `self`, pass, because no shared
function can replace them. A shared large integer fails at any size. The
PurRDF comparison and the local record keep the one-token minimum.

The [thin-rust rules](tools/census-thin-rust.ttl) give each `thin-rust-*`
library that member code uses one enforced job. The check fails when the jobs
and those libraries differ. The `thin-rust-allocation`, `thin-rust-base64`,
`thin-rust-blake3`, `thin-rust-deflate`, `thin-rust-delimited`,
`thin-rust-fixed-hash`,
`thin-rust-frame`, `thin-rust-hex`, `thin-rust-json` and `thin-rust-sha2`
jobs hold no forbidding pattern. The `thin-rust-error` job forbids paths into the banned
packages. It also forbids a second inspection
trait, recognized as a
trait method without a body whose parameters are `&self` or `&'a self` and
one `&mut dyn` visitor whose one generic argument is a lifetime. The visitor
is named by one, two or three path segments with no leading `::`, the
parameter list may end with the comma that `rustfmt` adds when it wraps the
signature, and the semicolon follows the parameter list. A forbidden match
fails the check, and no record holds it. A match outside a function body,
such as a trait method declaration or an attribute, stops RAF's index. The
refusal reports a dangling reference and names the item, or the module for
a `use` or an implementation header.

Other shapes of a second inspection trait pass, among them a visitor
without a lifetime parameter or with a further generic argument, a visitor
path of four or more segments or with a leading `::`, a visitor in
parentheses with a lifetime bound, a `&mut self` receiver, a further
parameter, a `where` clause, a method that returns a value, a generic or
`impl` visitor, a provided method with a body, and a method that returns a
list of fields. No check proves that each pattern still matches its shape.
RAF's index refuses a match in a declaration without naming the rule, and
the pass runs no other query, so a probe in the pass cannot tell the
patterns apart.

Types in seven packages still implement the `purrdf_hash::error` traits,
and the rules accept them. A token pattern cannot tell the PurRDF
`ErrorVisitor` from the `thin-rust-error` one. A rule that forbids the
PurRDF traits and their macros waits until PurRDF 6 moves those types to
`thin-rust-error`.

### Optimization guides

Each library and binding keeps an `OPTIMIZATIONS.md` linked from the
[optimization guide](docs/HOW_TO_OPTIMIZE.md). The workspace gate checks
the index and required sections. The release gate checks that each Rust
library ships its current guide. Use the
[conversion allocation probe](benchmarks/README.md#conversion-allocations)
to compare exports and reports.

## Try a conversion

Start with [CLI discovery](bindings/README.md#command-and-reply), then
use the [operation contract](docs/capabilities/README.md#calling-the-engine)
to plan and verify a conversion. For a self-contained CSV example, use
the reference kit.

Use Python 3.11 or later with assertions enabled. The native example uses
only the standard library.

```sh
cd reference/isotrip-0.3
python3 -B exercise.py --native
```

The example converts CSV to JSON, checks four recovery methods, and tests
refusal and mismatch handling. It compares the results with the saved fixtures.

## Build and verify the kit

Stay in the kit directory. Use a Python virtual environment, Node 24 or
later, a POSIX shell, GNU binutils and a C99 compiler such as GCC.

```sh
python3 -m pip install -r wire-00-02/requirements.txt
python3 -B check.py
```

The smoke check builds and tests the field codec and checks the manifest,
specification examples, conversions and gateway. Run `sh radio/run.sh`
for the codec alone.
For a complete rebuild of the studies and wire experiments, add a C++20
compiler and run `python3 -B check.py --full`. See the
[kit instructions](reference/isotrip-0.3/README.md) for versions that
affect byte comparisons.

## Glossary

| Term | Meaning |
| --- | --- |
| Specification edition | A pinned collection of sources, linked passages, examples and evidence. |
| Profile | A versioned interpretation with an admitted domain, mapping rules and checks. |
| Adapter | Software that reads or writes a physical format. |
| Route | A named mapping in one direction with explicit comparison and recovery rules. |
| Witness | Additional information delivered with a result to enable recovery. |
| Unit | An RDF dataset and an ordered list of zero or more file assets. |
| Archive | A unit with a directory for reading selected ranges. |
| Stream | A unit that delivers ordered batches and ends with an explicit completion record. |
| Compact | A self-contained RDF message without file assets. |
| Radio-1 | A separate datagram format for measurements with a prearranged field layout. |
| Fidelity | The properties a conversion preserves, such as values or exact source bytes. |

## Participate

Read the [contribution guide](CONTRIBUTING.md) and [code of conduct](CODE_OF_CONDUCT.md).
[Report security concerns privately](SECURITY.md). See the
[changelog](CHANGELOG.md) for the scope of the current draft.

## License and citation

© 2026 Blackcat Informatics® Inc. Choose MIT, Apache-2.0 or MulanPSL-2.0
for first-party code. Documentation and specifications use CC BY 4.0.
See the [licensing guide](LICENSING.md) and [source notices](PROVENANCE.md).
Use [CITATION.cff](CITATION.cff) to cite the kit. When referencing a
requirement, include the draft title, edition and section.
