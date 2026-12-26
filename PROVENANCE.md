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

## Document specifications

The specifications of five document formats and the guide to the XML
mapping are first-party documents from
[PurRDF](https://github.com/Blackcat-Informatics/purrdf/tree/fddc38f678c0b5da682d93d4200b608b4b33ece2/crates)
at revision `fddc38f678c0b5da682d93d4200b608b4b33ece2`,
© 2026 Blackcat Informatics® Inc. Each keeps the license of its donor file.
Each donor file has the same text at the PurRDF release 5.1.3. The
[identity comparison](conformance/identity/tests/identity.rs) runs the
document crates of that release beside the crates of this repository. The
history lists the PurRDF commits that changed the donor file, oldest first.

| File | Donor file | License | History in PurRDF |
| --- | --- | --- | --- |
| [JSON](crates/isotrip-json/SPEC.md) | `crates/json/SPEC.md` | `CC-BY-4.0` | `1ba74fa29` |
| [TOML](crates/isotrip-toml/SPEC.md) | `crates/toml/SPEC.md` | `CC-BY-4.0` | `6dc51c589`, `95bafe92d` |
| [Org](crates/isotrip-org/SPEC.md) | `crates/org/SPEC.md` | `CC-BY-4.0` | `00242e4e8`, `dd7ddb655`, `0b38aa25d`, `94e186103`, `92e81059a`, `21f9d2594`, `607faf6fb`, `7f08e1dd3`, `c5915a8a2`, `b801a32a0` |
| [Markdown](crates/isotrip-markdown/SPEC.md) | `crates/markdown/SPEC.md` | `MIT OR Apache-2.0 OR MulanPSL-2.0` | `c51b9317c`, `7937c8589`, `ba1fd7376`, `dd2a5616a`, `8cd6dd7ff`, `43221e2c4`, `45f33cd8d`, `04fac48ad`, `a2305d06b`, `f75a517cc`, `8e63d9b0d`, `8bfe536cb`, `a1250c143`, `a4ad9840d`, `0607d4662`, `c114dc680`, `66d3b8488`, `351c50f59`, `cd4cedf9f`, `65dce0d13`, `91e1d9113`, `81a27b358`, `34f143ea6`, `9c53340b1`, `fb02dd38b`, `e56422891`, `25c4402cf`, `94226563e`, `2283bf49f`, `58d2bdf8f` |
| [MIME](crates/isotrip-mime/SPEC.md) | `crates/mime/SPEC.md` | `CC-BY-4.0` | `9e6c6af64`, `6e71edc02` |
| [XML mapping](crates/isotrip-value/XML.md) | `crates/model/XML.md` | `CC-BY-4.0` | `24f9501cb`, `7995c0fc2` |

The files differ from their donor files as follows.

| File | Difference |
| --- | --- |
| JSON | The section on verification states what this repository checks, and links the tests and the benchmarks of PurRDF. |
| TOML | The typed codec is named as `isotrip_value::toml::Toml`. |
| Org | The two hash domains are named where the donor file links the domain table of PurRDF. The reader of a priority cookie is named as this profile. The classification table is linked at its revision. |
| Markdown | The conformance clause links the vector suite at its revision and names the check of this repository. The golden writer is named as that of PurRDF. |
| MIME | The two hash domains are named where the donor file calls them registered. Four joined words are separated. |
| XML mapping | The paths name `isotrip-value`. The sentence on XML text states which text is owned. The section on RDF/XML links the codec of PurRDF without its example. The test command is that of `isotrip-value`, and the `typed_xml` tests are linked in PurRDF. The dependency closure is that of `isotrip-value`. The copyright notice is added. |

The test suites, the corpora and the benchmarks of these formats are in
PurRDF at that revision, and this repository does not hold them. Three
documents about them stay there for that reason:
[`crates/json/MEASUREMENTS.md`](https://github.com/Blackcat-Informatics/purrdf/blob/fddc38f678c0b5da682d93d4200b608b4b33ece2/crates/json/MEASUREMENTS.md),
[`crates/toml/PROVENANCE.md`](https://github.com/Blackcat-Informatics/purrdf/blob/fddc38f678c0b5da682d93d4200b608b4b33ece2/crates/toml/PROVENANCE.md)
and
[`crates/mime/tests/corpus/cpython/PROVENANCE.md`](https://github.com/Blackcat-Informatics/purrdf/blob/fddc38f678c0b5da682d93d4200b608b4b33ece2/crates/mime/tests/corpus/cpython/PROVENANCE.md).
The TOML one also states that the TOML reader is written from the
[TOML 1.1 specification](https://toml.io/en/v1.1.0) and incorporates no
other parser.

The specification of the YAML format stays in PurRDF, as
[`crates/yaml/SPEC.md`](https://github.com/Blackcat-Informatics/purrdf/blob/fddc38f678c0b5da682d93d4200b608b4b33ece2/crates/yaml/SPEC.md).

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
