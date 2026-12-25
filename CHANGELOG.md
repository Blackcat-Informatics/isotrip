<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Changelog

## Unreleased packages

- [Conversion reports](docs/capabilities/README.md#conversion-reports)
  compare what each step observably lost with its contract and its
  prediction. `Step::realized` and `Step::returned` are optional, and
  `Refusal` reports `E_LOSS` or `E_EVIDENCE` with the evidence gathered so
  far and no product. `Ledger::counts` gives the count view,
  `Ledger::standing` the losses that stand with their origin, and
  `Engine::convert_after` continues a ledger through a later repack.
  `Ledger::json` writes version 2, which states each observed occurrence
  once, and `Ledger::trig` states the report in the GMEOW interchange
  vocabulary. A language-tagged literal is charged for its tag and not its
  datatype, a triple term is charged once, and an assertion that a mapping
  does not select is charged only as unmapped.
- A table that lacks a source cell after it is reopened, and an RDF text
  target that cannot hold a named or empty graph, are refused with a
  `Refusal` that holds the admission, the contract and the prediction. The
  `transcode` host operation replies to a refusal with the status `refused`,
  the diagnostic and the refused report, and the CLI writes the requested
  ledger before it exits with the failure and prints one line for it, with
  control characters escaped and each text cut at 160 characters.
- `Carried::archive` names the archive of an earlier operation that
  recovers a standing loss. The RDF report states as delivered only the
  witness of its own operation, names the refused step as `reportSubject`,
  and takes its node names from the SHA-256 of what it states.
- `isotrip-ledger` inspects its values through `thin-rust-error`. The loss
  types implement `thin_rust_error::StructuredError` in place of
  `purrdf_hash::error::StructuredError`, and the fields `iri` and `datatype`
  of a loss graph name and a loss term report the kind `Identifier` in place
  of `Iri`. Codes and field names do not change. The other packages keep the
  traits of `purrdf-hash` until isotrip adopts PurRDF version 6, so that each
  published package changes its error traits once. The tests and examples
  that count allocations use `thin-rust-alloc-probe` in place of
  `purrdf-alloc-probe`.
- [Field mappings](docs/capabilities/README.md#field-mappings) resolve exact
  and explicitly bound predicates without a reasoner. `correspond`, `mapped`
  and `recover_mapped` take a `Resolution` in place of a schema dataset.
  RDFS inference is opt-in through the `isotrip-rdfs` package, which closes a
  schema together with the documents that it imports.
- [Borrowed dataset views](docs/capabilities/README.md#borrowed-dataset-views)
  such as pack readers and composites export through `Engine::export_view`
  and `Engine::mapped_view` with a `Carrier`. `Engine::freeze` keeps one
  frozen unit in the carrier for every target that needs it. A native RDF
  target reads the view without a frozen copy until the carrier holds a
  unit, and then reads the unit. `Product` gains `exclusions` and
  `dependencies`, and `Unit::owned_graphs` names the graphs that the assets
  own. `Adapter::write` takes any `FallibleDatasetView`, `Adapter::freeze`
  and `Adapter::export_view` are added, and `isotrip_rdf::Error` gains
  `Read` for a failed view. A direct export builds no dataset of the input,
  and its peak is still above that of a freeze: the serializer's model, the
  output read back and the labelling state of each side of the comparison
  each hold the text for a time. For a pack view of 1,024 rows with
  1,048,576 bytes of literal text, a direct `TriG` export peaks at 8,274,589
  bytes and a freeze of the same view at 1,234,585 bytes.
- `datasets_equal` reads the rows of each input once, through canonical
  labelling, and builds no dataset from either input. For each side it holds
  the labelling state: the interned constants and lines and the canonical
  line sequence. `ComparisonError::InvalidProjection` is removed, and
  `isotrip_model` exports `Budget`.
- The [`Model` derive](crates/isotrip-derive/src/lib.rs) takes a field
  default as a value: `#[model(default = 14)]`,
  `#[model(default = "Berkeley Mono")]`, `#[model(default = Weight::Bold)]`
  or a call such as `#[model(default = fallback())]`. A string literal is
  the text itself and converts into the type of the field.
  `#[model(default)]` on a structure, or on one variant of an enum, writes
  `Default` from the same field defaults, so an empty record reads as
  `Default::default()`. This changes the meaning of `default = path` and
  `default = "path"`, which called the function `path`. A bare path is now
  a value and fails to compile where it names a function. A string fails to
  compile on a field whose type has no conversion from `&str`. On a text
  field such as `String` a string still compiles, and the field takes the
  path as its text. Search with the pattern `default *= *"` to find those
  uses and write each function as a call, `default = path()`.
- [Typed resources](docs/capabilities/README.md#typed-resources) are the
  module `isotrip_rdf::resource`. It holds `Mapping`, `Field`,
  `ResourceRef`, `ResourceModel`, `read_resource`, `write_resource`,
  `open_resource_edit`, `NativeTerm`, `ModelLiteral` and `LayoutBinding`,
  under the item names of `purrdf_rdf::resource`. A derived type names the
  module with `#[model(resource = ::isotrip_rdf::resource)]`. `isotrip-rdf`
  depends on `isotrip-value`, `purrdf-xsd` and `purrdf-hash`.
- The [`Model` derive](crates/isotrip-derive/src/lib.rs) gains these
  settings, and its rustdoc maps every `serde` attribute to its counterpart
  with each difference in behavior:
  - `skip_if = PREDICATE` and `skip_if_default` leave a named field out on
    writing. Both need a default on the field, so that the field reads back.
  - `rename_all = "RULE"` takes the eight case rules of `serde` on a
    structure, an enum or a variant with named fields.
  - `ignore_unknown_fields` on a structure with named fields, or on an enum
    with a record variant, passes over a field that the record does not
    name: the reader reads its value whole, within the format's bounds, and
    drops it. The record that holds a `flatten` field decides for the
    fields of the flattened record.
  - `from = TYPE` and `try_from = TYPE` read through another type, and a
    refusal keeps its original error in a `ConversionError`. `into = TYPE`
    writes through `From<&Self> for TYPE`, a borrowed conversion. A wrong
    type in one of these settings, or in `encode_with` and `decode_with`,
    is reported at the setting.
  - `encode_with = path` and `decode_with = path` replace one direction of
    a field's mapping.
  - `transparent` writes and reads a structure as its one field, also as a
    map key.
  - `deny_unknown_fields` fails to compile with a message that refusal is
    the default; remove the setting.
- A derived record refuses a field that it does not name, as before. The
  refusal is now `ModelErrorKind::UnknownField` in place of a mismatch that
  expects a "unique known model field". It names the field and every
  accepted name, and its path still ends in the field.
- `ReadHint` gains `PassOver`, which reads a value that no model reads: any
  value that is well-formed in the format arrives without a model reading,
  and a malformed value is refused. Every reader of `isotrip-value` answers
  it; a reader written elsewhere meets it in its arm for other hints, which
  `#[non_exhaustive]` already requires.
- `isotrip-value` maps `BTreeMap`, `HashMap`, `BTreeSet` and `HashSet`. A
  map or set is written in key order, so the key type of a `HashMap` or
  `HashSet` needs `Ord`. A repeated key or set member is refused on reading.
  YAML carries keys of integer types. JSON and TOML hold text keys and
  refuse an integer key, and every format takes a unit variant, a newtype
  of text and a `transparent` structure of text as a key.
- The typed reading and writing of TOML moves from `isotrip-toml` into
  `isotrip-value` as the module `toml`, beside `json` and `yaml`, so a
  program that reads its settings from TOML resolves no RDF model.
  `isotrip_toml::typed::{Toml, Reader, Writer, LocalDate, LocalDateTime,
  LocalTime, OffsetDateTime}` become `isotrip_value::toml::{...}` under the
  same names, and so do `isotrip_toml::{Bounds, Float, Key, Kind, Location,
  Node, Scalar, Statement, TableOrigin}`. The parser is public as
  `isotrip_value::toml::parse_bytes` with `Retain` and `Parsed`. The parser's
  refusals are `isotrip_value::toml::Error`, which `TomlError::Parse`
  carries in place of the variants `Utf8`, `Syntax` and `Limit`; their
  diagnostic codes are unchanged. A storage refusal while parsing is
  `TomlError::Parse(Error::Storage)`, so a match on `TomlError::Storage`
  sees only a storage refusal outside the parser. `source()` of a
  `TomlError::Parse` returns the parser's error, whose text equals the
  outer text, so a printed chain of causes shows the text twice.
  `Node::sealed` is public, as `isotrip-toml` reads it from another
  package. `python3 -B tools/check.py workspace`
  refuses any PurRDF package other than `purrdf-hash`, `purrdf-lex` and
  `purrdf-xsd` among the resolved dependencies of the example program
  `crates/isotrip-value/examples/settings.rs`.
- The JSON reader of `isotrip-value` words its refusal of a number that the
  destination type cannot hold as `value is not a readable representable JSON
  number`, in place of `value is not a readable a representable JSON number`.
  The `expected` of `ModelErrorKind::Malformed` is `representable JSON
  number` in place of `a representable JSON number`, as the YAML reader
  words its own. The cause keeps its text, `expected a representable JSON
  number`. No other message changes.

## Edition 0.3 working draft

- The [binary protocol](spec/protocol/isotrip-specification-0.3.md)
  adds the Radio-1 datagram profile and the `predicate-1` layout. Existing
  valid 0.2 files keep wire revision `00 02` and need no rewriting.
- The [fidelity contract](spec/fidelity/isotrip-fidelity-0.3.md)
  defines recovery requirements and evidence for conversions, including
  direct exchanges between native formats.
- The [reference kit](reference/isotrip-0.3/README.md) includes a C99
  field codec, gateway examples, conversion checks and reproducible studies.
  It preserves the earlier wire laboratory for comparison.
