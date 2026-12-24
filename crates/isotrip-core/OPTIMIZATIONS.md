<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing `isotrip-core`

## Automatic

`Limits::start` borrows a cancellation token. `Budget::charge` checks that
token and both remaining counts without allocating. A refused charge leaves
both counts intact. The compiler can inline `Budget::charge` and both
`Cancellation` checks into callers in other crates.

## Opt-in

Set `Limits::items` and `Limits::bytes` for the whole operation. Count
repeated visits. Pass the same budget through the stages that consume it.

## Maximum throughput

Charge a known batch before processing it. Each charge already polls for
cancellation. Use `Cancellation::check` for long stretches of work that
consume no input.

## Minimum memory

Keep the budget with the active operation. Use `Budget::remaining` when a
nested operation needs the unspent allowance.

## Trade-offs

A large batch increases the time between cancellation checks. The byte count
covers logical input only. Bound scratch space separately and start
independent operations with fresh tokens.
