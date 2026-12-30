// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use purrdf_hash::error::{ErrorValue, ErrorVisitor, StructuredError};
use thin_rust_base64::Base64Error;

/// The base64 reader's refusal of a body. Its offset counts the alphabet and
/// padding bytes of the body, without the bytes that the transfer rule ignores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base64Refusal(pub Base64Error);

impl StructuredError for Base64Refusal {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant(match self.0 {
            Base64Error::MisplacedPadding { .. } => "base64-misplaced-padding",
            Base64Error::NonzeroUnusedBits { .. } => "base64-nonzero-unused-bits",
            Base64Error::TrailingData { .. } => "base64-trailing-data",
            Base64Error::IncompleteGroup { .. } => "base64-incomplete-group",
            Base64Error::LengthOverflow => "base64-length-overflow",
            // The body holds no other byte and the output fits every piece.
            _ => "base64-refusal",
        });
        visitor.value(
            Some("offset"),
            ErrorValue::ByteCount(self.0.offset() as u128),
        );
    }
}

/// The exact transfer rule and the decoder's native evidence.
#[derive(Debug)]
#[non_exhaustive]
pub enum TransferFailure {
    /// A NUL occurred in a line-oriented body.
    Null,
    /// A byte falls outside the seven-bit range.
    HighByte(u8),
    /// A line feed has no preceding carriage return.
    BareLf,
    /// A carriage return has no following line feed.
    BareCr,
    /// The physical line exceeds the transfer syntax limit.
    LongLine(usize),
    /// A base64 group or its padding is invalid.
    Base64(Base64Refusal),
    /// Unsupported token in its original case, or the entire unfolded field
    /// value when the declaration is malformed.
    Unknown(Vec<u8>),
    /// Transfer declarations conflict.
    Ambiguous,
    /// Too few bytes follow the quoted-printable escape marker.
    Truncated(usize),
    /// The two octets do not form UTF-8.
    Utf8(std::str::Utf8Error),
    /// The two octets do not encode a hexadecimal byte.
    Hex(purrdf_hash::hex::HexError),
    /// An unescaped byte is outside the quoted-printable alphabet.
    Unescaped(u8),
    /// Storage refused the original transfer token.
    Storage(purrdf_lex::allocation::StorageError),
}

impl TransferFailure {
    /// The transfer rule that refused the source.
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::Null => "NUL in line-oriented transfer body",
            Self::HighByte(_) => "non-7bit byte under 7bit declaration",
            Self::BareLf => "bare LF in line-oriented transfer body",
            Self::BareCr => "bare CR in line-oriented transfer body",
            Self::LongLine(_) => "line exceeds RFC2045's 998-octet transfer syntax",
            Self::Base64(_) => "malformed base64 groups or padding",
            Self::Unknown(_) => "unsupported declared transfer encoding",
            Self::Ambiguous => "conflicting transfer encoding declarations",
            Self::Truncated(_) => "truncated quoted-printable escape",
            Self::Utf8(_) => "non-ASCII quoted-printable escape",
            Self::Hex(_) => "invalid quoted-printable hexadecimal escape",
            Self::Unescaped(_) => "illegal unencoded quoted-printable byte or bare line ending",
            Self::Storage(_) => "transfer token storage refused",
        }
    }
}

impl std::fmt::Display for TransferFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Self::Storage(cause) = self {
            cause.fmt(f)
        } else {
            f.write_str(self.reason())
        }
    }
}
purrdf_hash::error_sources!(TransferFailure, patterns Self::Utf8(cause)=>cause, Self::Hex(cause)=>cause, Self::Storage(cause)=>cause,);

impl StructuredError for TransferFailure {
    purrdf_hash::error_visit! {
        Null=>"mime-transfer-nul"{},
        HighByte(byte)=>"mime-transfer-high-byte"{"byte"=>Unsigned(u128::from(*byte))},
        BareLf=>"mime-transfer-bare-lf"{},
        BareCr=>"mime-transfer-bare-cr"{},
        LongLine(actual)=>"mime-transfer-long-line"{"actual"=>ByteCount(*actual as u128),"limit"=>ByteCount(998)},
        Base64(cause)=>"mime-transfer-base64"{"cause"=>Cause(cause)},
        Unknown(token)=>"mime-transfer-unknown"{"token"=>Bytes(token)},
        Ambiguous=>"mime-transfer-ambiguous"{},
        Truncated(remaining)=>"mime-transfer-truncated"{"remaining"=>ByteCount(*remaining as u128)},
        Utf8(cause)=>"mime-transfer-utf8"{"cause"=>Cause(cause)},
        Hex(cause)=>"mime-transfer-hex"{"cause"=>Cause(cause)},
        Unescaped(byte)=>"mime-transfer-unescaped"{"byte"=>Unsigned(u128::from(*byte))},
        Storage(cause)=>"mime-transfer-storage"{"cause"=>Cause(cause)},
    }
}
