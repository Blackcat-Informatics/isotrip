// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The ordered occurrence model over the workspace JSON reader
//! ([`purrdf_lex::json::occurrences`], RFC 8259 §§2, 4–7), with Unicode scalar
//! member names for the RFC 6901 §3 paths this crate builds.

pub(crate) mod assignment;
pub(crate) mod flow;
pub(crate) mod locate;
pub(super) mod splice;
pub use purrdf_lex::json::Value as Form;
use std::{borrow::Cow, fmt::Write as _, ops::Range};

use purrdf_lex::allocation::StorageError;
use purrdf_lex::json::{self as lex, ErrorKind, Limits};
use purrdf_lex::json_escape::JsonEscapeErrorKind;
use purrdf_lex::json_pointer;
use thin_rust_allocation::{Admission, Memory, Resident, StorageError as Refused};
use thin_rust_json::{AccountedError, Kind as Fault, unescape_into_with_memory};

/// A JSON value's syntactic kind. No numeric conversion changes its spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A string; its covering span excludes the quote delimiters.
    String,
    /// A JSON number, preserved as a lexical string.
    Number,
    /// The literal `true`.
    True,
    /// The literal `false`.
    False,
    /// The literal `null`.
    Null,
    /// An ordered array, including an empty array.
    Array,
    /// An object retaining every member occurrence, including duplicate names.
    Object,
}

impl Kind {
    /// The stable name for this kind.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::True => "true",
            Self::False => "false",
            Self::Null => "null",
            Self::Array => "array",
            Self::Object => "object",
        }
    }

    /// Whether this value owns lexical bytes in the cover.
    #[must_use]
    pub const fn is_scalar(self) -> bool {
        !matches!(self, Self::Array | Self::Object)
    }
}

/// One value occurrence, in preorder. Equal paths never collapse occurrences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    occurrence: lex::Occurrence,
    path: String,
}

impl Value {
    pub(super) fn member_name<'a>(
        &self,
        source: &'a str,
    ) -> Result<Option<Cow<'a, str>>, ScanError> {
        self.occurrence
            .key
            .as_ref()
            .map(|range| {
                let raw = source.get(range.clone()).ok_or(ScanError::Syntax {
                    at: range.start,
                    expected: "a member name",
                })?;
                unescape(raw, range.start)
            })
            .transpose()
    }
    /// Lexical byte span; containers span their complete syntax but do not cover it.
    #[must_use]
    pub fn span(&self) -> Range<usize> {
        self.occurrence.span.clone()
    }
    /// Syntactic JSON kind.
    #[must_use]
    pub const fn kind(&self) -> Kind {
        kind(self.occurrence.kind)
    }
    /// RFC 6901 pointer with decoded member names. Duplicates may share a pointer.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }
    /// Parent occurrence index, absent for the root value.
    #[must_use]
    pub const fn parent(&self) -> Option<usize> {
        self.occurrence.parent
    }
    /// Immediate element/member count for a container, including duplicate keys.
    /// Scalars have no container size.
    #[must_use]
    pub const fn size(&self) -> Option<usize> {
        if self.kind().is_scalar() {
            None
        } else {
            Some(self.occurrence.size)
        }
    }
    /// Zero-based member or element position within the parent; zero for the root.
    #[must_use]
    pub const fn ordinal(&self) -> usize {
        self.occurrence.ordinal
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Bounds {
    pub values: u32,
    pub depth: usize,
    pub pointer_bytes: u64,
}

/// A failure in the ordered occurrence scan.
#[derive(Debug)]
pub enum ScanError {
    /// The original reader progress observer refused work at this byte offset.
    Interrupted {
        /// Byte where the original progress observer stopped the read.
        at: usize,
    },
    /// The shared reader refused physical allocation or admission.
    Storage(StorageError),
    /// Source bytes are not UTF-8.
    InvalidUtf8 {
        /// Prefix length before the first invalid sequence.
        valid_up_to: usize,
    },
    /// JSON grammar refusal at a byte position.
    Syntax {
        /// First byte where the grammar fails.
        at: usize,
        /// The expected grammar element.
        expected: &'static str,
    },
    /// A resource bound in the profile was exceeded.
    Limit {
        /// The bounded resource's name.
        resource: &'static str,
        /// Declared maximum.
        limit: u64,
    },
    /// A JSON member name escape cannot form a Unicode scalar path component.
    LoneSurrogate {
        /// Start of the string's lexical span.
        at: usize,
    },
    /// Trailing bytes after the complete JSON value and whitespace.
    Trailing {
        /// First trailing byte.
        at: usize,
    },
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Interrupted { at } => write!(f, "scan interrupted at byte {at}"),
            Self::Storage(error) => write!(f, "occurrence storage failed: {error}"),
            Self::InvalidUtf8 { valid_up_to } => write!(f, "invalid UTF-8 at byte {valid_up_to}"),
            Self::Syntax { at, expected } => write!(f, "expected {expected} at byte {at}"),
            Self::Limit { resource, limit } => write!(f, "{resource} exceed the limit of {limit}"),
            Self::LoneSurrogate { at } => write!(f, "unpaired surrogate in text at byte {at}"),
            Self::Trailing { at } => write!(f, "trailing content at byte {at}"),
        }
    }
}
impl std::error::Error for ScanError {}

/// Decoded fields of an occurrence.
#[derive(Debug)]
pub struct Item<'a> {
    /// Immediate parent in preorder, absent at the root.
    pub parent: Option<usize>,
    /// Position within the immediate parent.
    pub ordinal: usize,
    /// The syntactic kind of this occurrence.
    pub kind: Kind,
    /// Present only on members of objects.
    pub key: Option<Cow<'a, str>>,
    /// Text of a scalar other than null, with number spelling intact.
    pub content: Option<Cow<'a, str>>,
}

/// The lexical content and the decoded object name at a verified occurrence.
pub(super) fn item<'a>(source: &'a str, value: &Value) -> Result<Item<'a>, ScanError> {
    let decode = |range: Range<usize>| {
        let text = source.get(range.clone()).ok_or(ScanError::Syntax {
            at: range.start,
            expected: "a valid span",
        })?;
        unescape(text, range.start)
    };
    let key = value.member_name(source)?;
    let content = match value.kind() {
        Kind::String => Some(decode(value.span())?),
        Kind::Array | Kind::Object | Kind::Null => None,
        _ => source.get(value.span()).map(Cow::Borrowed),
    };
    Ok(Item {
        key,
        content,
        parent: value.parent(),
        ordinal: value.ordinal(),
        kind: value.kind(),
    })
}

pub(super) fn occurrences(
    text: &str,
    bounds: Bounds,
) -> Result<impl ExactSizeIterator<Item = lex::Occurrence> + use<>, ScanError> {
    let limits = Limits {
        max_depth: bounds.depth,
        max_values: u64::from(bounds.values),
        ..Limits::DEFAULT
    };
    lex::occurrences(text, limits)
        .map(Vec::into_iter)
        .map_err(|error| refusal(error, bounds))
}

pub(super) fn items(
    text: &str,
    bounds: Bounds,
) -> Result<impl ExactSizeIterator<Item = Result<Item<'_>, ScanError>> + '_, ScanError> {
    Ok(occurrences(text, bounds)?.map(move |occurrence| {
        item(
            text,
            &Value {
                occurrence,
                path: String::new(),
            },
        )
    }))
}

#[expect(
    clippy::string_slice,
    reason = "The JSON scanner supplies complete UTF-8 token boundaries."
)]
pub(super) fn parse(
    text: &str,
    bounds: Bounds,
    cancelled: impl Fn() -> bool,
) -> Result<(Vec<Value>, Vec<Range<usize>>), ScanError> {
    let occurrences = occurrences(text, bounds)?;
    let mut values: Vec<Value> = Vec::with_capacity(occurrences.len());
    let mut remaining = bounds.pointer_bytes;
    let mut reserve = |length: usize| -> Result<String, ScanError> {
        let limit = || ScanError::Limit {
            resource: "pointer bytes",
            limit: bounds.pointer_bytes,
        };
        remaining = remaining.checked_sub(length as u64).ok_or_else(limit)?;
        let mut path = String::new();
        path.try_reserve_exact(length).map_err(|_reserve| limit())?;
        Ok(path)
    };
    for occurrence in occurrences {
        if cancelled() {
            return Err(ScanError::Interrupted {
                at: occurrence.span.start,
            });
        }
        let path = match (occurrence.parent, &occurrence.key) {
            (Some(parent), Some(key)) => {
                let name = unescape(&text[key.clone()], key.start)?;
                member_path(&values[parent].path, &name, &mut reserve)?
            }
            (Some(parent), None) => {
                element_path(&values[parent].path, occurrence.ordinal, &mut reserve)?
            }
            (None, _) => String::new(),
        };
        values.push(Value { occurrence, path });
    }
    let mut runs = Vec::new();
    let mut at = 0;
    for value in values.iter().filter(|value| value.kind().is_scalar()) {
        debug_assert!(
            value.occurrence.span.start >= at,
            "scalar spans follow source order"
        );
        if value.occurrence.span.start > at {
            runs.push(at..value.occurrence.span.start);
        }
        at = value.occurrence.span.end;
    }
    if at < text.len() {
        runs.push(at..text.len());
    }
    Ok((values, runs))
}

/// The pointer of an object member: the parent's pointer and the escaped name,
/// in one allocation of the final length.
fn member_path(
    parent: &str,
    name: &str,
    reserve: &mut impl FnMut(usize) -> Result<String, ScanError>,
) -> Result<String, ScanError> {
    let escapes = name
        .bytes()
        .filter(|byte| matches!(byte, b'~' | b'/'))
        .count();
    let mut path = reserve(
        parent
            .len()
            .saturating_add(1)
            .saturating_add(name.len())
            .saturating_add(escapes),
    )?;
    path.push_str(parent);
    json_pointer::push_token(&mut path, name);
    Ok(path)
}

/// The pointer of an array element: the parent's pointer and the ordinal, in one
/// allocation of the final length.
#[expect(
    clippy::expect_used,
    clippy::unwrap_in_result,
    reason = "Invariant: writing into a String is infallible."
)]
fn element_path(
    parent: &str,
    ordinal: usize,
    reserve: &mut impl FnMut(usize) -> Result<String, ScanError>,
) -> Result<String, ScanError> {
    let digits = ordinal.checked_ilog10().map_or(1, |log| log as usize + 1);
    let mut path = reserve(parent.len().saturating_add(1).saturating_add(digits))?;
    path.push_str(parent);
    write!(path, "/{ordinal}").expect("writing into a String");
    Ok(path)
}

const fn kind(kind: lex::Kind) -> Kind {
    match kind {
        lex::Kind::Null => Kind::Null,
        lex::Kind::True => Kind::True,
        lex::Kind::False => Kind::False,
        lex::Kind::Number => Kind::Number,
        lex::Kind::String => Kind::String,
        lex::Kind::Array => Kind::Array,
        lex::Kind::Object => Kind::Object,
    }
}

/// The reader's refusal as this crate's typed error.
fn refusal(error: lex::Error, bounds: Bounds) -> ScanError {
    let at = error.offset();
    match error.kind() {
        ErrorKind::Interrupted => ScanError::Interrupted { at },
        ErrorKind::Storage(error) | ErrorKind::Escape(JsonEscapeErrorKind::Storage(error)) => {
            ScanError::Storage(error)
        }
        ErrorKind::Expected(expected) => ScanError::Syntax { at, expected },
        ErrorKind::RawControl => ScanError::Syntax {
            at,
            expected: "an escaped control character",
        },
        ErrorKind::Escape(JsonEscapeErrorKind::BadHex) => ScanError::Syntax {
            at,
            expected: "four hexadecimal digits",
        },
        ErrorKind::Escape(_) => ScanError::Syntax {
            at,
            expected: "a JSON escape",
        },
        // The caller hands the reader a `&str`.
        ErrorKind::InvalidUtf8 => ScanError::InvalidUtf8 { valid_up_to: at },
        ErrorKind::Trailing => ScanError::Trailing { at },
        ErrorKind::Depth { .. } => ScanError::Limit {
            resource: "container depth",
            limit: bounds.depth as u64,
        },
        ErrorKind::Values { .. } => ScanError::Limit {
            resource: "value occurrences",
            limit: u64::from(bounds.values),
        },
        // Neither bound is set: occurrences decode no string and keep repeats.
        ErrorKind::StringBytes { .. } | ErrorKind::DuplicateMember => ScanError::Syntax {
            at,
            expected: "a JSON value",
        },
    }
}

// Every span comes from the occurrence reader, which refuses a malformed escape,
// bad hex and a raw control character. The decoder's one remaining grammar
// refusal is therefore an unpaired surrogate. Member names require paired
// surrogate escapes for a representable RFC 6901 pointer; a value keeps its
// text raw, and RFC 8259's grammar admits an unpaired surrogate there.
fn unescape(raw: &str, at: usize) -> Result<Cow<'_, str>, ScanError> {
    decode(raw, at, &mut Resident)
}

fn decode<'a, A: Admission>(
    raw: &'a str,
    at: usize,
    account: &mut A,
) -> Result<Cow<'a, str>, ScanError> {
    if !raw.contains('\\') {
        return Ok(Cow::Borrowed(raw));
    }
    Memory::new(account).try_scope(|memory| {
        // Decoded text is never longer than its body, so one reservation holds it.
        let mut text = String::new();
        memory
            .reserve_string(&mut text, raw.len())
            .map_err(|error| ScanError::Storage(storage(error)))?;
        unescape_into_with_memory(raw, &mut text, memory).map_err(|error| match error {
            AccountedError::Json(error) if error.kind == Fault::Syntax => {
                ScanError::LoneSurrogate { at }
            }
            AccountedError::Storage { error, .. } => ScanError::Storage(storage(error)),
            _ => ScanError::Syntax {
                at,
                expected: "a JSON escape",
            },
        })?;
        Ok(Cow::Owned(text))
    })
}

/// The decoder's storage fault in the type that [`ScanError::Storage`] holds.
/// Growth of one string names no logical space, so the decoder reports no
/// capacity refusal; one has no counterpart here and reads as a size that
/// cannot be represented.
fn storage(error: Refused) -> StorageError {
    match error {
        Refused::Capacity(_) | Refused::SizeOverflow => StorageError::SizeOverflow,
        Refused::AllocationFailed => StorageError::AllocationFailed,
        Refused::AdmissionFailed => StorageError::AdmissionFailed,
        Refused::FormattingFailed => StorageError::FormattingFailed,
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, Kind, ScanError, StorageError, decode, item, parse, storage};
    use thin_rust_allocation::{CapacityError, Ceiling, StorageError as Refused};

    fn bounds() -> Bounds {
        Bounds {
            values: 100,
            depth: 10,
            pointer_bytes: 500,
        }
    }

    #[test]
    fn a_lone_surrogate_member_name_is_refused_and_a_lone_surrogate_value_is_kept() {
        assert!(matches!(
            parse(r#"{"\ud800":1}"#, bounds(), || false),
            Err(ScanError::LoneSurrogate { at: 2 })
        ));
        let text = r#"{"😀":"\ud800"}"#;
        let (values, _) = parse(text, bounds(), || false).unwrap();
        assert_eq!(values[1].path, "/\u{1f600}");
        assert_eq!(values[1].kind(), Kind::String);
        // The value is refused only where its text is asked for, at its body.
        let at = values[1].span().start;
        assert!(matches!(
            item(text, &values[1]),
            Err(ScanError::LoneSurrogate { at: found }) if found == at
        ));
    }

    #[test]
    fn paths_escape_member_names_and_index_elements() {
        let (values, runs) = parse(r#" {"a/b":[true,{"~":null}]} "#, bounds(), || false).unwrap();
        let paths: Vec<&str> = values.iter().map(|value| value.path.as_str()).collect();
        assert_eq!(paths, ["", "/a~1b", "/a~1b/0", "/a~1b/1", "/a~1b/1/~0"]);
        assert_eq!(values[2].span(), 9..13);
        assert_eq!(values[3].size(), Some(1));
        assert_eq!(runs.first(), Some(&(0..9)));
    }

    #[test]
    fn the_pointer_budget_refuses_past_its_bound_and_accepts_at_it() {
        let at_bound = Bounds {
            pointer_bytes: 4,
            ..bounds()
        };
        assert!(parse(r#"{"abc":1}"#, at_bound, || false).is_ok());
        let below = Bounds {
            pointer_bytes: 3,
            ..bounds()
        };
        assert!(matches!(
            parse(r#"{"abc":1}"#, below, || false),
            Err(ScanError::Limit {
                resource: "pointer bytes",
                ..
            })
        ));
    }

    #[test]
    fn a_refused_admission_is_a_storage_fault_and_precedes_the_surrogate() {
        for raw in [r"a\n", r"abcdefgh\ud800"] {
            assert!(matches!(
                decode(raw, 3, &mut Ceiling(0)),
                Err(ScanError::Storage(StorageError::AdmissionFailed))
            ));
        }
        // The decoder has no path to a capacity refusal, so the mapping is direct.
        assert_eq!(
            storage(Refused::Capacity(CapacityError::new("records", 1, 0))),
            StorageError::SizeOverflow
        );
        assert!(matches!(
            decode(r"abcdefgh\ud800", 3, &mut Ceiling(64)),
            Err(ScanError::LoneSurrogate { at: 3 })
        ));
    }

    #[test]
    fn an_unknown_escape_is_refused_at_its_backslash() {
        for (text, at) in [(r#"{"\a":1}"#, 2), (r#"{"v":"ab\a"}"#, 8)] {
            assert!(matches!(
                parse(text, bounds(), || false),
                Err(ScanError::Syntax { at: found, expected: "a JSON escape" }) if found == at
            ));
        }
    }
}
