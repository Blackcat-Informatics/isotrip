<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# TOML grammar and frozen conformance data

The parser `isotrip_tree::assignment` is written independently from the
[TOML 1.1 specification](https://toml.io/en/v1.1.0). It decodes Unicode
escapes with the lexical code of `purrdf-lex` and validates dates and times
with the RFC 3339 code of `purrdf-xsd`. The RDF carrier `isotrip-toml` follows
the profile and cover contracts of the JSON and Markdown carriers and calls the
RDF builder, content digest and cover reconstruction of `purrdf-core`.

`suite` beside this document contains the exact TOML 1.1 selection from
[toml-test](https://github.com/toml-lang/toml-test/tree/ff49d109861c1ad25af53f687f2aef19ab650600/tests),
commit `ff49d109861c1ad25af53f687f2aef19ab650600`, acquired October 24, 2026.
The upstream selection lists 712 TOML inputs and 218 tagged JSON answers.
The case `frozen_toml_conformance_checks_grammar_and_typed_values` of
[`roundtrip.rs`](roundtrip.rs) validates both acceptance or refusal and typed
semantic values. No upstream parser implementation is incorporated. Payload
bytes are frozen; the upstream MIT license is retained at
`suite/LICENSES/MIT.txt`, and `suite/REUSE.toml` supplies the source-data
annotations.
