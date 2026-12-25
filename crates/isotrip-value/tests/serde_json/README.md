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

## Groups of cases

The names of the records state the group.

- `f64_*` and `f32_*` hold the text of a float: zero and negative zero, whole
  values either side of the switch to an exponent (`1e15`, `1e16`, `1e21`,
  `1e22` for `f64`; `1e12`, `1e13` for `f32`), fractions either side of the
  other switch (`1e-5` to `1e-7`), the least subnormal, the least normal and
  the greatest value, a value of 17 significant digits, negative values of
  the same kinds, and `f32` values whose shortest digits differ from those of
  the same value as an `f64` (`f32_tenth` beside `f32_tenth_widened`). The
  records of `NaN` and both infinities hold `null`.
- `read_f64_*` and `read_f32_*` hold the text written for a float that was
  read from an exponent form, an integer lexeme, `-0`, a long fraction, a
  decimal on a rounding boundary and a lexeme beyond the range of `f32`.
  `error_f64_beyond_range`, `error_fraction_into_integer` and
  `error_negative_zero_into_integer` hold the refusals of `serde_json`.
- `text_u*` hold the text written for one character each: every code point
  from U+0000 to U+001F, the quotation mark, the reverse solidus, the solidus,
  U+007F, U+0080, U+2028, U+2029 and U+1F600. `text_member_name` and
  `text_map_key` hold all of them in one member name and in one map key.
  `read_escape_*` hold the text read from `\/`, `\u` with lower-case and
  upper-case digits and a surrogate pair, and `error_escape_*` and
  `error_raw_control` hold the refusals of a lone high and a lone low
  surrogate, an unknown escape and a raw control character.
- `null_*` hold the text written for an absent option in a field, at the top
  level, in a sequence and as a map value, for the unit value, and for
  `Some(None)` and `Some(())`. `error_null_into_*` hold the refusals of
  `null` for a field of another type, with and without `default`.

The recorder prints its object in ASCII, so that a character outside U+0020
to U+007E appears as a `\u` escape of the object and the file holds no
control or line-separator character.

## Differences

Each test states the recorded text and what the model does.

- Deliberate: the JSON writer refuses a float that is not finite, where
  `serde_json` writes `null` (`f64_nan`, `f64_infinity`,
  `f64_negative_infinity` and the `f32` records). The reader refuses a
  lexeme beyond the range of its float type, where `serde_json` reads an
  `f32` beyond range as infinity (`read_f32_beyond_range`). The JSON writer
  refuses `Some(None)` and `Some(())`, where `serde_json` writes `null`
  (`null_some_none`, `null_some_unit`). The module documentation of
  `isotrip_value::json` states these.
- A property of the Lex of PurRDF, the reader and writer of JSON text that
  `isotrip-value` uses: the model reads `-0` into a signed integer as zero
  and refuses it for an unsigned one, where `serde_json` refuses it
  (`error_negative_zero_into_integer`). It rounds a float lexeme once and
  correctly: the decimal halfway between 1.0 and its successor reads as 1.0
  (`read_f64_tie`, where `serde_json` records the successor), and a decimal
  just above a halfway point of two `f32` values reads as the upper one
  (`read_f32_above_tie`, where `serde_json` records 1.0). The recorder's
  `serde_json` has not the `float_roundtrip` feature and reads an `f32`
  through an `f64`.

Every other record in these groups is written by the model with the same
text, and read back to the same value, bit for bit for a float. The text of a
refusal differs in its words in each case.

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
