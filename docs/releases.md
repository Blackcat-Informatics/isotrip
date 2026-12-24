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

## Choose the version

The Rust crates, the npm package and the wheel share one three-part
version. While it is below 1.0, a change that breaks a caller of a public
item raises the second number. Any other release raises the third.
A removed or changed public item, a removed trait implementation and a
changed variant or field of a public type each break a caller. A new
variant of a `#[non_exhaustive]` type does not. State each break and each
change of behavior in the [changelog](../CHANGELOG.md).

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

## Configure trusted publishing

Protect release tags and create the GitHub environment `release`.
Restrict deployments to tags matching `v*` and require approval.
Review the workflow at the selected tag before approving a deployment.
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
  The rehearsal reads the public registry index and names every
  workspace package without that registration before it packages one.
  It cannot read the trusted publisher of a package.
- On [npm](https://docs.npmjs.com/trusted-publishers/), register
  `isotrip` separately before configuring trust.
  Initial publication requires separate authorization. Grant publish
  permission and complete the first trusted publish within two days
  of configuration. Recreate an expired configuration.
- On [PyPI](https://pypi.org/manage/account/publishing/), add a
  pending publisher for `isotrip` before the first release. For an
  existing project, use its Publishing settings.

Only the registry publication jobs request an OpenID Connect token for a
registry. The attestation job requests one to sign attestations. Only
the GitHub release job can write repository contents. Keep registry
credentials out of GitHub secrets.

## Rehearse

Set the same three-part version in the root workspace, internal
dependency pins, CLI, Python and JavaScript manifests and lockfiles.
Refresh `conformance/identity/Cargo.lock`, which records the version of
each document crate.
Run `python3 -B tools/release.py check` to check package identities.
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

The Rust workspace requires each PurRDF crate as `5.1.3`, which admits
every later 5.x release. The workspace lockfile and the bindings
lockfile select one PurRDF release. Keep them in sync. The lockfile of the
[identity comparison](../conformance/README.md#compare-document-identities)
stays on PurRDF 5.1.3.
The dataset comparator requires `LabellingCapacity::with_credit` to
share one comparison budget across both inputs.

The [binding checks](../bindings/README.md#build-and-install) exercise
the installed wheel and npm tarball against Rust. npm and uv rehearse
uploads. The `all` and `github` targets also build the command for every
platform. A rehearsal attests and verifies the files of the selected
target. It publishes nothing and never tests live publisher credentials.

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

## Publish and recover

After the selected checks pass and the corresponding publishers are
configured, obtain release authorization. Tag the reviewed commit on
`main`. Dispatch **Release** on that tag with `publish` enabled.
Pushing a tag alone has no effect.

| Target | Tag | Publication order |
| --- | --- | --- |
| `all` | `v<version>` | Rust, then npm and PyPI, then the GitHub release |
| `bindings` | `v<version>` | npm and PyPI from the locked dependencies |
| `rust` | `v<version>-rust` | Rust only, after the registry dependencies are available |
| `github` | `v<version>` | GitHub release only, with the command archives |

Use the split targets when the bindings qualify ahead of their Rust
registry dependencies. The Rust follow-up also runs binding parity
checks on its own commit. It never republishes the bindings.

`all` publishes the same files to the registries and the GitHub release.
The `bindings` and `rust` targets create no GitHub release. After them,
the `github` target releases the command archives, the bill of materials
and `SHA256SUMS` from the `v<version>` tag. It attaches no registry
package: the registries hold those files, and the runs that published
them hold their attestations. The job requires an existing tag and fails
if the release exists.

The crates.io job packages the crates again and publishes only when
every digest is in `SHA256SUMS`. Cargo publishes in dependency order.
A crate the registry already holds at this version must be the attested
file, or the job stops. npm and PyPI upload the attested archives.
If interrupted, wait for registry
index updates, then rerun failed jobs on the same run. Cargo skips
only identical, available versions. Investigate any checksum mismatch
or yanked version. For an ambiguous host upload, check the registry
digest against the saved artifact before retrying. Never move a
release tag or replace a published version.

## Publish with PurRDF

The document crates of PurRDF become thin crates over `isotrip-json`,
`isotrip-toml`, `isotrip-yaml`, `isotrip-org`, `isotrip-markdown`,
`isotrip-mime`, `isotrip-value` and `isotrip-derive`. Those isotrip
crates require other PurRDF crates. A registry accepts a package only
after its dependencies, and one dependency graph holds one 5.x release
of a crate. The two projects therefore publish in this order.

1. PurRDF registers the loss rows of the `unit` source and the `itp`
   codec in `purrdf-core`, on its 5.1 line and on its next release line.
2. PurRDF publishes a release with those rows.
3. isotrip publishes a release in which `isotrip-ledger` re-exports the
   loss registry of `purrdf-core`. Its PurRDF requirement admits the 5.1
   line and the next release line.
4. PurRDF publishes the thin crates in its next release line only.

Until step 2, `isotrip-ledger` keeps its own registry. Before step 3,
build and test isotrip against both PurRDF lines. Widen the requirement
if the next release line is not a 5.x release. The
[identity comparison](../conformance/README.md#compare-document-identities)
shows that each isotrip crate mints the identities of the PurRDF crate
it replaces.
