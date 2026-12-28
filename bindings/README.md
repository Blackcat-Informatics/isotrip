<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Language bindings

Each host calls the same Rust operation on one immutable byte string.
Read the [operation contract](../docs/capabilities/README.md) and the
[comparison rules](../conformance/README.md) before selecting a route.
The CLI, Python, WebAssembly and C packages share a
[Cargo workspace](Cargo.toml) outside the portable engine. Handwritten
unsafe code is in the C boundary and in the
[interrupt module](cli/src/interrupt.rs) of the command.

## Build and install

Use the repository Rust toolchain with the `wasm32-unknown-unknown`
target, Python 3.11 or later, uv, Node 24 or later, npm, wasm-bindgen
CLI 0.2.131, cbindgen 0.29.4, a C99 compiler and GNU binutils. Run
these commands from the repository root on Linux. The build uses
maturin and the locked TypeScript compiler.

```sh
sh bindings/build.sh
sh bindings/check.sh
```

`sh bindings/test.sh` runs the Rust tests of the C interface and the
command with warnings denied and needs the Rust toolchain only.
`make test` runs it, the hosted job `check` runs `make test` on every
change that is more than documents, and `bindings/check.sh` runs it before
it exercises the built artifacts. `make check` runs Clippy on this workspace.

Build output goes under `target/` or an absolute `CARGO_TARGET_DIR`.
Install the desired artifacts. Activate a Python virtual environment
before installing the wheel. Set the C search paths to include the
local include and library directories.

```sh
install -Dm755 target/release/isotrip "$HOME/.local/bin/isotrip"
install -Dm644 bindings/c/isotrip_v1.h "$HOME/.local/include/isotrip_v1.h"
install -Dm755 target/release/libisotrip_c.so "$HOME/.local/lib/libisotrip_c.so"
uv pip install target/hosts/wheels/isotrip-*.whl
npm install ./target/hosts/isotrip-0.2.0.tgz
```

## Command and reply

Use UTF-8 JSON. Exact documents, products and witnesses travel as
lowercase hexadecimal. Keep null distinct from an empty byte string.
Numeric spellings and diagnostic positions remain strings. Pick the
methods, waivers and any priors locally. Never execute an untrusted
command as a grant of permissions. Discovery returns the available
routes and resource ceilings. `isotrip --version` prints the release version.

```sh
printf '%s' '{"op":"discover"}' > command.json
isotrip command.json reply.json
```

For a file operation use a fresh output path. Exit status zero means the
complete reply was published. Inspect the reply for refusal or a structured
error before consuming a product. A staging or output error returns nonzero.
The CLI leaves existing paths intact and
[publishes each file by a hard link](cli/README.md#publication). Interrupt
the process to request cancellation; WASI delivers no interrupt. Use
`--cancel` before the paths for a pre-cancelled command. Set the
[command byte ceiling](cli/README.md#isotrip-command) before that flag.

In Rust, adjust `isotrip::CommandLimits::portable()` and call its
`execute` method. The host budgets the outer command, controls, files,
native datasets and interpreted exchange separately. The exchange
intersects its document and dataset ceilings with the selected physical
limits. Discovery reports the resulting upper bounds. A declaration
can narrow admission further.

The profile command uses `op` equal to `profile`, a separate `action`
and a trusted store. The [parity runner](parity.py) shows how to
deliver the climate table and recover its fields with the ledger
commitment and a residual.

The following example runs a plan and a conversion from the same exact
control document. Run it from the repository root.

```python
from pathlib import Path
import json
import isotrip

files = Path("reference/isotrip-0.3/examples")
inputs = dict(control=(files / "residual.request.json").read_bytes().hex(),
              source=(files / "input.csv").read_bytes().hex(),
              methods=["residual"], waivers=[])
for op in ("plan", "convert"):
    command = json.dumps(dict(inputs, op=op)).encode()
    reply = json.loads(isotrip.execute(command))
    print(reply["status"])
```

Use `inspect` with the same fields and a binary control. Read `contract`
and `projection` from the plan and `realization` from the exchange.
For `verify`, supply those three ledgers plus the original inputs,
`report`, `primary` and `witness`. For `recover`, supply only `control`,
`methods`, `waivers`, `report`, `primary`, `witness` and any authorized
interpretation context. The [parity runner](parity.py) exercises these calls.

## Python and JavaScript

Python accepts immutable `bytes`. The binding retains the input while
releasing the interpreter lock during execution. Pass a fresh
`isotrip.Cancellation()` as the second argument and call its `cancel()`
method from another thread to interrupt the operation.

In a browser, initialize the WebAssembly module before calling
[the typed API](js/index.d.ts). The [Node consumer](js/consumer.mts)
shows initialization from package bytes.

```js
import init, { execute } from "isotrip";
await init();
const bytes = execute(new TextEncoder().encode('{"op":"discover"}'));
const discovery = JSON.parse(new TextDecoder().decode(bytes));
```

Use `BigInt` for exact integer strings. The synchronous WebAssembly call
accepts a pre-cancelled `Cancellation` as its second argument. Release
explicit tokens with `free()`. For a staging sink, await
`executeTo(command, writable, token)`. It writes one complete reply,
waits for acceptance and closes the stream. Discard provisional bytes
on rejection. Cancellation during the write aborts delivery before
close. The sink must support staging for irreversible delivery.

## C ABI generation 1

Link against `target/release/libisotrip_c.so` and include
[isotrip_v1.h](c/isotrip_v1.h). See the [C99 consumer](c/consumer.c).
Compare `isotrip_v1_abi_version()` with `ISOTRIP_ABI`. Obtain one opaque
handle with `isotrip_v1_new()`, check for NULL and use
`isotrip_v1_discover` or `isotrip_v1_execute`. Another thread can call
`isotrip_v1_cancel`. After every call returns, release the handle once
with `isotrip_v1_release`, including after cancellation or failed output.

The callback borrows the exact reply only during the call. Copy it
before returning `ISOTRIP_OK`. Return `ISOTRIP_ALLOC` or `ISOTRIP_OUTPUT`
on failure. Discard the staged bytes on any transport failure. Rust
unwinding returns `ISOTRIP_PANIC`. Process aborts, including fatal
allocator exhaustion inside dependencies, are outside this guarantee.

The [ABI check](c/abi.py) regenerates the header for comparison,
checks the [signature snapshot](c/abi-v1.txt) against the C package
major and compares the exported dynamic symbols. Review ownership and
behavior even when signatures agree. Use a new major for incompatible
changes. Compatible additions require an updated header and snapshot.

## Evidence boundaries

The checks run the public Rust library directly, invoke the file CLI,
import the installed wheel, compile and run the packaged TypeScript
consumer and link a C99 program against the shared object. They compare
complete replies, including positions, reports, witnesses and ledgers.
The five surfaces share the operation engine, parsers and decoders.
These comparisons measure binding parity. Independent interchange
requires a separately implemented observer.

## Measured parity

With engine 0.1.0 and the portable limits, all five hosts returned
identical bytes for each of 15 commands. The release build used
rustc 1.103.0-nightly on x86_64 Linux, GCC 16.2.1, CPython 3.13.12,
Node 27.0.0-alpha.0.4.0 and TypeScript 5.9.3.

| Per host | Count |
| --- | ---: |
| Discovered, applicable and attempted | 15 |
| Successful results | 11 |
| Expected refusal | 1 |
| Expected errors | 3 |
| Resource refusals, failures and skips | 0 |

The commands cover discovery, archive inspection, CSV planning and
verification, a typed integer above the JavaScript safe range, climate
projection and recovery, and an Arrow matrix round trip. Cancellation,
a damaged record and a changed witness produced the expected errors.
The refusal left both product slots empty.

Separate checks cover CLI cleanup after a name collision, C allocation
and output failures, Rust panic containment, and JavaScript backpressure,
failed writes and cancellation during delivery. The counts above exclude
these checks. Browser execution and other platforms remain unmeasured.
