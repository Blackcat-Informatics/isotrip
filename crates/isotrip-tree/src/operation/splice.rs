// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Source-relative scalar spelling and single-pass assembly.
use super::locate::Location;
use super::{Kind, Value};
use purrdf_lex::json::NumberRef;
use purrdf_lex::json_escape::{JsonEscapes, try_escape_body};
use std::{borrow::Cow, ops::Range};

pub(crate) enum Content<'a> {
    Text(&'a str),
    Boolean(bool),
    Decimal(&'a str),
    Float(&'a str),
    EndPair,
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
    Ok(if integer {
        Content::Decimal(text)
    } else {
        Content::Float(text)
    })
}

struct Member<'a> {
    prefix: Cow<'a, str>,
    name: &'a str,
    separator: &'static str,
    suffix: &'static str,
    indent: Cow<'a, str>,
}

#[derive(Clone, Copy)]
pub(crate) enum Spelling {
    Object,
    Table,
    Flow { scratch: usize },
}

pub(crate) struct Patch<'a> {
    span: Range<usize>,
    member: Option<Member<'a>>,
    content: Content<'a>,
}

impl<'a> Patch<'a> {
    pub(crate) fn document(
        patches: &mut Vec<Self>,
        location: Location<'a>,
        name: Option<&'a str>,
        content: Content<'a>,
    ) -> Result<(), SpliceError> {
        let (span, member) = match (location, name) {
            (Location::Token(span), None) => (span, None),
            (
                Location::Member {
                    at,
                    prefix,
                    separator,
                    suffix,
                    indent,
                },
                Some(name),
            ) => (
                at..at,
                Some(Member {
                    prefix,
                    name,
                    separator,
                    suffix,
                    indent,
                }),
            ),
            (Location::FlowPair(span), Some(name)) => {
                patches.push(Self {
                    span: span.end..span.end,
                    member: None,
                    content: Content::EndPair,
                });
                (
                    span.start..span.start,
                    Some(Member {
                        prefix: Cow::Borrowed("{"),
                        name,
                        separator: ": ",
                        suffix: ", ",
                        indent: Cow::Borrowed(""),
                    }),
                )
            }
            _ => return Err(SpliceError::Conflict),
        };
        patches.push(Self {
            span,
            member,
            content,
        });
        Ok(())
    }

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
            member: Some(Member {
                prefix: Cow::Borrowed(if target.size() == Some(0) { "" } else { "," }),
                name,
                separator: ":",
                suffix: "",
                indent: Cow::Borrowed(""),
            }),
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
    fn quoted(&mut self, text: &str, spelling: Spelling) -> Result<(), SpliceError> {
        if let Spelling::Flow { scratch } = spelling {
            use super::flow::lex;
            let left = self.limit.saturating_sub(self.bytes.len());
            let scalar = lex::emit_scalar(
                text,
                lex::EmitStyle::DoubleQuoted,
                lex::ScalarContext::Flow,
                lex::EmitLimits {
                    max_output_bytes: left,
                    max_allocation_bytes: scratch,
                },
            )
            .map_err(|_error| SpliceError::Limit)?;
            return self.push(&scalar.text);
        }
        let escapes = match spelling {
            Spelling::Table => JsonEscapes::Controls,
            _ => JsonEscapes::ShortForms,
        };
        self.push("\"")?;
        try_escape_body(text, escapes, |part| self.push(part))?;
        self.push("\"")
    }
}

pub(crate) fn splice(
    source: &str,
    patches: &mut [Patch<'_>],
    limit: usize,
) -> Result<Vec<u8>, SpliceError> {
    assemble(source, patches, limit, Spelling::Object)
}

pub(crate) fn assemble(
    source: &str,
    patches: &mut [Patch<'_>],
    limit: usize,
    spelling: Spelling,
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
        if let Some(member) = &patch.member {
            out.push(&member.prefix)?;
            out.quoted(member.name, spelling)?;
            out.push(member.separator)?;
        }
        match patch.content {
            Content::Text(text) => out.quoted(text, spelling)?,
            Content::Boolean(value) => out.push(if value { "true" } else { "false" })?,
            Content::Decimal(text) => out.push(text)?,
            Content::Float(text) => {
                out.push(text)?;
                if !matches!(spelling, Spelling::Object) && !text.contains(['.', 'e', 'E']) {
                    out.push(".0")?;
                }
            }
            Content::EndPair => out.push("}")?,
        }
        if let Some(member) = &patch.member {
            out.push(member.suffix)?;
            out.push(&member.indent)?;
        }
        at = patch.span.end;
    }
    out.push(source.get(at..).ok_or(SpliceError::Conflict)?)?;
    Ok(out.bytes)
}
