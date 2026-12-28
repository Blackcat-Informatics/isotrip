// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use purrdf_lex::terminals::is_ncname;
pub(crate) use purrdf_lex::terminals::is_ws;
pub(crate) use purrdf_lex::xml::{
    self, Document, Node, Options, XML_NAMESPACE as RESERVED_NAMESPACE, XmlError as SyntaxError,
    XmlErrorKind as SyntaxFault,
};
use std::borrow::Cow;

pub(crate) fn parse(text: &str, max_depth: usize) -> Result<Document<'_>, SyntaxError> {
    Document::parse_with_options(
        text,
        Options {
            max_depth,
            ..Options::default()
        },
    )
}

pub(crate) fn valid_name(namespace: Option<&str>, local: &str, attribute: bool) -> bool {
    is_ncname(local)
        && !matches!(namespace, Some("" | xml::XMLNS_NAMESPACE))
        && !(attribute && namespace.is_none() && local == "xmlns")
}

#[derive(Clone, Copy)]
pub(crate) enum Encoding {
    Utf8,
    Utf16,
    Latin1,
}

pub(crate) fn decode(input: &[u8]) -> Result<(Cow<'_, str>, Encoding), SyntaxError> {
    let text = xml::decode(input)?;
    let encoding = match (&text, input) {
        (Cow::Borrowed(_), _) => Encoding::Utf8,
        (
            _,
            [0xfe, 0xff, ..] | [0xff, 0xfe, ..] | [0, b'<', 0, b'?', ..] | [b'<', 0, b'?', 0, ..],
        ) => Encoding::Utf16,
        _ => Encoding::Latin1,
    };
    Ok((text, encoding))
}
pub(crate) fn byte_offset(text: &str, encoding: Encoding, offset: usize) -> Option<usize> {
    let preceding = text.get(..offset)?;
    Some(match encoding {
        Encoding::Utf8 => offset,
        Encoding::Utf16 => preceding.encode_utf16().count() * 2,
        Encoding::Latin1 => preceding.chars().count(),
    })
}

use xml::escape::{self, Context};

#[derive(Clone, Copy)]
pub(crate) enum Markup<'a> {
    Start(Option<&'a str>, &'a str),
    Attribute(Option<&'a str>, &'a str, usize, &'a str),
    EndStart,
    Text(&'a str),
    Close(Option<&'a str>, &'a str),
}

pub(crate) enum EmitError {
    Sink(fmt::Error),
    Character(escape::InvalidXmlChar),
}

impl From<fmt::Error> for EmitError {
    fn from(error: fmt::Error) -> Self {
        Self::Sink(error)
    }
}

impl From<escape::InvalidXmlChar> for EmitError {
    fn from(error: escape::InvalidXmlChar) -> Self {
        Self::Character(error)
    }
}

fn element_name(out: &mut impl fmt::Write, namespace: Option<&str>, local: &str) -> fmt::Result {
    match namespace {
        Some(RESERVED_NAMESPACE) => out.write_str("xml:")?,
        Some(_) => out.write_str("e:")?,
        None => {}
    }
    out.write_str(local)
}

pub(crate) fn emit(out: &mut impl fmt::Write, part: Markup<'_>) -> Result<(), EmitError> {
    match part {
        Markup::Start(namespace, local) => {
            out.write_str("<")?;
            element_name(out, namespace, local)?;
            if let Some(uri) = namespace.filter(|&uri| uri != RESERVED_NAMESPACE) {
                out.write_str(" xmlns:e=\"")?;
                escape::push_into(uri, Context::Attribute, out)?;
                out.write_str("\"")?;
            }
        }
        Markup::Attribute(namespace, local, index, value) => {
            match namespace {
                Some(RESERVED_NAMESPACE) => out.write_str(" xml:")?,
                Some(uri) => {
                    write!(out, " xmlns:a{index}=\"")?;
                    escape::push_into(uri, Context::Attribute, out)?;
                    write!(out, "\" a{index}:")?;
                }
                None => out.write_str(" ")?,
            }
            out.write_str(local)?;
            out.write_str("=\"")?;
            escape::push_into(value, Context::Attribute, out)?;
            out.write_str("\"")?;
        }
        Markup::EndStart => out.write_str(">")?,
        Markup::Text(text) => escape::push_into(text, Context::Text, out)?,
        Markup::Close(namespace, local) => {
            out.write_str("</")?;
            element_name(out, namespace, local)?;
            out.write_str(">")?;
        }
    }
    Ok(())
}

use std::fmt;
/// An otherwise well-formed XML document that the requested mapping refuses.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MappingError {
    /// Byte offset in the original encoded source.
    pub byte_offset: usize,
    /// The mapping rule that the value does not satisfy.
    pub reason: &'static str,
}

impl fmt::Display for MappingError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "at input byte {}: {}", self.byte_offset, self.reason)
    }
}

impl std::error::Error for MappingError {}

impl purrdf_hash::error::StructuredError for MappingError {
    purrdf_hash::error_visit! {
        @record self { byte_offset, reason } => "xml-model-mapping" {
            "byte_offset" => ByteCount(self.byte_offset as u128),
            "reason" => Text(self.reason)
        }
    }
}

/// Stable native diagnostic names and expectations.
pub(crate) mod diagnostic {
    pub(crate) const UNAMBIGUOUS_AND_VALID_LAYOUT: &str = "an unambiguous and valid XML layout";
    pub(crate) const DOCUMENT_ENCODING: &str = "XML document encoding";
    pub(crate) const OFFSET_ON_A_CHARACTER_BOUNDARY: &str = "an XML offset on a character boundary";
    pub(crate) const MODEL_MAPPING: &str = "XML model mapping";
    pub(crate) const MODEL_SCALAR: &str = "xml-model-scalar";
    pub(crate) const MODEL_INTEGER_WIDTH: &str = "xml-model-integer-width";
    pub(crate) const WELL_FORMED_DOCUMENT: &str = "well-formed XML document";
    pub(crate) const COMPLETE_PROJECTION: &str = "a complete XML projection";
    pub(crate) const OPEN_PROJECTION_EVENT: &str = "an open XML projection event";
    pub(crate) const RECORD_SEQUENCE_OR_A_ONE_VALUE_WRAPPER: &str =
        "record, sequence or a one-value XML wrapper";
    pub(crate) const RECORD_FIELD: &str = "XML record field";
    pub(crate) const ONE_VALUE_FOR_EACH_DISTINCT_MODEL_FIELD: &str =
        "one value for each distinct XML model field";
    pub(crate) const LEXICAL_SCALAR: &str = "an XML lexical scalar";
    pub(crate) const OPEN_MODEL_COMPOUND: &str = "an open XML model compound";
    pub(crate) const VALUE_FOR_EVERY_FIELD_OR_WRAPPER: &str =
        "a value for every XML field or wrapper";
    pub(crate) const DECLARED_MODEL_MEMBER_COUNT: &str = "the declared XML model member count";
    pub(crate) const NAMED_FIELD_BEFORE_ITS_VALUE: &str = "a named XML field before its value";
    pub(crate) const EXACTLY_ONE_VALUE_FOR_THIS_MODEL_POSITION: &str =
        "exactly one value for this XML model position";
    pub(crate) const UNFINISHED_WRITER: &str = "an unfinished XML writer";
    pub(crate) const ONE_COMPLETE_MODEL_VALUE: &str = "one complete XML model value";
    pub(crate) const ONE_LEXICAL_SCALAR_FOR_THE_ATTRIBUTE_OR_TEXT: &str =
        "one lexical scalar for the XML attribute or text";
    pub(crate) const ELEMENT_WITHIN_THE_DEPTH_LIMIT: &str = "an XML element within the depth limit";
    pub(crate) const RECORD_VALUE: &str = "an XML record value";
    pub(crate) const LAYOUT_ENTRIES_FOR_ALL_MODEL_FIELDS: &str =
        "XML layout entries for all model fields";
    pub(crate) const VALUE_FOR_THE_TEXT_FIELD: &str = "a value for the XML text field";
    pub(crate) const SEQUENCE_FOR_THE_REPEATED_CHILD_FIELD: &str =
        "a sequence for the repeated XML child field";
    pub(crate) const ONE_SEQUENCE_FOR_ORDERED_CONTENT: &str =
        "one sequence for XML ordered content";
    pub(crate) const NEWTYPE_VARIANT_IN_ORDERED_CONTENT: &str =
        "a newtype variant in XML ordered content";
    pub(crate) const ORDERED_CONTENT_VARIANT_IN_THE_LAYOUT: &str =
        "an XML ordered-content variant in the layout";
    pub(crate) const ONE_NONEMPTY_TEXT_RUN_BETWEEN_ELEMENTS: &str =
        "one nonempty XML text run between elements";
    pub(crate) const CHARACTER_VALUE: &str = "an XML character value";
}
