<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Package releases

The [release workflow](../.github/workflows/release.yml) runs only on
manual dispatch. It ships one version to four destinations.

| Destination | Source | Contents |
| --- | --- | --- |
| crates.io | `crates/` | The Rust libraries |
| npm | `bindings/js` | The WebAssembly package |
| PyPI | `bindings/python` | One Linux x86-64 wheel for CPython 3.11 and later |
| GitHub release | The tagged commit | The `isotrip` command for each platform, the bill of materials and `SHA256SUMS`. The `all` target adds the crate archives, the npm archive and the wheel |

The C library participates in parity checks and is not distributed. The
C ABI has its own version.

## Command targets

| Platform | Runs on | Version checked in the workflow |
| --- | --- | --- |
| `x86_64-unknown-linux-musl` | Linux on x86-64, statically linked | Yes |
| `aarch64-unknown-linux-musl` | Linux on 64-bit ARM, statically linked | Yes |
| `aarch64-apple-darwin` | macOS on Apple silicon | Yes |
| `x86_64-apple-darwin` | macOS on Intel | No |
| `wasm32-wasip1` | A WASI runtime | Yes, under Node |

Each archive is named `isotrip-<version>-<platform>.tar.gz`. It holds the
program, the three license texts and the
[command README](../bindings/cli/README.md). The macOS programs are
unsigned. WASI has no interrupt signal, so that program omits the
interrupt handler.

Native archives also hold the [specification publisher](../examples/format-spec/README.md),
the Blood reader, web assets and notices. Keep their relative paths when
installing. The publisher stays private to the build and has no crate
release. The workflow builds the reader once with the pinned compiler
and exercises a local preview on runnable native targets.

## Configure trusted publishing

Protect release tags and create the GitHub environment `release`.
Restrict deployments to tags matching `v*`. The environment requires no
approval, so a publishing run publishes without a pause. Enable
immutable releases for the repository, so that publication locks the files
of a GitHub release.
Review the workflow at the selected tag before starting a publishing run.
A dispatch uses the workflow definition from that ref.

Register GitHub Actions as the publisher for **each** package using
these exact values.

| Field | Value |
| --- | --- |
| Owner or organization | `Blackcat-Informatics` |
| Repository | `isotrip` |
| Workflow filename | `release.yml` |
| Environment | `release` |

- On [crates.io](https://crates.io/docs/trusted-publishing), open Settings
  for each package listed by `python3 -B tools/release.py check` in
  the Rust workspace. Each needs an initial empty `0.0.0` registration
  before configuration.
- On [npm](https://docs.npmjs.com/trusted-publishers/), register
  `isotrip` separately before configuring trust.
  Initial publication requires separate authorization. Grant publish
  permission and complete the first trusted publish within two days
  of configuration. Recreate an expired configuration.
- On [PyPI](https://pypi.org/manage/account/publishing/), add a
  pending publisher for `isotrip` before the first release. For an
  existing project, use its Publishing settings.

Only the registry publication jobs request an OpenID Connect token for a
registry, and only in a publishing run. The attestation job requests one to
sign attestations. The `source` job reads workflow runs to check CI. Only
the GitHub release job can write repository contents, and it writes only in
a publishing run. Keep registry credentials out of GitHub secrets.

## Rehearse

Set the same three-part version in the root workspace, internal
dependency pins, CLI, Python and JavaScript manifests and lockfiles.
Refresh `conformance/identity/Cargo.lock`, which records the version of
each document crate.
Run `python3 -B tools/release.py check` to check package identities. `make policy`
runs it, so the commit hook and the hosted `check` job refuse a workspace crate
that neither takes the release version and registry nor is excluded by name.
Run `make allocations` to compare the allocation probe with the
[stated figures](../benchmarks/README.md#conversion-allocations). When it
fails or refuses, run `make allocations-refresh`, state the cause of each
moved figure in that change and merge it before the rehearsal.
Run `make limits` to hold the three limits of the
[taken suites](../benchmarks/README.md#limits-of-the-taken-suites). It fails
when a limit does not hold, and the hosted `check` job runs it as well.
Dispatch the rehearsal on the merged commit.

```sh
gh workflow run release.yml --ref main -f publish=false
```

Cargo verifies the complete set with `cargo publish --dry-run`. The release
check compares each archive's licenses and optimization guide with the
source tree. For a local rehearsal, use a clean checkout and give each
commit a separate Cargo build directory. Cargo can otherwise reuse the
previous temporary registry's extracted sources for an unpublished version.
Set `CARGO_BUILD_DIR_ROOT` to a writable cache directory outside the checkout.

```sh
revision=$(git rev-parse HEAD)
CARGO_BUILD_BUILD_DIR="${CARGO_BUILD_DIR_ROOT:?Set a Cargo cache root}/isotrip-release-$revision" \
  python3 -B tools/release.py rust
```

The Rust workspace requires each PurRDF crate as `5.1.5`, which admits
every later 5.x release. The workspace lockfile and the bindings
lockfile select one PurRDF release. Keep them in sync. The
[identity comparison](../conformance/README.md#compare-document-identities)
also selects one PurRDF release and pins its reference codecs exactly.
The dataset comparator requires `LabellingCapacity::with_credit` to
share one comparison budget across both inputs.

The [binding checks](../bindings/README.md#build-and-install) exercise
the installed wheel and npm tarball against Rust. npm and uv rehearse
uploads. The `all` and `github` targets also build the command for every
platform. A rehearsal attests and verifies the files of the selected
target, and then runs the publication jobs up to the upload, as
[Rehearse the publication jobs](#rehearse-the-publication-jobs) states. It
publishes nothing and never tests live publisher credentials.

Select `publisher` on main with publishing disabled to attest a snapshot
of the native command bundles. The run verifies provenance and the bill
of materials and retains the release artifact. It stops before any
registry or release upload. Verify the exact source commit in the
attestation since the version may match a previous release.

Install Blood 0.0.23 with its notices next to the compiler. A local
native build fetches the locked CBOR dependency and prepares
missing reader files in `blood/dist`. Rebuild
the module after changing Blood sources.

Build, run and archive the command for one installed Rust target. The
archive goes to `target/command/`. Node runs the WASI program.

```sh
python3 -B tools/release.py command --target x86_64-unknown-linux-musl --run
```

## Bill of materials and attestations

The workflow describes the source tree in an SPDX 2.3 document,
`isotrip.spdx.json`. One job collects the files of the selected target
and stops if a file is missing or unexpected. `SHA256SUMS` lists their
digests.

| Target | Attested files |
| --- | --- |
| `all` | Crate archives, npm archive, wheel, command archives and bill of materials |
| `bindings` | npm archive, wheel and bill of materials |
| `rust` | Crate archives and bill of materials |
| `github` | Command archives and bill of materials |

Each split target attests the files that it alone releases, so a package
name and version has one set of bytes.

The job records two GitHub attestations for each file: build provenance
and the bill of materials. It verifies both against the release workflow
and the dispatched commit. A rehearsal records attestations too, for the
commit it ran on. Every publication job depends on this job and uses its
files.

Verify a downloaded file with the GitHub CLI.

```sh
file=isotrip-0.2.0-x86_64-unknown-linux-musl.tar.gz
gh attestation verify "$file" \
  --repo Blackcat-Informatics/isotrip \
  --signer-workflow Blackcat-Informatics/isotrip/.github/workflows/release.yml
```

Add `--predicate-type https://spdx.dev/Document/v2.3` to verify the bill
of materials attestation and `--format json` to read the document. Add
`--source-ref refs/tags/v0.2.0` to require the release tag and reject a
rehearsal. With `SHA256SUMS` in the same directory, check the digests.

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

## Rehearse the publication jobs

A rehearsal runs the `crates-io`, `npm`, `pypi` and `github` jobs of the
selected target. They run in the publication order and under the same
conditions on the earlier jobs as in a publishing run. Each job runs every
step that needs neither the publishing identity nor an upload. A publishing
run runs the same steps and adds the exchange of the identity for a registry
token, the upload and the steps that depend on the upload.

| Job | A rehearsal runs |
| --- | --- |
| `crates-io` | Downloads the attested files and packages the crates again. Requires that every packaged crate is an attested file. Reads the sparse index entry of each crate and prints the crates that the registry lacks |
| `npm` | Checks the attested digests. Reads the version document of `isotrip` and prints the archive when the registry lacks it |
| `pypi` | Checks the attested digests. Reads the JSON document of the `isotrip` version and prints the wheels that the registry lacks |
| `github` | Checks the attested digests. Reads the release of the `v<version>` tag. Where no release exists, prints every built file. Where one exists, downloads its files, compares them with the built files and prints the files that the release lacks |

A rehearsal runs on `main`, so the `github` job takes the name of the tag
from the version and not from the dispatched ref. A publishing run requires
that the dispatched ref is that tag before it creates or changes the
release.

Each read applies the checks that a publishing run applies before it
uploads, which [Repeat and finish a release](#repeat-and-finish-a-release)
states. A rehearsal of a version that a destination already holds with
other contents therefore stops at that destination: at a file with another
digest, at a yanked version, at a file that the run did not build, and at a
published GitHub release that lacks a built file. It also stops at a crate
without its `0.0.0` registration. Rehearse a version before any destination
holds it.

The `source` job reads the run of the Rust workflow for the push of the
dispatched commit to `main`, with the query of the publishing check, and
prints what it finds. A rehearsal requires nothing of the result, so a
commit without a run or with a failed run passes. The job stops when
GitHub does not answer the query.

The `release` environment admits release tags only. A rehearsal job
therefore enters no environment. The permissions
of a job are the same in both kinds of run, and no step of a rehearsal
requests an identity token or writes repository contents. Each trusted
publisher names the `release` environment, so a registry accepts no token
from a job outside it. The `crates-io` job compiles the crates and their
locked dependencies while it holds the permission to request a token, so a
build script or a procedural macro of a dependency could request one. In a
rehearsal such a token carries no environment, and the publisher entry
refuses it.

A rehearsal does not reach the steps below. Only a publishing run
exercises them.

| Job | Step | Why a rehearsal does not reach it |
| --- | --- | --- |
| `source` | Require the release tag, a commit on main and a passed CI run | It needs the release tag |
| `crates-io` | Exchange the identity token for a crates.io token | It needs the publishing identity |
| `crates-io` | Publish the crates that the registry lacks | It is the upload, and it needs the release tag and the publishing identity |
| `npm` | Publish the package that the registry lacks | It is the upload, and it needs the publishing identity |
| `npm` | Require that the registry serves the built package | It needs the upload |
| `pypi` | Publish the wheels that the registry lacks | It is the upload, and it needs the publishing identity |
| `pypi` | Require that the registry serves the built wheels | It needs the upload |
| `github` | Create the draft release and upload the files that it lacks | It is the upload, and it needs the release tag |
| `github` | Require that the release holds the built files | It needs the upload |
| `github` | Publish the release when it is still a draft | It needs the upload, and it writes the release |
| `github` | Require that the published release serves the built files | It needs the published release |

## Publish and recover

After the selected checks pass and the corresponding publishers are
configured, obtain release authorization. Tag the reviewed commit on
`main`, the last commit of its push, after the
[Rust workflow](../.github/workflows/rust.yml) succeeded on it. Dispatch
**Release** on that tag with `publish` enabled. Pushing a tag alone has no
effect.

A publishing dispatch requires that the Rust workflow succeeded in its run
for the push of the tagged commit to `main`. The `source` job reads that run
before any job builds, so a commit without a run, with a failed or
cancelled run or with a run in progress stops the release. A run for a pull
request does not count, because a pull request can change the workflow that
checks it. GitHub starts the workflow for the last commit of a push only.
Each push to `main` has a run in a group of its own, so a later push neither
cancels nor replaces it. Run the workflow again before the release if a
person cancelled the run of the tagged commit. A rehearsal reads the run of
its own commit with the same query, prints what it finds and requires
nothing of it.

| Target | Tag | Publication order |
| --- | --- | --- |
| `all` | `v<version>` | Rust, npm and PyPI at the same time, then the GitHub release |
| `bindings` | `v<version>` | npm and PyPI at the same time, from the locked dependencies |
| `rust` | `v<version>-rust` | Rust only, after the registry dependencies are available |
| `github` | `v<version>` | GitHub release only, with the command archives |

The registry jobs of a target start at the same time, after the
attestation job, and no registry goes first. The npm archive and the wheel
hold the compiled library, so neither needs the crates at crates.io. A
registry job that stops does not stop the others, so npm and PyPI can hold
a version that crates.io lacks until the `crates-io` job is run again. For
the `all` target the `github` job runs only after the `crates-io`, `npm`
and `pypi` jobs succeed.

Use the split targets when the bindings qualify ahead of their Rust
registry dependencies. The Rust follow-up also runs binding parity
checks on its own commit. It never republishes the bindings.

`all` publishes the same files to the registries and the GitHub release.
The `bindings` and `rust` targets create no GitHub release. After them,
the `github` target releases the command archives, the bill of materials
and `SHA256SUMS` from the `v<version>` tag. It attaches no registry
package: the registries hold those files, and the runs that published
them hold their attestations. The job creates a release only for an
existing tag.

## Authorize the publication

A publishing run publishes without a pause. The `release` environment
admits release tags and requires no approval, so each registry job uploads
without waiting for one. A release needs its authorization before it
starts: push no release tag and start no publishing run without it.

The `crates-io`, `npm` and `pypi` jobs name the `release` environment in a
publishing run and start at the same time. For the `all` target the
`github` job names no environment and runs only after all three registry
jobs succeed. For the `github` target it names the `release` environment
in a publishing run.

## Repeat and finish a release

Each publication job reads what its destination holds for the version
before it uploads, and again after it uploads. A rehearsal makes the first
read only.

| Destination | Read | Compared with the built file |
| --- | --- | --- |
| crates.io | The sparse index entry of each crate | SHA-256 checksum |
| npm | The version document of `isotrip` | SHA-512 integrity |
| PyPI | The JSON document of the `isotrip` version | SHA-256 of each file |
| GitHub release | The files of the release, downloaded | SHA-256 of each file |

A job uploads only what its destination lacks. A file that the
destination holds with the built digest stays as it is. The job stops at a
file with another digest and at a yanked version. For npm, PyPI and the
GitHub release it also stops at a file that this run did not build. It
replaces nothing. The crates.io job packages the crates again and
publishes only when every digest is in `SHA256SUMS`. Cargo publishes in
dependency order.

The GitHub release job creates the release as a draft when none exists
for the tag, uploads the files that the draft lacks, downloads the draft
and compares it with the built files, and publishes it last. Publication
locks the files of the release, so nothing is published while the release
is partial. A rerun finds the draft by its tag and resumes it. The job
stops when a release for the tag exists and cannot be read, so that it
creates no second draft. A published release that holds every built file
with the built digest passes without a change. A published release that
lacks a file, or holds a file with other contents, stops the job with a
message that names the file, because GitHub takes no file for a published
release.

After the upload, a job requires that the destination serves each built
file with the built digest. The job stops at a digest that differs. npm
and PyPI can serve a new version late, so the job reads them every fifteen
seconds for about ten minutes and stops at a file that stays absent. The
GitHub release job downloads the files of the draft before it publishes
and the files of the published release after, compares each set with the
built files, and stops at a missing, extra or different file.

A release that stops partway is finished by rerunning the failed jobs of
the same run. They use the files of that run, so the digests match, and
each uploads only what its destination lacks. Wait for the registry index
to update before a rerun that follows an interrupted crates.io upload. An
upload to the GitHub draft that stops partway can leave an empty or
unusable file in the draft, and the rerun stops at that file. A person
deletes the file from the draft and reruns the job. A new dispatch builds
files of its own, and the job of a destination that holds a file with
other contents stops. Investigate any stop at a digest or a yanked
version, and check the registry digest against the saved artifact before
retrying an ambiguous upload. If the files of the run are gone or must
change, release a new version. Never move a release tag or replace a
published version.

## Publish with PurRDF

Every isotrip crate except `isotrip-core` and `isotrip-radio` requires
PurRDF crates. A registry accepts a package only after its dependencies,
and one dependency graph holds one 5.x release of a crate. A release of
isotrip therefore needs every PurRDF release that it requires to be
published first.

`isotrip-ledger` owns the loss registry, with the loss rows of the `unit`
source and the `itp` codec. The registry needs no loss row of
`purrdf-core`, so a change of the registry waits for no PurRDF release. The
installed definition of the
[loss matrix](../spec/formats/README.md#single-root-event-mappings) writes
the published rows, and a test compares them with the
[saved bytes](../crates/isotrip-ledger/tests/loss-matrix.json). Those bytes
are also the source of the registry. To change a row, change the saved bytes
and pack them again into a new file:

```sh
cargo run --locked -p isotrip-ledger --example pairs -- "$work/pairs.bin"
```

Replace `crates/isotrip-ledger/pairs.bin` with that file. A test compares
the two. The rows of the `unit` source follow the installed loss definition
instead. When a release removes a pair, name each removed row in the pull
request.

The [identity comparison](../conformance/README.md#compare-document-identities)
runs the same inputs through isotrip crates and through PurRDF 5.1.5 crates
from the registry, and requires equal identities.
