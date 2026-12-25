// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Compiler-native derive for `PurRDF` application models.
//!

mod emit;
mod parse;

use proc_macro::{Delimiter, Group, Literal, Span, TokenStream, TokenTree};

#[derive(Debug)]
struct Diagnostic {
    span: Span,
    message: String,
}

impl Diagnostic {
    fn new(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
        }
    }

    #[expect(clippy::expect_used, reason = "Invariant: literal Rust macro path.")]
    fn tokens(&self) -> TokenStream {
        let mut message = Literal::string(&self.message);
        message.set_span(self.span);
        let mut group = Group::new(
            Delimiter::Brace,
            TokenStream::from(TokenTree::Literal(message)),
        );
        group.set_span(self.span);
        "::core::compile_error!"
            .parse::<TokenStream>()
            .expect("literal Rust macro path")
            .into_iter()
            .map(|mut token| {
                token.set_span(self.span);
                token
            })
            .chain([TokenTree::Group(group)])
            .collect()
    }
}

/// Derive the `PurRDF` model's encode, decode, and description implementations.
///
/// # Default values
///
/// Write a default once, as a value, on the field that it belongs to. Put
/// `#[model(default)]` on the structure to get `Default` from the same
/// values. Nested structures then need no helper function and no handwritten
/// `Default`. `isotrip_value` exports the derive and compiles this example
/// as a test.
///
/// ```text
/// #[derive(Model)]
/// #[model(default)]
/// struct FontFeatures {
///     #[model(default = "calt")]
///     ligatures: String,
/// }
///
/// #[derive(Model)]
/// #[model(default)]
/// struct FontSettings {
///     #[model(default = "Berkeley Mono")]
///     family: String,
///     #[model(default = 14)]
///     size: u16,
///     #[model(default)]
///     features: FontFeatures,
/// }
/// ```
///
/// An empty document, a document without `features` and a document with an
/// empty `features` table all read as `FontSettings::default()`.
///
/// ## Grammar of `default`
///
/// | On a field | Value of the field when the input leaves it out |
/// | --- | --- |
/// | `#[model(default)]` | `Default::default()` of the field type |
/// | `#[model(default = EXPRESSION)]` | the value of `EXPRESSION` |
///
/// `EXPRESSION` is one Rust expression of the field type: a literal such as
/// `14`, `-2`, `1.5` or `true`, a constant, an enum variant, `Some(3)`,
/// `vec![1, 2]` or a call. It may name any item in scope at the declaration.
/// The derive separates the settings of one attribute at commas and reads
/// `<` and `>` as brackets. Put an expression in parentheses when it holds
/// `<`, `>`, `<<`, `>>` or a comma outside its own brackets, as in
/// `default = (1 << 4)`.
///
/// - A lone string literal is the text itself. It converts into the field
///   type through `Into`, so `default = "calt"` serves `String`,
///   `Cow<'_, str>` and `&str`. With `skip` or `with` it serves any type
///   that converts from `&str`, such as `Box<str>`. A field whose type has
///   no conversion from `&str` refuses a string. Only a literal written in
///   the attribute is text: a string that a `macro_rules!` fragment of kind
///   `literal` or `expr` carries is an expression of type `&str`, and a
///   fragment of kind `tt` keeps it text.
/// - A function is written as a call, `default = fallback()`. A bare path is
///   a value such as a constant or an enum variant. The derive never calls
///   it.
/// - The expression runs only when the input leaves the field out, and in
///   `Default::default()`. A field that the input supplies evaluates no
///   default.
/// - The compiler reports a default of another type at the attribute.
///
/// A default combines with `rename`, `alias`, `with` and `skip` on a named
/// field, and with `with` and `skip` on a tuple field, in structures and in
/// enum variants. A skipped field takes
/// its default on every read, and `Default::default()` of its type when it
/// states none. A flattened field takes no default.
///
/// ## Writing `Default`
///
/// `#[model(default)]` on a structure writes `Default` for it from the field
/// defaults. On one variant of an enum it writes `Default` for the enum, and
/// the value is that variant. The variant may be a unit variant, or hold
/// tuple or named fields.
///
/// Every field of that structure or variant needs a default of its own, or
/// `skip`. A field without one is a compile error that names the field. A
/// flattened field is such a field: a structure or default variant that holds
/// one is refused. An enum takes the setting on one variant only.
///
/// The reader and `Default::default()` use the same expression for a field.
/// An empty record therefore reads as `Default::default()`. An empty nested
/// record does so when the nested type also carries `#[model(default)]`.
///
/// ## Leaving a field out on writing: `skip_if` and `skip_if_default`
///
/// | On a named field | The writer leaves the field out when |
/// | --- | --- |
/// | `#[model(default = ..., skip_if = PREDICATE)]` | `PREDICATE` returns `true` for a reference to the field |
/// | `#[model(default = ..., skip_if_default)]` | the field equals its default |
///
/// `PREDICATE` is one Rust expression that can be called with `&T`, where `T`
/// is the field type, and returns `bool`: a path such as `Option::is_none` or
/// `Vec::is_empty`, or a closure such as `|count| *count == 0`. As for
/// `default`, a string literal is not a path. Put a closure in parentheses
/// when it holds `<`, `>` or a comma outside its own brackets. The compiler
/// reports a predicate of another type at the attribute.
///
/// `skip_if_default` compares the field with the value of its `default`,
/// evaluated from the same expression that the reader uses, and needs
/// `PartialEq` on the field type. Both forms need a `default` on the field:
/// a field that the writer may leave out must read back, so the derive
/// refuses either form without one at compile time. Neither form combines
/// with `skip`, `flatten` or the other form. A record with such a field
/// announces no member count when it begins.
///
/// ## Renaming by one rule: `rename_all`
///
/// `#[model(rename_all = "RULE")]` on a structure with named fields renames
/// its fields. On an enum it renames the variants, and on a variant with
/// named fields it renames that variant's fields. `RULE` is one of
/// `"lowercase"`, `"UPPERCASE"`, `"PascalCase"`, `"camelCase"`,
/// `"snake_case"`, `"SCREAMING_SNAKE_CASE"`, `"kebab-case"` and
/// `"SCREAMING-KEBAB-CASE"`. A field name is read as `snake_case` words and a
/// variant name as `PascalCase` words. A `rename` on the field or variant
/// wins, and an `alias` is taken as written. Another rule name and a rule on
/// a structure or variant without named fields are compile errors.
///
/// ## Unknown fields: `ignore_unknown_fields`
///
/// A record refuses a field that it does not name. The error is
/// `isotrip_value::ModelErrorKind::UnknownField` at the place of the field,
/// whose path ends in its name. It carries the field name and every name the
/// record accepts, aliases included. A value supplied for a skipped field is
/// such a field.
///
/// `#[model(ignore_unknown_fields)]` on a structure with named fields passes
/// over such a field instead, and on an enum it does so in each record
/// variant; an enum without a record variant refuses the setting. The reader
/// passes over the value whole and within its bounds, whatever its shape: a
/// map with keys that are not text, a number that no model type represents
/// and any other value that the format allows. A malformed value is still
/// refused. A repeated key inside the passed-over value is refused where the
/// format reader compares keys: JSON and TOML compare every key, and YAML
/// compares scalar keys, and a number that no model type represents or that
/// is not finite by its spelling. The CBOR reader refuses a repeated field
/// name of a record, and leaves the keys of a map to the map type that reads
/// it, so the keys of a passed-over CBOR map are not compared, nor is a YAML
/// key that is a collection or has a tag that the Core schema does not
/// resolve. A repeated key in a passed-over CBOR map is well-formed in the
/// format, and no value of the map reaches the program.
/// `deny_unknown_fields` names the default and is refused with a message
/// that says so.
///
/// A record that flattens another accepts the names of both, and the record
/// that holds the `flatten` field decides what happens to a name that
/// neither claims: it refuses it, or passes over it under the setting. The
/// setting on a flattened record applies when that record is read alone. A
/// name that two fields claim is refused with or without the setting. With
/// `from` or `try_from` the fields are never read, and the combination is a
/// compile error.
///
/// ## Converting through another type: `from`, `try_from` and `into`
///
/// | On a structure or enum | Reading or writing |
/// | --- | --- |
/// | `#[model(from = TYPE)]` | reads a `TYPE` and converts it with `From<TYPE> for Self` |
/// | `#[model(try_from = TYPE)]` | reads a `TYPE` and converts it with `TryFrom<TYPE> for Self` |
/// | `#[model(into = TYPE)]` | converts `&Self` into a `TYPE` with `From<&Self> for TYPE` and writes that |
///
/// `TYPE` is a Rust type written as such, as in `from = String` or
/// `into = Cow<'_, str>`; a string literal is refused. The compiler reports a
/// `TYPE` without the conversion trait, or without the model, at the setting.
/// A refusal from `TryFrom` is an `isotrip_value::ModelError` at the place of
/// the value whose source is an `isotrip_value::ConversionError` that keeps
/// the original error; that error needs `Display`, `Debug`, `Send`, `Sync`
/// and `'static`. `TYPE` may borrow from the input under a lifetime of the
/// declaration.
///
/// `into` converts a borrowed value, and `From<&Self> for TYPE` decides what
/// is copied: a view type such as `Cow<'_, str>` or a structure of
/// references copies nothing, and an owned `TYPE` copies what its `From`
/// copies. On a generic declaration a view may elide its lifetime with `'_`
/// or `&`; the derive requires the model of `TYPE` for every lifetime. A view
/// whose `Encode` implementation states `T: 'a` itself, as in
/// `impl<'a, T: 'a> Encode for View<'a, T>`, makes the generic structure
/// writable only for a `T` that is `'static`, and the same view without the
/// stated bound works. Each direction stands alone: the other direction and
/// the description use the fields, except that `from` and `try_from` also
/// describe the value as `TYPE`. `from` and `try_from` exclude each other.
///
/// ## One direction of `with`: `encode_with` and `decode_with`
///
/// `#[model(with = module)]` names a module whose `encode`, `decode` and
/// `describe` functions replace the field type's own. `encode_with = path`
/// and `decode_with = path` name one function each:
///
/// ```text
/// fn encode(value: &T, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError>;
/// fn decode<'de>(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<T, ModelError>;
/// ```
///
/// The other direction and the description come from the field type. Either
/// or both combine with `default`, but not with `with`. The compiler reports a
/// function of another signature at the setting.
///
/// ## `transparent`
///
/// `#[model(transparent)]` on a structure with exactly one field that is
/// neither skipped nor flattened writes and reads that field as the whole
/// value. Skipped fields take their defaults. The field may be named or
/// positional, and it takes no `skip_if` or `skip_if_default`. A structure
/// with one positional field is already written as its field; the setting
/// then changes nothing. As the key of a map, such a structure reads and
/// writes as its field in JSON, TOML and YAML, wherever the format carries a
/// key of the field's type.
///
/// ## Coming from `serde`
///
/// Every `serde` attribute and its counterpart, with each difference in
/// behavior. A row without a counterpart leaves the difference empty.
///
/// | `serde` | `Model` | Difference |
/// | --- | --- | --- |
/// | `#[serde(rename = "name")]` on a container, variant or field | `#[model(rename = "name")]` | the same |
/// | `#[serde(rename(serialize = "a", deserialize = "b"))]` | no counterpart | one name serves both directions |
/// | `#[serde(alias = "name")]` on a field or variant | `#[model(alias = "name")]` | the same |
/// | `#[serde(rename_all = "rule")]` on a container | `#[model(rename_all = "rule")]` | the same eight rules; no split into `serialize` and `deserialize` |
/// | `#[serde(rename_all = "rule")]` on a variant | `#[model(rename_all = "rule")]` on the variant | the same |
/// | `#[serde(rename_all_fields = "rule")]` | no counterpart | put `rename_all` on each variant |
/// | `#[serde(deny_unknown_fields)]` | no attribute: refusing is the default | `serde` ignores unknown fields unless the attribute is set, and the derive refuses them unless `ignore_unknown_fields` is set; a structure that had `deny_unknown_fields` drops the attribute, which the derive refuses. With `flatten` the outer record refuses a name that neither record claims, and the refusal lists every accepted name, which `serde_json` omits under `flatten` |
/// | no attribute: an unknown field is ignored | `#[model(ignore_unknown_fields)]` | a structure that had neither attribute takes this one to keep its behavior; the value is passed over whole within the reader's bounds, whatever its shape |
/// | an `Option` field without an attribute | the same type | an absent field is refused unless the field has `default`; `serde_json` reads it as `None` |
/// | `#[serde(tag = "t")]` | `#[model(tag = "t")]` | the description carries the form; the JSON, TOML and YAML readers and writers of `isotrip-value` carry only the external form and refuse this one |
/// | `#[serde(tag = "t", content = "c")]` | `#[model(tag = "t", content = "c")]` | as for `tag` alone |
/// | `#[serde(untagged)]` on an enum | `#[model(untagged)]` | as for `tag` |
/// | `#[serde(untagged)]` on a variant | no counterpart | |
/// | `#[serde(transparent)]` | `#[model(transparent)]` | the same, also as a map key |
/// | `#[serde(from = "T")]` | `#[model(from = T)]` | `T` is a type, not a string |
/// | `#[serde(try_from = "T")]` | `#[model(try_from = T)]` | `T` is a type; the refusal keeps the original error as its cause; the error type needs `Display`, `Debug`, `Send`, `Sync` and `'static` |
/// | `#[serde(into = "T")]`, with `Self: Clone + Into<T>` | `#[model(into = T)]`, with `From<&Self> for T` | converts a borrowed value without `Clone`: a view type copies nothing, and an owned `T` copies what its `From` copies |
/// | `#[serde(default)]` on a field | `#[model(default)]` | the same |
/// | `#[serde(default = "path")]` on a field, with `fn path() -> T` | `#[model(default = path())]`, or the value itself: `#[model(default = 14)]` | a string is the text: `#[model(default = "calt")]` |
/// | `#[serde(default)]` on a struct, beside `#[derive(Default)]` or a handwritten `Default` | `#[model(default)]` on the structure and a default on every field | the derive writes `Default` from the field defaults |
/// | `#[serde(default = "path")]` on a struct | no counterpart | each field states its default |
/// | `#[derive(Default)]` with `#[default]` on a unit variant | `#[model(default)]` on one variant of any shape | |
/// | `#[serde(skip)]` and `#[serde(skip, default = "path")]` | `#[model(skip)]` and `#[model(skip, default = path())]` | a value supplied for the field is an unknown field: refused, or passed over under `ignore_unknown_fields` |
/// | `#[serde(skip_serializing_if = "path")]` | `#[model(default = ..., skip_if = path)]` | needs a default, so that the field reads back; also takes a closure |
/// | no counterpart | `#[model(default = ..., skip_if_default)]` | |
/// | `#[serde(skip_serializing)]` | `#[model(default = ..., skip_if = \|_\| true)]` | needs a default |
/// | `#[serde(skip_deserializing)]` | no counterpart | |
/// | `#[serde(flatten)]` on a structure field | `#[model(flatten)]` | a name that two records claim is refused; only a derived structure with named fields can be flattened, so an `Option`, an enum or a map that collects the remaining fields is a compile error |
/// | `#[serde(with = "module")]` | `#[model(with = module)]` | the module also provides `describe` |
/// | `#[serde(serialize_with = "path")]` | `#[model(encode_with = path)]` | the function signature of `encode` above |
/// | `#[serde(deserialize_with = "path")]` | `#[model(decode_with = path)]` | the function signature of `decode` above |
/// | `#[serde(borrow)]` | no attribute | a field of type `&'a str`, `&'a [u8]` or `Cow<'a, str>` borrows from the input wherever the reader can lend it |
/// | `#[serde(bound = "...")]` | no counterpart | bounds follow the field types |
/// | `#[serde(crate = "path")]` | `#[model(crate = path)]` | a path, not a string |
/// | `#[serde(remote = "...")]`, `getter`, `expecting`, `variant_identifier`, `field_identifier`, `other` | no counterpart | |
/// | `skip`, `serialize_with`, `deserialize_with`, `with` or `bound` on a variant | no counterpart | |
/// | `HashMap` and `BTreeMap` | the same types | a `HashMap` is written in key order; a repeated key is refused on reading, where `serde_json` keeps the last value. JSON refuses integer, `char` and `bool` keys on writing and reading, where `serde_json` writes integer keys as text; TOML refuses integer and `bool` keys; YAML carries any scalar key. A key of a newtype or `transparent` type reads and writes as its field, and a format refuses it on both sides where it refuses the field's type as a key |
/// | `HashSet` and `BTreeSet` | the same types | a repeated member is refused on reading |
/// | `f64` and `f32` written to JSON | the same types | a finite value has the digits and the notation of `serde_json`, which the records of the tests compare for both widths. A value that is not finite is refused on writing, where `serde_json` writes `null`, which it does not read back as a float |
/// | `f64` and `f32` read from JSON | the same types | the model rounds the lexeme once, to the nearest value of the type, and refuses a lexeme beyond the range of the type, such as `1e39` for an `f32`, where `serde_json` reads infinity. `serde_json` without its `float_roundtrip` feature can land on the neighbor: it reads the decimal halfway between `1.0` and its successor as the successor, where the model reads `1.0` (round half to even), and it reads an `f32` through an `f64`, so a decimal just above a halfway point of two `f32` values can round the other way |
/// | `-0` read into an integer | the same types | the model reads zero into a signed integer and refuses it for an unsigned one; `serde_json` refuses `-0` for a signed integer |
/// | `Some(None)` and `Some(())` written to JSON | the same types | `serde_json` writes `null` and reads it back as `None`; the JSON writer refuses a present option that holds `null`, so that a present value never reads back as absent |
///
/// A structure-level `#[serde(default)]` fills an absent field from the
/// structure's `Default` value. `#[model(default)]` on a structure fills
/// nothing by itself. Each field takes its own default, and `Default` is
/// built from those.
#[proc_macro_derive(Model, attributes(model))]
pub fn model(input: TokenStream) -> TokenStream {
    expand(input, "::isotrip_value")
}

/// Derive a mapping through the standalone `PurRDF` package re-export.
///
/// It takes the settings of `Model`, including its default values.
#[proc_macro_derive(PurRdfModel, attributes(model))]
pub fn purrdf_model(input: TokenStream) -> TokenStream {
    expand(input, "::purrdf_model")
}

fn expand(input: TokenStream, path: &str) -> TokenStream {
    match parse::parse(input).and_then(|mut item| {
        item.attributes
            .crate_path
            .get_or_insert_with(|| path.to_owned());
        emit::generate(&item)
    }) {
        Ok(generated) => generated,
        Err(issue) => issue.tokens(),
    }
}
