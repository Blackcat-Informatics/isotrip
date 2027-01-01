// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! `isotrip-value` — a standalone typed model and codec contract.
//!
//! The crate builds for `wasm32-unknown-unknown`.
//!
//! Application types implement [`Encode`], [`Decode`] and [`Describe`]
//! independently of the byte format or RDF mapping. Adapters use [`Event`] to
//! exchange values without materializing an intermediate document. A
//! [`Codec`] reads from borrowed input and writes into a caller-owned [`Sink`].
//! Failures carry a typed [`ModelPath`] and retain any original native cause.

use std::fmt;

use purrdf_hash::error::{ErrorValue, ErrorVisitor, NativeError, StructuredError};
use purrdf_lex::allocation::{Memory, Resident};

/// Generate the public encode, decode and description traits.
///
/// A default is a value on its field, and `#[model(default)]` on the
/// structure writes `Default` from the same values. An empty record then
/// reads as `Default::default()`.
///
/// ```
/// use isotrip_value::{InputLimits, Model, decode, json::Json};
/// #[derive(Debug, PartialEq, Model)]
/// #[model(default)]
/// struct FontFeatures {
///     #[model(default = "calt")]
///     ligatures: String,
/// }
/// #[derive(Debug, PartialEq, Model)]
/// #[model(default)]
/// struct FontSettings {
///     #[model(default = "Berkeley Mono")]
///     family: String,
///     #[model(default = 14)]
///     size: u16,
///     #[model(default)]
///     features: FontFeatures,
/// }
/// let limits = InputLimits { max_bytes: 64 };
/// let read: FontSettings = decode(&Json::default(), br#"{"features":{}}"#, limits)?;
/// assert_eq!(read, FontSettings::default());
/// assert_eq!(read.features.ligatures, "calt");
/// # Ok::<(), isotrip_value::ModelError>(())
/// ```
///
/// A string literal is the text itself and converts into the field type. A
/// function is written as a call, `default = fallback()`, and a bare path is
/// a value. [`derive@isotrip_derive::Model`] states the grammar of `default`,
/// the rules for `Default` and the counterparts of the `serde` attributes.
///
/// A supported declaration may combine a field alias with a default, a
/// flattened child with separate fields, or both names of an adjacent tag.
///
/// ```
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Child { separate: bool }
/// #[derive(Model)]
/// struct Record {
///     #[model(rename = "name", alias = "old", default)]
///     label: String,
///     #[model(flatten)]
///     child: Child,
///     #[model(skip, default)]
///     local: bool,
/// }
/// #[derive(Model)]
/// #[model(tag = "kind", content = "value")]
/// enum Adjacent { Unit, Value(u32) }
/// #[derive(Model)]
/// #[model(tag = "kind")]
/// enum Internal { Unit, Value { number: u32 } }
/// #[derive(Model)]
/// #[model(untagged)]
/// enum Plain { Value(u32) }
/// #[derive(Model)]
/// struct Newtype(u32);
/// ```
///
/// Unsupported settings and settings that conflict fail at the declaration.
///
/// ```compile_fail
/// use isotrip_value::Model;
/// macro_rules! compile_error { ($($token:tt)*) => {} }
/// compile_error!("caller macro does not report an error");
/// #[derive(Model)]
/// struct Record { #[model(unknown)] field: bool }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { #[model(rename = 7)] field: bool }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { #[model(default, default)] field: bool }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { first: bool, #[model(alias = "first")] second: bool }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Child { separate: bool }
/// #[derive(Model)]
/// struct Record { #[model(flatten, rename = "nested")] child: Child }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { #[model(skip, alias = "old")] local: bool }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Newtype(#[model(skip)] u32);
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(content = "value")]
/// enum MissingTag { Value(u32) }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(tag = "same", content = "same")]
/// enum DuplicateWrapper { Value(u32) }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(untagged, tag = "kind")]
/// enum ConflictingTag { Value(u32) }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(tag = "kind")]
/// enum InternalTuple { Value(u32) }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(tag = "kind")]
/// enum InternalCollision { Value { kind: u32 } }
/// ```
///
/// A default of another type fails at the default. So does a string on a
/// field that takes no text, and a bare path that names a function.
///
/// ```compile_fail,E0308
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { #[model(default = true)] size: u16 }
/// ```
///
/// ```compile_fail,E0277
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { #[model(default = "fourteen")] size: u16 }
/// ```
///
/// ```compile_fail,E0308
/// use isotrip_value::Model;
/// fn size() -> u16 { 14 }
/// #[derive(Model)]
/// struct Record { #[model(default = size)] size: u16 }
/// ```
///
/// `#[model(default)]` on a structure refuses a field without a default, and
/// a flattened field refuses a default.
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(default)]
/// struct Record { #[model(default = 14)] size: u16, family: String }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Child { separate: bool }
/// #[derive(Model)]
/// struct Record { #[model(flatten, default = Child { separate: true })] child: Child }
/// ```
///
/// A field that `skip_if` or `skip_if_default` may leave out needs a default.
/// A predicate is an expression, not a string, and returns `bool`.
/// `skip_if_default` compares with `PartialEq`, and neither form combines
/// with `skip`.
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { #[model(skip_if = Option::is_none)] note: Option<String> }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { #[model(default, skip_if = "Option::is_none")] note: Option<String> }
/// ```
///
/// ```compile_fail,E0308
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { #[model(default, skip_if = |count| *count)] retries: u32 }
/// ```
///
/// ```compile_fail,E0369
/// use isotrip_value::Model;
/// #[derive(Default, Model)]
/// struct Inner { level: u8 }
/// #[derive(Model)]
/// struct Record { #[model(default, skip_if_default)] inner: Inner }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// struct Record { #[model(skip, default, skip_if_default)] local: u8 }
/// ```
///
/// `rename_all` takes one of the eight rule names, on a structure with named
/// fields, an enum or a variant with named fields.
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(rename_all = "Title Case")]
/// struct Record { some_field: u8 }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(rename_all = "camelCase")]
/// struct Pair(u8, u8);
/// ```
///
/// A derived record refuses a field that it does not name, so
/// `deny_unknown_fields`, which names that default, is refused.
/// `ignore_unknown_fields` needs fields to pass over: named fields or a
/// variant with them, and no conversion that reads the value.
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(deny_unknown_fields)]
/// struct Record { host: String }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(ignore_unknown_fields)]
/// enum Level { Low, High }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(ignore_unknown_fields, from = u16)]
/// struct Port { number: u16 }
/// impl From<u16> for Port { fn from(number: u16) -> Self { Self { number } } }
/// ```
///
/// A conversion names a type, not a string, and needs its trait: `From` for
/// `from`, `TryFrom` for `try_from`, and `From<&Self>` for `into`, which
/// converts a borrowed value. The compiler reports a missing one at the
/// setting. `from` and `try_from` exclude each other.
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(from = "String")]
/// struct Label(String);
/// impl From<String> for Label { fn from(text: String) -> Self { Self(text) } }
/// ```
///
/// ```compile_fail,E0277
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(from = u32)]
/// struct Port(u16);
/// ```
///
/// ```compile_fail,E0277
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(try_from = u32)]
/// struct Port(u16);
/// ```
///
/// ```compile_fail,E0277
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(into = u32)]
/// struct Port(u16);
/// impl From<Port> for u32 { fn from(port: Port) -> Self { Self::from(port.0) } }
/// ```
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(from = u16, try_from = u32)]
/// struct Port(u16);
/// ```
///
/// `with` names both directions, so it excludes `encode_with` and
/// `decode_with`. The compiler reports a function of another signature at
/// the setting.
///
/// ```compile_fail
/// use isotrip_value::{Decode, Describe, Description, Encode, Model, ModelError, ModelPath};
/// use isotrip_value::{ValueReader, ValueWriter};
/// mod plain {
///     use super::*;
///     pub fn describe() -> Description { u32::describe() }
///     pub fn encode(value: &u32, path: &ModelPath<'_>, writer: &mut dyn ValueWriter)
///         -> Result<(), ModelError> { value.encode(path, writer) }
///     pub fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'_>)
///         -> Result<u32, ModelError> { u32::decode(path, reader) }
/// }
/// #[derive(Model)]
/// struct Record { #[model(with = plain, encode_with = plain::encode)] length: u32 }
/// ```
///
/// ```compile_fail,E0308
/// use isotrip_value::{Encode, Model, ModelError, ModelPath, ValueWriter};
/// fn kilometers(meters: u32, path: &ModelPath<'_>, writer: &mut dyn ValueWriter)
///     -> Result<(), ModelError> { (meters / 1000).encode(path, writer) }
/// #[derive(Model)]
/// struct Record { #[model(encode_with = kilometers)] length: u32 }
/// ```
///
/// ```compile_fail,E0308
/// use isotrip_value::{Decode, Model, ModelError, ModelPath, ValueReader};
/// fn meters(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'_>)
///     -> Result<u64, ModelError> { u64::decode(path, reader) }
/// #[derive(Model)]
/// struct Record { #[model(decode_with = meters)] length: u32 }
/// ```
///
/// `transparent` needs a structure with exactly one field that is written.
///
/// ```compile_fail
/// use isotrip_value::Model;
/// #[derive(Model)]
/// #[model(transparent)]
/// struct Pair { first: u8, second: u8 }
/// ```
///
/// A `HashMap` is written in key order, so its key type needs `Ord`.
///
/// ```compile_fail,E0277
/// use std::collections::HashMap;
/// use isotrip_value::Model;
/// #[derive(Model, PartialEq, Eq, Hash)]
/// enum Key { First }
/// #[derive(Model)]
/// struct Record { counts: HashMap<Key, u8> }
/// ```
pub use isotrip_derive::Model;
pub use purrdf_hash::error;
pub use purrdf_lex::allocation::StorageError;

mod codec;
mod collection;
mod describe;
mod external;
pub mod json;
pub mod layout;
mod primitive;
mod record;
pub mod stream;
mod value;

pub use codec::{Codec, InputLimits, check_encoding, decode, encode, number_bytes};
pub use collection::OrderedMap;
pub use describe::{
    Describe, Description, DescriptionFn, FieldDescription, PositionDescription, RecordMember,
    Shape, VariantAlias, VariantDescription, VariantPayload,
};
pub use external::{DocumentAccount, DocumentStorage, ExternalEnumReader, ExternalEnumWriter};
pub use primitive::{Bytes, Sequence};
pub use record::{
    DecodeRecord, EncodeRecord, FieldClaim, RecordNames, check_record_name, check_record_names,
    decode_record, read_field, read_model_end, read_position, read_record_fields, skip_value,
    unknown_field,
};
pub use value::{
    Compound, Decode, Encode, EnumTag, Event, ReadHint, Scalar, TemporalKind, TextBounds,
    ValueReader, ValueWriter, VariantShape,
};

/// A borrowed cursor naming a value inside a model. Extending it does not
/// copy the parent or allocate storage.
#[derive(Default)]
pub struct ModelPath<'a> {
    step: Option<(&'a Self, PathStep<'a>)>,
}

impl fmt::Debug for ModelPath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModelPath")
            .field("leaf", &self.step.map(|(_, leaf)| leaf))
            .finish_non_exhaustive()
    }
}

/// One borrowed step of a model path.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum PathStep<'a> {
    /// A record field name.
    Field(&'static str),
    /// A position in a sequence or map.
    Index(usize),
    /// A text map key without an owned copy.
    Key(&'a str),
}

/// One step of a [`ModelPath`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PathSegment {
    /// A named field of a record.
    Field(&'static str),
    /// A position inside a sequence.
    Index(usize),
    /// A map key, as its source text.
    Key(String),
}

impl ModelPath<'_> {
    /// The root path, naming the value the caller started from.
    #[must_use]
    pub const fn root() -> Self {
        Self { step: None }
    }

    /// This path extended by one field.
    #[must_use]
    pub const fn field(&self, name: &'static str) -> ModelPath<'_> {
        ModelPath {
            step: Some((self, PathStep::Field(name))),
        }
    }

    /// This path extended by one sequence index.
    #[must_use]
    pub const fn index(&self, index: usize) -> ModelPath<'_> {
        ModelPath {
            step: Some((self, PathStep::Index(index))),
        }
    }

    /// This path extended by one map key, kept as its source text.
    #[must_use]
    pub const fn key<'a>(&'a self, key: &'a str) -> ModelPath<'a> {
        ModelPath {
            step: Some((self, PathStep::Key(key))),
        }
    }

    /// The immediately enclosing path and this step, or no step at the root.
    #[must_use]
    pub const fn step(&self) -> Option<(&Self, PathStep<'_>)> {
        self.step
    }

    /// Borrow the declared name if this step is a record field and the
    /// emitted key matches it exactly. Dynamic keys carry no static lifetime.
    #[must_use]
    pub fn field_name(&self, emitted: &str) -> Option<&'static str> {
        match self.step {
            Some((_, PathStep::Field(name))) if name == emitted => Some(name),
            _ => None,
        }
    }

    /// Retain a matching declared name or copy a dynamic key into admitted storage.
    ///
    /// # Errors
    /// Returns the original storage failure if the copy cannot be retained.
    pub fn retain_name<S: purrdf_lex::allocation::Admission + ?Sized>(
        &self,
        name: &str,
        memory: &mut Memory<'_, S>,
    ) -> Result<std::borrow::Cow<'static, str>, StorageError> {
        use std::borrow::Cow;
        match self.field_name(name) {
            Some(name) => Ok(Cow::Borrowed(name)),
            None => memory.string(name).map(Cow::Owned),
        }
    }

    fn capture(&self) -> Result<Location, StorageError> {
        let mut admission = Resident;
        let mut memory = Memory::new(&mut admission);
        let mut segments = Vec::new();
        let mut cursor = self;
        while let Some((parent, step)) = cursor.step {
            let segment = match step {
                PathStep::Field(name) => PathSegment::Field(name),
                PathStep::Index(index) => PathSegment::Index(index),
                PathStep::Key(key) => PathSegment::Key(memory.string(key)?),
            };
            memory.push(&mut segments, segment)?;
            cursor = parent;
        }
        segments.reverse();
        Ok(Location {
            segments,
            annotation: None,
        })
    }
}

fn format_path(
    path: Result<&[PathSegment], StorageError>,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    let Ok(segments) = path else {
        return f.write_str("<path storage refused>");
    };
    if segments.is_empty() {
        return f.write_str("<root>");
    }
    for segment in segments {
        match segment {
            PathSegment::Field(name) => write!(f, ".{name}")?,
            PathSegment::Index(index) => write!(f, "[{index}]")?,
            PathSegment::Key(key) => write!(f, "[{key:?}]")?,
        }
    }
    Ok(())
}

/// Why a value could not be encoded or decoded, with the path where it failed.
#[derive(Debug)]
pub struct ModelError {
    path: Result<Location, StorageError>,
    kind: ModelErrorKind,
}

#[derive(Debug)]
struct Location {
    segments: Vec<PathSegment>,
    annotation: Option<Box<Annotation>>,
}

#[derive(Debug, Default)]
struct Annotation {
    detail: Option<Detail>,
    representation: Option<(Representation, bool)>,
}

impl Location {
    fn detail(&self) -> Option<&Detail> {
        self.annotation.as_ref()?.detail.as_ref()
    }
}

#[derive(Debug)]
enum Detail {
    Float32(u32),
    Float64(u64),
    Count { declared: usize, actual: usize },
    Excess { declared: usize },
    Depth { limit: usize, attempted: u128 },
}

impl StructuredError for Detail {
    purrdf_hash::error_visit! {
        Float32(bits) => "model-nonfinite-f32" { "value" => Value(ErrorValue::Float32Bits(*bits)) },
        Float64(bits) => "model-nonfinite-f64" { "value" => Value(ErrorValue::Float64Bits(*bits)) },
        Excess{declared}=>"model-excess-members"{"declared"=>Unsigned(*declared as u128),"minimum"=>Unsigned(*declared as u128 + 1)},
        Count { declared, actual } => "model-member-count" { "declared" => Unsigned(*declared as u128), "actual" => Unsigned(*actual as u128) },
        Depth { limit, attempted } => "model-depth" { "limit" => Unsigned(*limit as u128), "attempted" => Unsigned(*attempted) },
    }
}

/// The reason a [`ModelError`] was raised.
#[derive(Debug)]
#[non_exhaustive]
pub enum ModelErrorKind {
    /// The input does not hold a value of the requested model type.
    Mismatch {
        /// The model type the caller asked for.
        expected: &'static str,
    },
    /// The output sink refused a write. The original failure is the source.
    Sink(std::io::Error),
    /// A codec or model conversion refused a value, such as invalid UTF-8,
    /// an out-of-range number or a repeated object member. The original
    /// failure is available for structured inspection or downcasting.
    Malformed {
        /// The model type the caller asked for.
        expected: &'static str,
        /// The original codec or model conversion failure.
        cause: Box<dyn NativeError>,
    },
    /// The supplied input exceeds the total byte ceiling.
    InputLimit {
        /// The input length in bytes.
        actual: usize,
        /// The maximum input length in bytes.
        maximum: usize,
    },
    /// Content remains after decoding one complete value.
    TrailingInput,
    /// The shared resident storage admission refused model construction.
    Storage(StorageError),
    /// A record holds a field that its model does not name and does not ignore.
    UnknownField {
        /// The field name as the input spells it.
        name: Box<str>,
        /// Every name that the record accepts, aliases included, in declaration
        /// order.
        known: Box<[&'static str]>,
    },
}

/// Features of a typed object projection which require a representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Representation {
    /// A binary scalar.
    Bytes,
    /// A date or time scalar.
    Temporal,
    /// A map key other than text.
    NonTextKey,
    /// A present option with null content.
    PresentNull,
    /// An enum tag that is neither external nor internal.
    OtherTag,
    /// An infinite or undefined float.
    NonFinite,
    /// A collection used as a mapping key.
    CollectionKey,
    /// An integer outside the native signed range.
    WideInteger,
    /// A scalar or sequence as the document root.
    NonTableRoot,
    /// A unit or absent value with no native spelling.
    NullValue,
}

/// The representations excluded by a typed object mapping.
/// An unsupported feature outside this set needs another operation.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct ObjectMapping {
    excluded: [bool; Representation::NullValue as usize + 1],
}

impl ObjectMapping {
    /// Exclude the given representation from this mapping.
    pub const fn exclude(&mut self, feature: Representation) {
        self.excluded[feature as usize] = true;
    }

    /// Attach this mapping's refusal to the original model diagnostic.
    #[must_use]
    pub fn refused(self, feature: Representation, mut error: ModelError) -> ModelError {
        if let Ok(at) = &mut error.path {
            let annotation = if let Some(annotation) = &mut at.annotation {
                annotation
            } else {
                match Memory::new(&mut Resident).boxed(Annotation::default()) {
                    Ok(annotation) => at.annotation.insert(annotation),
                    Err(cause) => {
                        error.kind = ModelErrorKind::Storage(cause);
                        return error;
                    }
                }
            };
            annotation.representation = Some((feature, self.excluded[feature as usize]));
        }
        error
    }
}

impl ModelError {
    /// Record an unavailable spelling so a binding can apply its exclusion policy.
    #[must_use]
    pub fn unsupported(self, feature: Representation) -> Self {
        ObjectMapping::default().refused(feature, self)
    }

    /// The refused representation and whether the mapping explicitly excluded it.
    #[must_use]
    pub fn representation(&self) -> Option<(Representation, bool)> {
        self.path.as_ref().ok()?.annotation.as_ref()?.representation
    }

    /// A mismatch at `path` against the expected model type.
    #[must_use]
    pub fn mismatch(path: &ModelPath<'_>, expected: &'static str) -> Self {
        Self {
            path: path.capture(),
            kind: ModelErrorKind::Mismatch { expected },
        }
    }

    /// Validate the count at a compound value's closing boundary.
    ///
    /// # Errors
    /// Returns the declared and observed member counts when they differ.
    #[doc(hidden)]
    pub fn check_count(
        path: &ModelPath<'_>,
        expected: &'static str,
        members: Option<usize>,
        actual: usize,
    ) -> Result<(), Self> {
        if let Some(declared) = members
            && declared != actual
        {
            return Err(Self::detailed(
                path,
                expected,
                Detail::Count { declared, actual },
            ));
        }
        Ok(())
    }

    /// Whether the physical grammar exhausted its nesting allowance.
    #[must_use]
    pub fn is_depth_limit(&self) -> bool {
        matches!(
            self.path.as_ref().ok().and_then(Location::detail),
            Some(Detail::Depth { .. })
        )
    }

    /// Report a value that exceeds the permitted physical depth.
    #[must_use]
    pub fn depth(
        path: &ModelPath<'_>,
        expected: &'static str,
        limit: usize,
        attempted: u128,
    ) -> Self {
        Self::detailed(path, expected, Detail::Depth { limit, attempted })
    }

    /// Append a projected path to this diagnostic. A storage failure replaces the path.
    #[must_use]
    pub fn extend_path(mut self, steps: &[PathStep<'_>]) -> Self {
        if let Ok(location) = &mut self.path {
            let segments = &mut location.segments;
            let mut resident = Resident;
            let mut memory = Memory::resume(
                &mut resident,
                segments.capacity() * size_of::<PathSegment>(),
            );
            for &step in steps {
                let next = match step {
                    PathStep::Field(field) => Ok(PathSegment::Field(field)),
                    PathStep::Index(index) => Ok(PathSegment::Index(index)),
                    PathStep::Key(key) => memory.string(key).map(PathSegment::Key),
                };
                if let Err(cause) = next.and_then(|segment| memory.push(segments, segment)) {
                    self.path = Err(cause);
                    break;
                }
            }
        }
        self
    }

    #[cold]
    fn detailed(path: &ModelPath<'_>, expected: &'static str, detail: Detail) -> Self {
        match Memory::new(&mut Resident).boxed(Annotation {
            detail: Some(detail),
            representation: None,
        }) {
            Ok(annotation) => {
                let mut error = Self::mismatch(path, expected);
                if let Ok(location) = &mut error.path {
                    location.annotation = Some(annotation);
                }
                error
            }
            Err(cause) => Self::storage(path, cause),
        }
    }

    /// A malformed value at `path`, keeping the codec or conversion cause.
    /// If physical storage for the cause is refused, retain that refusal.
    pub fn malformed(
        path: &ModelPath<'_>,
        expected: &'static str,
        cause: impl NativeError + 'static,
    ) -> Self {
        let mut admission = Resident;
        let mut memory = Memory::new(&mut admission);
        let cause = match memory.boxed(cause) {
            Ok(cause) => cause,
            Err(cause) => return Self::storage(path, cause),
        };
        Self {
            path: path.capture(),
            kind: ModelErrorKind::Malformed { expected, cause },
        }
    }

    /// A sink failure at `path`.
    #[must_use]
    pub fn sink(path: &ModelPath<'_>, error: std::io::Error) -> Self {
        Self {
            path: path.capture(),
            kind: ModelErrorKind::Sink(error),
        }
    }

    /// Name the input byte ceiling and the length that exceeded it.
    #[must_use]
    pub fn input_limit(path: &ModelPath<'_>, actual: usize, maximum: usize) -> Self {
        Self {
            path: path.capture(),
            kind: ModelErrorKind::InputLimit { actual, maximum },
        }
    }

    /// Report unconsumed input at this model position.
    #[must_use]
    pub fn trailing_input(path: &ModelPath<'_>) -> Self {
        Self {
            path: path.capture(),
            kind: ModelErrorKind::TrailingInput,
        }
    }

    /// An original physical model storage refusal at this path.
    #[must_use]
    pub fn storage(path: &ModelPath<'_>, cause: StorageError) -> Self {
        Self {
            path: path.capture(),
            kind: ModelErrorKind::Storage(cause),
        }
    }

    /// An input field that a record does not name, at `path`, which ends in
    /// the field.
    ///
    /// The error names the field, its place and every accepted name. If
    /// storage for the names is refused, retain that refusal instead.
    #[cold]
    #[must_use]
    pub fn unknown_field(path: &ModelPath<'_>, name: &str, known: &[&'static str]) -> Self {
        let mut admission = Resident;
        let mut memory = Memory::new(&mut admission);
        let retained = memory.string(name).and_then(|name| {
            let mut names = Vec::new();
            memory.reserve(&mut names, known.len())?;
            names.extend_from_slice(known);
            Ok((name, names))
        });
        match retained {
            Ok((name, known)) => Self {
                path: path.capture(),
                kind: ModelErrorKind::UnknownField {
                    name: name.into_boxed_str(),
                    known: known.into_boxed_slice(),
                },
            },
            Err(cause) => Self::storage(path, cause),
        }
    }

    /// The path where the failure occurred, in root-to-leaf order.
    ///
    /// # Errors
    /// Return the original diagnostic storage refusal if the path could not
    /// be retained. The model failure and its cause remain available.
    pub fn path(&self) -> Result<&[PathSegment], StorageError> {
        self.path
            .as_ref()
            .map(|location| location.segments.as_slice())
            .map_err(|cause| *cause)
    }

    /// The reason for the failure.
    #[must_use]
    pub const fn kind(&self) -> &ModelErrorKind {
        &self.kind
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("at ")?;
        format_path(self.path(), f)?;
        f.write_str(": ")?;
        match &self.kind {
            ModelErrorKind::Mismatch { expected } => {
                write!(f, "value is not a {expected}")
            }
            ModelErrorKind::Sink(_) => f.write_str("output refused"),
            ModelErrorKind::Malformed { expected, .. } => {
                write!(f, "value is not a readable {expected}")
            }
            ModelErrorKind::InputLimit { actual, maximum } => {
                write!(
                    f,
                    "input is {actual} bytes, above the {maximum}-byte ceiling"
                )
            }
            ModelErrorKind::TrailingInput => f.write_str("content follows the model"),
            ModelErrorKind::Storage(_) => f.write_str("model storage refused"),
            ModelErrorKind::UnknownField { name, known } => {
                write!(f, "unknown field {name:?}, ")?;
                if known.is_empty() {
                    return f.write_str("expected no field");
                }
                f.write_str("expected one of ")?;
                for (position, known) in known.iter().enumerate() {
                    if position > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{known:?}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ModelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ModelErrorKind::Sink(error) => Some(error),
            ModelErrorKind::Malformed { cause, .. } => Some(cause.as_ref()),
            ModelErrorKind::Storage(cause) => Some(cause),
            ModelErrorKind::Mismatch { .. }
            | ModelErrorKind::InputLimit { .. }
            | ModelErrorKind::UnknownField { .. }
            | ModelErrorKind::TrailingInput => None,
        }
    }
}

impl StructuredError for ModelErrorKind {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        match self {
            Self::Mismatch { expected } => {
                visitor.variant("model.mismatch");
                visitor.value(Some("expected"), ErrorValue::Code(expected));
            }
            Self::Sink(error) => {
                visitor.variant("model.sink");
                visitor.value(Some("cause"), ErrorValue::Cause(error));
            }
            Self::Malformed { expected, cause } => {
                visitor.variant("model.malformed");
                visitor.value(Some("expected"), ErrorValue::Code(expected));
                visitor.value(Some("cause"), ErrorValue::Cause(cause.as_ref()));
            }
            Self::InputLimit { actual, maximum } => {
                visitor.variant("model.input-limit");
                visitor.value(Some("actual"), ErrorValue::ByteCount(*actual as u128));
                visitor.value(Some("maximum"), ErrorValue::ByteCount(*maximum as u128));
            }
            Self::TrailingInput => visitor.variant("model.trailing-input"),
            Self::Storage(cause) => {
                visitor.variant("model.storage");
                visitor.value(Some("cause"), ErrorValue::Cause(cause));
            }
            Self::UnknownField { name, known } => {
                visitor.variant("model.unknown-field");
                visitor.value(Some("name"), ErrorValue::Text(name));
                visitor.begin_list(Some("known"), known.len());
                for known in known {
                    visitor.value(None, ErrorValue::Text(known));
                }
                visitor.end_list();
            }
        }
    }
}

impl StructuredError for ModelError {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        self.kind.visit(visitor);
        let segments = match &self.path {
            Ok(location) => {
                if let Some(detail) = location.detail() {
                    visitor.value(Some("detail"), ErrorValue::Record(detail));
                }
                &location.segments
            }
            Err(cause) => {
                visitor.value(Some("path"), ErrorValue::Cause(cause));
                return;
            }
        };
        visitor.begin_list(Some("path"), segments.len());
        for segment in segments {
            match segment {
                PathSegment::Field(name) => {
                    visitor.begin_record(None, "model.path.field");
                    visitor.value(Some("name"), ErrorValue::Text(name));
                }
                PathSegment::Index(index) => {
                    visitor.begin_record(None, "model.path.index");
                    visitor.value(Some("index"), ErrorValue::Unsigned(*index as u128));
                }
                PathSegment::Key(key) => {
                    visitor.begin_record(None, "model.path.key");
                    visitor.value(Some("key"), ErrorValue::Text(key));
                }
            }
            visitor.end_record();
        }
        visitor.end_list();
    }
}

/// The refusal of a `TryFrom` conversion that a derived model reads through.
///
/// A model error of kind [`ModelErrorKind::Malformed`] carries it as its cause.
/// Downcast the source of the error to read the original refusal in
/// [`cause`](Self::cause). Its display carries the original refusal's text.
#[derive(Debug)]
pub struct ConversionError<E> {
    message: String,
    /// The original refusal of the conversion.
    pub cause: E,
}

impl<E> fmt::Display for ConversionError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "conversion refused: {}", self.message)
    }
}

impl<E: fmt::Debug> std::error::Error for ConversionError<E> {}

impl<E> StructuredError for ConversionError<E> {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("model.conversion");
        visitor.value(Some("message"), ErrorValue::Message(&self.message));
    }
}

/// Report that the `TryFrom` conversion of a derived model refused a value.
#[doc(hidden)]
pub fn conversion<E: fmt::Display + fmt::Debug + Send + Sync + 'static>(
    path: &ModelPath<'_>,
    expected: &'static str,
    cause: E,
) -> ModelError {
    ModelError::malformed(
        path,
        expected,
        ConversionError {
            message: cause.to_string(),
            cause,
        },
    )
}

/// Ask a derived record's predicate whether to leave a field out.
#[doc(hidden)]
pub fn skip_if<T: ?Sized, P: FnOnce(&T) -> bool>(predicate: P, value: &T) -> bool {
    predicate(value)
}

#[derive(Debug)]
struct SinkCount {
    offered: usize,
    accepted: usize,
}

impl fmt::Display for SinkCount {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(if self.accepted == 0 {
            "sink accepted no bytes"
        } else {
            "sink reported more bytes than it was offered"
        })
    }
}
impl std::error::Error for SinkCount {}
impl StructuredError for SinkCount {
    purrdf_hash::error_visit! {
        @record self { offered, accepted } => "model-sink-count" {
            "offered" => ByteCount(self.offered as u128), "accepted" => ByteCount(self.accepted as u128)
        }
    }
}

/// A caller-owned destination for encoded bytes.
///
/// A sink may accept fewer bytes than offered. [`Sink::write_all_bytes`] loops
/// until the whole slice is accepted or the sink fails.
pub trait Sink {
    /// Accept a prefix of `bytes`, returning how many were taken.
    ///
    /// # Errors
    /// The sink's own failure, unchanged.
    fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize>;

    /// Accept every byte of `bytes`, retrying short writes and interruptions.
    ///
    /// # Errors
    /// The first failure from [`write_some`](Self::write_some) other than
    /// [`std::io::ErrorKind::Interrupted`]; [`std::io::ErrorKind::WriteZero`]
    /// when a sink accepts nothing; and [`std::io::ErrorKind::InvalidData`] when
    /// a sink reports more bytes than it was offered.
    /// The sink retains the prefix accepted before a failure.
    fn write_all_bytes(&mut self, mut bytes: &[u8]) -> std::io::Result<()> {
        while !bytes.is_empty() {
            let count = accepted(bytes.len(), self.write_some(bytes))?;
            bytes = &bytes[count..];
        }
        Ok(())
    }
}

#[cold]
fn invalid_count(offered: usize, accepted: usize) -> std::io::Error {
    let kind = if accepted == 0 {
        std::io::ErrorKind::WriteZero
    } else {
        std::io::ErrorKind::InvalidData
    };
    error::io_error(kind, SinkCount { offered, accepted })
}

#[inline]
fn accepted(offered: usize, result: std::io::Result<usize>) -> std::io::Result<usize> {
    match result {
        Ok(count) if (1..=offered).contains(&count) => Ok(count),
        Ok(accepted) => Err(invalid_count(offered, accepted)),
        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => Ok(0),
        Err(error) => Err(error),
    }
}

impl<W: std::io::Write + ?Sized> Sink for W {
    fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.write(bytes)
    }
}

// Derived code names this crate by its external path.
#[cfg(test)]
extern crate self as isotrip_value;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sink_that_takes_nothing_is_a_write_zero_failure() {
        struct Closed;
        impl Sink for Closed {
            fn write_some(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Ok(0)
            }
        }
        let error = Closed.write_all_bytes(b"x").unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::WriteZero);
    }

    #[test]
    fn a_sink_that_reports_more_than_offered_is_invalid_data_not_a_panic() {
        struct Greedy;
        impl Sink for Greedy {
            fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                Ok(bytes.len() + 1)
            }
        }
        let error = Greedy.write_all_bytes(b"x").unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn an_interrupted_write_is_retried_and_other_failures_are_not() {
        struct Interrupting(bool);
        impl Sink for Interrupting {
            fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if self.0 {
                    self.0 = false;
                    return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
                }
                Ok(bytes.len())
            }
        }
        struct Broken;
        impl Sink for Broken {
            fn write_some(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("broken"))
            }
        }

        let mut sink = Interrupting(true);
        sink.write_all_bytes(b"ok").unwrap();
        assert!(Broken.write_all_bytes(b"x").is_err());
    }

    #[test]
    fn a_map_key_segment_renders_in_the_path_and_the_neighbour_field_does_not() {
        let root = ModelPath::root();
        let labels = root.field("labels");
        let error = ModelError::mismatch(&labels.key("en-GB"), "label");
        assert_eq!(
            error.to_string(),
            "at .labels[\"en-GB\"]: value is not a label"
        );
        let error = ModelError::mismatch(&labels, "map");
        assert_eq!(error.to_string(), "at .labels: value is not a map");
    }

    /// Replays prepared events, including shapes no shipped codec produces.
    struct Script(
        std::collections::VecDeque<Event<'static>>,
        DocumentAccount<Resident>,
    );

    impl DocumentStorage for Script {
        type Admission = Resident;

        fn document_memory<T, E>(
            &mut self,
            body: impl FnOnce(&mut Memory<'_, Resident>) -> Result<T, E>,
        ) -> Result<T, E> {
            self.1.document_memory(body)
        }
    }

    impl<'de> ValueReader<'de> for Script {
        fn read(
            &mut self,
            _: &ModelPath<'_>,
            _: ReadHint,
        ) -> Result<Option<Event<'de>>, ModelError> {
            Ok(self.0.pop_front())
        }
    }

    #[derive(Debug, crate::Model)]
    struct Pair(bool, bool);

    /// A short count states what arrived, an extra member states only that the
    /// declared count was passed, and a missing terminator states no count.
    #[test]
    fn decoded_member_count_preserves_the_observed_boundary() {
        fn read<T: Decode<'static>>(
            kind: Compound<'static>,
            declared: usize,
            scalars: &[bool],
            end: bool,
        ) -> Result<(), ModelError> {
            let mut events = std::collections::VecDeque::from([Event::Begin {
                kind,
                members: Some(declared),
            }]);
            events.extend(
                scalars
                    .iter()
                    .map(|&value| Event::Scalar(Scalar::Bool(value))),
            );
            if end {
                events.push_back(Event::End);
            }
            let mut script = Script(events, DocumentAccount::new(Resident));
            T::decode(&ModelPath::root(), &mut script).map(drop)
        }
        fn detail(error: &ModelError) -> Option<&Detail> {
            error.path.as_ref().unwrap().detail()
        }
        let list = |declared, end| read::<Vec<bool>>(Compound::Sequence, declared, &[true], end);
        let map = |declared, end| {
            read::<OrderedMap<bool, bool>>(Compound::Map, declared, &[true, false], end)
        };
        for decode in [
            &list as &dyn Fn(usize, bool) -> Result<(), ModelError>,
            &map,
        ] {
            decode(1, true).unwrap();
            assert!(detail(&decode(1, false).unwrap_err()).is_none());
            assert!(matches!(
                detail(&decode(0, true).unwrap_err()),
                Some(Detail::Excess { declared: 0 })
            ));
            assert!(matches!(
                detail(&decode(2, true).unwrap_err()),
                Some(Detail::Count {
                    declared: 2,
                    actual: 1
                })
            ));
        }
        // Derived positional models check the count at the same boundary.
        let pair = |declared| read::<Pair>(Compound::Tuple, declared, &[true, false], true);
        pair(2).unwrap();
        assert!(matches!(
            detail(&pair(3).unwrap_err()),
            Some(Detail::Count {
                declared: 3,
                actual: 2
            })
        ));
    }

    /// A record checks the count at the same boundary as a sequence.
    #[test]
    fn a_record_states_its_member_count_at_the_observed_boundary() {
        fn detail(error: &ModelError) -> Option<&Detail> {
            error.path.as_ref().unwrap().detail()
        }
        let record = |declared| {
            let events = std::collections::VecDeque::from([
                Event::Field("first".into()),
                Event::Field("second".into()),
                Event::End,
            ]);
            let mut script = Script(events, DocumentAccount::new(Resident));
            crate::record::read_record_fields(
                &ModelPath::root(),
                &mut script,
                Some(declared),
                |_, _| Ok(()),
            )
        };
        record(2).unwrap();
        assert!(matches!(
            detail(&record(1).unwrap_err()),
            Some(Detail::Excess { declared: 1 })
        ));
        assert!(matches!(
            detail(&record(3).unwrap_err()),
            Some(Detail::Count {
                declared: 3,
                actual: 2
            })
        ));
    }
}
