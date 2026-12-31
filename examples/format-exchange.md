<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Supply a table exchange after the build

Run these commands in the repository root with Cargo and uv installed. The publisher creates a new
directory. The same executable accepts both revisions of the page
definition.

```sh
cargo build --locked --release --manifest-path bindings/Cargo.toml -p isotrip-cli
work=$(mktemp -d)
cargo run --locked --release -p isotrip-format --example publish -- "$work/definitions"
uv run --no-project --with rdflib==7.2.1 --with-requirements conformance/requirements.txt \
    python -B conformance/profile_exchange.py bindings/target/release/isotrip \
    --definitions "$work/definitions"
```

The last command runs the [independent readers](../conformance/requirements.txt)
and checks the optional climate interpretation with RDFLib.
Pass the actual path of the built command if Cargo uses a shared target
directory. The [publisher](../crates/isotrip-format/examples/publish.rs)
uses the public Rust types. The receiving command reads only the portable
artifacts and the source.

## Supply the authority

The host chooses the root, the local store, the operations and the ceilings.
Treat the entire request as local authority. Keep the trusted report
commitment separately from the delivered bytes. A digest received from the
same untrusted source as the report cannot authenticate it.

Every artifact has two files. The `.cbor` file contains one deterministic
typed CBOR value. Its `.pin` file holds the identifier, positive decimal
revision and SHA-256 digest of those exact bytes, encoded as a typed CBOR
`Pin`. The JSON envelope spells all bytes in lowercase hexadecimal. It
carries no executable code or retrieval address.

This example uses only the standard library after the build. It sends the
same source to two mappings and verifies the delivery with the original
input. Recovery uses the product and the trusted report commitment without
the input.

```sh
python3 -B - "$work" bindings/target/release/isotrip <<'PY'
from pathlib import Path
import json
import subprocess
import sys

work, binary = map(Path, sys.argv[1:])
def artifact(name, suffix):
    return (work / "definitions" / f"{name}.{suffix}").read_bytes().hex()

def send(**request):
    path, reply = work / "request.json", work / "reply.json"
    path.write_text(json.dumps(dict(op="format", **request)))
    subprocess.run([binary, path, reply], check=True)
    result = json.loads(reply.read_bytes())
    reply.unlink()
    return result

source = {"primary": Path("crates/isotrip/tests/list-v2.parquet").read_bytes().hex()}
for mapping, pages in [("forward", "wide"), ("restricted", "narrow")]:
    store = {artifact(n, "pin"): artifact(n, "cbor") for n in (mapping, pages, "stream")}
    authority = dict(root=artifact(mapping, "pin"), store=store)
    result = send(action="convert", source=source, **authority)
    if mapping == "restricted":
        assert result["error"]["code"] == "E_EXCLUDED"
        assert result["error"]["record"] == "urn:example:pages"
        continue
    assert result["status"] == "committed"
    proof = {k: result[k] for k in ("product", "report", "commitment", "witness")}
    assert send(action="verify", source=source, **authority, **proof)["status"] == "verified"
    assert send(action="recover", **authority, **proof)["status"] == "recovered"
PY
```

## Choose an operation

| `action` | Inputs beyond the local permissions | Result |
| --- | --- | --- |
| `discover` | None | Contracts, ceilings and the pins, bytes and directions of the shipped definitions |
| `describe` | Format root, store and named source | Physical schema in typed CBOR and a decimal row count |
| `plan` | Mapping root and store | Part names and omitted fields when the input definition fixes the schema |
| `convert` | Mapping root, store and source | Named product, report, report commitment and optional witness |
| `verify` | Mapping root, store, source and delivery with commitment | Confirmation of the source, reopened product and inverse |
| `recover` | Mapping root, store and delivery with commitment | Ordered structural rows and schema in typed CBOR |

The optional `without` array withdraws named operations. For example,
`["LevelsV2"]` refuses the wide plan with `E_CAPABILITY`. The narrow plan
compiles without that operation and refuses the first version 2 page with
`E_EXCLUDED`. The optional `limits` object sets quantities with canonical
unsigned decimal strings. The local host may raise or lower any quantity
from `Amounts::PORTABLE`. A declaration cannot raise a limit. Excess work returns `E_LIMIT`. A missing pin or a
digest mismatch returns `E_BIND`.

One structural mapping draws on the same remaining account for its source,
projection, primary, reopening and inverse. A profile exchange charges
each compilation and directional execution separately under
[the profile limits](../spec/profiles/README.md#7-limits-and-refusal).
A writer includes its verification in that execution.

The operations accept one named primary part per traversal. An unknown
model, additional part or unsupported operation is a refusal. The ordered
row model compares names, order, types, presence and cell values. It makes
no claim of identical file bytes. A delimited source declares its columns.
A delimited target can take the schema from the selected fields. In these
examples an empty bare field represents null and a quoted empty field
represents empty text.
Quotes double inside a quoted field. The `stations` and `units` mappings
read semicolons and single quotes and write vertical bars and tildes.
Each retains only the omitted cells with their source row ordinal.

Set `Dialect.null` to a single printable ASCII marker distinct from the
delimiter and quote to leave a bare empty field available for empty text.
Quote a present value that equals the marker. Choose `Fixed` for a decimal
point at the declared scale or `Coefficient` for the signed integer.
Set `allow_plus` to admit a leading plus on nonnegative numeric input.
The writer omits it. Set `utc_seconds` to require whole seconds in RFC 3339
form. Otherwise the dialect uses signed Unix milliseconds.

The `encode`, `repack` and `render` mappings carry the `samples` schema from
delimited records through Arrow and Parquet and back. Timestamps use signed
Unix milliseconds in the records and UTC microseconds in both files.
The `timed` array definition selects the zone name `Etc/UTC`. The page
layout requires the UTC adjustment flag. An
overflow on output fails with `E_TYPE`. A fraction of a millisecond on
input needs `TimeResolution` and gives `E_CAPABILITY` in these examples. Both files use
signed 64-bit decimal coefficients with precision eight and scale three.
The `timed` and `long` definitions accept timestamps and decimals only.
They exclude a text column that the `stream` and `wide` definitions accept.
The generated files keep the sign of instants before the epoch and the
distinction between null and zero.

## Register a carrier or a projection

For `discover`, `transcode` and `profile`, put `without` and `limits`
inside `authority`. Supply the exact catalog pin as `authority.catalog`
and put the catalog and its referenced declarations in `authority.store`.
The store maps each hex pin to the hex bytes it authenticates. For
`op = format`, `action = discover`, put these members at the top level.
The semantic `roots` and `store` of a profile request remain separate.

The [independent test](../conformance/profile_exchange.py) generates a
fresh carrier name and catalog after the build. It discovers the name,
converts to and from it with `transcode`, and checks the target of the
loss record. It publishes a projection that selects temperature before
start time and separates the two fields with a colon. The time contains
a colon, so the requested tilde quotes appear in every row. Verification
and recovery reopen the result under the same physical pin.

To narrow a registered binding, include `authority.storage`, an object
mapping its short name to an exact format pin. Include the artifact in
`authority.store`. Keep the edition, part names, literal values, positions
of the envelope markers and terminal read operation. Keep the complete
writer and edit traversals or omit either to withdraw it. Reversible exchanges
require both directions.

To change how a unit holds a table, include `authority.table`, the exact
pin of a [table definition](../spec/formats/README.md#8-structural-language-1), with its
artifact in `authority.store`.

To state the losses of a conversion under other codes, or to refuse one,
include `authority.losses`, the exact pin of a
[loss definition](../spec/formats/README.md#8-structural-language-1), with
its artifact in `authority.store`.

In a profile contract, list the profile closures in `context`, then the
additional catalog pin if its mapping is selected, then each selected
storage override in root order. Encode each pin as the identifier,
revision and lowercase digest triple. Changing or dropping a required
pin during recovery fails with `E_BIND`.

The registration's `time` member selects `Rfc3339` or `Milliseconds`
for readable records. This choice preserves the same structural instant
in either representation.

The library exposes `Library::open` and `Registry::extend` for the same
registration step. Use `isotrip::physical` to link a registry and ceilings,
`Engine::with_physical` to install them, and `Engine::endpoint` to resolve
local names. For the installed catalog, pass physical ceilings to `engine`,
`shared_engine` and `transcode`. Each quantity is bounded by both the
host and the selected profile. Set physical ceilings on the file command with a repeatable option,
for example `isotrip convert parquet arrow in.parquet out.arrow --limit Rows=100`.
Each option takes one quantity name and a canonical unsigned decimal.
A repeated or unknown name is an error. An explicit `Input` also bounds
the file read. Without that option the file read uses the ordinary
document allowance. Command documents use `authority.limits` for the
same settings. Unspecified quantities start at `Amounts::PORTABLE`,
except that the document command uses the [ordered cover bounds](../crates/isotrip-json/SPEC.md#language-and-resource-limits)
for tree input, output, depth, values and pointer text.

## Supply an ordered tree

The publisher writes `tree` and `tree-narrow` under `urn:example:tree`.
Set `authority.storage.json` to the hexadecimal pin and place the
corresponding hexadecimal declaration under that pin in `authority.store`.
The same authority applies to `transcode`, [`edit`](../docs/capabilities/README.md#edit-a-document)
and the matrix transfers.

For [this document](../crates/isotrip/tests/ordered-tree.json), insert
`{"change":"insert","at":{"path":[]},"name":"n","value":{"boolean":true}}`.
The first definition admits the new member and keeps the escaped spelling
of the second key. The second excludes `Insertion` and reports
`E_EXCLUDED` with `urn:example:tree`. It also excludes `RepeatedKey`,
so two spellings of the same decoded key fail on read. Withdrawing
`InsertMember` under the first definition gives `E_CAPABILITY`.

## Supply table assignments or a document stream

Use the pin for `toml` or `yaml` under the same name in
`authority.storage` and the corresponding definition in `authority.store`.
Send the [table](../crates/isotrip/tests/assignments.toml) or the
[stream](../crates/isotrip/tests/stream.yaml) as hexadecimal `source`.
A strict conversion to the same carrier preserves every byte. A
[rewrite](../docs/capabilities/README.md#rewrite-typed-documents) keeps
the table date and expands the stream alias.

Keep the carrier and source fixed. Substitute the pin and definition
for `toml-narrow` or `yaml-narrow`. The table now excludes
`TemporalValue` and the stream excludes `Alias`. Both requests return
`E_EXCLUDED` with the declaring identifier in `record`. With the wide
definitions, withdrawing `TemporalAssignment` or `AliasReference`
instead returns `E_CAPABILITY`.

The installed table definition and `toml` exclude `WideInteger`, so an
integer from 9223372036854775808 through 18446744073709551615 returns
`E_EXCLUDED`. Under `toml-wide` the same request keeps each integer through
18446744073709551615 exactly. An integer beyond that maximum returns `E_TYPE`. Withdrawing `WideAssignment` returns
`E_CAPABILITY`.

## Supply an event mapping

Send `rewrite` with the fixture bytes in hexadecimal `source`. Supply the
definition and its pin through `authority.store` and select the pin in
`authority.storage` under the carrier name.

| Carrier | Source | Definition and result |
| --- | --- | --- |
| `xml` | [Ordered content](../crates/isotrip/tests/event-elements.xml) | `xml` maps the root to `note` in `urn:example:notes`. The rewrite keeps the text on either side of the child. `xml-narrow` excludes those runs. |
| `cbor` | [Typed keys](../crates/isotrip/tests/event-items.cbor) | `cbor` orders the map by encoded key and preserves the byte string. `cbor-narrow` excludes that value. |
| `loss-ledger` | [Ledger of losses](../crates/isotrip/tests/loss-ledger.json) | `loss-ledger` removes the white space between tokens. A rewrite without it restores the source. |

The narrow definitions return `E_EXCLUDED` with their identifier in
`record`. Withdrawing `OrderedText` or `BinaryScalar` from the corresponding
wide definition returns `E_CAPABILITY`, as does withdrawing `NamedMembers`
from either ledger definition.

## Supply a layer, lines or a unit file

The installed catalog holds the definitions `bytes`, `gzip`, `lines` and `itp`. A
`transcode` request narrows or replaces one of them with `authority.storage`,
which maps the short name to the exact pin of a definition, and with the
definition in `authority.store`. The publisher writes such definitions beside the others, including
the unit files that admit other assets.

| Definitions | Identity | Request | Result |
| --- | --- | --- | --- |
| `members` and `single-member` | `urn:example:members` | `from` `gzip`, `to` `bytes`, with the file [`two-members.gz`](../crates/isotrip/tests/two-members.gz) as `source` | `members` converts both members. `single-member` excludes a further member and refuses with `E_EXCLUDED` and its identity in `record`. |
| `stored-members` and `members` | `urn:example:members` | `from` `bytes`, `to` `bytes.gz`, with any octets as `source`, then `from` `bytes.gz`, `to` `bytes` with the product | `stored-members` states level 0, and its layer holds the source octets verbatim. `members` states level 6 and codes them. Each layer reads back to the source. |
| `text-lines` and `ended-lines` | `urn:example:lines` | `from` `itp`, `to` `nq`, with the archive [`unterminated-line.itp`](../crates/isotrip/tests/unterminated-line.itp) as `source` | `text-lines` admits the last line without a separator. `ended-lines` excludes it and refuses with `E_EXCLUDED` and its identity in `record`. |
| `itp`, `itp-narrow` and `itp-edition` | `urn:example:unit-file` | `from` `itp`, `to` `nq`, with the archive [`unterminated-line.itp`](../crates/isotrip/tests/unterminated-line.itp) or [`s-one.itp`](../reference/isotrip-0.3/wire-00-02/vectors/s-one.itp) as `source` | `itp` admits both. `itp-narrow` admits the first and refuses the second, a chain, with `E_EXCLUDED`. `itp-edition` states headers that no reader implements, so both are refused with `E_CAPABILITY`. |

`without` set to `["Members"]` or `["Lines"]` withdraws the operation and
gives `E_CAPABILITY`. `limits` with `Decoded` below the decoded size of the
file, 27 octets here, gives `E_LIMIT`, and at that size the file converts.
The lines of a unit that this route reads are bounded by the unit bounds of
`portable_limits()`, and the file routes run the installed definition of
lines. `python3 -B tools/behaviour.py` runs these requests on the built
command.

Reproduce the installed distribution in a new file and compare it with
the embedded publication.

```sh
work=$(mktemp -d)
cargo run --locked --release -p isotrip-format --example distribute -- "$work/tables.cbor"
cmp "$work/tables.cbor" crates/isotrip-format/tables.cbor
```

## Select a preservation request

The [row contract](../spec/loss-ledger/README.md#receiver-selection-for-interpreted-rows)
governs the request bytes in a profile exchange. Set `authority.contract`
to a hexadecimal pin and place the corresponding declaration under that
pin in `authority.store`. Keep the profile declarations in the separate
top-level `store`. Run `discover` with the same authority and read
`profile.contractDefinition` and `profile.directions`.

The publisher writes `request` and `request-narrow`. Both name the input
digest `sourceDigest`, accept an omitted empty waiver list, admit the
waiver `Layout` and spell the residual method `joinByRow`. The first admits that method. The second
excludes it. Grant `residual` in the command to allow the first request.
Keep the declaration and pin for replay. Withdrawing `ClosedRecord`
removes the interpreted directions.
