// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed CBOR through the Lex reader and deterministic encoding primitives.
//!
//! Integers use the ordinary CBOR integer heads when possible and RFC 8949
//! bignum tags 2 and 3 otherwise. Other tags and unmodeled simple values are
//! refused. Text and bytes retain their distinct types, and definite strings
//! borrow the input. Typed keys use their own CBOR representations. Records
//! have text field names. Options use an array of zero or one element, unit
//! uses null, and newtypes are transparent. Enums use the external
//! representation of [`ExternalEnumWriter`]: a unit variant is its name as a
//! text string, and any other variant is a one-entry map from the variant name
//! to the payload.

use crate::operation::items::diagnostic;
use purrdf_lex::allocation::{Ceiling, Memory};

use crate::operation::items::{
    self as syntax, Atom, BorrowedChildren, BorrowedEntries, BorrowedItem, CompoundIndex,
    MemberNames, NameError, ProjectionError, ProjectionKind, Token, lex,
};
use isotrip_value::{
    Codec, Compound, DocumentAccount, DocumentStorage, Event, ExternalEnumReader,
    ExternalEnumWriter, ModelError, ModelPath, ReadHint, Scalar, Shape, Sink, TextBounds,
    ValueReader, ValueWriter,
};

/// How an optional application value is stored in a typed item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, isotrip_value::Model)]
pub enum Presence {
    /// Use an empty array for absence and one member for presence.
    Array,
    /// Accept only concrete values. Optional projections are unavailable.
    Required,
}

/// CBOR adapter with a presence rule and storage and nesting bounds.
#[derive(Clone, Copy, Debug)]
pub struct ItemCodec<'a> {
    max_model_bytes: usize,
    presence: Presence,
    limits: lex::Limits,
    bounds: TextBounds<'a>,
}

impl<'a> ItemCodec<'a> {
    /// Select the presence rule and bound nesting, counting the root as one level.
    /// Limit the storage for indexing, frame stacks and staged output in bytes.
    #[must_use]
    pub const fn new(max_depth: usize, max_model_bytes: usize, presence: Presence) -> Self {
        Self {
            max_model_bytes,
            presence,
            limits: lex::Limits { max_depth },
            bounds: TextBounds::UNBOUNDED,
        }
    }

    /// Give these bounds of the host to each decoder that computes from a text.
    #[must_use]
    pub const fn with_bounds(mut self, bounds: TextBounds<'a>) -> Self {
        self.bounds = bounds;
        self
    }
}

impl Codec for ItemCodec<'_> {
    type Reader<'codec, 'de>
        = Reader<'codec, 'de>
    where
        Self: 'codec;
    type Writer<'codec, 'out, S: Sink + ?Sized + 'out>
        = Writer<'out, S>
    where
        Self: 'codec;

    fn reader<'de>(&self, input: &'de [u8]) -> Result<Reader<'_, 'de>, ModelError> {
        let mut account = DocumentAccount::new(Ceiling(self.max_model_bytes));
        account
            .document_memory(|memory| {
                memory.add_bytes(syntax::index_bytes(input, self.limits.max_depth))
            })
            .map_err(|cause| ModelError::storage(&ModelPath::root(), cause))?;
        Ok(Reader {
            codec: self,
            events: ExternalEnumReader::new(Items {
                input,
                limits: self.limits,
                at: 0,
                index: None,
                frames: Vec::new(),
                pending: None,
                account,
            }),
        })
    }

    fn writer<'out, S: Sink + ?Sized + 'out>(
        &self,
        sink: &'out mut S,
    ) -> Result<Writer<'out, S>, ModelError> {
        Ok(Writer {
            presence: self.presence,
            events: ExternalEnumWriter::new(Definite {
                sink,
                maximum_depth: self.limits.max_depth,
                depth: 0,
                frames: Vec::new(),
                pieces: Vec::new(),
                arena: Vec::new(),
                wrote_root: false,
                account: DocumentAccount::new(Ceiling(self.max_model_bytes)),
            }),
        })
    }
}

enum InputFrame<'de> {
    Array(BorrowedChildren<'de>),
    Record(BorrowedEntries<'de>, MemberNames<'de, 4>),
    Map(BorrowedEntries<'de>, Option<BorrowedItem<'de>>),
    Wrapper,
}

/// Source-backed typed CBOR event reader.
pub struct Reader<'codec, 'de> {
    codec: &'codec ItemCodec<'codec>,
    events: ExternalEnumReader<Items<'de>>,
}

purrdf_hash::debug_non_exhaustive!(Reader<'_, '_> { events });

impl<'de> ValueReader<'de> for Reader<'_, 'de> {
    fn read(
        &mut self,
        path: &ModelPath<'_>,
        hint: ReadHint,
    ) -> Result<Option<Event<'de>>, ModelError> {
        if self.codec.presence == Presence::Required
            && matches!(hint.shape(), Some(Shape::Option(_)))
        {
            return Err(ModelError::malformed(
                path,
                "a concrete item type",
                crate::Refusal::Optional,
            ));
        }
        self.events.read(path, hint)
    }

    fn bounds(&self) -> TextBounds<'_> {
        self.codec.bounds
    }
}

struct Items<'de> {
    input: &'de [u8],
    limits: lex::Limits,
    at: usize,
    index: Option<CompoundIndex<'de>>,
    frames: Vec<InputFrame<'de>>,
    pending: Option<BorrowedItem<'de>>,
    account: DocumentAccount<Ceiling>,
}

impl DocumentStorage for Items<'_> {
    type Admission = Ceiling;

    fn document_memory<T, E>(
        &mut self,
        body: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<T, E>,
    ) -> Result<T, E> {
        self.account.document_memory(body)
    }
}

purrdf_hash::debug_non_exhaustive!(Items<'_> { limits, at });

impl<'de> Items<'de> {
    fn refuse(
        &self,
        path: &ModelPath<'_>,
        raw: BorrowedItem<'_>,
        kind: ProjectionKind,
    ) -> ModelError {
        let at = syntax::offset(self.input, raw);
        ModelError::malformed(
            path,
            diagnostic::REPRESENTABLE_MODEL_ITEM,
            ProjectionError { at, kind },
        )
    }

    fn push(&mut self, path: &ModelPath<'_>, frame: InputFrame<'de>) -> Result<(), ModelError> {
        self.account
            .document_memory(|memory| memory.push(&mut self.frames, frame))
            .map_err(|cause| ModelError::storage(path, cause))
    }

    #[cold]
    fn wide_integer(&mut self, path: &ModelPath<'_>, raw: BorrowedItem<'_>) -> ModelError {
        let mut encoded = Vec::new();
        if let Err(cause) = self
            .account
            .document_memory(|memory| memory.reserve(&mut encoded, raw.encoded().len()))
        {
            return ModelError::storage(path, cause);
        }
        encoded.extend_from_slice(raw.encoded());
        self.refuse(path, raw, ProjectionKind::WideInteger(encoded))
    }

    fn word(
        &self,
        path: &ModelPath<'_>,
        raw: BorrowedItem<'_>,
        negative: bool,
        argument: u128,
        shape: Option<Shape>,
    ) -> Result<Scalar<'de>, ModelError> {
        let range = |cause| {
            self.refuse(
                path,
                raw,
                ProjectionKind::IntegerRange {
                    negative,
                    argument,
                    cause,
                },
            )
        };
        if matches!(shape, Some(Shape::Unsigned(_))) && negative {
            return Err(range(None));
        }
        if negative || matches!(shape, Some(Shape::Signed(_))) {
            let value = i128::try_from(argument).map_err(|cause| range(Some(cause)))?;
            return Ok(Scalar::Signed(if negative { !value } else { value }));
        }
        Ok(Scalar::Unsigned(argument))
    }

    fn scalar(
        &mut self,
        path: &ModelPath<'_>,
        item: BorrowedItem<'de>,
        shape: Option<Shape>,
    ) -> Result<Scalar<'de>, ModelError> {
        let fault = |cause| ModelError::malformed(path, diagnostic::STRING, cause);
        if matches!(shape, Some(Shape::Temporal(_))) {
            return Err(ModelError::mismatch(path, diagnostic::SCALAR)
                .unsupported(isotrip_value::Representation::Temporal));
        }
        match syntax::atom(item) {
            Atom::Number { negative, argument } => self.word(path, item, negative, argument, shape),
            Atom::Invalid(raw, cause) => Err(self.refuse(path, raw, cause)),
            Atom::Overflow => Err(self.wide_integer(path, item)),
            Atom::Text => {
                let text = item
                    .text()
                    .map_err(fault)?
                    .ok_or_else(|| ModelError::mismatch(path, diagnostic::TEXT))?;
                if matches!(shape, Some(Shape::Char)) {
                    let mut chars = text.chars();
                    return match (chars.next(), chars.next()) {
                        (Some(value), None) => Ok(Scalar::Char(value)),
                        _ => Err(ModelError::mismatch(path, "one Unicode scalar")),
                    };
                }
                Ok(Scalar::Text(text))
            }
            Atom::Bytes => item
                .bytes()
                .map_err(fault)?
                .map(Scalar::Bytes)
                .ok_or_else(|| ModelError::mismatch(path, diagnostic::BYTES)),
            Atom::Float(value, bits) => {
                if matches!(shape, Some(Shape::Float32)) {
                    return value
                        .exact_float32()
                        .map(Scalar::Float32)
                        .ok_or_else(|| self.refuse(path, item, ProjectionKind::FloatRange(bits)));
                }
                Ok(Scalar::Float64(f64::from_bits(bits)))
            }
            Atom::Boolean(value) => Ok(Scalar::Bool(value)),
            Atom::Null => Ok(Scalar::Unit),
            Atom::Container => Err(ModelError::mismatch(path, diagnostic::SCALAR)),
        }
    }

    fn record_key(
        &mut self,
        path: &ModelPath<'_>,
        raw: BorrowedItem<'de>,
    ) -> Result<Event<'de>, ModelError> {
        let text = raw
            .text()
            .map_err(|cause| ModelError::malformed(path, diagnostic::FIELD_NAME, cause))?
            .ok_or_else(|| ModelError::mismatch(path, diagnostic::TEXT_FIELD_NAME))?;
        let at = path.key(&text);
        let Some(InputFrame::Record(_, fields)) = self.frames.last_mut() else {
            return Err(ModelError::mismatch(path, diagnostic::RECORD_FRAME));
        };
        let offset = syntax::offset(self.input, raw);
        self.account
            .document_memory(|memory| fields.remember(&text, offset, memory))
            .map_err(|error| match error.kind() {
                NameError::DuplicateMember => self.refuse(&at, raw, ProjectionKind::DuplicateField),
                NameError::Storage(cause) => ModelError::storage(&at, cause),
                _ => ModelError::malformed(&at, diagnostic::FIELD_NAME, error),
            })?;
        Ok(Event::Field(text))
    }

    #[expect(
        clippy::expect_used,
        reason = "Invariant: every projected item belongs to the root index."
    )]
    fn item(
        &mut self,
        path: &ModelPath<'_>,
        raw: BorrowedItem<'de>,
        hint: ReadHint,
    ) -> Result<Event<'de>, ModelError> {
        if matches!(hint, ReadHint::PassOver) {
            return self.pass_over(path, raw);
        }
        let shape = hint.shape();
        if matches!(shape, Some(Shape::Newtype(_) | Shape::MappedNewtype(_))) {
            self.push(path, InputFrame::Wrapper)?;
            self.pending = Some(raw);
            return Ok(Event::Begin {
                kind: Compound::Newtype,
                members: Some(1),
            });
        }
        if let Some(mut array) = raw.array() {
            let kind = match shape {
                Some(Shape::Option(_)) => {
                    let fault = |cause| ModelError::malformed(path, diagnostic::OPTION, cause);
                    let index = self
                        .index
                        .as_ref()
                        .expect("every projected item belongs to the root index");
                    let Some(child) = index.next_child(&mut array).transpose().map_err(fault)?
                    else {
                        return Ok(Event::Scalar(Scalar::None));
                    };
                    if index
                        .next_child(&mut array)
                        .transpose()
                        .map_err(fault)?
                        .is_some()
                    {
                        return Err(self.refuse(path, raw, ProjectionKind::OptionArity));
                    }
                    self.push(path, InputFrame::Wrapper)?;
                    self.pending = Some(child);
                    return Ok(Event::Begin {
                        kind: Compound::Some,
                        members: Some(1),
                    });
                }
                Some(Shape::Tuple(_) | Shape::MappedTuple(_)) => Compound::Tuple,
                _ => Compound::Sequence,
            };
            self.push(path, InputFrame::Array(array))?;
            return Ok(Event::Begin {
                kind,
                members: None,
            });
        }
        if let Some(entries) = raw.map() {
            let (frame, kind) =
                if matches!(hint, ReadHint::Any) || matches!(shape, Some(Shape::Map { .. })) {
                    (InputFrame::Map(entries, None), Compound::Map)
                } else {
                    (
                        InputFrame::Record(entries, MemberNames::default()),
                        Compound::Record,
                    )
                };
            self.push(path, frame)?;
            return Ok(Event::Begin {
                kind,
                members: None,
            });
        }
        self.scalar(path, raw, shape).map(Event::Scalar)
    }

    /// Report a well-formed item that no model reads: a tag reads as its
    /// content, a map as a map with keys of any kind, and a scalar without
    /// a model reading as [`Scalar::Unit`]. Text must still be valid UTF-8.
    /// A run of tags costs no stack, whatever the bound on nesting.
    fn pass_over(
        &mut self,
        path: &ModelPath<'_>,
        mut raw: BorrowedItem<'de>,
    ) -> Result<Event<'de>, ModelError> {
        while let Some((_, content)) = raw.tag() {
            raw = content;
        }
        let (frame, kind) = if let Some(array) = raw.array() {
            (InputFrame::Array(array), Compound::Sequence)
        } else if let Some(entries) = raw.map() {
            (InputFrame::Map(entries, None), Compound::Map)
        } else {
            return Ok(Event::Scalar(if syntax::is_string(raw) {
                self.scalar(path, raw, None)?
            } else {
                Scalar::Unit
            }));
        };
        self.push(path, frame)?;
        Ok(Event::Begin {
            kind,
            members: None,
        })
    }
}

impl<'de> ValueReader<'de> for Items<'de> {
    #[expect(
        clippy::expect_used,
        reason = "Invariant: open frames belong to the root index."
    )]
    fn read(
        &mut self,
        path: &ModelPath<'_>,
        hint: ReadHint,
    ) -> Result<Option<Event<'de>>, ModelError> {
        let fault = |cause| ModelError::malformed(path, diagnostic::VALUE, cause);
        if let Some(item) = self.pending.take() {
            return self.item(path, item, hint).map(Some);
        }
        if self.frames.is_empty() {
            if self.at == self.input.len() {
                return Ok(None);
            }
            if self.at != 0 {
                return Err(ModelError::trailing_input(path));
            }
            let index = CompoundIndex::prefix(self.input, self.limits).map_err(fault)?;
            let item = index.item();
            self.at = item.encoded().len();
            self.index = Some(index);
            return self.item(path, item, hint).map(Some);
        }
        let index = self
            .index
            .as_ref()
            .expect("open frames belong to the root index");
        match self.frames.last_mut() {
            Some(InputFrame::Array(children)) => {
                if let Some(item) = index.next_child(children).transpose().map_err(fault)? {
                    return self.item(path, item, hint).map(Some);
                }
            }
            Some(InputFrame::Record(entries, _)) => {
                if let Some((key, value)) = index.next_entry(entries).transpose().map_err(fault)? {
                    self.pending = Some(value);
                    return self.record_key(path, key).map(Some);
                }
            }
            Some(InputFrame::Map(entries, next_value)) => {
                if let Some(value) = next_value.take() {
                    return self.item(path, value, hint).map(Some);
                }
                if let Some((key, value)) = index.next_entry(entries).transpose().map_err(fault)? {
                    *next_value = Some(value);
                    return self.item(path, key, hint).map(Some);
                }
            }
            Some(InputFrame::Wrapper) | None => {}
        }
        if let Some(InputFrame::Record(_, fields)) = self.frames.pop() {
            let bytes = fields.table_storage_bytes();
            drop(fields);
            self.account
                .document_memory(|memory| memory.release_bytes(bytes))
                .map_err(|cause| ModelError::storage(path, cause))?;
        }
        Ok(Some(Event::End))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Array,
    Record,
    Map,
    Some,
    Newtype,
}

impl Kind {
    const fn uses_wire_depth(self) -> bool {
        !matches!(self, Self::Newtype)
    }
}

struct OutputFrame {
    kind: Kind,
    expected: Option<usize>,
    parts: Vec<Part>,
}

/// An encoded item whose arena ranges are linked in wire order.
#[derive(Clone, Copy)]
struct Part {
    first: usize,
    last: usize,
}

struct Piece {
    bytes: std::ops::Range<usize>,
    next: Option<usize>,
}

/// Definite-length writer with bytewise deterministic key ordering.
pub struct Writer<'out, S: ?Sized> {
    presence: Presence,
    events: ExternalEnumWriter<Definite<'out, S>>,
}

purrdf_hash::debug_non_exhaustive!(['out, S: ?Sized] Writer<'out, S> { events });

impl<S: Sink + ?Sized> ValueWriter for Writer<'_, S> {
    fn write(&mut self, path: &ModelPath<'_>, event: Event<'_>) -> Result<(), ModelError> {
        if self.presence == Presence::Required
            && matches!(
                event,
                Event::Scalar(Scalar::None)
                    | Event::Begin {
                        kind: Compound::Some,
                        ..
                    }
            )
        {
            return Err(ModelError::malformed(
                path,
                "a concrete item value",
                crate::Refusal::Optional,
            ));
        }
        self.events.write(path, event)
    }

    fn finish(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        self.events.finish(path)
    }
}

struct Definite<'out, S: ?Sized> {
    sink: &'out mut S,
    maximum_depth: usize,
    depth: usize,
    frames: Vec<OutputFrame>,
    pieces: Vec<Piece>,
    arena: Vec<u8>,
    wrote_root: bool,
    account: DocumentAccount<Ceiling>,
}

impl<S: ?Sized> DocumentStorage for Definite<'_, S> {
    type Admission = Ceiling;

    fn document_memory<T, E>(
        &mut self,
        body: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<T, E>,
    ) -> Result<T, E> {
        self.account.document_memory(body)
    }
}

purrdf_hash::debug_non_exhaustive!(['out, S: ?Sized] Definite<'out, S> { depth, maximum_depth });

impl<S: Sink + ?Sized> Definite<'_, S> {
    fn check_depth(&self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        if self.depth == self.maximum_depth {
            return Err(ModelError::depth(
                path,
                diagnostic::VALUE_WITHIN_THE_NESTING_LIMIT,
                self.maximum_depth,
                self.depth as u128 + 1,
            ));
        }
        Ok(())
    }

    fn append(&mut self, path: &ModelPath<'_>, token: Token<'_>) -> Result<(), ModelError> {
        self.account
            .document_memory(|memory| token.append(memory, &mut self.arena))
            .map_err(|cause| ModelError::storage(path, cause))
    }

    fn value(&mut self, path: &ModelPath<'_>, part: Part, field: bool) -> Result<(), ModelError> {
        if let Some(parent) = self.frames.last_mut() {
            if field != (parent.kind == Kind::Record && parent.parts.len().is_multiple_of(2)) {
                return Err(ModelError::mismatch(
                    path,
                    diagnostic::RECORD_FIELD_FOLLOWED_BY_A_VALUE,
                ));
            }
            return self
                .account
                .document_memory(|memory| memory.push(&mut parent.parts, part))
                .map_err(|cause| ModelError::storage(path, cause));
        }
        if field || self.wrote_root {
            return Err(ModelError::mismatch(path, diagnostic::ONE_ROOT_VALUE));
        }
        let mut current = part.first;
        loop {
            let piece = &self.pieces[current];
            self.sink
                .write_all_bytes(&self.arena[piece.bytes.clone()])
                .map_err(|cause| ModelError::sink(path, cause))?;
            if current == part.last {
                break;
            }
            current = piece
                .next
                .ok_or_else(|| ModelError::mismatch(path, diagnostic::COMPLETE_VALUE))?;
        }
        self.wrote_root = true;
        Ok(())
    }

    fn piece(&mut self, path: &ModelPath<'_>, start: usize) -> Result<Part, ModelError> {
        let id = self.pieces.len();
        let bytes = start..self.arena.len();
        self.account
            .document_memory(|memory| memory.push(&mut self.pieces, Piece { bytes, next: None }))
            .map_err(|cause| ModelError::storage(path, cause))?;
        Ok(Part {
            first: id,
            last: id,
        })
    }

    fn chunks(&self, part: Part) -> impl Iterator<Item = &[u8]> {
        let mut next = Some(part.first);
        std::iter::from_fn(move || {
            let id = next?;
            let piece = &self.pieces[id];
            next = if id == part.last { None } else { piece.next };
            Some(&self.arena[piece.bytes.clone()])
        })
    }

    fn joined(
        &mut self,
        path: &ModelPath<'_>,
        prefix: usize,
        children: Vec<Part>,
    ) -> Result<Part, ModelError> {
        let mut part = self.piece(path, prefix)?;
        for child in &children {
            self.pieces[part.last].next = Some(child.first);
            part.last = child.last;
        }
        self.account
            .document_memory(|memory| memory.release_vec(children))
            .map_err(|cause| ModelError::storage(path, cause))?;
        Ok(part)
    }

    fn scalar(&mut self, path: &ModelPath<'_>, value: &Scalar<'_>) -> Result<(), ModelError> {
        self.check_depth(path)?;
        let start = self.arena.len();
        let mut character = [0; 4];
        let token = match value {
            Scalar::Bool(value) => Token::Boolean(*value),
            Scalar::Unit => Token::Null,
            Scalar::None => Token::Array(0),
            Scalar::Unsigned(value) => Token::Number(false, *value),
            Scalar::Signed(value) => {
                let negative = *value < 0;
                Token::Number(
                    negative,
                    if negative { !*value } else { *value }.unsigned_abs(),
                )
            }
            Scalar::Text(text) => Token::Text(text),
            Scalar::Char(ch) => Token::Text(ch.encode_utf8(&mut character)),
            Scalar::Bytes(value) => Token::Bytes(value),
            Scalar::Temporal { .. } => {
                return Err(ModelError::mismatch(
                    path,
                    diagnostic::EXPLICIT_REPRESENTATION_FOR_TEMPORAL_VALUES,
                )
                .unsupported(isotrip_value::Representation::Temporal));
            }
            Scalar::Float32(value) => Token::Float32(*value),
            Scalar::Float64(value) => Token::Float64(*value),
            _ => return Err(ModelError::mismatch(path, "a supported item scalar")),
        };
        if token.levels() > self.maximum_depth - self.depth {
            return Err(ModelError::depth(
                path,
                diagnostic::VALUE_WITHIN_THE_NESTING_LIMIT,
                self.maximum_depth,
                self.depth as u128 + token.levels() as u128,
            ));
        }
        self.append(path, token)?;
        let part = self.piece(path, start)?;
        self.value(path, part, false)
    }

    fn compound(&mut self, path: &ModelPath<'_>, mut frame: OutputFrame) -> Result<(), ModelError> {
        if frame.kind.uses_wire_depth() {
            self.depth -= 1;
        }
        let start = self.arena.len();
        match frame.kind {
            Kind::Array | Kind::Some => {
                let count = frame.parts.len();
                verify_members(
                    path,
                    count,
                    if frame.kind == Kind::Some {
                        Some(1)
                    } else {
                        frame.expected
                    },
                )?;
                self.append(path, Token::Array(count))?;
            }
            Kind::Map | Kind::Record => {
                let (pairs, dangling) = frame.parts.as_chunks_mut::<2>();
                if !dangling.is_empty() {
                    return Err(ModelError::mismatch(
                        path,
                        diagnostic::MAP_KEY_FOLLOWED_BY_A_VALUE,
                    ));
                }
                verify_members(path, pairs.len(), frame.expected)?;
                let compare = |a: &[Part; 2], b: &[Part; 2]| {
                    self.chunks(a[0]).flatten().cmp(self.chunks(b[0]).flatten())
                };
                // Equal keys are refused, so order among equal entries never reaches the sink.
                pairs.sort_unstable_by(compare);
                if pairs
                    .windows(2)
                    .any(|pair| compare(&pair[0], &pair[1]).is_eq())
                {
                    return Err(ModelError::mismatch(path, diagnostic::DISTINCT_MAP_KEYS));
                }
                self.append(path, Token::Map(pairs.len()))?;
            }
            Kind::Newtype => {
                verify_members(path, frame.parts.len(), Some(1))?;
                let body = frame
                    .parts
                    .pop()
                    .ok_or_else(|| ModelError::mismatch(path, diagnostic::ONE_NEWTYPE_MEMBER))?;
                self.account
                    .document_memory(|memory| memory.release_vec(frame.parts))
                    .map_err(|cause| ModelError::storage(path, cause))?;
                return self.value(path, body, false);
            }
        }
        let part = self.joined(path, start, frame.parts)?;
        self.value(path, part, false)
    }
}

fn verify_members(
    path: &ModelPath<'_>,
    count: usize,
    expected: Option<usize>,
) -> Result<(), ModelError> {
    ModelError::check_count(path, diagnostic::COMPLETE_COMPOUND, expected, count)
}

impl<S: Sink + ?Sized> ValueWriter for Definite<'_, S> {
    fn write(&mut self, path: &ModelPath<'_>, event: Event<'_>) -> Result<(), ModelError> {
        match event {
            Event::Scalar(value) => self.scalar(path, &value),
            Event::Field(name) => {
                let start = self.arena.len();
                self.append(path, Token::Text(&name))?;
                let part = self.piece(path, start)?;
                self.value(path, part, true)
            }
            Event::Begin { kind, members } => {
                let kind = match kind {
                    Compound::Sequence | Compound::Tuple => Kind::Array,
                    Compound::Map => Kind::Map,
                    Compound::Record => Kind::Record,
                    Compound::Some => Kind::Some,
                    Compound::Newtype => Kind::Newtype,
                    Compound::Variant { .. } | Compound::TaggedVariant { .. } => {
                        return Err(ModelError::mismatch(path, "external enum representation")
                            .unsupported(isotrip_value::Representation::OtherTag));
                    }
                    _ => return Err(ModelError::mismatch(path, "a supported compound item")),
                };
                if kind.uses_wire_depth() {
                    self.check_depth(path)?;
                    self.depth += 1;
                }
                self.account
                    .document_memory(|memory| {
                        memory.push(
                            &mut self.frames,
                            OutputFrame {
                                kind,
                                expected: members,
                                parts: Vec::new(),
                            },
                        )
                    })
                    .map_err(|cause| ModelError::storage(path, cause))
            }
            Event::End => {
                let frame = self
                    .frames
                    .pop()
                    .ok_or_else(|| ModelError::mismatch(path, diagnostic::OPEN_COMPOUND))?;
                self.compound(path, frame)
            }
            _ => Err(ModelError::mismatch(path, "a supported item event")),
        }
    }

    fn finish(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        if self.wrote_root && self.frames.is_empty() {
            Ok(())
        } else {
            Err(ModelError::mismatch(path, diagnostic::COMPLETE_VALUE))
        }
    }
}

pub(super) fn refusal(cause: &(dyn std::error::Error + 'static)) -> Option<super::Refusal> {
    use super::Refusal;
    if let Some(error) = cause.downcast_ref::<lex::DecodeError>()
        && matches!(error.kind(), lex::DecodeErrorKind::Depth { .. })
    {
        return Some(Refusal::Depth);
    }
    match cause.downcast_ref::<ProjectionError>()?.kind {
        ProjectionKind::Tag(_) => Some(Refusal::Tag),
        ProjectionKind::Simple(_) => Some(Refusal::Simple),
        _ => None,
    }
}
