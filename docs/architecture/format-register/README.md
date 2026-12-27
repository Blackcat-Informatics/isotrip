<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Format register

A format is a definition, and code names no format. This directory records each place
that breaks the rule as a bypass, and each invariant or reusable operation as an
annotation. `python3 -B tools/check.py formats` lets the set of bypasses only shrink,
apart from the row of a place that the register missed.
`python3 -B tools/formats.py document` writes this document.

## Figures

| Kind | Bypass rows | Annotation rows | Definition rows |
| --- | ---: | ---: | ---: |
| direction | 134 | 0 | 8 |
| limit | 106 | 49 | 0 |
| route | 41 | 0 | 0 |
| selector | 193 | 13 | 4 |
| total | 474 | 62 | 12 |

The figure of the register is 474 bypass rows. Name rows are counted
apart. Each states how often one source file names one format:

| Name rows | Count |
| --- | ---: |
| rows that hold a bypass | 153 |
| rows that hold none | 7 |
| occurrences | 981 |
| occurrences that are bypasses | 962 |

## What the guard does not find

- The scan reads the files and the names that `scope.toml` lists. Another spelling of a
  format, a file outside the scanned trees, and a file or a directory with a name that
  `scope.toml` leaves out, pass unseen.
- In a Rust file the scan leaves out the body of each inline module under
  `#[cfg(test)]` and reads all other code. It leaves such a module out inside a macro
  call too, where the macro can drop the attribute.
- In a JavaScript or TypeScript file a slash opens a regular expression literal only
  after the word `return` or one of the characters `( , = : [ ! & | ? { } ;`, with or
  without white space between them. After anything else, such as an arrow, a closing
  parenthesis, another word or a comment, the scan reads the slash as a division, and
  two slashes in such a literal then open a comment. A closing brace can end a value,
  and the scan reads a division after one as the start of a literal.
- The scan leaves out the scheme and the host of a URL. A name in the path of a URL or
  in a `urn:` counts.
- A name row counts the occurrences of one name in one file. A change that removes one
  occurrence and adds another in the same file passes.
- A direction, a limit, a selector and a route are found by reading the code. The guard
  checks the anchor of each listed row and does not find a place that has no row. An
  anchor counts where a name counts: outside comments and outside test modules.
- The class of a limit, the kind of a selector and the bypasses among the occurrences of
  a name are judgments. Review checks them.
- A change of `scope.toml` changes what the scan reads. The guard refuses a scope that
  reads less than the scope of the earlier revision, and one under which a file of the
  earlier revision loses a name. An entry for a path that the earlier revision does not
  hold passes, and review checks it.
- A row leaves the register, or moves to another path or anchor, only where the text
  of its anchor no longer occurs in the file that it named. The guard seeks the text in
  that file alone. A change that rewrites the text and keeps what the code does passes,
  and so does one that renames the file or moves the code to another file and drops the
  rows. `python3 -B tools/formats.py since REVISION` prints each row that left or moved
  and each count that fell, name rows included. Review checks that the change removed
  the place or names the same one, and that it did not spell a name another way.
- A place that the register missed gets its row only in a change that leaves the file
  of the place byte for byte as the earlier revision holds it. There a new row, an
  annotation that becomes a bypass and a higher count pass.
  `python3 -B tools/formats.py since REVISION` prints each such row, and the pull
  request lists it. The guard cannot tell a place that the register missed from one
  that an earlier change added without a row.
- A refusal that an outside package raises and the code passes on has no row.
- The hosted check holds a pull request to its base and a push to the head that the
  branch had before it. It reports after the push, and the commit hook refuses before
  it. The guard holds each change to the revision before it and keeps no record of its
  own: a change that lands although its check failed is the revision that the next
  change is held to.
- A row has the state `definition` only where it names a behaviour case in `case` and
  that case has the state `met`. The guard checks that link and prints each row that
  came to the state. The page case runs the same input through two publications.
  Independent readers check the typed transfers. A new catalog supplies a framed
  stream and a quoted climate projection to one binary. Review checks each link
  between the operation and the declaration that selects it.

## Documents that isotrip defines

A document that isotrip itself defines and that another party reads is a format, and
it gets a definition under its own version. The bootstrap is the one exception: the
encoding in which a definition arrives, and the envelope in which the host states
permissions and ceilings. A direction of such a document states its class in `own`. A
row of either class counts as a bypass while its state is `bypass`.

| Class | Direction rows |
| --- | ---: |
| `format` | 59 |
| `invariant` | 0 |

## Limits

A limit row records a number that the code states and beyond which it refuses, reports
a problem, cuts or clamps. It also records each use of a preset of limits, which is a
bypass while the code selects it. These have no row: a number by which a grammar tells
one construct from another, which belongs to the reader; the size of a fixed structure,
also where the code charges that size against a ceiling of the caller; a code or an
identifier; a conversion that fails or saturates at the width of an integer type; a
preset used where none of its limits can apply; and storage that the code admits
without a ceiling of its own where a limit of the caller or the size of the input
bounds it.

| Class | Rows | State |
| --- | ---: | --- |
| `policy` | 106 | `bypass` |
| `invariant` | 26 | `annotation` |
| `accounting` | 23 | `annotation` |

## Selectors

A selector row of the kind `refusal` records a place where a reader refuses input that
the format allows, or a writer refuses a value that the model allows. These have no
row: a check that the grammar of the format requires; a mismatch with a mapping or a
profile that the caller declares; a value that does not fit its target type; the
refusal of a value for which no spelling reads back and no loss code is registered,
such as a member that occurs twice; the refusal of a query whose replay can differ;
and a refusal that an outside package raises.

| Kind | Bypass rows | Annotation rows | Definition rows |
| --- | ---: | ---: | ---: |
| `table` | 54 | 0 | 0 |
| `dispatch` | 21 | 0 | 0 |
| `default` | 11 | 0 | 0 |
| `entry` | 15 | 13 | 0 |
| `refusal` | 72 | 0 | 3 |
| `policy` | 20 | 0 | 1 |

## Directions

A direction row records a function that reads or writes the octets of a format. A
direction with the state `bypass` does not run from a definition. A part of a format
has a row of its own only where the register names the part as a format. A mapping
between a dataset and typed records under a layout that the caller declares reads no
octets and has no row.

| Row | Format | Edition | Direction | Model | Path | Own | State |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `direction:isotrip-columnar:arrow-matrix-read` | `Arrow IPC matrix` | `V5` | `read` | matrix | `crates/isotrip-columnar/src/lib.rs` |  | `bypass` |
| `direction:isotrip-columnar:arrow-matrix-write` | `Arrow IPC matrix` | `V5` | `write` | matrix | `crates/isotrip-columnar/src/lib.rs` |  | `bypass` |
| `direction:isotrip-columnar:arrow-read` | `Arrow IPC` | `V5` | `read` | typed records | `crates/isotrip-columnar/src/ipc.rs` |  | `definition` |
| `direction:isotrip-columnar:arrow-schema-read` | `Arrow IPC` | `V5` | `read` | typed records | `crates/isotrip-columnar/src/ipc.rs` |  | `definition` |
| `direction:isotrip-columnar:arrow-write` | `Arrow IPC` | `V5` | `write` | typed records | `crates/isotrip-columnar/src/ipc/writer.rs` |  | `definition` |
| `direction:isotrip-columnar:parquet-infer` | `Parquet` | `2.10.0` | `infer` | typed records | `crates/isotrip-columnar/src/parquet/reader.rs` |  | `definition` |
| `direction:isotrip-columnar:parquet-read` | `Parquet` | `2.10.0` | `read` | typed records | `crates/isotrip-columnar/src/parquet/reader.rs` |  | `definition` |
| `direction:isotrip-columnar:parquet-write` | `Parquet` | `2.10.0` | `write` | typed records | `crates/isotrip-columnar/src/parquet/writer.rs` |  | `definition` |
| `direction:isotrip-convert:arrow-cover` | `Arrow IPC` | `V5` | `cover` | source-bearing unit | `crates/isotrip-convert/src/columnar.rs` |  | `bypass` |
| `direction:isotrip-convert:bytes-copy` | `bytes` | not stated | `copy` | octets | `crates/isotrip-convert/src/lib.rs` |  | `bypass` |
| `direction:isotrip-convert:bytes-read` | `bytes` | not stated | `read` | octets | `crates/isotrip-convert/src/lib.rs` |  | `bypass` |
| `direction:isotrip-convert:conversion-report-json-write` | `conversion report JSON` | `2` | `write` | typed records | `crates/isotrip-convert/src/report.rs` | `format` | `bypass` |
| `direction:isotrip-convert:conversion-report-trig-write` | `conversion report TriG` | not stated | `write` | graph | `crates/isotrip-convert/src/rdf_report.rs` | `format` | `bypass` |
| `direction:isotrip-convert:csv-cover` | `CSV` | not stated | `cover` | source-bearing unit | `crates/isotrip-convert/src/lib.rs` |  | `bypass` |
| `direction:isotrip-convert:csv-records-read` | `CSV` | not stated | `read` | typed records | `crates/isotrip-convert/src/records.rs` |  | `bypass` |
| `direction:isotrip-convert:csv-records-write` | `CSV` | `RFC 4180` | `write` | typed records | `crates/isotrip-convert/src/records.rs` |  | `bypass` |
| `direction:isotrip-convert:gzip-read` | `gzip` | `RFC 1952` | `read` | octets | `crates/isotrip-convert/src/plan.rs` |  | `bypass` |
| `direction:isotrip-convert:gzip-write` | `gzip` | `RFC 1952` | `write` | octets | `crates/isotrip-convert/src/plan.rs` |  | `bypass` |
| `direction:isotrip-convert:json-records-read` | `JSON` | not stated | `read` | typed records | `crates/isotrip-convert/src/records.rs` |  | `bypass` |
| `direction:isotrip-convert:json-records-write` | `JSON` | not stated | `write` | typed records | `crates/isotrip-convert/src/records.rs` |  | `bypass` |
| `direction:isotrip-convert:parquet-cover` | `Parquet` | `2.10.0` | `cover` | source-bearing unit | `crates/isotrip-convert/src/columnar.rs` |  | `bypass` |
| `direction:isotrip-exchange:climate-context-read` | `climate-context-1` | `1` | `read` | typed records | `crates/isotrip-exchange/src/climate.rs` | `format` | `bypass` |
| `direction:isotrip-exchange:climate-context-write` | `climate-context-1` | `1` | `write` | typed records | `crates/isotrip-exchange/src/climate.rs` | `format` | `bypass` |
| `direction:isotrip-exchange:climate-flat-read` | `climate flat CSV` | `climate-flat-1` | `read` | matrix | `crates/isotrip-exchange/src/climate.rs` |  | `definition` |
| `direction:isotrip-exchange:climate-flat-write` | `climate flat CSV` | `climate-flat-1` | `write` | matrix | `crates/isotrip-exchange/src/climate.rs` |  | `definition` |
| `direction:isotrip-exchange:contract-read` | `isotrip-ledger-1 contract` | `1` | `read` | typed records | `crates/isotrip-exchange/src/contract.rs` | `format` | `bypass` |
| `direction:isotrip-exchange:exchange-command-read` | `profile exchange command` | not stated | `read` | typed records | `crates/isotrip-exchange/src/lib.rs` | `format` | `bypass` |
| `direction:isotrip-exchange:exchange-reply-write` | `profile exchange reply` | not stated | `write` | typed records | `crates/isotrip-exchange/src/lib.rs` | `format` | `bypass` |
| `direction:isotrip-exchange:json-document-read` | `JSON` | `RFC 8259` | `read` | ordered tree | `crates/isotrip-exchange/src/document.rs` |  | `bypass` |
| `direction:isotrip-exchange:logical-rows-write` | `logical JSON rows` | `1` | `write` | typed records | `crates/isotrip-exchange/src/logical.rs` | `format` | `bypass` |
| `direction:isotrip-exchange:projection-write` | `isotrip-ledger-1 projection` | `1` | `write` | typed records | `crates/isotrip-exchange/src/contract.rs` | `format` | `bypass` |
| `direction:isotrip-exchange:realization-write` | `isotrip-ledger-1 realization` | `1` | `write` | typed records | `crates/isotrip-exchange/src/contract.rs` | `format` | `bypass` |
| `direction:isotrip-gpd:gpd-binding-read` | `gpd-2007-v1 binding` | `gpd-2007-v1` | `read` | typed records | `crates/isotrip-gpd/src/binding.rs` | `format` | `bypass` |
| `direction:isotrip-gpd:gpd-binding-write` | `gpd-2007-v1 binding` | `gpd-2007-v1` | `write` | typed records | `crates/isotrip-gpd/src/binding.rs` | `format` | `bypass` |
| `direction:isotrip-gpd:gpd-csv-read` | `CSV` | `gpd-2007-v1` | `read` | typed values | `crates/isotrip-gpd/src/value.rs` |  | `bypass` |
| `direction:isotrip-gpd:gpd-declaration-read` | `gpd-2007-v1 type expression` | `gpd-2007-v1` | `read` | typed values | `crates/isotrip-gpd/src/domain.rs` | `format` | `bypass` |
| `direction:isotrip-gpd:gpd-json-read` | `JSON` | `gpd-2007-v1` | `read` | typed values | `crates/isotrip-gpd/src/value.rs` |  | `bypass` |
| `direction:isotrip-gpd:gpd-json-write` | `JSON` | `gpd-2007-v1` | `write` | typed values | `crates/isotrip-gpd/src/value.rs` |  | `bypass` |
| `direction:isotrip-gpd:gpd-values-read` | `gpd-values` | `gpd-2007-v1` | `read` | typed values | `crates/isotrip-gpd/src/value.rs` | `format` | `bypass` |
| `direction:isotrip-gpd:gpd-values-write` | `gpd-values` | `gpd-2007-v1` | `write` | typed values | `crates/isotrip-gpd/src/value.rs` | `format` | `bypass` |
| `direction:isotrip-json:json-cover` | `JSON` | `RFC 8259` | `cover` | source-bearing unit | `crates/isotrip-json/src/decode.rs` |  | `bypass` |
| `direction:isotrip-json:json-describe` | `JSON` | `RFC 8259` | `describe` | graph | `crates/isotrip-json/src/project.rs` |  | `bypass` |
| `direction:isotrip-json:json-edit` | `JSON` | `RFC 8259` | `edit` | ordered tree | `crates/isotrip-json/src/edit.rs` |  | `bypass` |
| `direction:isotrip-json:json-read` | `JSON` | `RFC 8259` | `read` | ordered tree | `crates/isotrip-json/src/lib.rs` |  | `bypass` |
| `direction:isotrip-ledger:gts-loss-matrix-json-write` | `RDF and GTS loss matrix JSON` | not stated | `write` | typed records | `crates/isotrip-ledger/src/lib.rs` | `format` | `bypass` |
| `direction:isotrip-ledger:loss-ledger-json-write` | `loss ledger JSON` | not stated | `write` | typed records | `crates/isotrip-ledger/src/lib.rs` | `format` | `bypass` |
| `direction:isotrip-ledger:loss-matrix-json-write` | `loss matrix JSON` | not stated | `write` | typed records | `crates/isotrip-ledger/src/lib.rs` | `format` | `bypass` |
| `direction:isotrip-markdown:markdown-author` | `Markdown` | not stated | `author` | ordered tree | `crates/isotrip-markdown/src/syntax/authoring.rs` |  | `bypass` |
| `direction:isotrip-markdown:markdown-code-span-edit` | `Markdown` | not stated | `edit` | source-bearing unit | `crates/isotrip-markdown/src/syntax/code_span.rs` |  | `bypass` |
| `direction:isotrip-markdown:markdown-cover` | `Markdown` | not stated | `cover` | source-bearing unit | `crates/isotrip-markdown/src/decode.rs` |  | `bypass` |
| `direction:isotrip-markdown:markdown-parse` | `Markdown` | not stated | `parse` | ordered tree | `crates/isotrip-markdown/src/syntax/mod.rs` |  | `bypass` |
| `direction:isotrip-markdown:markdown-read` | `Markdown` | not stated | `read` | ordered tree | `crates/isotrip-markdown/src/lib.rs` |  | `bypass` |
| `direction:isotrip-markdown:markdown-render` | `Markdown` | not stated | `render` | graph | `crates/isotrip-markdown/src/claims.rs` |  | `bypass` |
| `direction:isotrip-markdown:markdown-syntax-read` | `Markdown` | not stated | `read-syntax` | ordered tree | `crates/isotrip-markdown/src/lib.rs` |  | `bypass` |
| `direction:isotrip-mime:mime-cover` | `MIME` | `RFC 2045` | `cover` | source-bearing unit | `crates/isotrip-mime/src/decode.rs` |  | `bypass` |
| `direction:isotrip-mime:mime-describe` | `MIME` | `RFC 2045` | `describe` | graph | `crates/isotrip-mime/src/project.rs` |  | `bypass` |
| `direction:isotrip-mime:mime-read` | `MIME` | `RFC 2045` | `read` | ordered tree | `crates/isotrip-mime/src/parse.rs` |  | `bypass` |
| `direction:isotrip-mime:mime-transfer-read` | `MIME` | `RFC 2045` | `decode` | octets | `crates/isotrip-mime/src/model.rs` |  | `bypass` |
| `direction:isotrip-model:asset-csv-describe` | `CSV` | `0.3` | `describe` | graph | `crates/isotrip-model/src/profiles.rs` |  | `bypass` |
| `direction:isotrip-model:asset-json-describe` | `JSON` | `0.3` | `describe` | graph | `crates/isotrip-model/src/profiles.rs` |  | `bypass` |
| `direction:isotrip-model:asset-lines-describe` | `UTF-8 lines` | `0.3` | `describe` | graph | `crates/isotrip-model/src/profiles.rs` |  | `bypass` |
| `direction:isotrip-model:csv-read` | `CSV` | `0.3` | `read` | matrix | `crates/isotrip-model/src/profiles.rs` |  | `bypass` |
| `direction:isotrip-org:org-author` | `Org` | not stated | `author` | source-bearing unit | `crates/isotrip-org/src/graph.rs` |  | `bypass` |
| `direction:isotrip-org:org-cover` | `Org` | not stated | `cover` | source-bearing unit | `crates/isotrip-org/src/graph.rs` |  | `bypass` |
| `direction:isotrip-org:org-describe` | `Org` | not stated | `describe` | graph | `crates/isotrip-org/src/graph.rs` |  | `bypass` |
| `direction:isotrip-org:org-edit` | `Org` | not stated | `edit` | source-bearing unit | `crates/isotrip-org/src/edit.rs` |  | `bypass` |
| `direction:isotrip-org:org-read` | `Org` | not stated | `read` | ordered tree | `crates/isotrip-org/src/lib.rs` |  | `bypass` |
| `direction:isotrip-profile:declaration-read` | `isotrip-profile-1 declaration` | `1` | `read` | typed records | `crates/isotrip-profile/src/grammar.rs` | `format` | `bypass` |
| `direction:isotrip-profile:logical-rows-read` | `logical JSON rows` | `1` | `read` | typed records | `crates/isotrip-profile/src/execute.rs` | `format` | `bypass` |
| `direction:isotrip-profile:projection-graph-read` | `isotrip-profile-1 projection graph` | `1` | `read` | graph | `crates/isotrip-profile/src/rdf/inverse.rs` | `format` | `bypass` |
| `direction:isotrip-profile:projection-graph-write` | `isotrip-profile-1 projection graph` | `1` | `write` | graph | `crates/isotrip-profile/src/rdf.rs` | `format` | `bypass` |
| `direction:isotrip-radio:radio-read` | `Radio-1` | `0.3` | `read` | typed records | `crates/isotrip-radio/src/lib.rs` | `format` | `bypass` |
| `direction:isotrip-radio:radio-write` | `Radio-1` | `0.3` | `write` | typed records | `crates/isotrip-radio/src/lib.rs` | `format` | `bypass` |
| `direction:isotrip-rdf:layout-binding-read` | `pinned fixed layout` | not stated | `read` | graph | `crates/isotrip-rdf/src/resource/layout.rs` | `format` | `bypass` |
| `direction:isotrip-rdf:layout-binding-write` | `pinned fixed layout` | not stated | `write` | graph | `crates/isotrip-rdf/src/resource/layout.rs` | `format` | `bypass` |
| `direction:isotrip-rdf:nquads-read` | `N-Quads` | `1.2` | `read` | graph | `crates/isotrip-rdf/src/read.rs` |  | `bypass` |
| `direction:isotrip-rdf:nquads-write` | `N-Quads` | `1.2` | `write` | graph | `crates/isotrip-rdf/src/write.rs` |  | `bypass` |
| `direction:isotrip-rdf:ntriples-read` | `N-Triples` | `1.2` | `read` | graph | `crates/isotrip-rdf/src/read.rs` |  | `bypass` |
| `direction:isotrip-rdf:ntriples-write` | `N-Triples` | `1.2` | `write` | graph | `crates/isotrip-rdf/src/write.rs` |  | `bypass` |
| `direction:isotrip-rdf:trig-read` | `TriG` | `1.2` | `read` | graph | `crates/isotrip-rdf/src/read.rs` |  | `bypass` |
| `direction:isotrip-rdf:trig-write` | `TriG` | `1.2` | `write` | graph | `crates/isotrip-rdf/src/write.rs` |  | `bypass` |
| `direction:isotrip-rdf:turtle-read` | `Turtle` | `1.2` | `read` | graph | `crates/isotrip-rdf/src/read.rs` |  | `bypass` |
| `direction:isotrip-rdf:turtle-write` | `Turtle` | `1.2` | `write` | graph | `crates/isotrip-rdf/src/write.rs` |  | `bypass` |
| `direction:isotrip-toml:toml-cover` | `TOML` | `1.1` | `cover` | source-bearing unit | `crates/isotrip-toml/src/codec.rs` |  | `bypass` |
| `direction:isotrip-toml:toml-describe` | `TOML` | `1.1` | `describe` | graph | `crates/isotrip-toml/src/codec.rs` |  | `bypass` |
| `direction:isotrip-toml:toml-edit` | `TOML` | `1.1` | `edit` | ordered tree | `crates/isotrip-toml/src/edit.rs` |  | `bypass` |
| `direction:isotrip-toml:toml-read` | `TOML` | `1.1` | `read` | ordered tree | `crates/isotrip-toml/src/lib.rs` |  | `bypass` |
| `direction:isotrip-value:cbor-read` | `CBOR` | `RFC 8949` | `read` | typed values | `crates/isotrip-value/src/cbor.rs` |  | `bypass` |
| `direction:isotrip-value:cbor-write` | `CBOR` | `RFC 8949` | `write` | typed values | `crates/isotrip-value/src/cbor.rs` |  | `bypass` |
| `direction:isotrip-value:frame-read` | `framed model stream` | not stated | `read` | typed values | `crates/isotrip-value/src/stream.rs` | `format` | `bypass` |
| `direction:isotrip-value:frame-read-async` | `framed model stream` | not stated | `read-async` | typed values | `crates/isotrip-value/src/stream.rs` | `format` | `bypass` |
| `direction:isotrip-value:frame-write` | `framed model stream` | not stated | `write` | typed values | `crates/isotrip-value/src/stream.rs` | `format` | `bypass` |
| `direction:isotrip-value:json-record-read` | `JSON` | `RFC 8259` | `read` | typed values | `crates/isotrip-value/src/json/record.rs` |  | `bypass` |
| `direction:isotrip-value:json-record-write` | `JSON` | `RFC 8259` | `write` | typed values | `crates/isotrip-value/src/json/record.rs` |  | `bypass` |
| `direction:isotrip-value:json-typed-read` | `JSON` | `RFC 8259` | `read` | typed values | `crates/isotrip-value/src/json.rs` |  | `bypass` |
| `direction:isotrip-value:json-typed-write` | `JSON` | `RFC 8259` | `write` | typed values | `crates/isotrip-value/src/json.rs` |  | `bypass` |
| `direction:isotrip-value:layout-open` | `pinned fixed layout` | not stated | `open` | typed records | `crates/isotrip-value/src/layout/image.rs` | `format` | `bypass` |
| `direction:isotrip-value:layout-read` | `pinned fixed layout` | not stated | `read` | typed records | `crates/isotrip-value/src/layout/image.rs` | `format` | `bypass` |
| `direction:isotrip-value:layout-relayout` | `pinned fixed layout` | not stated | `relayout` | typed records | `crates/isotrip-value/src/layout/image.rs` | `format` | `bypass` |
| `direction:isotrip-value:layout-write` | `pinned fixed layout` | not stated | `write` | typed records | `crates/isotrip-value/src/layout/image.rs` | `format` | `bypass` |
| `direction:isotrip-value:toml-parse` | `TOML` | `1.1` | `parse` | ordered tree | `crates/isotrip-value/src/toml/parse.rs` |  | `bypass` |
| `direction:isotrip-value:toml-typed-read` | `TOML` | `1.1` | `read` | typed values | `crates/isotrip-value/src/toml.rs` |  | `bypass` |
| `direction:isotrip-value:toml-typed-write` | `TOML` | `1.1` | `write` | typed values | `crates/isotrip-value/src/toml.rs` |  | `bypass` |
| `direction:isotrip-value:xml-read` | `XML` | `1.0` | `read` | typed values | `crates/isotrip-value/src/xml.rs` |  | `bypass` |
| `direction:isotrip-value:xml-write` | `XML` | `1.0` | `write` | typed values | `crates/isotrip-value/src/xml.rs` |  | `bypass` |
| `direction:isotrip-value:yaml-document-read` | `YAML` | `1.2` | `read` | typed values | `crates/isotrip-value/src/yaml.rs` |  | `bypass` |
| `direction:isotrip-value:yaml-document-write` | `YAML` | `1.2` | `write` | typed values | `crates/isotrip-value/src/yaml.rs` |  | `bypass` |
| `direction:isotrip-value:yaml-stream-read` | `YAML stream` | `1.2` | `read` | typed values | `crates/isotrip-value/src/yaml.rs` |  | `bypass` |
| `direction:isotrip-value:yaml-stream-write` | `YAML stream` | `1.2` | `write` | typed values | `crates/isotrip-value/src/yaml.rs` |  | `bypass` |
| `direction:isotrip-wire:itp-archive-read` | `itp Archive` | `0.3` | `read` | source-bearing unit | `crates/isotrip-wire/src/read.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-archive-write` | `itp Archive` | `0.3` | `write` | source-bearing unit | `crates/isotrip-wire/src/file/output.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-compact-read` | `itp Compact` | `0.3` | `read` | source-bearing unit | `crates/isotrip-wire/src/read.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-compact-write` | `itp Compact` | `0.3` | `write` | source-bearing unit | `crates/isotrip-wire/src/file/output.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-envelope-write` | `itp` | `0.3` | `write` | octets | `crates/isotrip-wire/src/write.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-map-read` | `itp MAP` | `0.3` | `read` | source-bearing unit | `crates/isotrip-wire/src/assets/map.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-stream-read` | `itp Stream` | `0.3` | `read` | source-bearing unit | `crates/isotrip-wire/src/read.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-stream-write` | `itp Stream` | `0.3` | `write` | source-bearing unit | `crates/isotrip-wire/src/file/output.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-table-read` | `itp TABLE` | `0.3` | `read` | matrix | `crates/isotrip-wire/src/assets/table.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-unit-read` | `itp` | `0.3` | `open` | source-bearing unit | `crates/isotrip-wire/src/file.rs` | `format` | `bypass` |
| `direction:isotrip-wire:itp-zstd-read` | `Zstandard` | not stated | `read` | octets | `crates/isotrip-wire/src/payload.rs` |  | `bypass` |
| `direction:isotrip-yaml:yaml-cover` | `YAML` | `1.2` | `cover` | source-bearing unit | `crates/isotrip-yaml/src/decode.rs` |  | `bypass` |
| `direction:isotrip-yaml:yaml-describe` | `YAML` | `1.2` | `describe` | graph | `crates/isotrip-yaml/src/project.rs` |  | `bypass` |
| `direction:isotrip-yaml:yaml-edit` | `YAML` | `1.2` | `edit` | ordered tree | `crates/isotrip-yaml/src/edit.rs` |  | `bypass` |
| `direction:isotrip-yaml:yaml-read` | `YAML` | `1.2` | `read` | ordered tree | `crates/isotrip-yaml/src/model.rs` |  | `bypass` |
| `direction:isotrip:chain-triples-write` | `composition digest triples` | not stated | `write` | typed records | `crates/isotrip/src/chain.rs` | `format` | `bypass` |
| `direction:isotrip:command-error-reply-write` | `host reply JSON` | not stated | `write` | typed records | `crates/isotrip/src/command.rs` | `format` | `bypass` |
| `direction:isotrip:command-read` | `host command JSON` | not stated | `read` | typed records | `crates/isotrip/src/command.rs` | `format` | `bypass` |
| `direction:isotrip:command-reply-write` | `host reply JSON` | not stated | `write` | typed records | `crates/isotrip/src/command.rs` | `format` | `bypass` |
| `direction:isotrip:contract-write` | `isotrip-ledger-1 contract` | `1` | `write` | typed records | `crates/isotrip/src/ledger.rs` | `format` | `bypass` |
| `direction:isotrip:control-read` | `control request JSON` | `0.3` | `read` | typed records | `crates/isotrip/src/control.rs` | `format` | `bypass` |
| `direction:isotrip:csv-matrix-read` | `CSV` | `0.3` | `read` | matrix | `crates/isotrip/src/csv.rs` |  | `bypass` |
| `direction:isotrip:csv-matrix-write` | `CSV` | `0.3` | `write` | matrix | `crates/isotrip/src/csv.rs` |  | `bypass` |
| `direction:isotrip:csv-shape-read` | `csv-shape-1` | `1` | `read` | typed records | `crates/isotrip/src/csv.rs` | `format` | `bypass` |
| `direction:isotrip:csv-shape-write` | `csv-shape-1` | `1` | `write` | typed records | `crates/isotrip/src/csv.rs` | `format` | `bypass` |
| `direction:isotrip:discovery-reply-write` | `discovery reply JSON` | not stated | `write` | typed records | `crates/isotrip/src/operations.rs` | `format` | `bypass` |
| `direction:isotrip:inspection-reply-write` | `inspection reply JSON` | not stated | `write` | typed records | `crates/isotrip/src/operations.rs` | `format` | `bypass` |
| `direction:isotrip:json-matrix-read` | `JSON matrix` | `0.3` | `read` | matrix | `crates/isotrip/src/csv.rs` | `format` | `bypass` |
| `direction:isotrip:json-matrix-write` | `JSON matrix` | `0.3` | `write` | matrix | `crates/isotrip/src/csv.rs` | `format` | `bypass` |
| `direction:isotrip:projection-write` | `isotrip-ledger-1 projection` | `1` | `write` | typed records | `crates/isotrip/src/ledger.rs` | `format` | `bypass` |
| `direction:isotrip:realization-write` | `isotrip-ledger-1 realization` | `1` | `write` | typed records | `crates/isotrip/src/ledger.rs` | `format` | `bypass` |
| `direction:isotrip:report-read` | `report JSON` | `0.3` | `read` | typed records | `crates/isotrip/src/transfer.rs` | `format` | `bypass` |
| `direction:isotrip:report-write` | `report JSON` | `0.3` | `write` | typed records | `crates/isotrip/src/control.rs` | `format` | `bypass` |
