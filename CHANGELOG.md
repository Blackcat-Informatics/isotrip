<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Changelog

## Packages 0.2.0

The Rust crates change public items of 0.1.0. The npm package, the wheel
and the C ABI keep their interfaces.

Incompatible changes:

- `isotrip::Method` implements neither `serde::Serialize` nor
  `serde::Deserialize`, and `isotrip::Failure` does not implement
  `serde::Serialize`. The crates do not depend on serde.
- `isotrip_mime::MimeError::Profile` is replaced by `EmptyProfile`,
  `Namespace` and `UnknownTerm`. Their structured codes are
  `mime-profile-empty`, `mime-profile-namespace` and `mime-profile-term`
  in place of `mime-profile`.
- `isotrip_mime::MimeError::Limit` carries the field `actual`.
- `isotrip_mime::MimeError::ProfileMismatch` carries the fields `expected`
  and `actual`. `isotrip_mime::decode_document` reports a declared profile
  that differs as `DeclaredProfile`, with the code `mime-profile-declared`.
- `isotrip_mime::MimeError::Transfer` carries `cause`, a `TransferFailure`,
  in place of `reason`.

Changed behavior:

- `isotrip_value::layout::Layout::compile_shared` reports a refused shared
  owner as `LayoutError::Shared`. Version 0.1.0 reported
  `LayoutError::Storage`.
- `isotrip_value::layout::StateImage::patch` and `relayout` report an
  exhausted owner count as `AccessError::Shared`. Version 0.1.0 reported
  `AccessError::Storage`.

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
