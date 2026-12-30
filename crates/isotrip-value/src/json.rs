// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed JSON using the Lex grammar, number conversions and string escaping.
//!
//! Records and text-keyed maps use objects with unique decoded member names.
//! Byte strings and non-text map
//! keys have no implicit JSON representation. Unit and absence use `null`,
//! and newtypes and present options are transparent. A present option cannot
//! contain a value that would itself encode as `null`. Integer destinations
//! require integer lexemes and never round a value through a float. A float
//! destination rounds the lexeme once, to the nearest value of its own type,
//! and refuses a lexeme beyond the range of the type; the writer refuses a
//! float that is not finite. Enums use
//! the external representation of [`ExternalEnumWriter`]: a unit variant is
//! its name as a string, and any other variant is an object with one member,
//! the variant name, whose value is the payload (`{"Name":[1,2]}`). A unit
//! variant is also a text map key. An enum with an internal tag is an object
//! whose first member is the tag (`{"kind":"Name","length":2}`), and a reader
//! refuses the tag in any later place.

use crate::{ObjectMapping, Representation};
use std::borrow::Cow;
use std::fmt;

use purrdf_lex::allocation::{Memory, Resident, StorageError};
use purrdf_lex::json::{self as lex, ErrorKind, Event as LexEvent, Number, NumberRef};
use purrdf_lex::json_escape::{JsonEscapes, try_escape_body};

use crate::codec::push_resident;
use crate::{
    Codec, Compound, DocumentAccount, DocumentStorage, EnumTag, Event, ExternalEnumReader,
    ExternalEnumWriter, ModelError, ModelPath, ReadHint, Scalar, Shape, Sink, ValueReader,
    ValueWriter,
};

/// JSON adapter with Lex input limits.
#[derive(Clone, Copy, Debug, Default)]
pub struct Json {
    limits: lex::Limits,
    mapping: ObjectMapping,
    layout: Layout,
}

/// Line layout of the JSON that a writer emits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// No white space between tokens. The default.
    #[default]
    Compact,
    /// White space for a reader, and a newline after the document.
    ///
    /// An array or object at most `levels` deep, where the root is at level
    /// one, starts each element or member on its own line and closes on its
    /// own line, also when it is empty. A deeper one stays on one line with a
    /// space after each comma. A space follows each colon. Options and
    /// newtypes add no level.
    Pretty {
        /// Spaces for each level.
        indent: u8,
        /// Levels that are broken into lines.
        levels: u8,
    },
    /// White space for a reader at every level, and a newline after the
    /// document.
    ///
    /// Each element or member starts on its own line, and an array or object
    /// that holds one closes on its own line. An empty one stays on one line.
    /// A space follows each colon. Options and newtypes add no level.
    Indented {
        /// Spaces for each level.
        indent: u8,
    },
}

/// White space in front of an element, a member or a closing bracket.
#[derive(Clone, Copy)]
enum Gap {
    None,
    Space,
    Line(usize),
}

impl Gap {
    const fn len(self) -> usize {
        match self {
            Self::None => 0,
            Self::Space => 1,
            Self::Line(spaces) => 1 + spaces,
        }
    }
}

impl Layout {
    /// The gap before a member of the container at `depth`.
    fn before_member(self, depth: usize, comma: bool) -> Gap {
        match self {
            Self::Pretty { indent, levels } if depth <= usize::from(levels) => {
                Gap::Line(usize::from(indent) * depth)
            }
            Self::Indented { indent } => Gap::Line(usize::from(indent) * depth),
            Self::Pretty { .. } if comma => Gap::Space,
            _ => Gap::None,
        }
    }

    /// The gap before the closing bracket of the container at `depth`.
    fn before_close(self, depth: usize, empty: bool) -> Gap {
        match self {
            Self::Indented { indent } if !empty => {
                Gap::Line(usize::from(indent) * depth.saturating_sub(1))
            }
            Self::Pretty { indent, levels } if depth <= usize::from(levels) => {
                Gap::Line(usize::from(indent) * depth.saturating_sub(1))
            }
            _ => Gap::None,
        }
    }
}

impl Json {
    /// Create a codec with the given limits. Object member names must always
    /// be unique after escape decoding. The writer emits compact JSON.
    #[must_use]
    pub const fn new(limits: lex::Limits) -> Self {
        Self {
            limits,
            mapping: ObjectMapping {
                excluded: [false; Representation::NullValue as usize + 1],
            },
            layout: Layout::Compact,
        }
    }

    /// Return this codec with the layout that its writers emit. Readers accept
    /// either layout and are unaffected.
    #[must_use]
    pub const fn with_layout(self, layout: Layout) -> Self {
        Self { layout, ..self }
    }
}

mod mapping;

impl Codec for Json {
    type Reader<'codec, 'de> = Reader<'de>;
    type Writer<'codec, 'out, S: Sink + ?Sized + 'out> = Writer<'out, S>;

    fn reader<'de>(&self, input: &'de [u8]) -> Result<Reader<'de>, ModelError> {
        let reader = lex::Reader::from_slice(
            input,
            lex::Limits {
                unique_members: true,
                ..self.limits
            },
        )
        .map_err(|cause| malformed(&ModelPath::root(), "UTF-8 JSON", cause))?;
        Ok(Reader {
            events: ExternalEnumReader::new(Lexed {
                mapping: self.mapping,
                source: reader,
                pending: None,
                wrappers: Vec::new(),
                containers: Vec::new(),
                account: DocumentAccount::new(Resident),
            }),
        })
    }

    fn writer<'out, S: Sink + ?Sized + 'out>(
        &self,
        sink: &'out mut S,
    ) -> Result<Writer<'out, S>, ModelError> {
        Ok(Writer {
            events: ExternalEnumWriter::new(Compact {
                mapping: self.mapping,
                layout: self.layout,
                sink,
                frames: Vec::new(),
                started: false,
                emitted: 0,
                account: DocumentAccount::new(Resident),
            }),
        })
    }
}

fn malformed(path: &ModelPath<'_>, expected: &'static str, cause: lex::Error) -> ModelError {
    ModelError::malformed(path, expected, cause)
}

fn number(
    path: &ModelPath<'_>,
    hint: ReadHint,
    text: &str,
    at: usize,
) -> Result<Scalar<'static>, ModelError> {
    let value = NumberRef::from_lexeme(text).map_err(|cause| {
        malformed(
            path,
            "number",
            lex::Error::new(cause.kind(), at + cause.offset()),
        )
    })?;
    if matches!(hint, ReadHint::PassOver) {
        // A well-formed number of any range passes without a model reading.
        return Ok(Scalar::Unit);
    }
    // The model error reads "value is not a readable {expected}", and the
    // Lex error reads "expected {what}", so each takes its own article.
    project_number(
        path,
        hint.shape(),
        value,
        "representable JSON number",
        || {
            Some(lex::Error::new(
                ErrorKind::Expected("a representable JSON number"),
                at,
            ))
        },
    )
}

#[derive(Debug)]
pub(crate) enum NumberFailure {
    Lexeme {
        text: String,
        domain: &'static str,
        bits: Option<u32>,
        cause: Option<lex::Error>,
    },
    Float32(u32),
    Float64(u64),
}

impl fmt::Display for NumberFailure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Self::Lexeme {
            cause: Some(error), ..
        } = self
        {
            return error.fmt(out);
        }
        out.write_str("number is not representable by the selected type")
    }
}

impl std::error::Error for NumberFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Lexeme {
                cause: Some(error), ..
            } => Some(error),
            _ => None,
        }
    }
}

impl crate::error::StructuredError for NumberFailure {
    fn visit<'a>(&'a self, visitor: &mut dyn crate::error::ErrorVisitor<'a>) {
        use crate::error::ErrorValue;
        match self {
            Self::Lexeme {
                text,
                domain,
                bits,
                cause,
            } => {
                visitor.variant(if cause.is_some() {
                    "json-model-number-range"
                } else {
                    "yaml-model-number-range"
                });
                visitor.value(Some("lexeme"), ErrorValue::Text(text));
                visitor.value(Some("domain"), ErrorValue::Code(domain));
                visitor.value(
                    Some("bits"),
                    bits.map_or(ErrorValue::Absent, |n| ErrorValue::Unsigned(n.into())),
                );
                if let Some(cause) = cause {
                    visitor.value(Some("cause"), ErrorValue::Cause(cause));
                }
            }
            Self::Float32(bits) => {
                visitor.variant("model-nonfinite-f32");
                visitor.value(Some("value"), ErrorValue::Float32Bits(*bits));
            }
            Self::Float64(bits) => {
                visitor.variant("model-nonfinite-f64");
                visitor.value(Some("value"), ErrorValue::Float64Bits(*bits));
            }
        }
    }
}

impl ObjectMapping {
    /// Project a parsed number into the domain requested by a typed reader.
    /// # Errors
    /// Reject an out-of-range value with its original spelling and model position.
    pub fn number(
        path: &ModelPath<'_>,
        shape: Option<Shape>,
        value: NumberRef<'_>,
        expected: &'static str,
    ) -> Result<Scalar<'static>, ModelError> {
        project_number(path, shape, value, expected, || None)
    }

    /// Keep the original bits in the diagnostic of a refused single precision value.
    #[must_use]
    pub fn invalid_f32(path: &ModelPath<'_>, expected: &'static str, value: f32) -> ModelError {
        ModelError::malformed(path, expected, NumberFailure::Float32(value.to_bits()))
    }

    /// Keep the original bits in the diagnostic of a refused double precision value.
    #[must_use]
    pub fn invalid_f64(path: &ModelPath<'_>, expected: &'static str, value: f64) -> ModelError {
        ModelError::malformed(path, expected, NumberFailure::Float64(value.to_bits()))
    }
}

fn project_number(
    path: &ModelPath<'_>,
    shape: Option<Shape>,
    value: NumberRef<'_>,
    expected: &'static str,
    cause: impl FnOnce() -> Option<lex::Error>,
) -> Result<Scalar<'static>, ModelError> {
    let scalar = match shape {
        Some(Shape::Signed(_)) => value.as_i128().map(Scalar::Signed),
        Some(Shape::Unsigned(_)) => value.as_u128().map(Scalar::Unsigned),
        Some(Shape::Float32) => {
            let value = value.as_f32();
            value.is_finite().then_some(Scalar::Float32(value))
        }
        Some(Shape::Float64) => {
            let value = value.as_f64();
            value.is_finite().then_some(Scalar::Float64(value))
        }
        _ if value.is_integer() => value
            .as_i128()
            .map(Scalar::Signed)
            .or_else(|| value.as_u128().map(Scalar::Unsigned)),
        _ => {
            let value = value.as_f64();
            value.is_finite().then_some(Scalar::Float64(value))
        }
    };
    scalar.ok_or_else(|| {
        let (domain, bits) = match shape {
            Some(Shape::Unsigned(bits)) => ("unsigned", Some(bits)),
            Some(Shape::Signed(bits)) => ("signed", Some(bits)),
            Some(Shape::Float32) => ("float", Some(32)),
            Some(Shape::Float64) => ("float", Some(64)),
            _ => ("number", None),
        };
        match Memory::new(&mut Resident).string(value.lexeme()) {
            Ok(text) => ModelError::malformed(
                path,
                expected,
                NumberFailure::Lexeme {
                    text,
                    domain,
                    bits,
                    cause: cause(),
                },
            ),
            Err(storage) => ModelError::storage(path, storage),
        }
    })
}

enum Container<'de> {
    Array,
    Object(lex::MemberNames<'de, 4>),
}

/// Event reader over borrowed JSON input.
pub struct Reader<'de> {
    events: ExternalEnumReader<Lexed<'de>>,
}

purrdf_hash::debug_non_exhaustive!(Reader<'_> { events });

impl<'de> ValueReader<'de> for Reader<'de> {
    fn read(
        &mut self,
        path: &ModelPath<'_>,
        hint: ReadHint,
    ) -> Result<Option<Event<'de>>, ModelError> {
        let mapping = self.events.get_ref().mapping;
        match hint.shape() {
            Some(Shape::Bytes) => return Err(mapping.mismatch(path, Representation::Bytes)),
            Some(Shape::Temporal(_)) => {
                return Err(mapping.mismatch(path, Representation::Temporal));
            }
            Some(Shape::TaggedEnum {
                tag: EnumTag::Adjacent { .. } | EnumTag::Untagged,
                ..
            }) => {
                return Err(mapping.mismatch(path, Representation::OtherTag));
            }
            _ => (),
        }
        self.events.read(path, hint)
    }
}

struct Lexed<'de> {
    mapping: ObjectMapping,
    source: lex::Reader<'de>,
    pending: Option<LexEvent<'de>>,
    wrappers: Vec<usize>,
    containers: Vec<Container<'de>>,
    account: DocumentAccount<Resident>,
}

impl DocumentStorage for Lexed<'_> {
    type Admission = Resident;

    fn document_memory<T, E>(
        &mut self,
        body: impl FnOnce(&mut Memory<'_, Resident>) -> Result<T, E>,
    ) -> Result<T, E> {
        self.account.document_memory(body)
    }
}

purrdf_hash::debug_non_exhaustive!(Lexed<'_> { source });

impl<'de> Lexed<'de> {
    fn text(&self, path: &ModelPath<'_>, raw: lex::Str<'de>) -> Result<Cow<'de, str>, ModelError> {
        self.source
            .decode_string(raw)
            .map_err(|cause| malformed(path, "JSON text", cause))
    }

    fn key(
        &mut self,
        path: &ModelPath<'_>,
        raw: lex::Str<'de>,
        hint: ReadHint,
    ) -> Result<Event<'de>, ModelError> {
        let text = self.text(path, raw)?;
        let key_path = path.key(&text);
        let Some(Container::Object(names)) = self.containers.last_mut() else {
            return Err(ModelError::mismatch(path, "JSON object field"));
        };
        let name_storage = names.table_storage_bytes();
        names
            .remember(
                &text,
                raw.span().start - 1,
                &mut Memory::resume(&mut Resident, name_storage),
            )
            .map_err(|cause| malformed(&key_path, "unique JSON object member", cause))?;
        // Without a requested shape an object opens as a record, so its names are fields.
        Ok(
            if matches!(hint, ReadHint::Field | ReadHint::PassOver | ReadHint::Any) {
                Event::Field(text)
            } else if matches!(
                hint,
                ReadHint::Value(
                    Shape::Text
                        | Shape::Enum(_)
                        | Shape::TaggedEnum {
                            tag: EnumTag::External,
                            ..
                        }
                )
            ) {
                // A unit variant key is its name; the enum adapter reads it.
                Event::Scalar(Scalar::Text(text))
            } else {
                return Err(self.mapping.mismatch(&key_path, Representation::NonTextKey));
            },
        )
    }
}

fn text_scalar<'de>(
    path: &ModelPath<'_>,
    hint: ReadHint,
    text: Cow<'de, str>,
) -> Result<Scalar<'de>, ModelError> {
    if matches!(hint.shape(), Some(Shape::Char)) {
        let mut chars = text.chars();
        return match (chars.next(), chars.next()) {
            (Some(value), None) => Ok(Scalar::Char(value)),
            _ => Err(ModelError::mismatch(path, "one Unicode scalar")),
        };
    }
    Ok(Scalar::Text(text))
}

impl<'de> ValueReader<'de> for Lexed<'de> {
    fn read(
        &mut self,
        path: &ModelPath<'_>,
        hint: ReadHint,
    ) -> Result<Option<Event<'de>>, ModelError> {
        if self.pending.is_none() && self.wrappers.last() == Some(&self.containers.len()) {
            self.wrappers.pop();
            return Ok(Some(Event::End));
        }

        let wire = match self.pending.take() {
            Some(event) => event,
            None => self
                .source
                .next_event()
                .map_err(|cause| malformed(path, "JSON value", cause))?,
        };
        let hint_shape = hint.shape();
        if !matches!(
            wire,
            LexEvent::End | LexEvent::EndArray { .. } | LexEvent::EndObject { .. }
        ) {
            let wrapper = match hint_shape {
                Some(Shape::Option(_))
                    if !matches!(wire, LexEvent::Null { .. } | LexEvent::Key(_)) =>
                {
                    Some(Compound::Some)
                }
                Some(Shape::Newtype(_) | Shape::MappedNewtype(_)) => Some(Compound::Newtype),
                _ => None,
            };
            if let Some(kind) = wrapper {
                push_resident(path, &mut self.wrappers, self.containers.len())?;
                self.pending = Some(wire);
                return Ok(Some(Event::Begin {
                    kind,
                    members: Some(1),
                }));
            }
        }
        let event = match wire {
            LexEvent::Bool { value, .. } => Event::Scalar(Scalar::Bool(value)),
            LexEvent::Null { .. } => {
                Event::Scalar(if matches!(hint_shape, Some(Shape::Option(_))) {
                    Scalar::None
                } else {
                    Scalar::Unit
                })
            }
            LexEvent::Number { lexeme, at } => Event::Scalar(number(path, hint, lexeme, at)?),
            LexEvent::String(raw) => Event::Scalar(text_scalar(path, hint, self.text(path, raw)?)?),
            LexEvent::Key(raw) => self.key(path, raw, hint)?,
            LexEvent::BeginArray { .. } | LexEvent::BeginObject { .. } => {
                let (container, kind) = if matches!(wire, LexEvent::BeginArray { .. }) {
                    (
                        Container::Array,
                        match hint_shape {
                            Some(Shape::Tuple(_) | Shape::MappedTuple(_)) => Compound::Tuple,
                            _ => Compound::Sequence,
                        },
                    )
                } else {
                    (
                        Container::Object(lex::MemberNames::default()),
                        match hint_shape {
                            Some(Shape::Map { .. }) => Compound::Map,
                            _ => Compound::Record,
                        },
                    )
                };
                push_resident(path, &mut self.containers, container)?;
                Event::Begin {
                    kind,
                    members: None,
                }
            }
            LexEvent::EndArray { .. } | LexEvent::EndObject { .. } => {
                self.containers.pop();
                Event::End
            }
            LexEvent::End => return Ok(None),
        };
        Ok(Some(event))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Array,
    Record,
    Map,
    Some,
    Newtype,
    KeyNewtype(usize),
}

impl Kind {
    /// Whether brackets enclose the compound.
    fn is_container(self) -> bool {
        matches!(self, Self::Array | Self::Record | Self::Map)
    }
}

struct Frame {
    kind: Kind,
    /// Arrays and objects that are open here, this one included.
    depth: usize,
    count: usize,
    expected: Option<usize>,
    pending_value: bool,
    names: lex::MemberNames<'static, 4>,
}

/// Streaming JSON writer in the layout of its codec. After a failed event, the writer
/// refuses more events and cannot report complete output.
pub struct Writer<'out, S: ?Sized> {
    events: ExternalEnumWriter<Compact<'out, S>>,
}

purrdf_hash::debug_non_exhaustive!(['out, S: ?Sized] Writer<'out, S> { events });

impl<S: Sink + ?Sized> ValueWriter for Writer<'_, S> {
    fn write(&mut self, path: &ModelPath<'_>, event: Event<'_>) -> Result<(), ModelError> {
        let other_tag = matches!(
            &event,
            Event::Begin {
                kind: Compound::TaggedVariant {
                    tag: EnumTag::Adjacent { .. } | EnumTag::Untagged,
                    ..
                },
                ..
            }
        );
        self.events.write(path, event).map_err(|error| {
            if other_tag {
                self.events
                    .get_ref()
                    .mapping
                    .refused(Representation::OtherTag, error)
            } else {
                error
            }
        })
    }

    fn finish(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        self.events.finish(path)
    }
}

struct Compact<'out, S: ?Sized> {
    mapping: ObjectMapping,
    layout: Layout,
    sink: &'out mut S,
    frames: Vec<Frame>,
    started: bool,
    emitted: usize,
    account: DocumentAccount<Resident>,
}

impl<S: ?Sized> DocumentStorage for Compact<'_, S> {
    type Admission = Resident;

    fn document_memory<T, E>(
        &mut self,
        body: impl FnOnce(&mut Memory<'_, Resident>) -> Result<T, E>,
    ) -> Result<T, E> {
        self.account.document_memory(body)
    }
}

purrdf_hash::debug_non_exhaustive!(['out, S: ?Sized] Compact<'out, S> { started });

impl<S: Sink + ?Sized> Compact<'_, S> {
    fn bytes(&mut self, path: &ModelPath<'_>, bytes: &[u8]) -> Result<(), ModelError> {
        let end = self
            .emitted
            .checked_add(bytes.len())
            .ok_or_else(|| ModelError::storage(path, StorageError::SizeOverflow))?;
        self.sink
            .write_all_bytes(bytes)
            .map_err(|error| ModelError::sink(path, error))?;
        self.emitted = end;
        Ok(())
    }

    fn gap(&mut self, path: &ModelPath<'_>, gap: Gap) -> Result<(), ModelError> {
        const SPACES: &[u8] = &[b' '; 64];
        let mut remaining = match gap {
            Gap::None => return Ok(()),
            Gap::Space => return self.bytes(path, b" "),
            Gap::Line(spaces) => spaces,
        };
        self.bytes(path, b"\n")?;
        while remaining > 0 {
            let part = remaining.min(SPACES.len());
            self.bytes(path, &SPACES[..part])?;
            remaining -= part;
        }
        Ok(())
    }

    fn string(&mut self, path: &ModelPath<'_>, text: &str) -> Result<(), ModelError> {
        self.bytes(path, b"\"")?;
        try_escape_body(text, JsonEscapes::ShortForms, |part| {
            self.bytes(path, part.as_bytes())
        })?;
        self.bytes(path, b"\"")
    }

    fn integer(
        &mut self,
        path: &ModelPath<'_>,
        value: impl fmt::Display,
    ) -> Result<(), ModelError> {
        let mut digits = [0; 40];
        let text = crate::codec::number_bytes(path, &mut digits, value)?;
        self.bytes(path, text)
    }

    fn value(&mut self, path: &ModelPath<'_>, null: bool) -> Result<(), ModelError> {
        let Some(frame) = self.frames.last_mut() else {
            if self.started {
                return Err(ModelError::mismatch(path, "one JSON root value"));
            }
            self.started = true;
            return Ok(());
        };
        if frame.expected == Some(frame.count) && !frame.pending_value {
            return Err(ModelError::mismatch(path, "end of compound"));
        }
        let comma = match frame.kind {
            Kind::Array => frame.count > 0,
            Kind::Some | Kind::Newtype => {
                if frame.count != 0 {
                    return Err(ModelError::mismatch(path, "one wrapper member"));
                }
                false
            }
            Kind::KeyNewtype(_) => {
                return Err(self.mapping.mismatch(path, Representation::NonTextKey));
            }
            Kind::Record | Kind::Map => {
                if !frame.pending_value {
                    return Err(ModelError::mismatch(path, "JSON object member name"));
                }
                frame.pending_value = false;
                false
            }
        };
        frame.count += 1;
        let gap = match frame.kind {
            Kind::Array => self.layout.before_member(frame.depth, comma),
            _ => Gap::None,
        };
        if null
            && self
                .frames
                .iter()
                .rev()
                .take_while(|frame| matches!(frame.kind, Kind::Some | Kind::Newtype))
                .any(|frame| frame.kind == Kind::Some)
        {
            return Err(self.mapping.mismatch(path, Representation::PresentNull));
        }
        if comma {
            self.bytes(path, b",")?;
        }
        self.gap(path, gap)
    }

    fn key(&mut self, path: &ModelPath<'_>, text: &str, kind: Kind) -> Result<(), ModelError> {
        let index = self.frames.len().saturating_sub(1);
        self.key_at(path, text, kind, index)
    }

    fn key_at(
        &mut self,
        path: &ModelPath<'_>,
        text: &str,
        kind: Kind,
        index: usize,
    ) -> Result<(), ModelError> {
        let frame = self
            .frames
            .get_mut(index)
            .ok_or_else(|| ModelError::mismatch(path, "JSON object"))?;
        if frame.kind != kind || frame.pending_value || frame.expected == Some(frame.count) {
            return Err(ModelError::mismatch(path, "JSON object member"));
        }
        let comma = frame.count != 0;
        let gap = self.layout.before_member(frame.depth, comma);
        let at = self
            .emitted
            .checked_add(usize::from(comma) + gap.len())
            .ok_or_else(|| ModelError::storage(path, StorageError::SizeOverflow))?;
        let storage = frame.names.table_storage_bytes();
        let mut resident = Resident;
        let mut memory = Memory::resume(&mut resident, storage);
        match path.field_name(text) {
            Some(name) => frame.names.remember(&Cow::Borrowed(name), at, &mut memory),
            None => frame.names.remember_copy(text, at, &mut memory),
        }
        .map_err(|cause| malformed(path, "unique JSON object member", cause))?;
        frame.pending_value = true;
        if comma {
            self.bytes(path, b",")?;
        }
        self.gap(path, gap)?;
        self.string(path, text)?;
        self.bytes(path, b":")?;
        if self.layout != Layout::Compact {
            self.bytes(path, b" ")?;
        }
        Ok(())
    }

    fn scalar(&mut self, path: &ModelPath<'_>, scalar: Scalar<'_>) -> Result<(), ModelError> {
        if let Some(Frame {
            kind: Kind::KeyNewtype(map),
            count,
            ..
        }) = self.frames.last_mut()
        {
            if let Scalar::Text(text) = scalar
                && *count == 0
            {
                let map = *map;
                *count = 1;
                return self.key_at(path, &text, Kind::Map, map);
            }
            return Err(self.mapping.mismatch(path, Representation::NonTextKey));
        }
        if self
            .frames
            .last()
            .is_some_and(|f| f.kind == Kind::Map && !f.pending_value)
        {
            return match scalar {
                Scalar::Text(text) => self.key(path, &text, Kind::Map),
                _ => Err(self.mapping.mismatch(path, Representation::NonTextKey)),
            };
        }
        self.value(path, matches!(scalar, Scalar::Unit | Scalar::None))?;
        let mut resident = Resident;
        let mut memory = Memory::new(&mut resident);
        match scalar {
            Scalar::Bool(true) => self.bytes(path, b"true"),
            Scalar::Bool(false) => self.bytes(path, b"false"),
            Scalar::Unit | Scalar::None => self.bytes(path, b"null"),
            Scalar::Text(text) => self.string(path, &text),
            Scalar::Char(value) => self.string(path, value.encode_utf8(&mut [0; 4])),
            Scalar::Signed(value) => self.integer(path, value),
            Scalar::Unsigned(value) => self.integer(path, value),
            Scalar::Float32(value) => self.float(
                path,
                Number::from_f32_with_memory(value, &mut memory),
                crate::Detail::Float32(value.to_bits()),
            ),
            Scalar::Float64(value) => self.float(
                path,
                Number::from_f64_with_memory(value, &mut memory),
                crate::Detail::Float64(value.to_bits()),
            ),
            Scalar::Bytes(_) => Err(self.mapping.mismatch(path, Representation::Bytes)),
            Scalar::Temporal { .. } => Err(self.mapping.mismatch(path, Representation::Temporal)),
        }
    }

    fn float(
        &mut self,
        path: &ModelPath<'_>,
        number: Result<Option<Number>, StorageError>,
        refusal: crate::Detail,
    ) -> Result<(), ModelError> {
        let number = number
            .map_err(|cause| ModelError::storage(path, cause))?
            .ok_or_else(|| self.mapping.nonfinite(path, refusal))?;
        self.bytes(path, number.lexeme().as_bytes())
    }
}

impl<S: Sink + ?Sized> Compact<'_, S> {
    fn event(&mut self, path: &ModelPath<'_>, event: Event<'_>) -> Result<(), ModelError> {
        match event {
            Event::Scalar(scalar) => self.scalar(path, scalar),
            Event::Field(text) => self.key(path, &text, Kind::Record),
            Event::Begin { kind, members } => {
                if matches!(kind, Compound::Newtype) {
                    let target = match self.frames.last() {
                        Some(Frame {
                            kind: Kind::Map,
                            pending_value: false,
                            ..
                        }) => Some(self.frames.len() - 1),
                        Some(Frame {
                            kind: Kind::KeyNewtype(map),
                            count: 0,
                            ..
                        }) => Some(*map),
                        _ => None,
                    };
                    if let Some(map) = target {
                        return self.open_frame(path, Kind::KeyNewtype(map), members);
                    }
                }
                let (kind, opening) = match kind {
                    Compound::Sequence | Compound::Tuple => (Kind::Array, &b"["[..]),
                    Compound::Map => (Kind::Map, &b"{"[..]),
                    Compound::Record => (Kind::Record, &b"{"[..]),
                    Compound::Some => (Kind::Some, &b""[..]),
                    Compound::Newtype => (Kind::Newtype, &b""[..]),
                    Compound::Variant { .. } | Compound::TaggedVariant { .. } => {
                        return Err(self.mapping.mismatch(path, Representation::OtherTag));
                    }
                };
                self.value(path, false)?;
                self.open_frame(path, kind, members)?;
                self.bytes(path, opening)
            }
            Event::End => self.end(path),
        }
    }

    fn end(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        let frame = self
            .frames
            .pop()
            .ok_or_else(|| ModelError::mismatch(path, "open compound"))?;
        let expected = match frame.kind {
            Kind::Some | Kind::Newtype | Kind::KeyNewtype(_) => Some(1),
            _ => frame.expected,
        };
        if let Some(declared) = expected
            && declared != frame.count
        {
            return Err(ModelError::detailed(
                path,
                "complete compound",
                crate::Detail::Count {
                    declared,
                    actual: frame.count,
                },
            ));
        }
        if frame.pending_value {
            return Err(ModelError::mismatch(path, "complete compound"));
        }
        if frame.kind.is_container() {
            self.gap(
                path,
                self.layout.before_close(frame.depth, frame.count == 0),
            )?;
        }
        match frame.kind {
            Kind::Array => self.bytes(path, b"]"),
            Kind::Record | Kind::Map => self.bytes(path, b"}"),
            Kind::Some | Kind::Newtype => Ok(()),
            Kind::KeyNewtype(_) => {
                if let Some(Frame {
                    kind: Kind::KeyNewtype(_),
                    count,
                    ..
                }) = self.frames.last_mut()
                {
                    *count = 1;
                }
                Ok(())
            }
        }
    }

    fn open_frame(
        &mut self,
        path: &ModelPath<'_>,
        kind: Kind,
        expected: Option<usize>,
    ) -> Result<(), ModelError> {
        let depth =
            self.frames.last().map_or(0, |frame| frame.depth) + usize::from(kind.is_container());
        push_resident(
            path,
            &mut self.frames,
            Frame {
                kind,
                depth,
                expected,
                count: 0,
                pending_value: false,
                names: lex::MemberNames::default(),
            },
        )
    }
}

impl<S: Sink + ?Sized> ValueWriter for Compact<'_, S> {
    fn write(&mut self, path: &ModelPath<'_>, event: Event<'_>) -> Result<(), ModelError> {
        self.event(path, event)
    }

    fn finish(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        if self.started && self.frames.is_empty() {
            if self.layout != Layout::Compact {
                self.bytes(path, b"\n")?;
            }
            Ok(())
        } else {
            Err(ModelError::mismatch(path, "complete JSON value"))
        }
    }
}
