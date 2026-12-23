<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-derive`

## Automatic

`Model` parses compiler token trees and generates encoding, decoding and
description implementations at compile time. Field names and trait bounds come
from the declaration.

## Opt-in

Use `#[derive(isotrip_value::Model)]` on application types that travel through
several codecs. Keep field mapping attributes on the shared declaration.

## Maximum throughput

Reuse the model type across formats so each format can consume its events
directly. Measure compiler time separately from the time to encode or decode a
value.

## Minimum memory

Use borrowed fields where the codec can return slices of the input. Keep the
source alive for the lifetime of a borrowed model.

## Trade-offs

Generated implementations add compiler work for each model. A borrowed field
can keep a large input alive and can reject text that needs unescaping. Choose
owned fields when either constraint matters.
