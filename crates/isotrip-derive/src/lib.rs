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
#[proc_macro_derive(Model, attributes(model))]
pub fn model(input: TokenStream) -> TokenStream {
    expand(input, "::isotrip_value")
}

/// Derive a mapping through the standalone `PurRDF` package re-export.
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
