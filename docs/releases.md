<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Package releases

The [release workflow](../.github/workflows/release.yml) runs only on
manual dispatch. It ships the Rust libraries, the WebAssembly package
and one Linux x86-64 wheel for CPython 3.11 and later. The CLI and C
library participate in parity checks. The C ABI has its own version.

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
- On [npm](https://docs.npmjs.com/trusted-publishers/), register
  `isotrip` separately before configuring trust.
  Initial publication requires separate authorization. Grant publish
  permission and complete the first trusted publish within two days
  of configuration. Recreate an expired configuration.
- On [PyPI](https://pypi.org/manage/account/publishing/), add a
  pending publisher for `isotrip` before the first release. For an
  existing project, use its Publishing settings.

Only publication jobs request OpenID Connect tokens. Keep registry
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
uploads. A rehearsal never tests live publisher credentials.

## Publish and recover

After the selected checks pass and the corresponding publishers are
configured, obtain release authorization. Tag the reviewed commit on
`main`. Dispatch **Release** on that tag with `publish` enabled.
Pushing a tag alone has no effect.

| Target | Tag | Publication order |
| --- | --- | --- |
| `all` | `v<version>` | Rust, then npm and PyPI |
| `bindings` | `v<version>` | npm and PyPI from the locked dependencies |
| `rust` | `v<version>-rust` | Rust only, after the registry dependencies are available |

Use the split targets when the bindings qualify ahead of their Rust
registry dependencies. The Rust follow-up also runs binding parity
checks on its own commit. It never republishes the bindings.

Cargo publishes in dependency order and checks registry checksums
against the verified crates. npm and PyPI upload the tested archives. If interrupted, wait for registry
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
