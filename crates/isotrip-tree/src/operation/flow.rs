// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::fmt;

pub(crate) mod locate;

pub(crate) const SCALAR_DOMAIN: &str = "non-temporal YAML Core scalar";
pub(crate) const KEY_DOMAIN: &str = "non-temporal YAML Core key";
pub(crate) use purrdf_lex::yaml as lex;

pub(crate) fn payload<'a>(
    syntax: &lex::SyntaxStream<'a>,
    scalar: &lex::SyntaxScalar,
) -> Option<&'a str> {
    if let Some(raw) = syntax.raw(scalar.raw) {
        if raw == scalar.text {
            return Some(raw);
        }
        // Borrow an unescaped quoted payload only when it equals the
        // parser's normalized scalar byte for byte.
        if let [quote @ (b'"' | b'\''), .., end] = raw.as_bytes()
            && quote == end
            && let Some(payload) = raw.get(1..raw.len() - 1)
            && payload == scalar.text
        {
            return Some(payload);
        }
    }
    None
}

use purrdf_lex::allocation::{Ceiling, Memory, growth_capacity};

/// Append one quoted scalar. Charge the buffer and any escaped spelling together.
pub(crate) fn quoted(
    output: &mut String,
    value: &str,
    maximum: usize,
    remaining: usize,
    memory: &mut Memory<'_, Ceiling>,
) -> Result<(), lex::EmitError> {
    let limit = maximum.saturating_sub(output.len());
    if value.len().saturating_add(2) <= limit && lex::unescaped_double_quoted_body(value) {
        let required = output.len() + value.len() + 2;
        if required > output.capacity() {
            memory
                .reserve_string(
                    output,
                    growth_capacity::<u8>(output.capacity(), required)
                        .map_err(lex::EmitError::Storage)?,
                )
                .map_err(lex::EmitError::Storage)?;
        }
        output.push('"');
        output.push_str(value);
        output.push('"');
        return Ok(());
    }
    let lexeme = lex::emit_scalar(
        value,
        lex::EmitStyle::DoubleQuoted,
        lex::ScalarContext::Flow,
        lex::EmitLimits {
            max_output_bytes: limit,
            max_allocation_bytes: remaining,
        },
    )?;
    memory
        .add_bytes(lexeme.text.capacity())
        .map_err(lex::EmitError::Storage)?;
    let result = memory.push_str(output, &lexeme.text);
    let released = memory.release_string(lexeme.text);
    result.and(released).map_err(lex::EmitError::Storage)
}

pub(crate) const START: &str = "---\n";
pub(crate) const END: &str = "\n";
pub(crate) const COMMA: &str = ", ";
pub(crate) const KEY: &str = "? ";
pub(crate) const SEPARATOR: &str = " : ";
pub(crate) const TRUE: &str = "true";
pub(crate) const FALSE: &str = "false";
pub(crate) const NULL: &str = "null";
pub(crate) const ARRAY_OPEN: &str = "[";
pub(crate) const MAP_OPEN: &str = "{";
pub(crate) const ARRAY_CLOSE: &str = "]";
pub(crate) const MAP_CLOSE: &str = "}";

// Stable diagnostic names for callers inspecting stream failures.
pub(crate) const STREAM: &str = "model-yaml";
pub(crate) const SYNTAX: &str = "model-yaml-syntax";
pub(crate) const VALUE: &str = "model-yaml-value";
pub(crate) const MISSING: &str = "model-yaml-missing-document";
pub(crate) const MULTIPLE: &str = "model-yaml-multiple-documents";
pub(crate) const OUTPUT: &str = "model-yaml-output-documents";
pub(crate) const CANCELLED: &str = "model-yaml-cancelled";

#[derive(Debug)]
pub(crate) enum Refusal {
    Repeated { first: usize, repeated: usize },
    CollectionKey,
    NullOption,
    Depth { limit: usize },
    Output { attempted: u128, limit: usize },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Repeated { first, repeated } => write!(
                f,
                "stream key at byte {repeated} repeats the key at byte {first}"
            ),
            Self::CollectionKey => f.write_str("a stream model key must be a scalar"),
            Self::NullOption => f.write_str("a present stream option cannot encode as null"),
            Self::Depth { limit } => write!(f, "stream output depth exceeds {limit}"),
            Self::Output { limit, .. } => write!(f, "stream document output exceeds {limit} bytes"),
        }
    }
}

impl std::error::Error for Refusal {}

impl purrdf_hash::error::StructuredError for Refusal {
    purrdf_hash::error_visit! {
        Repeated { first, repeated } => "yaml-model-duplicate-key" { "first" => ByteCount(*first as u128), "repeated" => ByteCount(*repeated as u128) },
        CollectionKey => "yaml-model-collection-key" {},
        NullOption => "yaml-model-null-option" {},
        Depth { limit } => "yaml-model-depth" { "limit" => Unsigned(*limit as u128) },
        Output { attempted, limit } => "yaml-model-output" { "attempted" => ByteCount(*attempted), "limit" => ByteCount(*limit as u128) },
    }
}
