<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Exchange a profiled table

A profile exchange binds both carrier contracts and compares the complete
[logical view](../spec/profiles/README.md). A different encoding can
preserve this view. The two roots still confer different type identities.
The [climate specialization](climate.md) uses the same physical exchange
as any other compatible pair of profiles.

## Select a command protocol

The installed protocol uses the names below. To select another protocol
in the [file host](format-exchange.md), put its hexadecimal pin in
`authority.protocol` and the hexadecimal declaration under that pin in
`authority.store`. In Rust call `Registry::select_protocol` on the
receiver registry. Discovery gives the pin in `profile.protocolDefinition`
and lists the accepted verbs in `profile.actions`. Withdrawing
`ClosedRecord` or `WriteRecord` removes those actions and directions.

A protocol assigns distinct names to the action selector and payload
members in both directions. It assigns one verb per admitted action.
The `documents` record names the registration of each role, `command`,
`contract`, `projection`, `realization`, `rows` and `residual`. Each name
must resolve to a single root of named members in the receiver catalog.
An unknown name, another model or a stream gives `E_BIND`. Select a
receiver catalog before calling `Registry::select_protocol` in Rust.
An override in `authority.storage` applies to every role using its
registration. Each of the six roles needs both a reader and a writer.
If either is unavailable, discovery lists no actions or directions and
the exchange returns `E_CAPABILITY` for a missing operation.

The host reserves `op`, `authority`, `roots`, `methods`, `store`, `outer`,
`steps`, `status` and `error`. The status values and diagnostics remain
fixed. A protocol cannot grant a recovery method or change the
[preservation request](format-exchange.md#select-a-preservation-request).

For example, the published `protocol` uses `"perform":"deliver"`,
`inputBytes` for the source and `product` for the primary. The
`protocol-narrow` declaration accepts planning, verification and
recovery with those member names and rejects delivery. Keep the exact
contract and products. Changing only the command protocol preserves
the bytes of the ledgers, so either protocol can verify that delivery.

## Portable command

Send one UTF-8 JSON object to
[`isotrip_exchange::execute`](../crates/isotrip-exchange/src/lib.rs).
Use lowercase hexadecimal for each exact file. Preserve the returned files
and the exact request. The host supplies authority separately from the
contract. Never accept the sender's choice of trusted pins as local policy.

| Member | Meaning |
| --- | --- |
| `op`, `action` | `profile` and one of `plan`, `convert`, `verify`, `recover` |
| `roots` | Independently selected pin tuples in direction order |
| `store` | Authorized offline entries `[pin,hex]` with no duplicate pin |
| `methods` | Receiver permissions intersected with the request |
| `contract` | Exact [stageContract](../spec/loss-ledger/README.md) bytes |
| `source` | Exact source bytes for every action except `recover` |

Use `scope` equal to `rows`, empty `allowLoss`, null `control` and
`exclusions` equal to `["Physical","Lexical"]`. Bind `input` to the source
SHA-256 digest. Put each complete pin closure in `context` in postorder.
Concatenate the closures in direction order, repeating shared pins.

| Mapping | Input and output | Forward requirement | Return comparison and methods |
| --- | --- | --- | --- |
| `parquet-arrow-1` | Parquet to Arrow IPC | `["isotrip-profile-1"]` | `isotrip-profile-1`, intrinsic |
| `arrow-parquet-1` | Arrow IPC to Parquet | `["isotrip-profile-1"]` | `isotrip-profile-1`, intrinsic |
| `climate-flat-1` | Logical JSON rows to CSV | `["start","temperature"]` | `climate-rows-1`, residual then archival |

The physical directions admit the [registered uncompressed bindings](../crates/isotrip-columnar/src/lib.rs).
Use both roots. Their compiled declarations must agree apart from the
codec. Comparison covers ordered cells, nulls, associated facts and every
assessment, including links to applicable premises. Ledger keys are
`field:<name>` in declaration order, `fact:<IRI>` in UTF-8 order, then
`rule:<IRI>` when present. No gap is permitted.

The flat direction uses only the [Parquet root](../profiles/climate/parquet.json)
and its logical row evidence. It excludes the original file layout.
The [flat contract](../spec/loss-ledger/README.md#4-worked-directional-contracts)
defines its keys and gaps. Require an additional feature in the primary
to exercise refusal even when a full archive is available.

## Inspect delivery

1. Run `plan` for a projected ledger. Physical forecasts inspect the
   instance. Climate forecasts use shape after validating the input. They
   leave the assessment count unknown until realization.
2. Run `convert`. A commit returns `contract`, `projection`, `realization`,
   `primary`, optional `witness` and the SHA-256 `commitment` of the
   realization. A physical exchange also returns `rows` as logical JSON
   and `rdf` as TriG. Use `rows` directly as the flat source and recompute
   its exact input digest. A refused delivery has no primary or witness.
3. Run `verify` with the original invocation and returned files, including
   both physical side outputs when present. Verification compares the
   primary independently, then the inverse and both ledgers. Pin the
   verified realization commitment through a trusted channel.
4. Run `recover` with the same authority and contract, that commitment,
   `projection`, `realization`, `primary` and any required `witness`. Omit
   `source`, `rows` and `rdf`. The result is `source` in the original
   carrier. An archival return restores the original evidence bytes.
   Intrinsic and residual returns promise the selected logical view.

Call `discover()` for the operation ceilings. Commands and replies each
allow 16 MiB. Under `authority.limits`, `Input` bounds the source,
`DeclarationBytes` bounds the contract and the profile store separately,
and `Product` bounds each primary, witness, ledger, logical table and
TriG graph. These quantities default to 1 MiB each. Raising them leaves
the enclosing command and reply limits, parser, model and graph
comparison budgets in force. Reopening a primary also consumes input
and decoded bytes. Limits and cancellation withhold all products. An error reply includes a refusal code and detail.

## Reproduce the climate evidence

Run the following from the repository root with Cargo and uv installed.
The [observer](../conformance/profile_exchange.py) uses fresh temporary
files. It creates independent Arrow batches and Parquet row groups with
PyArrow, compares both returned tables and checks all 49 quads against
the [expected TriG](../profiles/climate/expected.trig) with RDFLib.
It compares both climate ledgers, exercises both recovery methods and
rejects truncated products and absent witnesses. It also checks the
[supplied table definitions](format-exchange.md) on the same executable.

```sh
cargo test --locked --release -p isotrip-exchange
cargo build --locked --release --manifest-path bindings/Cargo.toml -p isotrip-cli
uv run --no-project --with rdflib==7.2.1 --with-requirements conformance/requirements.txt python -B conformance/profile_exchange.py bindings/target/release/isotrip
```

The tests also reject reordered context ordinals and rounded temperatures
with recomputed file digests. The result qualifies these checked instances
and the stated mapping controls. Other declarations require their own
authority and evidence.
