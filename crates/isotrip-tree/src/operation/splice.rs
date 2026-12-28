// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Source-relative scalar spelling and single-pass assembly.
use super::{Kind, Value};
use purrdf_lex::json::NumberRef;
use purrdf_lex::json_escape::{JsonEscapes, try_escape_body};
use std::ops::Range;

pub(crate) enum Content<'a> {
    Text(&'a str),
    Boolean(bool),
    Decimal(&'a str),
}

pub(crate) enum NumberError {
    Malformed,
    NonFinite,
}

pub(crate) fn decimal(text: &str, integer: bool) -> Result<Content<'_>, NumberError> {
    if !integer && matches!(text, "NaN" | "Infinity" | "-Infinity" | "inf" | "-inf") {
        return Err(NumberError::NonFinite);
    }
    let number = NumberRef::from_lexeme(text).map_err(|_lexeme| NumberError::Malformed)?;
    if integer && !number.is_integer() {
        return Err(NumberError::Malformed);
    }
    if !integer && !number.as_f64().is_finite() {
        return Err(NumberError::NonFinite);
    }
    Ok(Content::Decimal(text))
}

pub(crate) struct Patch<'a> {
    span: Range<usize>,
    member: Option<(&'a str, bool)>,
    content: Content<'a>,
}

impl<'a> Patch<'a> {
    pub(crate) fn replace(target: &Value, content: Content<'a>) -> Self {
        let mut span = target.span();
        if target.kind() == Kind::String {
            span = span.start - 1..span.end + 1;
        }
        Self {
            span,
            member: None,
            content,
        }
    }

    pub(crate) fn insert(target: &Value, name: &'a str, content: Content<'a>) -> Self {
        let at = target.span().end - 1;
        Self {
            span: at..at,
            member: Some((name, target.size() != Some(0))),
            content,
        }
    }
}

pub(crate) enum SpliceError {
    Conflict,
    Limit,
}

struct Output {
    bytes: Vec<u8>,
    limit: usize,
}

impl Output {
    fn push(&mut self, text: &str) -> Result<(), SpliceError> {
        if text.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(SpliceError::Limit);
        }
        self.bytes
            .try_reserve(text.len())
            .map_err(|_reserve| SpliceError::Limit)?;
        self.bytes.extend_from_slice(text.as_bytes());
        Ok(())
    }
    fn quoted(&mut self, text: &str) -> Result<(), SpliceError> {
        self.push("\"")?;
        try_escape_body(text, JsonEscapes::ShortForms, |part| self.push(part))?;
        self.push("\"")
    }
}

pub(crate) fn splice(
    source: &str,
    patches: &mut [Patch<'_>],
    limit: usize,
) -> Result<Vec<u8>, SpliceError> {
    patches.sort_unstable_by_key(|patch| patch.span.start);
    if patches.windows(2).any(|pair| {
        pair[0].span.end > pair[1].span.start || pair[0].span.start == pair[1].span.start
    }) {
        return Err(SpliceError::Conflict);
    }
    let mut out = Output {
        bytes: Vec::new(),
        limit,
    };
    let mut at = 0;
    for patch in patches {
        out.push(
            source
                .get(at..patch.span.start)
                .ok_or(SpliceError::Conflict)?,
        )?;
        if let Some((name, comma)) = patch.member {
            if comma {
                out.push(",")?;
            }
            out.quoted(name)?;
            out.push(":")?;
        }
        match patch.content {
            Content::Text(text) => out.quoted(text)?,
            Content::Boolean(value) => out.push(if value { "true" } else { "false" })?,
            Content::Decimal(text) => out.push(text)?,
        }
        at = patch.span.end;
    }
    out.push(source.get(at..).ok_or(SpliceError::Conflict)?)?;
    Ok(out.bytes)
}
