<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Changelog

## Unreleased packages

- [Field mappings](docs/capabilities/README.md#field-mappings) resolve exact
  and explicitly bound predicates without a reasoner. `correspond`, `mapped`
  and `recover_mapped` take a `Resolution` in place of a schema dataset.
  RDFS inference is opt-in through the `isotrip-rdfs` package, which closes a
  schema together with the documents that it imports.
- [Typed files](docs/capabilities/README.md#typed-files) take part in
  ordinary conversion. The engine reads and writes Parquet and Arrow IPC
  under a declared physical binding, and `mapped` writes either from a
  field mapping. A host supplies each physical direction separately
  through `Physical`. `Engine::routes` lists them with the pins of the
  engine's bindings, and discovery lists them with their need for a
  binding. `isotrip::transcode` takes compiled bindings, and the
  `transcode` command declares them in `roots` and `store` members in the
  shapes of the profile command. A target binding that does not hold the
  source columns exactly returns `Refusal::Schema`. Each ledger step
  names its operation: `original`, `projection` or `typed`. The isotrip
  loss profile, `isotrip_ledger::isotrip_profile`, registers
  `decimal-spelling-normalized` and the losses of a typed file beside the
  builtin registry. `ParquetReader`, `ParquetCell`, `with_parquet_reader`
  and `parquet_records` are removed.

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
