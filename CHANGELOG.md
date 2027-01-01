<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Changelog

## Packages 0.4.0

- A language 1 profile admits every type expression of Profile U:
  `boolean`, `integer`, `range`, `rational`, `octets`, `record`, `choice`,
  every `sequence` and a `scaled` type of any scale and interval. A type
  without a compact cell has the new `Kind::Tree`, and its cell is a
  `Cell::Text` that holds the canonical tree. `Kind`, `Scalar` and
  `Algorithm` each gain a variant, and `Value` of `isotrip-gpd` gains
  `Instant`. The projection gains the terms `p:name` and `p:alternative`.
  The shipped definitions exclude these columns with `E_EXCLUDED`, and
  their pins keep their values. The definitions `value-pages`,
  `value-arrays` and `value-records` show how to list `Scalar::Tree`.

- Each value inside a tree counts as a cell. The check of a tree charges
  its visits and label searches to `Work`, and the heap that it holds to
  `Scratch`. `Field::parse_cell`, `Field::display_cell` and
  `display_column` take a digit ceiling and a stop request, which they
  apply to a column of `Kind::Tree`. A declared type is admitted to
  `Scratch` by the storage that it keeps and the index that checks its
  names, before it is built, so a profile with an `enum` type, or a nested
  `nullable` or `sequence` type, reports a higher cost. An engine without
  physical operations applies the portable digit ceiling. The bounds of a stored type expression
  obey the `Digits` ceiling and the stop request of the receiver, which
  `ValueReader::bounds` of `isotrip-value` gives to a decoder as `TextBounds`.
  A reader that wraps another one returns the bounds of the inner reader.
  `ItemCodec` of `isotrip-events` and its `Reader` gain a lifetime parameter,
  and `ItemCodec::with_bounds` states the bounds. `isotrip_format::stated`
  returns the code with which a decoder refused a value.
  The value engine reports an exhausted parser budget as
  `Error::Interrupted`, where it was `Error::Limit`.

- `isotrip-gpd` reads and writes the canonical and the readable text of a
  value with `Engine::read_text`, `write_text`, `read_spelling` and
  `write_spelling`, and a parsed tree with `read_tree`. It also gains
  `Engine::holding`, `Engine::embedded`,
  `Engine::widest`, `Value::inside`, `Domain::width`, `Domain::expression`
  and `Domain::composite`. `isotrip-format` gains `Expression`, which holds
  a checked type expression, `Spelled`, which holds a value that it read,
  and `Kind::of`, which selects the kind of a type.

- A `bounds` entry whose ends lie outside a 32-bit coefficient is compared
  with the inherited interval, and one outside it is refused with
  `E_CONFLICT`, where it was `E_SCHEMA`.

- `isotrip-value` and `isotrip-tree` spell the body of a JSON string with
  `thin-rust-json` 0.1.4. The written bytes are unchanged.

- A language 1 profile has the cell type `["instant"]`, which admits a UTC
  instant at any millisecond in the years 0001 through 9999. Its text has
  exactly three fractional digits. `["utc"]` keeps its meaning and admits
  whole seconds only. `Domain::mapping` returns `Option<Mapping>`, which is
  `None` for the new domain. `Domain` and `Kind` each gain an `Instant`
  variant.

- `Amounts` has no `Default`. A caller names a preset such as
  `Amounts::PORTABLE`, which holds the same values.

- `Profile::compile` applies the `Depth` ceiling of the caller to the JSON
  nesting of a declaration, where it lowered a larger one to 64. A type
  expression still nests at most 64 levels, and a deeper one is refused
  with `Code::Limit` and `Quantity::Depth`.

- The native command archives hold `isotrip-format-spec`, which publishes an
  existing Markdown specification as a site with an offline reader. It checks
  references and source ranges, compares an edition with an earlier one,
  writes its findings as text and SARIF, and answers queries without a
  network. The [guide](examples/format-spec/README.md) states the commands and
  [Specification publication](spec/formats/publication.md) states the files.
  The program is not a package of a registry.

- `isotrip_outline::syntax::pipe_table` splits a row of a pipe-delimited table
  into cells and recognizes the row below its header. `isotrip_gpd::instant`
  tests the text of a UTC instant with milliseconds.

- `Profile::compile` walks the JSON of a declaration on the heap and charges
  the open containers to `Scratch`, beside the parsed document. The reported
  `Scratch` cost of a declaration rises with its nesting.

## Packages 0.3.0

- A language 1 profile admits a scaled type of up to nine fractional digits
  and any interval of a signed 32-bit coefficient. The storage definition
  decides which columns and coefficients a file holds: a scale above its
  precision is refused with `E_EXCLUDED`, and a coefficient beyond it with
  `E_TYPE`.

- A table definition can state the text of a null and of a list in the
  optional member `text`, and whether a field mapping reads a text as a list.
  `TableSpec::text` holds it as a `CellText`. A definition without the member
  keeps its bytes, its pin and its behaviour. A prepared mapping that reads a
  list under such a definition states its pin in its identity and refuses an
  engine of another one with `Mismatch::Binding`. Every other identity keeps
  its value.

- `UnitBinding::endpoints` names the three explicit file endpoints.
  The unit definitions and catalog have new pins. `Context::unit_file`
  selects the registration for explicit controls. A committed report
  under another unit definition binds its bytes in `unitDefinition`.

- A definition states the envelopes of a unit file, and the catalog registers
  it as `itp`. A receiver can supply another definition or withdraw an
  envelope. `convert::Format::Unit` replaces `Format::Itp`, and
  `Format::unit` gives the installed registration. A step that reads or
  writes an archive, its witness included, names its definition in `pins`. A
  report with such a step has other bytes, so recover an older one with the
  release that wrote it. `Step::witness_file` holds the name and the pin.
  `Recovered::media` gives the registered media type of an archive and of
  an RDF syntax, where it gave `application/octet-stream` before, and
  `Endpoint::reserved` no longer holds `itp`. A header that no envelope
  has is refused with `E_TYPE`. A program that builds its own registry for
  the engine joins `isotrip_wire::registry()` before it writes a witness. The
  catalog root changes.

- The definition of a unit file states the assets that a unit admits. Each
  `AssetRule` gives a profile octet, its media types, how the unit reads the
  source and whether a byte order mark can start it. For revision `00 02`
  a definition may restrict admission. A new profile code or a change to the
  meaning of a code fails with `E_BIND`. `UnitOptions::profiles`
  holds the rules, and `UnitFile::asset_rules` gives those of a registration.
  `Unit::profiles` gives the rules that admitted a unit. A file whose rules
  read an asset of the unit in another way refuses the unit.
  `Asset::reading` and `Asset::content` replace `Asset::matrix`,
  `Asset::is_matrix` and `Asset::accepts_media`. `assets::encode` and
  `assets::decode_with` take the rules. The installed definition keeps the
  bytes of every unit. The catalog root changes. A unit's sources and maps are
  stored under the profile that its rules give, and `write_unit` refuses an
  asset that a file reads in another way. The records that a typed binding
  reads and writes still need profiles 1 and 2, until the typed-value slice.

- A declaration states the losses between pairs of representations.
  `PairSpec::read` reads one, `LossProfile::declared` selects it, and
  `LossProfile::contract` and `LossProfile::matrix` give the losses of one
  pair and of all. The builtin registry is such a declaration and keeps the
  bytes of its matrix. The functions `*_loss_ledger`, `rdf_gts_loss_matrix_json`,
  `canonical_codec_name`, `supports_quads`, `supports_stars` and
  `is_projection`, the constants `LOSS_*` and the lists `*_CODECS` of
  `isotrip-ledger` are removed. `contract` also lists
  `empty-named-graph-dropped`, which `pair_loss_ledger` left out. For a name
  or a pair that the registry does not hold, `contract` gives an empty
  ledger where `pair_loss_ledger` panicked, so check a name with
  `LossProfile::registered_pairs`.

- A loss definition states each loss of a conversion: its code, its meaning,
  its distinction and the targets that can realize it. A receiver supplies
  one as `authority.losses` or with `Registry::select_losses`, and
  `Physical::losses` gives it to the engine. A loss without a rule for the
  target is refused with `E_LOSS`. The module `isotrip_ledger::conversion`
  and the items `SCALE`, `TYPED_FILE`, `isotrip_profile`, `typed_profile`,
  `dataset_profile` and `record_profile` are removed. `LossProfile::of`
  builds a profile from its definitions alone. RDF report identifiers
  include the declared distinctions and the witness registration name.
  A refusal for a missing rule names the loss in JSON and emits no RDF
  entry for that unregistered loss. `TablePlan::unit` holds the table definition as a
  `RecordChoice`, which has the methods `rules` and `explicit_pin`.

- A table definition states how a unit holds a physical table: its assets,
  their profiles and the writer of its records, the fewest columns, the
  column properties that a target shares and the distinctions that the text
  may omit. A receiver supplies one as `authority.table` or with
  `Registry::select_table`. A table without a column is refused with
  `E_EXCLUDED`. So is a unit of one or two assets that holds a table in
  another form, which an export passed over before. UTF-8 text beside a
  typed file counts as such a form if no registration has its media type,
  so an unregistered HTML or SVG asset there is refused too. A host names
  its registrations with `Physical::registered`. Discovery lists a
  direction of a physical table only if a conversion can use it, which
  `Engine::table_routes` states.

- Definitions own the bytes of a command, a control, an exchange command and
  an exchange contract: `host-command`, `host-control`, `exchange-command`
  and `exchange-contract`. A receiver can select a narrower control. The
  edition of `host-control` states the revision that a control names. An
  integer in an open member keeps every digit, where one outside 64 bits
  took a `binary64` spelling before.

- `ProtocolSpec` declares the `operation` that reaches the exchange and
  the `documents` that bind each exchange role to a registration.
  `ContractSpec` declares the `waivers` that a request may claim.
  The installed definitions use `profile`, six named registrations and
  no waivers. Supplied declarations must state these choices. Their pins
  change. The pins of the installed `contract/rows` and `protocol/exchange`
  also change under revision 1. A protocol cannot take the name of an
  operation that the host runs itself. A command with an unknown operation
  and an invalid `authority` is refused with `E_SCHEMA` instead of
  `E_ROUTE`. `isotrip_exchange::bindings_in` replaces `bindings`,
  `document::read` takes a definition and `document::admit` is removed.

- `convert::ReportForm` names the form of a conversion report by its
  registration, and `Ledger::report` and `Refusal::report` render it. The
  command line takes the extension of a ledger path from it, so the names
  of the registered report and of its dataset grammar are also accepted.

- A definition can declare a fixed image: the layout of its fields and the
  RDF term of each one. A receiver catalog registers it and the `image`
  command reads, writes and moves it. `isotrip-tree` compiles it as
  `image::Binding`. `Layout::compile`, `compile_shared` and `compile_pinned`
  now take the ceiling of the overlap proof from the caller. It covers all
  pairs of fields together, and replaces a fixed ceiling of 4,194,304 for
  each pair. `isotrip_rdf::resource::LayoutBinding` is built
  from declared `FieldTerm`s instead of a `Mapping`, and its methods and
  errors name a field by its identifier. `TermFidelity` is now
  `isotrip_format::TermSpelling`, stated when the binding is built.

- An event definition can declare the framing of a stream of records, as
  lines or after a length. The catalog registers `record-lines` and
  `record-frames`, and `rewrite` accepts both names. In `isotrip-tree`,
  `events::Binding::records` and `record_writer` read and write a stream.
  `isotrip_value::stream` keeps the boundaries only: `Writer::stage_bytes`
  replaces `Writer::stage`, and a caller of `Reader::read` or `read_async`
  decodes the record that `next_bytes` or `next_bytes_async` returns. A
  length over the ceiling is now an input limit error.

- An event definition can declare records as objects with named members and
  the [white space](spec/formats/README.md#single-root-event-mappings) of a
  product. The catalog registers `loss-matrix` and `loss-ledger`, and
  `rewrite` accepts both names. Every earlier definition keeps its bytes and
  its pin. The catalog root changes.

- The installed `conversion-report` definition writes the JSON report of a
  conversion. It is compact throughout, so the ledgers inside it lose their
  line breaks and spaces. The members, their order and version 3 stay. A
  receiver can select another definition, which `Ledger::records_under` and
  `Refusal::records_under` also take. A `transcode` now requires the
  `NamedMembers` operation.

- Definitions own the bytes of the ledgers, report, step digests and
  inspection reply that a host writes. The catalog registers `host-contract`,
  `host-projection`, `host-realization`, `host-report`, `host-steps` and
  `host-inspection`. The bytes under them stay the same except for the report
  of a composed path, which now has its members in report order. A transfer
  now requires the `NamedMembers` operation. `isotrip::Context` has a new
  public field `evidence` for the selected `EvidenceDefinitions`.

- `verify_chain` compares the documents of a composed path by value and checks
  the digests that link them, as `verify` does. It accepts evidence that
  release 0.2.0 wrote. `recover` reads a report through its definition: a
  report with a member of the wrong type is refused with `E_EVIDENCE`, also
  in `steps`, and a `null` optional member counts as absent.

- The `host-reply` definition writes the replies of a command, and discovery.
  The bytes under it stay the same. A command can select another layout for
  its reply; an error reply keeps the installed one. A reply does not depend
  on the operations that a command withdraws. `isotrip::Context` has a new
  public field `replies` for the selected `ReplyDefinition`.

- A definition of records with named members can declare the `Indented`
  layout, which breaks every level into lines and keeps an empty list on one.

- Definitions own the bytes of the exchange documents. The catalog registers
  `exchange-projection`, `exchange-realization`, `exchange-rows` and
  `exchange-residual`, and a receiver can supply another layout for each.
  The bytes under the installed definitions stay the same. An exchange now
  requires the `NamedMembers` operation: a program that builds its own
  `isotrip_exchange::Receiver` joins `isotrip_tree::registry()`. Without the
  operation, discovery lists no exchange and a command is refused with
  `E_CAPABILITY`.

- `isotrip-ledger` states its documents as typed values, and the installed
  definitions write them. `loss_matrix` replaces `loss_matrix_json`, and
  `LossLedger::document` and `document_in` replace `render_json` and
  `render_json_in`. The bytes stay the same. The variants of `LossTerm`,
  `LossGraphName`, `LossSubject` and `LossValue` that held one unnamed value
  now name it, as in `LossTerm::Iri { value }`.

- The enum adapter of `isotrip-value` writes and reads an enum with an
  internal tag (`#[model(tag = "kind")]`) as a record whose first field is the
  tag. A reader refuses the tag in a later place. Adjacent and untagged enums
  stay refused.

- `isotrip_tree::events::installed` opens a registered event definition by its
  identity.

- `isotrip_value::json::Layout` selects compact or broken lines for a JSON
  writer. Compact stays the default. Without a requested shape the JSON
  reader reports the member names of an object as fields, as it opens the
  object as a record.

- `isotrip-tree` decodes the escapes of JSON member names and scalar text with
  `thin-rust-json`. It accepts and refuses the same text, with the same errors
  and byte positions.

- GPD octets and the base64 transfer of MIME parts use `thin-rust-base64`.
  They accept the same text and give the same bytes. In a MIME refusal the
  cause of `mime-transfer-base64` now names the broken rule, such as
  `base64-misplaced-padding`, and an `offset`. It replaces
  `binary-invalid-lexical`. `TransferFailure::Base64` holds the new
  `Base64Refusal`.

- `Engine::recover_delivered` and the command `recover_transcode` recover
  a [transcode](docs/capabilities/README.md#recover-a-transcode) from its
  delivered outputs, or from the files that `isotrip convert` writes. A
  document or a typed file returns its original bytes, a document inside
  encodings returns its decoded content, and RDF text or an archive returns
  its unit. The reply names each claim that the outputs do not bind. A
  `transcode` reply with a witness gains `report`. The `isotrip convert`
  command refuses two spellings of one output path, where it could publish a
  ledger and no product.

- The JSON ledger has version 3. Each step lists its definitions in `pins`,
  and `reader` names the reader of a document source. `Step::definitions`
  replaces `Step::dataset`.

- The typed TOML codec reads and writes integers through `u64::MAX` when an
  application selects `Assignment::integers(Integers::Unsigned)`. The default
  keeps the signed 64-bit range. `parse_bytes` takes the range as a new
  argument. `Scalar::Unsigned` holds an integer above the signed maximum, and
  `Error::IntegerRange` reports one outside the selected range with the
  location of its first byte. A document definition that does not exclude
  `WideInteger` admits the same values through the operation `WideAssignment`.
  The installed definition excludes the feature. It answers `E_EXCLUDED` for
  an integer from 2^63 through 2^64 - 1, where it answered `E_TYPE`.

- [Typed files](docs/capabilities/README.md#typed-files) take part in
  ordinary conversion. The engine reads and writes Parquet and Arrow IPC
  under a declared physical binding, and `mapped` writes either from a
  field mapping. A host supplies each physical direction separately
  through `Physical`. `Engine::routes` lists them with the pins of the
  engine's bindings, and discovery lists them with their need for a
  binding. `isotrip::transcode` takes compiled bindings, and the
  `transcode` command declares them in `roots` and `store` members in the
  shapes of the profile command. A target binding that does not hold the
  source columns exactly returns
  `TypedRefusal::Schema`. A field mapping beyond the row, cell or text
  ceiling of its target binding returns `TypedRefusal::Ceiling`, and no
  value beyond the ceiling is copied. `Step` gains the public field
  `operation`, and each step of version 2 of the JSON report gains the member
  `operation`: `exact`, `original`, `projection` or `typed`. A strict typed
  conversion returns a `Refusal` with its evidence. A mapping into a typed
  file records the loss `decimal-spelling-normalized` at each cell whose
  decimal spelling differs from its column's declared scale, beside the
  losses of a named record.

## Packages 0.2.0

- The Rust workspaces use PurRDF 5.1.5. Markdown reference lookup uses
  `thin-rust-fixed-hash`.

- [`isotrip-matrix`](crates/isotrip-matrix/src/lib.rs) binds text matrices,
  named records and spelling recovery to a registered definition. Replace
  `Format::Csv` with `Format::matrix()` or `Format::Matrix(alias)`. Supply
  `UnitOptions.matrix` for text matrix assets and `Physical::matrices` on
  a custom host. Use `Binding::visit` for borrowed cells and `Matrices::read`
  and `Matrices::write` for Arrow batches. The command supplies both bindings.
  Set `SuppliedBinding.terms` to `RecordTerms::default()` for IRI keys and
  cells that accept IRIs and literals.

- [`isotrip-tree`](crates/isotrip-tree/src/lib.rs) binds ordered documents,
  typed objects, matrices, named records and [edits](docs/capabilities/README.md#edit-a-document)
  to registered definitions. Resolve the carrier with `Engine::endpoint`,
  use `Format::Tree(alias)` or call `Format::tree()` for the installed
  registration. These replace `Format::Json`. Supply `UnitOptions.tree`
  when attaching a JSON asset. The host supplies it for command requests.
  Register ordered documents on a custom host with `Physical::trees`.
  Use `Binding::edit` or the `edit` command in place of `Document::edit`.
  The RDF cover keeps its profile and document identifiers.
- `isotrip-value` exposes `ObjectMapping` and the representation of a
  typed refusal. `Sequence` encodes a borrowed slice as successive values.
  The `json_record!` macro and the `json` module's `lex_record`, `Index`,
  `index`, `record_string`, `tagged` and `write_record` leave the API.
  Use the typed codec for application records.

- `isotrip-value` uses `thin-rust-blake3` for layout pins. It shares
  `thin-rust-frame` with the JSON, Markdown, MIME, Org, TOML and YAML
  packages. Layout pins, document identities and length-prefixed stream
  records keep their bytes.

- The TOML reader refuses a decimal literal beyond the range of a 64-bit
  float, which it read as infinity. The spellings `inf` and `nan` read as
  before. `RelayoutReport` gains the public field `truncated`, which gives
  each shortened field with the number of elements that the new layout
  leaves out.

- A fourth foundation states that a format is a definition and that code
  names no format. The companion [Format definitions](spec/formats/README.md)
  states what a definition declares. The
  [format register](docs/architecture/format-register/README.md) lists
  the places of the code and the documents that break the rule and states
  what its search does not find. `python3 -B tools/check.py formats`,
  which `make policy` runs, lets the set of those places only shrink, apart from a
  place that the register missed and whose file the change leaves untouched. `make test` runs
  `python3 -B tools/behaviour.py` on one command with two supplied
  page definitions, a fresh carrier, a quoted climate projection, two
  definitions of gzip members, two definitions of lines and two ordered tree definitions.
- [`isotrip-format`](crates/isotrip-format/src/lib.rs) compiles portable
  definitions for Parquet, Arrow IPC and a delimited projection. The
  [command](examples/format-exchange.md) reads structural tables without a
  semantic profile. Register local names through `Library::open` and
  `Registry::extend`. The types `Format` and `Source` now require a clone
  when reused after a move. Use `Alias` and `Format::Typed` for typed carriers,
  `describe` for self-describing input and `Receiver` to supply physical
  permissions for a semantic exchange. Read a budget with `limits[key]`,
  set a ceiling with `limits.set(key, value)` and deduct a charge with
  `limits.spend(key, count)`. Indexed assignment is no longer available.
  Pass physical ceilings to `engine`, `shared_engine`, `transcode`,
  `Physical::new` and `isotrip_exchange::bindings`. Resolve endpoint
  names with `Engine::endpoint`. Pass a borrowed format to `Engine::value`.
  Set physical ceilings on `isotrip convert` with `--limit Quantity=COUNT`.
  A declared schema preserves the distinction between a missing operation,
  an explicit exclusion and a mismatch of supported types.
  Use `ArrayFault` and `ArrayRefusal` for batch metadata and `PageFault`,
  `PageRefusal`, `PageAnnotation` and `PageUnion` for page metadata.
  A definition exclusion gives
  `E_EXCLUDED` and an unavailable operation gives `E_CAPABILITY`.
- The [columnar adapters](adapters/columnar.md) separate byte operations
  from definition bindings. The Arrow reader delivers list elements
  directly to the destination table. It checks schema references and
  field metadata, including list children, before reporting an unsupported
  feature of that schema or field. A Parquet version 1 page with a level
  encoding other than `RLE` or `BIT_PACKED` gives `E_TYPE`, even when the
  column omits that level.
- [`isotrip-octets`](crates/isotrip-octets/src/lib.rs) is a new package.
  Opaque octets, UTF-8 lines and gzip members are definitions that a name
  selects. The registrations `bytes`, `gzip`, which `gz` also spells, and
  `lines` of the embedded catalog name them, and the catalog is at revision
  2. Their media types are `application/octet-stream`, `application/gzip`
  and `text/plain`, so a supplied catalog that binds one of the three to a
  carrier of its own is refused as a conflict. The host joins the operations of `isotrip-octets` to its registry. A
  caller of `isotrip::physical` that wants them joins
  `isotrip_octets::registry()` itself; without them the names answer
  `E_CAPABILITY`. `Format::Bytes`, `Encoding` and `Endpoint::encodings` are
  gone. Use `Format::Octets` and `Endpoint::layers`, which hold the `Alias`
  of a registered definition, and install the plans with `Physical::octets`,
  `Physical::whole_extent` and `Physical::lines`. The suffix `.bytes` names a
  layer of opaque octets that changes no octet. A cut member is refused with
  `E_TYPE`, where the command answered `E_ROUTE`. A definition that excludes
  a feature gives `E_EXCLUDED` and a missing operation gives `E_CAPABILITY`.
  Discovery of the action `format` lists the six operations of the package,
  and the entries of `bytes`, `gzip` and `lines` list their directions.
- `isotrip-octets` uses the checked member headers and boundaries of
  `thin-rust-deflate` 0.1.2. The decoder reads each gzip header once and
  stops for the admission decision before it decodes the content.
- `isotrip-octets` and `isotrip-columnar` use `thin-rust-delimited` 0.1.0
  for line boundaries and delimited records. The reader borrows unescaped
  fields, reuses space for doubled quotes and checks decimal spelling
  without allocating a string. For delimited records, the Rust error
  `isotrip_columnar::Error::Utf8` carries the byte offset in the record
  stream through `valid_up_to()`. The reader validates a field's UTF-8
  before charging its decoded text against the text limit.
- A chain of rows that holds an operation of octets is refused as a missing
  capability. A writer of octets must have the same steps as its reader in
  the same order. A mismatch gives `E_CONFLICT`.
- Withdrawing the writer of the whole extent preserves the reader and
  layers over other content. Writing the octets gives `E_CAPABILITY`.
- Multiple names of one definition count once when selecting the whole
  extent or the lines profile. Distinct qualifying definitions give
  `E_CONFLICT`. Each direct endpoint keeps its name. Inside a layer an
  installed name takes precedence, with ties decided in byte order.
  Archive replay preserves the media type of the source across names.
- `Prepared::retained_bytes` counts each target layer's registered name
  along with its handle.
- A read of the whole extent charges `Input` alone, and a write charges
  `Input` and `Product`.
- A mapping, an import and a projection relate definitions of rows. An
  endpoint of another model is refused as a missing capability when the
  mapping is resolved or the catalog is installed, and a definition of
  another model is no logical binding of a table.
- The removal of a layer from a source states no prediction, observation or
  recovery in the report. It stated an exact step without a comparison of
  the layer with its content. The addition of a layer to a target stays
  exact, because the engine reads the product back and compares it.
- An endpoint of octets and every layer take the ceilings of the request,
  where each layer took the fixed ceilings of `portable_limits()`. The
  default of the command line is 1 MiB for `Input`, `Decoded` and `Product`,
  so a raw or compressed conversion of more than 1 MiB is refused with
  `E_LIMIT` until the caller raises them. Pass `--limit Quantity=COUNT` to
  `isotrip convert`, or the member `limits` in the request of the action
  `format` and in `authority` of the command `transcode`.
- The model divides no text into lines itself. `UnitOptions` gains the field
  `lines`, which holds the operation that divides a source of the lines
  profile. Without it, `Unit::attach`, `Unit::validate` and `Unit::lift`
  refuse such a source as a missing operation, `UnitError::Lines` with the
  kind `LinesError::Capability`. This includes `isotrip_wire::Reader` and
  `write_unit` under `portable_limits()` alone, and `Engine::new` without
  `with_physical`. The host supplies the operation from the one definition
  of the model of lines in its registry: none gives `E_CAPABILITY` and
  several give `E_CONFLICT`. A definition qualifies only with the framing
  of the profile, which is that of the installed definition, and with a
  read traversal. A receiver built with `isotrip::physical` holds
  it in `Physical::lines`. The ceilings of the operation are the input
  bounds of the unit: its octets, and its items for the count of lines. The
  diagnostic list of the wire gains no code. A reader of the wire reports a
  refusal of the operation of lines as `E_PROFILE` and keeps the kind in the
  cause, which `isotrip_wire::Error::unit` returns. The command replies with
  the code of the kind on the file routes and on `transcode`, and an
  exclusion names the definition in `record`. A definition of lines that a
  request supplies is read by `transcode` from an `itp` archive; the file
  routes run the installed definition.
- The Parquet reader of `isotrip-columnar` refuses a member of
  `LogicalType` or of `TimeUnit` that release 2.10.0 of the format does
  not name as `Code::Capability` instead of `Code::Type`, in both readers.
  The text of that refusal begins with `E_CODEC`. The variant
  `Error::Annotation` carries the public type
  `PageAnnotation` with its `PageUnion`; a `match` on `Error` without
  a wildcard arm needs an arm for it. A union that holds a second field
  that the release does not name is refused as `Code::Type`; a logical
  type union with one named member and such a field is therefore newly
  refused. The reader decodes a `TIME` as it does a `TIMESTAMP`, so one
  that lacks a required field, or whose unit is a union without a field or
  with two, is refused as `Code::Type`.
- The specifications of the JSON, TOML, Org, Markdown and MIME formats and
  the guide to the XML mapping of `isotrip-value` are in this repository,
  each beside its crate and in its package. The
  [specification index](spec/README.md#document-formats) lists them, and
  [Provenance](PROVENANCE.md#document-specifications) names their source
  revision in PurRDF. The documentation of each document crate links its
  specification. No codec changes.
- `make wasm` checks the root workspace for `wasm32-unknown-unknown`,
  where it checked eight named packages. Cargo compiles the procedural
  macros of `isotrip-derive` for the host. The
  documentation of the six document crates and of `isotrip-value` states
  that target.
- `make test` runs the conformance suites of the JSON, TOML, Org, Markdown
  and MIME crates and the tests of the typed model, taken from PurRDF. Each
  suite runs against the crate that took the place of its PurRDF crate, with
  the same cases and expected results, and the tests of `isotrip-value` run
  from `conformance/identity`.
  [Provenance](PROVENANCE.md#conformance-suites) names the donor files and
  their revision, and states each case that differs. No codec changes.
- `make limits` runs three probes that hold limits which suites taken from
  PurRDF assert there: the peak of working bytes of `isotrip-markdown` for a
  long heading, no allocation in reading the structured record of a refusal
  of `isotrip-value` through a reused buffer, and no limit of `isotrip-mime`
  of its own at 2^24 bytes of source or 2^16 headers. The hosted `check` job
  runs it after the tests, and the commit hook does not. A probe is an
  example of the package that runs the case. The
  [benchmark document](benchmarks/README.md#limits-of-the-taken-suites) states
  the question, the cost and the exception to the testing rules for each. No
  codec changes.
- The gzip layer of a conversion endpoint comes from `thin-rust-deflate`,
  through `isotrip-octets`, and no byte that isotrip writes changes. The
  boxed error of a refused gzip layer is `isotrip_octets::Error`, whose
  variant `Member` holds `thin_rust_deflate::Error` in place of
  `purrdf_deflate::Error`, so a caller that downcasts it names another type.
  The text of each such refusal begins with `E_TYPE` and ends in
  ` at input byte N`, the offset of the fault.
  Bytes after the last member that begin no other member read `bytes after
  the last gzip member do not begin another member at input byte N`. A
  stream that ends inside a dynamic block can read `unassigned code-length
  code in data`, `unassigned literal/length code in data` or `unassigned
  distance code in data` where it read `input ended inside the stream`.
- `isotrip-columnar` reads and writes the Arrow IPC messages with its own
  FlatBuffers codec. The bytes of every written Arrow IPC stream change, with
  the same schema and values and an equal or smaller size. `Error::Ipc` carries
  `ArrayRefusal`, whose `ArrayFault` names the fault. Damaged streams of four forms
  are newly refused: a vtable or table size that leaves the buffer or is below
  the header, a field beyond the declared size of its table, a string without
  its terminating zero, and a value that is not at its alignment. A stream whose
  table has its vtable before the offset that leads to the table is read, where
  it was refused. A stream with two faults can report the other fault and
  another code than before. Reading a record batch of one column takes
  about 300 more instructions, which verify its metadata before a row is
  reserved, and a text value can take 4 more instructions to read and 3
  more to write; the
  [trade-offs](crates/isotrip-columnar/OPTIMIZATIONS.md#trade-offs) state
  the measurements.
- The Parquet reader of `isotrip-columnar` refuses as `Code::Type` nine
  forms of Thrift metadata that it accepted before: a field that declares
  another wire type than its definition, a list that declares another
  element type than its definition, a decoded field that occurs twice in
  one struct, a field identifier outside 1 to 32767, a stop of any struct
  of a footer or a page header whose octet is not zero, an `i32` whose
  varint carries bits above 32, an `i64` whose tenth varint octet exceeds
  1, a string length, list count or map count wider than 32 bits in a
  decoded or a skipped field, and an empty list or set in a skipped field
  that declares the element type 0. `PageRefusal` and `PageFault`
  name what `Error::Parquet` carries. Every other file that the reader
  accepted before reads under the same limits: the footer decoder may take
  one 8th of the remaining scratch for its lists, which holds every footer
  that the earlier decoder held with a margin of nearly two. It borrows
  names from the file. The bytes of the file bound two reservations: a
  list of the footer is reserved for no more elements than the footer has
  bytes left, and the rows of a row group are reserved ahead
  for no more than the bytes of the remaining pages. After reading its
  levels, a page makes rows ahead: at most one for each value that it
  declares, no more than its values that take no byte and the bytes left
  in its body together, and none beyond the rows that the row group
  declares; for a repeated column these can include rows that a later page
  begins. A page of a column that is not repeated holds no more values than
  rows remain in its column chunk, and is refused before its level vectors
  are made. The level vectors of a page are charged to scratch, those of a
  repeated column are bounded by `Cells`, and a column that is neither
  repeated nor nullable makes none. The reader does less work on every
  measured file. A program that reads many Parquet files in one process
  with the default settings of glibc can still take longer than before, by
  up to 46 % as measured; the
  [trade-offs](crates/isotrip-columnar/OPTIMIZATIONS.md#trade-offs) state
  the files, the cause and the remedy.
- The SHA-2 digests that isotrip computes itself come from
  `thin-rust-sha2`, and the hexadecimal text that it renders and reads
  itself comes from `thin-rust-hex`. `purrdf_core::ContentDigest` stays
  the content digest of the RDF model, computed and rendered by PurRDF.
  Two public types change. `isotrip_wire::Hex` is
  `thin_rust_hex::Lower` in place of `purrdf_hash::hex::Lower`.
  `isotrip_yaml::Document::lex_source_id` returns
  `thin_rust_hex::Digest32` in place of `purrdf_hash::hex::Digest32`; it
  implements `thin_rust_error::StructuredError` and not the PurRDF trait.
  `TransferFailure::Hex` of `isotrip-mime` holds
  `purrdf_hash::hex::HexError`. No byte that isotrip writes changes, and no
  text that it accepts or refuses as hexadecimal changes.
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
  each hold the text for a time. The
  [allocation probe](benchmarks/README.md#conversion-allocations) states
  both peaks for a pack view of 1,024 rows with 1,048,576 bytes of literal
  text.
- [Blank node labels](docs/capabilities/README.md#blank-node-labels-in-rdf-text)
  in RDF text change. `Adapter::write`, and so `Adapter::export`,
  `Adapter::transcode` and every `Engine` export to Turtle, `TriG`,
  N-Triples or N-Quads, writes each blank node as `_:N`, where `N` is the
  key that an Archive of this writer gives the node: its rank among the
  terms of the Archive dictionary. For a unit, under either selection, that
  is the key in the Archive of its explicit dataset, which the witness of a
  product holds. A source label such as `_:b1` no longer reaches the output.
  A unit read from an Archive of this writer holds each node under the label
  of its key and writes that label again, while a unit read from an Archive
  that numbers its nodes otherwise writes the rank of each node. Reifier and
  annotation rows are written as ordinary rows, as an Archive carries them,
  and the assertion and mapped exports to CSV and JSON read every row family
  once, in the order of the Archive writer. A unit read from RDF text and
  the unit read from its Archive write the same bytes, so `Engine::recover`
  and `Engine::recover_mapped` accept a product whose source labelled its
  blank nodes or holds reifiers. Capture the source bytes to keep their
  spelling. When a native RDF product carries a witness,
  `Engine::export_view` freezes the carrier and writes the text of the
  frozen unit. A composite literal that spells a blank label inside its
  lexical form keeps that spelling, so the label no longer names the node.
  `isotrip_model` exports `canonical_integer`, `datatype_is_implied` and
  `unit_blank_label`, which the Archive writer and reader share with the
  text writers.
- An Archive of a dataset with reifiers or annotations holds the set of its
  rows in the order of a frozen dataset, by subject, predicate, object and
  graph identifier, so the unit read back writes the same Archive.
  `Unit::attach` transfers the terms of such a dataset into its expansion in
  the same row order. The earlier writer emitted the ordinary rows, then the
  reifiers, then the annotations, each row once at its first occurrence.
  Where that order differs from the sorted one, as when a reifier row sorts
  before an ordinary row, the Archive has new bytes and a new root;
  elsewhere its bytes are unchanged. An Archive of a dataset without
  reifiers or annotations keeps its bytes, the wire edition stays 0.3 and
  every Archive written before still reads.
- `Unit::lift` builds its expanded view as `Unit::attach` does: it rebuilds
  the expansion from the verified explicit dataset and the generated graphs,
  so `expanded()` holds the facts of the supplied dataset under the
  numbering that `Unit::attach` gives that explicit dataset, and no longer
  returns the supplied dataset. That view holds a reifier or an annotation
  as an ordinary row, so its reifier and annotation rows are empty where
  the supplied dataset had some. A lifted unit, and a dataset view or a pack
  view of an expansion with assets, which `Engine::freeze` lifts, now
  recover their CSV, JSON and mapped products. A pack view of an expansion
  was refused before even for a source without blank nodes or reifiers.
  `isotrip_model` exports `ArchiveRows`, the one order of rows that the
  Archive writer, the expansion of a unit and the table exports share. A
  CSV or JSON export of a Parquet unit numbers the overlay rows that it
  leaves out in that order, so its witness recovers the ledger when the
  overlay holds reifiers in named graphs.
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
- The `isotrip` command refuses to publish on a filesystem without hard
  links, such as FAT, exFAT or some network mounts. The message tells the
  user to write to a filesystem that has hard links and to copy the file.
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
- The minimum supported Rust version of every package is 1.101.0, in place
  of 1.98.
- [Typed files](docs/capabilities/README.md#typed-files) take part in
  ordinary conversion. The engine reads and writes Parquet and Arrow IPC
  under a declared physical binding, and `mapped` writes either from a
  field mapping. A host supplies each physical direction separately
  through `Physical`. `Engine::routes` lists them with the pins of the
  engine's bindings, and discovery lists them with their need for a
  binding. `isotrip::transcode` takes compiled bindings, and the
  `transcode` command declares them in `roots` and `store` members in the
  shapes of the profile command. A target binding that does not hold the
  source columns exactly returns
  `TypedRefusal::Schema`. A field mapping beyond the row, cell or text
  ceiling of its target binding returns `TypedRefusal::Ceiling`, and no
  value beyond the ceiling is copied. `Step` gains the public field
  `operation`, and each step of version 2 of the JSON report gains the member
  `operation`: `exact`, `original`, `projection` or `typed`. A strict typed
  conversion returns a `Refusal` with its evidence. The isotrip
  loss profile, `isotrip_ledger::isotrip_profile`, registers
  `decimal-spelling-normalized` and the losses of a typed file beside the
  builtin registry. `ParquetReader`, `ParquetCell`, `with_parquet_reader`
  and `parquet_records` are removed.
- [Prepared mappings](docs/capabilities/README.md#prepared-mappings):
  `Engine::prepare` prepares a declared mapping once into an immutable
  `Prepared` plan, and `Engine::execute` runs it over each input after
  `Prepared::check` compares the schema, scope, dependencies and
  authorization of the input with the plan. A column reads a property
  forward or reversed, or holds a fixed value, and may declare an exact
  conversion. For a readable target, a fixed value that the conversion
  refuses is a `MapRefusal::Declaration` at preparation.
  `Execution::records` names the assertion or solution behind each cell
  that one fills, and overlaps are reported. `Engine::mapped` and
  `Engine::recover_mapped` run through the same plan. A repeated value is
  `MapRefusal::Multiple`, which names the field, the record and both
  sources. `Engine::prepare_supplied` prepares the
  [selected bindings](docs/capabilities/README.md#supplied-bindings) that a
  host supplies, runs them through the `PurRDF` evaluator under
  `QueryLimits` and cancellation, and validates the whole final match
  before it writes any record. A source selection that calls `NOW`,
  `RAND`, `UUID` or `STRUUID` is refused at preparation, because recovery
  replays a plan and compares the bytes. The answer of a selection must
  not depend on the label of a blank node: preparation does not detect
  that, and recovery refuses such a product. A selected variable that
  the selection does not project is `MapRefusal::Unprojected` at
  preparation, and an engine
  without a shared cancellation token, or whose `stop` holds another token
  at a run, is `MapRefusal::Unshared`. A supplied run holds once the cells
  of each answer that a selected template reads and releases the others when
  their binding is evaluated. The item limit of the plan bounds its matches,
  one for each solution that a selected template reads.
  `isotrip::shared_engine` writes Parquet and Arrow from a supplied plan.
  A supplied plan charges every assertion of its dataset as
  `unmapped-assertion`, an upper bound, and `Execution::notes` returns the
  `Notes` of each binding under its identity. A plan refuses a typed file
  longer than its byte limit. A reverse flow is refused.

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
