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
| JSON | The section on verification states what this repository checks, links the tests of this crate and links the benchmarks of PurRDF. |
| TOML | The typed codec is named as `isotrip_tree::assignment::Assignment`. A section on verification links the tests of this crate and the notes on the TOML selection. |
| Org | The two hash domains are named where the donor file links the domain table of PurRDF. The reader of a priority cookie is named as this profile. The classification table and the test that checks it are linked in this crate. |
| Markdown | The conformance clause links the vector suite of this crate, names the donor file of its cases and names the identity comparison of this repository. The golden writer is named as that of PurRDF. |
| MIME | The two hash domains are named where the donor file calls them registered. Four joined words are separated. The paragraph on limits states how a maximum refuses and which sizes the tests do not observe. A section on verification links the tests of this crate. |
| XML mapping | The paths name `isotrip-value`. The sentence on XML text states which text is owned. The section on RDF/XML links the codec of PurRDF without its example. The test command is that of `isotrip-value`, and the `typed_xml` tests are linked in `conformance/identity`, which runs them. The dependency closure is that of `isotrip-value`. The copyright notice is added. |

The test suites and the corpora of these formats are in this repository, as
[Conformance suites](#conformance-suites) states. Two documents describe the
data from outside:
[`crates/isotrip-toml/tests/PROVENANCE.md`](crates/isotrip-toml/tests/PROVENANCE.md)
and
[`crates/isotrip-mime/tests/corpus/cpython/PROVENANCE.md`](crates/isotrip-mime/tests/corpus/cpython/PROVENANCE.md).
The TOML one also states that the TOML reader is written from the
[TOML 1.1 specification](https://toml.io/en/v1.1.0) and incorporates no
other parser. The benchmarks of these formats and the document about the
JSON measurements,
[`crates/json/MEASUREMENTS.md`](https://github.com/Blackcat-Informatics/purrdf/blob/fddc38f678c0b5da682d93d4200b608b4b33ece2/crates/json/MEASUREMENTS.md),
stay in PurRDF at that revision, and this repository does not hold them.

The specification of the YAML format stays in PurRDF, as
[`crates/yaml/SPEC.md`](https://github.com/Blackcat-Informatics/purrdf/blob/fddc38f678c0b5da682d93d4200b608b4b33ece2/crates/yaml/SPEC.md).

## Conformance suites

The tests of the JSON, TOML, Org, Markdown and MIME crates are first-party
code from the
[PurRDF document crates](https://github.com/Blackcat-Informatics/purrdf/tree/fddc38f678c0b5da682d93d4200b608b4b33ece2/crates)
at revision `fddc38f678c0b5da682d93d4200b608b4b33ece2`,
© 2026 Blackcat Informatics® Inc., `MIT OR Apache-2.0 OR MulanPSL-2.0`,
apart from the two selections from outside named below. Each suite runs
against the crate of this repository that took the place of its PurRDF
crate, with the cases and the expected results of its donor files. Each test
and each helper has the text of its donor file apart from the paths of the
crates and of the typed model, the order of imports, the scoped lint
expectations that the lints of this workspace require and the differences
stated below. Each data file has the bytes of its donor file. The two
documents about the data from outside differ as stated below. The history
lists the PurRDF commits that changed the donor file, oldest first.

| File | Donor file | History in PurRDF |
| --- | --- | --- |
| [`isotrip-json/tests/roundtrip.rs`](crates/isotrip-json/tests/roundtrip.rs) | `crates/json/tests/roundtrip.rs` | `1ba74fa29`, `9c53340b1`, `c9d5edb6a`, `117a86061`, `9fbcd33a0`, `80ec82890`, `001777545`, `b892e75c0` |
| [`isotrip-json/tests/structured_errors.rs`](crates/isotrip-json/tests/structured_errors.rs) | `crates/json/tests/structured_errors.rs` | `1fc0b20a2` |
| [`isotrip-toml/tests/roundtrip.rs`](crates/isotrip-toml/tests/roundtrip.rs) | `crates/toml/tests/roundtrip.rs` | `6dc51c589`, `001777545`, `78a8f5e82` |
| [`isotrip-toml/tests/typed.rs`](crates/isotrip-toml/tests/typed.rs) | `crates/toml/tests/typed.rs` | `95bafe92d`, `fe7f5ceb9`, `78a8f5e82`, `188c23a07`, `4c7d8f01b`, `de0671a73`, `23448caa5`, `2a0e895a9`, `a2be85133`, `e4c24b388`, `521fc1495` |
| [`isotrip-toml/tests/suite`](crates/isotrip-toml/tests/suite) | `crates/toml/tests/suite` | `6dc51c589` |
| [`isotrip-toml/tests/PROVENANCE.md`](crates/isotrip-toml/tests/PROVENANCE.md) | `crates/toml/PROVENANCE.md` | `6dc51c589` |
| [`isotrip-org/tests/boundaries.rs`](crates/isotrip-org/tests/boundaries.rs) | `crates/org/tests/boundaries.rs` | `c5915a8a2`, `b801a32a0` |
| [`isotrip-org/tests/data/boundaries.tsv`](crates/isotrip-org/tests/data/boundaries.tsv) | `crates/org/tests/data/boundaries.tsv` | `c5915a8a2`, `b801a32a0` |
| [`isotrip-org/tests/edits.rs`](crates/isotrip-org/tests/edits.rs) | `crates/org/tests/edits.rs` | `91f370b5a` |
| [`isotrip-org/tests/refusals.rs`](crates/isotrip-org/tests/refusals.rs) | `crates/org/tests/refusals.rs` | `91f370b5a` |
| [`isotrip-org/tests/roundtrip.rs`](crates/isotrip-org/tests/roundtrip.rs) | `crates/org/tests/roundtrip.rs` | `91f370b5a` |
| [`isotrip-org/tests/support/mod.rs`](crates/isotrip-org/tests/support/mod.rs) | `crates/org/tests/support/mod.rs` | `91f370b5a` |
| [`isotrip-markdown/tests/slicer`](crates/isotrip-markdown/tests/slicer/main.rs) | `crates/markdown/tests/slicer.rs` | `a9b19ceb8`, `aeb808c0c`, `038ba07b3`, `b1fece24b`, `c51b9317c`, `7937c8589`, `ba1fd7376`, `dd2a5616a`, `8cd6dd7ff`, `43221e2c4`, `45f33cd8d`, `04fac48ad`, `a2305d06b`, `f75a517cc`, `8e63d9b0d`, `8bfe536cb`, `a1250c143`, `a4ad9840d`, `cd4cedf9f`, `e1a43cf93`, `81a27b358`, `9c53340b1`, `e79b811eb`, `07420071b`, `ec36ff311`, `495b47b23`, `709c324d8`, `7a5d95a89`, `0a4c4807b`, `639996090`, `fb02dd38b`, `0a4c4aca4` |
| [`isotrip-markdown/tests/authoring.rs`](crates/isotrip-markdown/tests/authoring.rs) | `crates/markdown/tests/authoring.rs` | `e56422891`, `25c4402cf`, `68e0ddc76`, `94226563e`, `00abb6cd7`, `2283bf49f`, `58d2bdf8f` |
| [`isotrip-markdown/tests/roundtrip.rs`](crates/isotrip-markdown/tests/roundtrip.rs) | `crates/markdown/tests/roundtrip.rs` | `cd4cedf9f`, `a331e6ecf`, `91e1d9113`, `94d68f827`, `81a27b358`, `146544ff1`, `2f73759ed`, `622532341`, `1576c621c`, `51ef0500b`, `9c53340b1`, `e79b811eb`, `117a86061`, `7a5d95a89`, `fb02dd38b` |
| [`isotrip-markdown/tests/structured_errors.rs`](crates/isotrip-markdown/tests/structured_errors.rs) | `crates/markdown/tests/structured_errors.rs` | `1fc0b20a2` |
| [`isotrip-markdown/tests/support/mod.rs`](crates/isotrip-markdown/tests/support/mod.rs) | `crates/markdown/tests/support/mod.rs` | `7a5d95a89` |
| [`isotrip-markdown/tests/fixtures/field-guide.md`](crates/isotrip-markdown/tests/fixtures/field-guide.md) | `crates/markdown/tests/fixtures/field-guide.md` | `a9b19ceb8`, `45f33cd8d`, `04fac48ad`, `a2305d06b` |
| [`isotrip-markdown/tests/fixtures/field-guide.nt`](crates/isotrip-markdown/tests/fixtures/field-guide.nt) | `crates/markdown/tests/fixtures/field-guide.nt` | `a9b19ceb8`, `7937c8589`, `45f33cd8d`, `04fac48ad`, `a2305d06b`, `f75a517cc`, `8e63d9b0d`, `cd4cedf9f`, `fb02dd38b` |
| [`isotrip-markdown/tests/fixtures/field-guide.canon.nt`](crates/isotrip-markdown/tests/fixtures/field-guide.canon.nt) | `crates/markdown/tests/fixtures/field-guide.canon.nt` | `a9b19ceb8`, `7937c8589`, `45f33cd8d`, `04fac48ad`, `a2305d06b`, `f75a517cc`, `8e63d9b0d`, `cd4cedf9f`, `fb02dd38b` |
| [`isotrip-markdown/tests/fixtures/README.md`](crates/isotrip-markdown/tests/fixtures/README.md) | `crates/markdown/README.md` | `a9b19ceb8`, `aeb808c0c`, `038ba07b3`, `c51b9317c`, `7937c8589`, `8cd6dd7ff`, `43221e2c4`, `45f33cd8d`, `04fac48ad`, `a2305d06b`, `f75a517cc`, `8e63d9b0d`, `0607d4662`, `cd4cedf9f`, `34f143ea6`, `9c53340b1`, `a508902f2`, `7163e3fd6`, `fb02dd38b` |
| [`isotrip-mime/tests/lossless.rs`](crates/isotrip-mime/tests/lossless.rs) | `crates/mime/tests/lossless.rs` | `9e6c6af64`, `80ec82890`, `6e71edc02`, `adac8ab16`, `5ac923e7a` |
| [`isotrip-mime/tests/structured_errors.rs`](crates/isotrip-mime/tests/structured_errors.rs) | `crates/mime/tests/structured_errors.rs` | `1fc0b20a2`, `5ac923e7a`, `263d32eaa` |
| [`isotrip-mime/tests/support/corpus.rs`](crates/isotrip-mime/tests/support/corpus.rs) | `crates/mime/tests/support/corpus.rs` | `9e6c6af64`, `6e71edc02` |
| [`isotrip-mime/tests/corpus/cpython`](crates/isotrip-mime/tests/corpus/cpython/PROVENANCE.md) | `crates/mime/tests/corpus/cpython` | `9e6c6af64` |
| [`isotrip-mime/tests/golden/serialized-corpus.sha256`](crates/isotrip-mime/tests/golden/serialized-corpus.sha256) | `crates/mime/tests/golden/serialized-corpus.sha256` | `9e6c6af64`, `1255cbe1f` |

Two selections come from outside, and each keeps its notices beside it.
[`crates/isotrip-toml/tests/suite`](crates/isotrip-toml/tests/suite/REUSE.toml)
holds the TOML 1.1 selection of `toml-test` at commit
`ff49d109861c1ad25af53f687f2aef19ab650600`, © 2018 TOML authors, `MIT`,
with [its license](crates/isotrip-toml/tests/suite/LICENSES/MIT.txt), and
[the TOML notes](crates/isotrip-toml/tests/PROVENANCE.md) describe the selection.
[`crates/isotrip-mime/tests/corpus/cpython`](crates/isotrip-mime/tests/corpus/cpython/PROVENANCE.md)
holds two mail messages of CPython at commit
`0ec3aee262b03276a18aeb23cb9957e1b57c9d08`, © 2001-2026 Python Software
Foundation, `Python-2.0`, with
[its license](crates/isotrip-mime/tests/corpus/cpython/LICENSES/Python-2.0.txt).
The classification table of the Org suite is first-party; its rows were
read from GNU Emacs 32.0.50 with Org 9.8.13 through the element parser of
Org.

The two documents about the data from outside state the facts of this
repository where their donor files state those of PurRDF.

| File | Difference |
| --- | --- |
| [`isotrip-toml/tests/PROVENANCE.md`](crates/isotrip-toml/tests/PROVENANCE.md) | It is in the `tests` directory, which the package of `isotrip-toml` leaves out together with the suite it describes, where the donor file is at the root of its crate. It names the parser as `isotrip_tree::assignment` and the lexical and calendar code as `purrdf-lex` and `purrdf-xsd`, where the donor file names the lexical and RFC 3339 code of its own workspace. It names the paths from its place and the case that checks the selection. |
| [`isotrip-mime/tests/corpus/cpython/PROVENANCE.md`](crates/isotrip-mime/tests/corpus/cpython/PROVENANCE.md) | It states that the golden digest of the serialization transcript holds the bytes of the two messages and that the case that compares them runs on the host in `make test`, where the donor file names a corpus guard and a transcript across targets. |

The test of the typed TOML reader is a test of `isotrip-toml` and names
the types of `isotrip_tree::assignment`. The Markdown README case reads the
donor's `crates/markdown/README.md`, which the Markdown fixtures hold
unchanged, and the specification case reads the `SPEC.md` of
`isotrip-markdown`.

The donor file `crates/markdown/tests/slicer.rs` has more lines than a
source file of this workspace may hold. Its cases form one test target,
[`slicer`](crates/isotrip-markdown/tests/slicer/main.rs), cut at the
section comments of the donor file. Each case keeps its name, its body and
its expected result, and its test name begins with the name of its module.
[`common.rs`](crates/isotrip-markdown/tests/slicer/common.rs) holds the
shared helpers, a helper that another module calls is visible to the
crate of the test target, and each module imports what its cases use. The
cases of the donor file that run in PurRDF,
103, all run here.

| Module | Donor lines | Cases |
| --- | --- | --- |
| [`common`](crates/isotrip-markdown/tests/slicer/common.rs) | 1 to 337 | 0 |
| [`structure`](crates/isotrip-markdown/tests/slicer/structure.rs) | 338 to 1096 | 13 |
| [`anchorless_rows`](crates/isotrip-markdown/tests/slicer/anchorless_rows.rs) | 1097 to 2575 | 25 |
| [`leading_indent`](crates/isotrip-markdown/tests/slicer/leading_indent.rs) | 2576 to 3814 | 29 |
| [`stand_off`](crates/isotrip-markdown/tests/slicer/stand_off.rs) | 3815 to 4132 | 5 |
| [`concordance`](crates/isotrip-markdown/tests/slicer/concordance.rs) | 4133 to 4572 | 9 |
| [`intervals`](crates/isotrip-markdown/tests/slicer/intervals.rs) | 4573 to 4627 | 1 |
| [`namespace`](crates/isotrip-markdown/tests/slicer/namespace.rs) | 4628 to 4894 | 3 |
| [`purremb`](crates/isotrip-markdown/tests/slicer/purremb.rs) | 4895 to 5186 | 6 |
| [`dialect_grammar`](crates/isotrip-markdown/tests/slicer/dialect_grammar.rs) | 5187 to 5340 | 1 |
| [`anchor_lift`](crates/isotrip-markdown/tests/slicer/anchor_lift.rs) | 5341 to 5423 | 1 |
| [`preimage`](crates/isotrip-markdown/tests/slicer/preimage.rs) | 5424 to 5662 | 4 |
| [`heading_stack`](crates/isotrip-markdown/tests/slicer/heading_stack.rs) | 5663 to 5778 | 1 |
| [`forbidden_sets`](crates/isotrip-markdown/tests/slicer/forbidden_sets.rs) | 5779 to 5893 | 1 |
| [`specification`](crates/isotrip-markdown/tests/slicer/specification.rs) | 5894 to 6052 | 1 |
| [`readme`](crates/isotrip-markdown/tests/slicer/readme.rs) | 6053 to 6440 | 3 |

The donor function `regenerate_goldens`, at lines 2906 to 2920, is ignored
in PurRDF and rewrites the golden files of the donor crate when it is run
by name. It is a tool and not a case, and this repository does not take it.

A test here asserts no count of allocations and no bytes of memory, because
such a count is a measurement. Two cases do not make the assertion of their
donor cases that the table names, and make every other. Their test files
install no counting allocator and the cases open no measuring window; in the
donor files these serve that assertion alone. A probe holds each limit that
such a case does not assert. It is an example of the package that runs the
case, and `make limits` runs it. The
[benchmark document](benchmarks/README.md#limits-of-the-taken-suites) states
its question, its cost and the exception that lets it hold a memory figure.

| Case | Difference |
| --- | --- |
| `long_headings_do_not_amplify_authoring_peak_storage` of the Markdown `authoring` test | The peak of working memory is not compared with its allowance. A comment on the case states what it checks. The probe [`authoring_peak`](crates/isotrip-markdown/examples/authoring_peak.rs) holds the limit with the donor's documents and allowance. |
| `numeric_refusals_keep_operands_paths_and_native_causes` of the typed model `formats` test | Reading the structured record of a refusal is not checked to make no allocation. The probe [`refusal_allocations`](conformance/identity/examples/refusal_allocations.rs) holds the limit with the donor's input and buffer. |

One case expects the same refusal in another form.

| Case | Difference |
| --- | --- |
| `depth_nodes_and_model_bounds_refuse_without_native_recursion` of the TOML `roundtrip` test | `isotrip-toml` reports the limit as `TomlError::Parse(Error::Limit { .. })`, where the donor crate reports `TomlError::Limit { .. }`. |

One case exceeds the same three limits with smaller data, because the data
that one test holds stays within 16 MiB. The probe
[`caller_limits`](crates/isotrip-mime/examples/caller_limits.rs) holds the
limits at the donor's sizes, and the
[MIME specification](crates/isotrip-mime/SPEC.md) states what it observes.

| Case | Difference |
| --- | --- |
| `large_original_source_and_header_multiset_have_only_caller_limits` of the MIME `lossless` test | The source has 385 bytes with a body line of 348 under source and line maxima of 384 and 255, where the donor source has 16,777,345 bytes under maxima of 16,777,344 and 16,777,215. Five headers meet a maximum of four, where 65,537 headers meet 65,536. Each refusal names the same resource and states the limit and the count. A comment on the case states this. |

The tests of the typed model run against `isotrip-value` from the package
[`conformance/identity`](conformance/identity/Cargo.toml), because
`isotrip-value` takes no PurRDF package, not even as a development
dependency. They come from the same revision with the same terms. Each test
has the text of its donor file apart from the path of the typed model, the
order of imports, the scoped lint expectations that the lints of the package
require and the difference stated above. Each golden image has the bytes of
its donor file.

| File | Donor file | History in PurRDF |
| --- | --- | --- |
| [`formats.rs`](conformance/identity/tests/formats.rs) | `crates/model/tests/formats.rs` | `e2f1c76e4`, `e064deb95`, `ba5927ccf`, `88e628b43`, `e4c24b388`, `521fc1495`, `47eabb0be`, `4155277f9`, `2328a7b14`, `dd92ebbea`, `9f784b5e2`, `34bc2e51d`, `6240abab6` |
| [`layout.rs`](conformance/identity/tests/layout.rs) | `crates/model/tests/layout.rs` | `551e61258`, `4226d4db0`, `35aa7ba34`, `d906987e0`, `5c71d0110`, `96690950f`, `7e51e6e94`, `9f784b5e2`, `988cca029` |
| [`stream.rs`](conformance/identity/tests/stream.rs) | `crates/model/tests/stream.rs` | `9f784b5e2` |
| [`typed_xml.rs`](conformance/identity/tests/typed_xml.rs) | `crates/model/tests/typed_xml.rs` | `24f9501cb`, `7995c0fc2`, `8ec330bee`, `dc772fc4e`, `387497511`, `ed8a8abb3`, `1b1942bea`, `695b84143` |
| [`typed_yaml.rs`](conformance/identity/tests/typed_yaml.rs) | `crates/model/tests/typed_yaml.rs` | `1989ae150`, `e4487814e`, `2bb8e11d3`, `e4c24b388`, `2328a7b14`, `695b84143` |
| [`golden/layout_kinds_32.hex`](conformance/identity/tests/golden/layout_kinds_32.hex) | `crates/model/tests/golden/layout_kinds_32.hex` | `551e61258` |
| [`golden/layout_pairs_132.hex`](conformance/identity/tests/golden/layout_pairs_132.hex) | `crates/model/tests/golden/layout_pairs_132.hex` | `551e61258` |
| [`golden/layout_status_256.hex`](conformance/identity/tests/golden/layout_status_256.hex) | `crates/model/tests/golden/layout_status_256.hex` | `551e61258` |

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
