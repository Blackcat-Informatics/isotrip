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
/// ## Coming from `serde`
///
/// | `serde` | `Model` |
/// | --- | --- |
/// | `#[serde(default)]` on a field | `#[model(default)]` |
/// | `#[serde(default = "path")]` on a field, with `fn path() -> T` | `#[model(default = path())]`, or the value itself: `#[model(default = 14)]` |
/// | a string in `default = "..."` names a function | a string is the text: `#[model(default = "calt")]` |
/// | `#[serde(default)]` on a struct, beside `#[derive(Default)]` or a handwritten `Default` | `#[model(default)]` on the structure and a default on every field. The derive writes `Default` |
/// | `#[serde(default = "path")]` on a struct | no counterpart. Each field states its default |
/// | `#[derive(Default)]` with `#[default]` on a unit variant | `#[model(default)]` on one variant of any shape |
/// | `#[serde(skip)]` and `#[serde(skip, default = "path")]` | `#[model(skip)]` and `#[model(skip, default = path())]` |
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
