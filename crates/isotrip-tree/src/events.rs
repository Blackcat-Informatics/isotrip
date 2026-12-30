// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Registered event traversals for one typed root.
use super::{Error, Registration, refusal, typed::Output};
use isotrip_events::{
    Refusal,
    elements::{Elements, Limits},
    items::ItemCodec,
};
use isotrip_format::{
    Alias, Amounts, Cancellation, Code, Direction, EventBinding, EventRules, Feature, FormatSpec,
    MemberLayout, Plan, Presence, Quantity, Registry, Storage,
};
use isotrip_value::{
    Codec, Decode, Encode, Event, ModelError, ModelErrorKind, ModelPath, ObjectMapping, ReadHint,
    Scalar, ValueReader, ValueWriter,
};
use std::sync::Arc;

/// A single-root structural traversal and the receiver's effective limits.
pub type Binding = Registration<Limits>;

/// The registered definition with the identity `id`, with the full extent that
/// it declares.
/// # Errors
/// Refuse an identity that the embedded catalog does not register and a
/// definition of another model.
pub fn installed(id: &str) -> Result<Binding, Code> {
    let (alias, spec) = isotrip_format::catalog()
        .carriers()
        .find(|(_, spec)| spec.id == id)
        .ok_or(Code::Bind)?;
    let mut limits = Amounts::PORTABLE;
    for quantity in [
        Quantity::Input,
        Quantity::Product,
        Quantity::Depth,
        Quantity::Values,
        Quantity::Scratch,
        Quantity::Work,
    ] {
        limits.set(quantity, usize::MAX);
    }
    Binding::compile(&super::registry(), alias.clone(), Arc::clone(spec), limits)
}

fn failure(plan: &Plan, error: ModelError) -> Error {
    if matches!(
        error.kind(),
        ModelErrorKind::Storage(_) | ModelErrorKind::InputLimit { .. }
    ) || error.is_depth_limit()
        || error.is_reader_limit()
    {
        return Code::Limit.into();
    }
    if let Some((representation, _)) = error.representation()
        && let Some((_, feature)) = super::typed::REPRESENTATIONS
            .iter()
            .find(|(r, _)| *r == representation)
    {
        return refusal(plan, *feature);
    }
    let feature = match isotrip_events::refusal(&error) {
        Some(Refusal::Depth | Refusal::Work) => return Code::Limit.into(),
        Some(Refusal::Optional) => {
            return Error::Excluded(Box::new(plan.pin().clone()), Feature::OptionalValue);
        }
        Some(Refusal::Run) => Feature::CharacterRun,
        Some(Refusal::DocumentType) => Feature::DocumentType,
        Some(Refusal::Tag) => Feature::OtherTag,
        Some(Refusal::Simple) => Feature::SimpleValue,
        None => return Error::Model(error),
    };
    refusal(plan, feature)
}

enum Source<'a, T: ?Sized> {
    Value(&'a T),
    Encoded(&'a [u8]),
}

struct Budget<'a> {
    plan: &'a Plan,
    stop: &'a Cancellation,
    left: Amounts,
    refused: Option<Error>,
}

impl Budget<'_> {
    fn check(&mut self, event: &Event<'_>) -> Result<(), Error> {
        self.stop.check().map_err(|_stop| Code::Cancel)?;
        let bytes = match event {
            Event::Scalar(Scalar::Bytes(data)) => {
                self.plan
                    .feature(Feature::ByteString)
                    .map_err(|_reason| refusal(self.plan, Feature::ByteString))?;
                data.len()
            }
            Event::Scalar(Scalar::Text(text)) | Event::Field(text) => text.len(),
            Event::Begin {
                kind: isotrip_value::Compound::Variant { name, .. },
                ..
            } => name.len(),
            _ => 0,
        };
        for (quantity, count) in [
            (Quantity::Values, 1),
            (Quantity::Work, 1),
            (Quantity::Text, bytes),
            (
                Quantity::Scratch,
                bytes.saturating_add(size_of::<Event<'_>>()),
            ),
        ] {
            self.left.spend(quantity, count).map_err(|_q| Code::Limit)?;
        }
        Ok(())
    }

    fn admit(&mut self, path: &ModelPath<'_>, event: &Event<'_>) -> Result<(), ModelError> {
        self.check(event).map_err(|error| {
            self.refused = Some(error);
            ModelError::mismatch(path, "an admitted model event")
        })
    }

    fn error(&mut self, error: ModelError) -> Error {
        self.refused
            .take()
            .unwrap_or_else(|| failure(self.plan, error))
    }
}

struct Checked<'a, T> {
    inner: T,
    budget: Budget<'a>,
}

impl<'de, T: ValueReader<'de>> ValueReader<'de> for Checked<'_, T> {
    fn read(
        &mut self,
        path: &ModelPath<'_>,
        hint: ReadHint,
    ) -> Result<Option<Event<'de>>, ModelError> {
        let event = self.inner.read(path, hint)?;
        if let Some(value) = &event {
            self.budget.admit(path, value)?;
        }
        Ok(event)
    }
}

impl<T: ValueWriter> ValueWriter for Checked<'_, T> {
    fn write(&mut self, path: &ModelPath<'_>, event: Event<'_>) -> Result<(), ModelError> {
        self.budget.admit(path, &event)?;
        self.inner.write(path, event)
    }
    fn finish(&mut self, path: &ModelPath<'_>) -> Result<(), ModelError> {
        self.inner.finish(path)
    }
}

impl Binding {
    /// Compile the registered directions under local resource ceilings.
    /// # Errors
    /// Reject another model, an invalid layout or a mismatched pin.
    pub fn compile(
        registry: &Registry,
        alias: Alias,
        spec: Arc<FormatSpec>,
        mut limits: Amounts,
    ) -> Result<Self, Code> {
        let Storage::Events(rules) = &spec.storage else {
            return Err(Code::Bind);
        };
        for (q, max) in [
            (Quantity::Input, rules.bytes),
            (Quantity::Product, rules.bytes),
            (Quantity::Depth, rules.depth),
            (Quantity::Values, rules.events),
            (Quantity::Scratch, rules.model_bytes),
        ] {
            limits.set(q, limits[q].min(max as usize));
        }
        let extent = Limits {
            max_depth: limits[Quantity::Depth],
            max_model_bytes: limits[Quantity::Scratch],
        };
        Self::registered(registry, alias, spec, limits, extent)
    }

    fn budget<'a>(
        &'a self,
        direction: Direction,
        stop: &'a Cancellation,
    ) -> Result<Budget<'a>, Error> {
        stop.check().map_err(|_stop| Code::Cancel)?;
        self.plan(direction)?;
        // The reader owns the optional representations, including for output verification.
        let plan = self.plan(Direction::Read)?;
        let left = *self.limits();
        if left[Quantity::Depth] == 0 || left[Quantity::Scratch] == 0 {
            return Err(Code::Limit.into());
        }
        Ok(Budget {
            plan,
            stop,
            left,
            refused: None,
        })
    }

    fn rules(&self) -> Result<&EventBinding, Code> {
        match self.plan(Direction::Read)?.storage() {
            Storage::Events(rules) => Ok(rules),
            _ => Err(Code::Bind),
        }
    }

    fn elements<'a>(
        &self,
        layout: &'a [isotrip_events::elements::Element],
    ) -> Result<Elements<'a>, Code> {
        let runs = self
            .plan(Direction::Read)?
            .feature(Feature::CharacterRun)
            .is_ok();
        Ok(Elements::new(layout, self.extent)
            .character_runs(runs)
            .comparisons(self.limits()[Quantity::Work]))
    }

    fn items(&self, presence: Presence) -> ItemCodec {
        ItemCodec::new(self.extent.max_depth, self.extent.max_model_bytes, presence)
    }

    fn mapping(&self) -> Result<(ObjectMapping, usize, u64), Code> {
        let plan = self.plan(Direction::Read)?;
        let mut mapping = ObjectMapping::default();
        for (kind, feature) in super::typed::REPRESENTATIONS {
            if plan.feature(feature) == Err(Code::Excluded) {
                mapping.exclude(kind);
            }
        }
        let values = u64::try_from(self.limits()[Quantity::Values]).unwrap_or(u64::MAX);
        Ok((mapping, self.extent.max_depth, values))
    }

    fn write_members<T: Encode + ?Sized>(
        &self,
        layout: MemberLayout,
        source: &Source<'_, T>,
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        let (mapping, depth, values) = self.mapping()?;
        match layout {
            MemberLayout::Compact => self.write_with(&mapping.codec(depth, values), source, stop),
            MemberLayout::Lines { indent, levels } => {
                self.write_with(&mapping.lines(depth, values, indent, levels), source, stop)
            }
        }
    }

    /// Decode a complete application value. Input-backed fields borrow only the source.
    /// # Errors
    /// Refuse malformed, excluded or trailing input, missing operations, cancellation and exhausted limits.
    pub fn decode<'de, T: Decode<'de>>(
        &self,
        bytes: &'de [u8],
        stop: &Cancellation,
    ) -> Result<T, Error> {
        match &self.rules()?.rules {
            EventRules::Items(presence) => self.decode_with(&self.items(*presence), bytes, stop),
            EventRules::Elements(layout) => self.decode_with(&self.elements(layout)?, bytes, stop),
            EventRules::Members(_) => {
                let (mapping, depth, values) = self.mapping()?;
                self.decode_with(&mapping.codec(depth, values), bytes, stop)
            }
        }
    }

    fn decode_with<'de, T: Decode<'de>>(
        &self,
        codec: &impl Codec,
        bytes: &'de [u8],
        stop: &Cancellation,
    ) -> Result<T, Error> {
        // Check the entire source, including values a typed receiver skips.
        self.visit(codec, bytes, None, stop)?;
        let path = ModelPath::root();
        let budget = self.input(bytes, stop)?;
        let inner = codec.reader(bytes).map_err(|e| failure(budget.plan, e))?;
        let mut reader = Checked { inner, budget };
        let value = T::decode(&path, &mut reader).map_err(|e| reader.budget.error(e))?;
        if reader
            .read(&path, ReadHint::Any)
            .map_err(|e| reader.budget.error(e))?
            .is_some()
        {
            return Err(Code::Type.into());
        }
        stop.check().map_err(|_stop| Code::Cancel)?;
        Ok(value)
    }

    /// Encode and reopen a typed value under the same declaration.
    /// # Errors
    /// Reject unavailable or excluded representations, limits, cancellation and invalid output.
    pub fn encode(
        &self,
        value: &(impl Encode + ?Sized),
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        match &self.rules()?.rules {
            EventRules::Items(presence) => {
                self.write_with(&self.items(*presence), &Source::Value(value), stop)
            }
            EventRules::Elements(layout) => {
                self.write_with(&self.elements(layout)?, &Source::Value(value), stop)
            }
            EventRules::Members(layout) => self.write_members(*layout, &Source::Value(value), stop),
        }
    }

    /// Re-emit one complete event sequence, preserving values and discarding presentation.
    /// # Errors
    /// Refuse unavailable traversals, malformed data, excluded features, limits and cancellation.
    pub fn rewrite(&self, bytes: &[u8], stop: &Cancellation) -> Result<Vec<u8>, Error> {
        match &self.rules()?.rules {
            EventRules::Items(presence) => {
                self.write_with(&self.items(*presence), &Source::<()>::Encoded(bytes), stop)
            }
            EventRules::Elements(layout) => {
                self.write_with(&self.elements(layout)?, &Source::<()>::Encoded(bytes), stop)
            }
            EventRules::Members(layout) => {
                self.write_members(*layout, &Source::<()>::Encoded(bytes), stop)
            }
        }
    }

    fn write_with<T: Encode + ?Sized>(
        &self,
        codec: &impl Codec,
        source: &Source<'_, T>,
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        let budget = self.budget(Direction::Write, stop)?;
        let mut out = Output {
            bytes: Vec::new(),
            limit: self.limits()[Quantity::Product],
            exceeded: false,
        };
        let result = {
            let inner = codec
                .writer(&mut out)
                .map_err(|e| failure(budget.plan, e))?;
            let mut writer = Checked { inner, budget };
            let path = ModelPath::root();
            let written = match source {
                Source::Value(value) => value
                    .encode(&path, &mut writer)
                    .map_err(|e| writer.budget.error(e)),
                Source::Encoded(bytes) => self.visit(codec, bytes, Some(&mut writer.inner), stop),
            };
            written.and_then(|()| writer.finish(&path).map_err(|e| writer.budget.error(e)))
        };
        if out.exceeded {
            return Err(Code::Limit.into());
        }
        result?;
        self.visit(codec, &out.bytes, None, stop)?;
        Ok(out.bytes)
    }

    fn input<'a>(&'a self, bytes: &[u8], stop: &'a Cancellation) -> Result<Budget<'a>, Error> {
        let mut budget = self.budget(Direction::Read, stop)?;
        if bytes.is_empty() {
            return Err(Code::Type.into());
        }
        for quantity in [Quantity::Input, Quantity::Work] {
            budget
                .left
                .spend(quantity, bytes.len())
                .map_err(|_q| Code::Limit)?;
        }
        Ok(budget)
    }

    fn visit(
        &self,
        codec: &impl Codec,
        bytes: &[u8],
        mut output: Option<&mut dyn ValueWriter>,
        stop: &Cancellation,
    ) -> Result<(), Error> {
        let mut budget = self.input(bytes, stop)?;
        let path = ModelPath::root();
        let mut reader = codec.reader(bytes).map_err(|e| failure(budget.plan, e))?;
        while let Some(event) = reader
            .read(&path, ReadHint::Any)
            .map_err(|e| failure(budget.plan, e))?
        {
            budget.check(&event)?;
            if let Some(writer) = output.as_deref_mut() {
                writer
                    .write(&path, event)
                    .map_err(|e| failure(budget.plan, e))?;
            }
        }
        stop.check().map_err(|_stop| Code::Cancel.into())
    }
}
