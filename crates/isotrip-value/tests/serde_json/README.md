<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Records of `serde_json`

`records.json` maps each case name to the JSON text that `serde_json` wrote
for one value, or to the message with which it refused an input. A case
whose name begins with `read_` holds the text that `serde_json` wrote for
the value it read from an input of the program, so that the record shows
what it read. [`serde_comparison.rs`](../serde_comparison.rs) compares the
text that the model writes with these records and reads each record back.
Where the model differs on purpose, as for integer map keys, an absent
`Option` field, a repeated map key and the internal, adjacent and untagged
enum forms, the test states the record and the model's refusal, and the
table "Coming from `serde`" in the rustdoc of `Model` lists the difference.
No manifest of the workspace names `serde` or `serde_json`, and the tests
need neither: they read the records with the model's own JSON reader.

The records come from a separate binary package with this manifest, built
with `rustc 1.103.0-nightly (47a8f579a 2026-12-20)`. The lockfile resolved
`serde` and `serde_derive` 1.0.230 and `serde_json` 1.0.157.

```toml
[package]
name = "recorder"
version = "0.0.0"
edition = "2024"
publish = false

[workspace]

[dependencies]
serde = { version = "=1.0.230", features = ["derive"] }
serde_json = "=1.0.157"
```

[`definitions.rs`](definitions.rs) holds the structures and
[`recorder.rs`](recorder.rs) the program. To repeat the record, put them in
that package as `src/definitions.rs` and `src/main.rs`, run
`cargo run --quiet > records.json` and compare the output with
`records.json`. Neither file is part of a target of this workspace.
