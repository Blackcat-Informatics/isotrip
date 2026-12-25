<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-derive`

## Automatic

`Model` parses compiler token trees and generates encoding, decoding and
description implementations at compile time. Field names and trait bounds come
from the declaration. A default expression runs only for a field that the
input leaves out. A field that the input supplies evaluates no default and
allocates nothing for one. A setting that a declaration does not use adds no
code to it.

## Opt-in

Use `#[derive(isotrip_value::Model)]` on application types that travel through
several codecs. Keep field mapping attributes on the shared declaration.
Write a default as a value on its field, `#[model(default = 14)]`, and put
`#[model(default)]` on the structure to get `Default` from the same values.

## Maximum throughput

Reuse the model type across formats so each format can consume its events
directly. Measure compiler time separately from the time to encode or decode a
value.

## Minimum memory

Use borrowed fields where the codec can return slices of the input. Keep the
source alive for the lifetime of a borrowed model. A string default on a
`Cow<'_, str>` or `&str` field borrows the literal, so the field allocates
neither when it is present nor when it is absent. `into` converts a borrowed
value, so a view type such as `Cow<'_, str>` writes without a copy, and a
`from` type that borrows keeps borrowing from the input.

## Trade-offs

Generated implementations add compiler work for each model. A borrowed field
can keep a large input alive and can reject text that needs unescaping. Choose
owned fields when either constraint matters. The reader and the generated
`Default` each compile their own copy of a default expression. Move a long
computation into a function and write the default as a call to it.
`skip_if_default` evaluates the default once for each write of the field.
