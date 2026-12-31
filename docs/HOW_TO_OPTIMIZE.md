<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# How to optimize isotrip for speed or memory

Choose the preservation contract before measuring. Hold the source, target,
loss policy, encoding stack and verification requirements fixed. A readable
CSV projection with a recovery archive does more work and retains more bytes
than the same projection with just a ledger.

## Choosing an operation

- For several targets, keep one checked unit and export each target in turn.
  To include input decoding in every report, run the complete conversion for
  each target.
- For source inspection, query the document model directly. Projection can
  add a complete RDF dataset while the original bytes are still live.
- For typed application data, encode the same Rust model to a selected sink.
  For repeated profile exchanges, compile the authorized profile once per
  fixed set of permissions and limits.
- Every successful document conversion includes its ledger. Read typed
  entries directly and render the report when the destination needs it.
  Choose recovery evidence according to what must survive the return trip.

## Measuring a change

Use the [conversion allocation probe](../benchmarks/README.md#conversion-allocations)
to compare export and report costs separately. Match the primary and ledger
digests across runs. For a recovery policy also compare the witness and
exercise recovery. Keep malformed input, cancellation and budget exhaustion
in the verification cases.

Measure elapsed time on the same corpus, target CPU and build profile.
Record allocation count, requested bytes, peak live bytes and retained bytes
separately. A reusable buffer can reduce calls while increasing retained
memory. Check the actual release build on each supported target before
attributing gains to vector instructions.

## Package guides

Each package under `crates/` and `bindings/` keeps an `OPTIMIZATIONS.md`.
Describe automatic behavior, opt-in choices, maximum throughput, minimum
memory and trade-offs in the five corresponding sections. Link each guide
once in this table. Run `python3 -B tools/check.py workspace` to check the
guides and table together.

| Package | First choice |
| --- | --- |
| [`isotrip`](../crates/isotrip/OPTIMIZATIONS.md) | Choose an in-process conversion engine or the portable command protocol. |
| [`isotrip-columnar`](../crates/isotrip-columnar/OPTIMIZATIONS.md) | Pick the physical reader that matches the required authority. |
| [`isotrip-convert`](../crates/isotrip-convert/OPTIMIZATIONS.md) | Share the checked intermediate and inspect typed loss entries. |
| [`isotrip-core`](../crates/isotrip-core/OPTIMIZATIONS.md) | Share a budget across stages of one operation. |
| [`isotrip-derive`](../crates/isotrip-derive/OPTIMIZATIONS.md) | Derive one model for multiple codecs. |
| [`isotrip-events`](../crates/isotrip-events/OPTIMIZATIONS.md) | Borrow definite strings and bound staging by the input shape. |
| [`isotrip-exchange`](../crates/isotrip-exchange/OPTIMIZATIONS.md) | Plan profile exchanges before producing large artifacts. |
| [`isotrip-format`](../crates/isotrip-format/OPTIMIZATIONS.md) | Resolve pinned definitions once for inputs under the same authority. |
| [`isotrip-format-spec`](../crates/isotrip-format-spec/OPTIMIZATIONS.md) | Publish once and fetch pages and assets separately. |
| [`isotrip-gpd`](../crates/isotrip-gpd/OPTIMIZATIONS.md) | Keep typed values for domain queries and bound numeric work. |
| [`isotrip-json`](../crates/isotrip-json/OPTIMIZATIONS.md) | Limit cumulative JSON Pointer storage. |
| [`isotrip-ledger`](../crates/isotrip-ledger/OPTIMIZATIONS.md) | Inspect borrowed occurrences and serialize only for delivery. |
| [`isotrip-markdown`](../crates/isotrip-markdown/OPTIMIZATIONS.md) | Query the analyzed document before rendering claims. |
| [`isotrip-mime`](../crates/isotrip-mime/OPTIMIZATIONS.md) | Inspect raw parts before decoding attachments. |
| [`isotrip-outline`](../crates/isotrip-outline/OPTIMIZATIONS.md) | Inspect source spans and apply typed edits without building a graph. |
| [`isotrip-parts`](../crates/isotrip-parts/OPTIMIZATIONS.md) | Visit decoded bodies without allocating whole attachments. |
| [`isotrip-model`](../crates/isotrip-model/OPTIMIZATIONS.md) | Choose validation alone or retain a checked unit for reuse. |
| [`isotrip-octets`](../crates/isotrip-octets/OPTIMIZATIONS.md) | Compile one plan for each definition and reuse it for every call. |
| [`isotrip-org`](../crates/isotrip-org/OPTIMIZATIONS.md) | Batch compatible edits against one document identity. |
| [`isotrip-profile`](../crates/isotrip-profile/OPTIMIZATIONS.md) | Compile the authorized closure once for repeated inputs. |
| [`isotrip-radio`](../crates/isotrip-radio/OPTIMIZATIONS.md) | Reuse a provisioned packet layout and fixed buffers. |
| [`isotrip-rdf`](../crates/isotrip-rdf/OPTIMIZATIONS.md) | Read once and write each selected RDF dataset with verification. |
| [`isotrip-rdfs`](../crates/isotrip-rdfs/OPTIMIZATIONS.md) | Declare known correspondences and infer only the rest. |
| [`isotrip-toml`](../crates/isotrip-toml/OPTIMIZATIONS.md) | Walk table and scalar spans without projecting a graph. |
| [`isotrip-matrix`](../crates/isotrip-matrix/OPTIMIZATIONS.md) | Visit borrowed fields and retain spelling only for comparison or recovery. |
| [`isotrip-tree`](../crates/isotrip-tree/OPTIMIZATIONS.md) | Reuse the traversal and batch disjoint edits against one occurrence index. |
| [`isotrip-value`](../crates/isotrip-value/OPTIMIZATIONS.md) | Write typed values to a sink or read one framed record at a time. |
| [`isotrip-wire`](../crates/isotrip-wire/OPTIMIZATIONS.md) | Open an existing byte slice and request indexes deliberately. |
| [`isotrip-yaml`](../crates/isotrip-yaml/OPTIMIZATIONS.md) | Budget syntax, byte coverage and projection independently. |
| [`isotrip-capi`](../bindings/c/OPTIMIZATIONS.md) | Consume a complete reply within its callback lifetime. |
| [`isotrip-cli`](../bindings/cli/OPTIMIZATIONS.md) | Request a serialized report only when it needs a file. |
| [`isotrip-wasm`](../bindings/js/OPTIMIZATIONS.md) | Reuse the initialized module and control reply delivery. |
| [`isotrip-python`](../bindings/python/OPTIMIZATIONS.md) | Pass immutable command bytes and bound concurrent replies. |
