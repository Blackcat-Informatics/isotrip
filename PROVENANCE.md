<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Provenance

## Brand artwork

The [logo and sharing card](docs/BRAND.md) adapt the cat and layout from the
[PurRDF logo](https://github.com/Blackcat-Informatics/purrdf/blob/485a87be958e6fca2124a3e3780600899b6f80e3/docs/purrdf-logo.svg)
and [sharing card](https://github.com/Blackcat-Informatics/purrdf/blob/485a87be958e6fca2124a3e3780600899b6f80e3/docs/social-preview.svg).
The SVGs and rendered PNG retain the source terms, © 2026 Blackcat Informatics® Inc.,
`MIT OR Apache-2.0 OR MulanPSL-2.0`. See the [licensing guide](LICENSING.md#code)
for the license texts.

## Typed resources

The module [`isotrip_rdf::resource`](crates/isotrip-rdf/src/resource.rs) is
first-party code from the
[PurRDF `rdf` crate](https://github.com/Blackcat-Informatics/purrdf/tree/90bf3249cc8c4aaef37c072df3d8bc7e17e34a6e/crates/rdf)
at revision `90bf3249cc8c4aaef37c072df3d8bc7e17e34a6e`,
© 2026 Blackcat Informatics® Inc., `MIT OR Apache-2.0 OR MulanPSL-2.0`.
Each file has the text of its donor file apart from the paths of the typed
model, the two checks below, what the lints and the duplicate-code check
of this workspace require, and one sentence in the rustdoc of
`open_resource_edit`, which states what `ResourceEditPlan::apply` refuses.
The history lists the PurRDF commits that changed the donor file, oldest
first.

| File | Donor file | History in PurRDF |
| --- | --- | --- |
| [`resource.rs`](crates/isotrip-rdf/src/resource.rs) | `crates/rdf/src/resource.rs` | `00d4766e6`, `8f802ea15`, `405dee970`, `9073db9c6`, `4226d4db0`, `4155277f9` |
| [`resource/edit.rs`](crates/isotrip-rdf/src/resource/edit.rs) | `crates/rdf/src/resource/edit.rs` | `8f802ea15`, `5d3ae238d`, `23872d206`, `8f999e999`, `1865afe42`, `4226d4db0` |
| [`resource/error.rs`](crates/isotrip-rdf/src/resource/error.rs) | `crates/rdf/src/resource/error.rs` | `00d4766e6`, `8f802ea15`, `12dcd5533`, `9f784b5e2` |
| [`resource/layout.rs`](crates/isotrip-rdf/src/resource/layout.rs) | `crates/rdf/src/resource/layout.rs` | `9073db9c6`, `35aa7ba34`, `56c10d9cb`, `5c71d0110`, `96690950f`, `2328a7b14` |
| [`resource/literal.rs`](crates/isotrip-rdf/src/resource/literal.rs) | `crates/rdf/src/resource/literal.rs` | `00d4766e6`, `9073db9c6`, `b3dbd9373`, `d906987e0`, `96690950f`, `4155277f9`, `2328a7b14`, `9f784b5e2` |
| [`resource/model.rs`](crates/isotrip-rdf/src/resource/model.rs) | `crates/rdf/src/resource/model.rs` | `4155277f9`, `a63829d32`, `f2ed74fba` |
| [`resource/read.rs`](crates/isotrip-rdf/src/resource/read.rs) | `crates/rdf/src/resource/read.rs` | `00d4766e6`, `8f802ea15`, `12dcd5533`, `5d3ae238d`, `4226d4db0`, `4155277f9` |
| [`resource/write.rs`](crates/isotrip-rdf/src/resource/write.rs) | `crates/rdf/src/resource/write.rs` | `00d4766e6`, `8f802ea15`, `12dcd5533`, `25d89c5d2`, `4226d4db0`, `4155277f9` |

The module checks the label of a blank node and the identity of a literal.
`purrdf-rdf` keeps both checks private to its crate, so
[`resource/term.rs`](crates/isotrip-rdf/src/resource/term.rs) carries them
from the same revision.

| Carried item | Donor file |
| --- | --- |
| `validate_blank_label`, `validate_literal_identity` and `validate_language_tag` | `crates/rdf/src/projections/term.rs` |
| `validate_absolute_iri` | `crates/rdf/src/projections/util.rs` |
| The text and the structured record of each refusal, in `TermError` and `InvalidInput` | `crates/rdf/src/projections/error.rs` |

The tests of the module, their shared helper and their golden image come
from the same revision. Each test has the text of its donor file apart from
the paths of the module and the typed model, the order of imports, one line
that names the dependencies the test does not use, and the scoped lint
expectations that the lints of this workspace require. The helper and the
golden image are unchanged.

| File | Donor file | History in PurRDF |
| --- | --- | --- |
| [`typed_resources.rs`](crates/isotrip-rdf/tests/typed_resources.rs) | `crates/rdf/tests/typed_resources.rs` | `00d4766e6`, `12dcd5533`, `25d89c5d2`, `a63829d32`, `2328a7b14`, `f2ed74fba` |
| [`typed_resource_edits.rs`](crates/isotrip-rdf/tests/typed_resource_edits.rs) | `crates/rdf/tests/typed_resource_edits.rs` | `8f802ea15`, `ba71a8914`, `5d3ae238d`, `23872d206`, `8f999e999`, `1865afe42`, `4226d4db0` |
| [`layout_terms.rs`](crates/isotrip-rdf/tests/layout_terms.rs) | `crates/rdf/tests/layout_terms.rs` | `9073db9c6`, `4226d4db0`, `b3dbd9373`, `35aa7ba34`, `d906987e0`, `56c10d9cb`, `5c71d0110`, `2328a7b14`, `988cca029` |
| [`support/typed_literal.rs`](crates/isotrip-rdf/tests/support/typed_literal.rs) | `crates/rdf/tests/support/typed_literal.rs` | `4226d4db0` |
| [`golden/layout_terms_40.hex`](crates/isotrip-rdf/tests/golden/layout_terms_40.hex) | `crates/rdf/tests/golden/layout_terms_40.hex` | `9073db9c6` |

## Reference kit

The 0.3 reference kit incorporates the following external materials.

| Material | Origin and terms |
| --- | --- |
| GMEOW Logic | The [ontology notes](reference/isotrip-0.3/ontology/README.md) identify the CC BY 4.0 source revision and describe the extraction, projections and derived fixtures. |
| Seattle weather | The [wire laboratory](reference/isotrip-0.3/wire-00-02/README.md#inputs-and-upstream-notices) identifies the pinned NOAA-derived input distributed by Vega Datasets. |
| FSST | The [vendored sources](reference/isotrip-0.3/wire-00-02/native/vendor/fsst/) retain the MIT copyright and permission notices. |
| ALP | The selected headers ship with their [original MIT license](reference/isotrip-0.3/wire-00-02/native/vendor/ALP/LICENSE). |

The wire laboratory records the upstream revisions for both codecs.
Keep those notices with any redistributed copies.

The kit manifest records hashes for local consistency checks. To verify
origin, compare the manifest against an independently trusted copy.
