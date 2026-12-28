// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

pub(crate) use purrdf_lex::cbor::{
    self as lex, BorrowedChildren, BorrowedEntries, BorrowedItem, CompoundIndex, StructuralItem,
    head,
};

const POSITIVE_BIGNUM: u64 = 2;
const NEGATIVE_BIGNUM: u64 = 3;
const FALSE: u8 = 20;
const TRUE: u8 = 21;
const NULL: u8 = 22;

pub(crate) fn offset(input: &[u8], raw: BorrowedItem<'_>) -> usize {
    raw.encoded().as_ptr() as usize - input.as_ptr() as usize
}

fn simple(item: BorrowedItem<'_>) -> u8 {
    match item.encoded() {
        [byte] => byte & 31,
        [_, code] => *code,
        _ => unreachable!("an admitted non-float simple item occupies one or two bytes"),
    }
}

fn magnitude<R>(argument: u128, write: impl FnOnce(&[u8]) -> R) -> R {
    let bytes = argument.to_be_bytes();
    let start = (argument.leading_zeros() / 8) as usize;
    write(&bytes[start..])
}

fn wide(chunks: impl Iterator<Item = impl AsRef<[u8]>>) -> Option<u128> {
    let mut value = 0_u128;
    for chunk in chunks {
        for &byte in chunk.as_ref() {
            value = value.checked_mul(256)?.checked_add(u128::from(byte))?;
        }
    }
    Some(value)
}

use purrdf_lex::allocation::{Ceiling, Memory, StorageError};

// The native index holds at most one span per octet. Allow for a growable
// span vector, open map frames and joined indefinite strings. A definite
// string at the root borrows its payload and needs no compound spans.
pub(crate) fn index_bytes(input: &[u8], depth: usize) -> usize {
    let Some(&first) = input.first() else {
        return 0;
    };
    if matches!(first >> 5, head::TEXT | head::BYTES) && first & 31 != 31 {
        return 0;
    }
    let spans = input.len().max(4).saturating_mul(4 * size_of::<usize>());
    let stack = depth.min(input.len()).max(4).saturating_mul(128);
    spans
        .saturating_add(stack)
        .saturating_add(input.len().saturating_mul(4))
}

pub(crate) enum Atom<'a> {
    Number { negative: bool, argument: u128 },
    Text,
    Bytes,
    Boolean(bool),
    Null,
    Float(StructuralItem<'a>, u64),
    Invalid(BorrowedItem<'a>, ProjectionKind),
    Overflow,
    Container,
}

pub(crate) fn atom(item: BorrowedItem<'_>) -> Atom<'_> {
    let major = item.major();
    match major {
        head::UNSIGNED | head::NEGATIVE => match head::read_argument(&mut item.encoded(), major) {
            Some(value) => Atom::Number {
                negative: major == head::NEGATIVE,
                argument: u128::from(value),
            },
            None => Atom::Overflow,
        },
        head::TAG => {
            let Some((tag, child)) = item.tag() else {
                return Atom::Container;
            };
            if !matches!(tag, POSITIVE_BIGNUM | NEGATIVE_BIGNUM) {
                return Atom::Invalid(item, ProjectionKind::Tag(tag));
            }
            let Some(chunks) = child.byte_chunks() else {
                return Atom::Invalid(child, ProjectionKind::BignumPayload(child.major()));
            };
            match wide(chunks) {
                Some(argument) => Atom::Number {
                    negative: tag == NEGATIVE_BIGNUM,
                    argument,
                },
                None => Atom::Overflow,
            }
        }
        head::TEXT => Atom::Text,
        head::BYTES => Atom::Bytes,
        head::SIMPLE => {
            let value = StructuralItem::from(item);
            if let Some(bits) = value.float_bits() {
                return Atom::Float(value, bits);
            }
            match simple(item) {
                FALSE => Atom::Boolean(false),
                TRUE => Atom::Boolean(true),
                NULL => Atom::Null,
                code => Atom::Invalid(item, ProjectionKind::Simple(code)),
            }
        }
        _ => Atom::Container,
    }
}

pub(crate) fn is_string(item: BorrowedItem<'_>) -> bool {
    matches!(item.major(), head::TEXT | head::BYTES)
}

pub(crate) enum Token<'a> {
    Number(bool, u128),
    Text(&'a str),
    Bytes(&'a [u8]),
    Float32(f32),
    Float64(f64),
    Boolean(bool),
    Null,
    Array(usize),
    Map(usize),
}

impl Token<'_> {
    pub(crate) const fn levels(&self) -> usize {
        if matches!(self, Self::Number(_, n) if *n > u64::MAX as u128) {
            2
        } else {
            1
        }
    }

    pub(crate) fn append(
        self,
        memory: &mut Memory<'_, Ceiling>,
        out: &mut Vec<u8>,
    ) -> Result<(), StorageError> {
        let mut put = |bytes: &[u8]| {
            let required = out
                .len()
                .checked_add(bytes.len())
                .ok_or(StorageError::SizeOverflow)?;
            if required > out.capacity() {
                memory.reserve(out, required.max(out.capacity().saturating_mul(2)))?;
            }
            out.extend_from_slice(bytes);
            Ok(())
        };
        match self {
            Self::Number(negative, argument) => {
                if let Ok(small) = u64::try_from(argument) {
                    return head::with_encoded_head(
                        if negative {
                            head::NEGATIVE
                        } else {
                            head::UNSIGNED
                        },
                        small,
                        put,
                    );
                }
                let tag = if negative {
                    NEGATIVE_BIGNUM
                } else {
                    POSITIVE_BIGNUM
                };
                head::with_encoded_head(head::TAG, tag, &mut put)?;
                magnitude(argument, |bytes| Token::Bytes(bytes).append(memory, out))
            }
            Self::Text(text) => {
                head::with_encoded_head(head::TEXT, text.len() as u64, &mut put)?;
                put(text.as_bytes())
            }
            Self::Bytes(bytes) => {
                head::with_encoded_head(head::BYTES, bytes.len() as u64, &mut put)?;
                put(bytes)
            }
            Self::Float32(value) => lex::with_encoded_float32(value, put),
            Self::Float64(value) => lex::with_encoded_float(value, put),
            Self::Boolean(value) => head::with_encoded_head(
                head::SIMPLE,
                u64::from(if value { TRUE } else { FALSE }),
                put,
            ),
            Self::Null => head::with_encoded_head(head::SIMPLE, u64::from(NULL), put),
            Self::Array(len) => head::with_encoded_head(head::ARRAY, len as u64, put),
            Self::Map(len) => head::with_encoded_head(head::MAP, len as u64, put),
        }
    }
}

pub(crate) use purrdf_lex::json::{ErrorKind as NameError, MemberNames};
use std::fmt;
#[derive(Debug)]
pub(crate) enum ProjectionKind {
    Tag(u64),
    BignumPayload(u8),
    IntegerRange {
        negative: bool,
        argument: u128,
        cause: Option<std::num::TryFromIntError>,
    },
    WideInteger(Vec<u8>),
    FloatRange(u64),
    Simple(u8),
    DuplicateField,
    OptionArity,
}

impl fmt::Display for ProjectionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tag(tag) => write!(f, "unsupported CBOR tag {tag}"),
            Self::BignumPayload(_) => f.write_str("a CBOR bignum requires a byte string"),
            Self::IntegerRange { .. } | Self::WideInteger(_) => {
                f.write_str("CBOR integer exceeds the requested model range")
            }
            Self::FloatRange(_) => {
                f.write_str("CBOR float is not exactly representable at the requested width")
            }
            Self::Simple(_) => f.write_str("CBOR simple value has no model representation"),
            Self::DuplicateField => f.write_str("CBOR record repeats a field name"),
            Self::OptionArity => f.write_str("a CBOR option array has more than one element"),
        }
    }
}

impl purrdf_hash::error::StructuredError for ProjectionKind {
    purrdf_hash::error_visit! {
        Tag(tag) => "model-cbor-unsupported-tag" { "tag" => Unsigned(u128::from(*tag)) },
        BignumPayload(major) => "model-cbor-bignum-payload" { "major" => Unsigned(u128::from(*major)) },
        IntegerRange { negative, argument, cause } => "model-cbor-integer-range" {
            "negative" => Boolean(*negative), "argument" => Unsigned(*argument),
            "cause" => Value(cause.as_ref().map_or(purrdf_hash::error::ErrorValue::Absent, |cause| purrdf_hash::error::ErrorValue::Cause(cause)))
        },
        WideInteger(encoded) => "model-cbor-integer-range" { "encoded" => Bytes(encoded) },
        FloatRange(bits) => "model-cbor-float-range" { "value" => Value(purrdf_hash::error::ErrorValue::Float64Bits(*bits)), "bits" => Unsigned(32) },
        Simple(code) => "model-cbor-simple" { "code" => Unsigned(u128::from(*code)) },
        DuplicateField => "model-cbor-duplicate-field" {},
        OptionArity => "model-cbor-option-arity" {},
    }
}

#[derive(Debug)]
pub(crate) struct ProjectionError {
    pub(crate) at: usize,
    pub(crate) kind: ProjectionKind,
}

impl fmt::Display for ProjectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CBOR byte {}: {}", self.at, self.kind)
    }
}

impl std::error::Error for ProjectionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ProjectionKind::IntegerRange {
                cause: Some(cause), ..
            } => Some(cause),
            _ => None,
        }
    }
}

impl purrdf_hash::error::StructuredError for ProjectionError {
    purrdf_hash::error_visit! {
        @record self { at, kind } => "model-cbor-item" {
            "offset" => ByteCount(self.at as u128),
            "kind" => Cause(&self.kind),
        }
    }
}

/// Stable native diagnostic names and expectations.
pub(crate) mod diagnostic {
    pub(crate) const REPRESENTABLE_MODEL_ITEM: &str = "representable CBOR model item";
    pub(crate) const STRING: &str = "CBOR string";
    pub(crate) const TEXT: &str = "CBOR text";
    pub(crate) const BYTES: &str = "CBOR bytes";
    pub(crate) const SCALAR: &str = "CBOR scalar";
    pub(crate) const FIELD_NAME: &str = "CBOR field name";
    pub(crate) const TEXT_FIELD_NAME: &str = "CBOR text field name";
    pub(crate) const RECORD_FRAME: &str = "CBOR record frame";
    pub(crate) const OPTION: &str = "CBOR option";
    pub(crate) const VALUE: &str = "CBOR value";
    pub(crate) const VALUE_WITHIN_THE_NESTING_LIMIT: &str = "CBOR value within the nesting limit";
    pub(crate) const RECORD_FIELD_FOLLOWED_BY_A_VALUE: &str =
        "CBOR record field followed by a value";
    pub(crate) const ONE_ROOT_VALUE: &str = "one CBOR root value";
    pub(crate) const EXPLICIT_REPRESENTATION_FOR_TEMPORAL_VALUES: &str =
        "explicit CBOR representation for temporal values";
    pub(crate) const MAP_KEY_FOLLOWED_BY_A_VALUE: &str = "CBOR map key followed by a value";
    pub(crate) const DISTINCT_MAP_KEYS: &str = "distinct CBOR map keys";
    pub(crate) const ONE_NEWTYPE_MEMBER: &str = "one CBOR newtype member";
    pub(crate) const COMPLETE_COMPOUND: &str = "complete CBOR compound";
    pub(crate) const OPEN_COMPOUND: &str = "open CBOR compound";
    pub(crate) const COMPLETE_VALUE: &str = "complete CBOR value";
}
