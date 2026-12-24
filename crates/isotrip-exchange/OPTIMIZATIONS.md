<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-exchange`

## Automatic

`execute` validates one JSON command and resolves the contract against
receiver-selected roots, methods and declarations. A `plan` evaluates the
source and returns projection evidence without writing a primary.

A command reads its JSON once and hashes each delivered file once. `convert`
and `verify` reopen the delivered primary once and use it for both the forward
and the inverse check. Ledgers and logical rows are written directly as text.

## Opt-in

Read `discover()` for the supported directions, methods and ceilings. Use
`plan` when the result determines whether to proceed. Use `convert` directly
for an already authorized delivery.

## Maximum throughput

Each command resolves its own authority. A conversion following a plan reads
the source again. Keep the exact returned evidence for `verify` or `recover`
so the receiver can check the original delivery.

## Minimum memory

Allow two hex characters per embedded byte plus the surrounding JSON.
Individual decoded files are bounded at 1 MiB and commands at 16 MiB. The
complete reply also has to fit the command ceiling.

## Trade-offs

`verify` uses the source to check the exchange. `recover` can work without
that source and still checks the primary and required evidence. Retaining the
necessary witness costs additional space.
