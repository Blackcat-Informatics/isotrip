<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Language bindings

Expose the [operation contracts](../docs/capabilities/README.md) through
idiomatic interfaces. Each host must preserve exact values, error codes,
positions, cancellation and the final transaction status. A shared engine
can still have a faulty binding.

| Initial surface | Planned integration | Host-specific check |
| --- | --- | --- |
| Rust | Public library and thin CLI | Exercise the public crate directly as well as file operations |
| Python | PyO3 and maturin | Keep borrowed bytes alive across calls and surface structured refusals |
| JavaScript | WebAssembly with TypeScript declarations | Preserve integers beyond safe Number precision and honor a slow writable stream |
| C | Independently versioned ABI | Compile a real consumer against the header and check runtime agreement |

## C stability contract

Follow the [PurRDF C ABI precedent](https://github.com/Blackcat-Informatics/purrdf/blob/485a87be958e6fca2124a3e3780600899b6f80e3/crates/rdf-capi/README.md).
Use opaque handles, length-delimited data, explicit lifetimes and matching
release operations. Return stable numeric status codes with structured
details. Contain unwinding at the boundary. Expose ABI version and build
capabilities at runtime.

Compare generated headers and exported signature snapshots against the
declared version. Review behavior and ownership changes even when the
prototype is unchanged. Test allocation failure, cancellation and release
after an aborted operation.

Additional wrappers can reuse this ABI. Identify the underlying engine in
[parity results](../conformance/README.md). An independent implementation
must disclose any shared decoder, generated logic or parser.
