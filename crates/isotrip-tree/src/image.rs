// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Direct reads and writes of the fields that a selected definition places.
use super::{Code, Error, Registration, refusal};
use isotrip_core::Cancellation;
use isotrip_format::{
    Alias, Amounts, Direction, Feature, FormatSpec, ImageBinding, Quantity, Registry, Storage,
};
use isotrip_value::layout::{
    AccessError, Epoch, FieldRef, Layout, LayoutError, RelayoutReport, SharedLayout, StateImage,
    Value,
};
use std::sync::Arc;

/// The compiled layout of one definition and the receiver's effective limits.
pub type Binding = Registration<SharedLayout>;

const fn declared(error: &LayoutError) -> Code {
    match error {
        LayoutError::OverlapCheckTooCostly { .. }
        | LayoutError::Storage(_)
        | LayoutError::Shared(_) => Code::Limit,
        _ => Code::Schema,
    }
}

const fn accessed(error: &AccessError) -> Code {
    match error {
        AccessError::Storage(_) | AccessError::Shared(_) => Code::Limit,
        _ => Code::Type,
    }
}

impl Binding {
    /// Compile the layout under the registered directions. The `Work` ceiling
    /// bounds the whole proof that no two fields share a bit.
    /// # Errors
    /// Reject another model, an invalid layout, an image above the input or
    /// product ceiling and a proof above the work ceiling.
    pub fn compile(
        registry: &Registry,
        alias: Alias,
        spec: Arc<FormatSpec>,
        limits: Amounts,
    ) -> Result<Self, Code> {
        let Storage::Image(declaration) = &spec.storage else {
            return Err(Code::Bind);
        };
        let ceiling = limits[Quantity::Input].min(limits[Quantity::Product]);
        if declaration.layout.physical.size > ceiling as u64 {
            return Err(Code::Limit);
        }
        let checks = limits[Quantity::Work] as u64;
        let layout = Layout::compile_shared(declaration.layout.clone(), checks)
            .map_err(|error| declared(&error))?;
        Self::registered(registry, alias, spec, limits, layout)
    }

    /// The declaration of the layout and of its RDF terms.
    /// # Errors
    /// Refuse a withdrawn reader.
    pub fn declaration(&self) -> Result<&ImageBinding, Code> {
        match self.plan(Direction::Read)?.storage() {
            Storage::Image(declaration) => Ok(declaration),
            _ => Err(Code::Bind),
        }
    }

    /// The field with a declared name.
    /// # Errors
    /// Refuse a name that the layout does not declare.
    pub fn field(&self, name: &str) -> Result<FieldRef, Error> {
        let fields = &self.declaration()?.layout.schema.fields;
        let field = fields
            .iter()
            .find(|field| field.name == name)
            .ok_or(Error::Selection)?;
        self.extent
            .field(field.id)
            .map_err(|_unknown| Error::Selection)
    }

    /// Admit the bytes of a canonical image.
    /// # Errors
    /// Refuse a withdrawn reader, another size, set padding, stored codes or
    /// references that the layout does not admit, and an absent element that
    /// the definition excludes.
    pub fn open<B: AsRef<[u8]>>(
        &self,
        bytes: B,
        epoch: Epoch,
        stop: &Cancellation,
    ) -> Result<StateImage<B>, Error> {
        let image = self.draft(bytes, epoch, stop)?;
        self.present(&image, stop)?;
        Ok(image)
    }

    /// Admit the bytes of an image that the caller completes. The caller ends
    /// its writes with [`Self::present`].
    /// # Errors
    /// Refuse what [`Self::open`] refuses, except an absent element.
    pub fn draft<B: AsRef<[u8]>>(
        &self,
        bytes: B,
        epoch: Epoch,
        stop: &Cancellation,
    ) -> Result<StateImage<B>, Error> {
        self.plan(Direction::Read)?;
        stop.check().map_err(|_stop| Code::Cancel)?;
        StateImage::open(self.extent.clone(), epoch, bytes).map_err(|e| accessed(&e).into())
    }

    fn check_layout<B: AsRef<[u8]>>(&self, image: &StateImage<B>) -> Result<(), Error> {
        if image.layout().pins() != self.extent.pins() {
            return Err(Code::Type.into());
        }
        Ok(())
    }

    /// Check every element that a presence map governs against the exclusions
    /// of the definition, whether or not its field has a term.
    /// # Errors
    /// Refuse another layout or an absent element that the definition excludes.
    pub fn present<B: AsRef<[u8]>>(
        &self,
        image: &StateImage<B>,
        stop: &Cancellation,
    ) -> Result<(), Error> {
        self.check_layout(image)?;
        stop.check().map_err(|_stop| Code::Cancel)?;
        if !self
            .plan(Direction::Read)?
            .definition()
            .storage
            .exclusions()
            .contains(&Feature::OptionalValue)
        {
            return Ok(());
        }
        let layout = image.layout();
        for declared in &self.declaration()?.layout.schema.fields {
            let field = layout.field(declared.id).map_err(|e| accessed(&e))?;
            let info = layout.describe(field).map_err(|e| accessed(&e))?;
            if info.presence.is_none() {
                continue;
            }
            for index in 0..info.count {
                stop.check().map_err(|_stop| Code::Cancel)?;
                let value = image.read(field, index).map_err(|e| accessed(&e))?;
                self.optional(value.is_some())?;
            }
        }
        Ok(())
    }

    /// Read one element. An absent element has no value.
    /// # Errors
    /// Refuse a withdrawn reader, another layout, an index past the field and
    /// an absent element that the definition excludes.
    pub fn read<'a, B: AsRef<[u8]>>(
        &self,
        image: &'a StateImage<B>,
        field: FieldRef,
        index: u64,
    ) -> Result<Option<Value<'a>>, Error> {
        self.plan(Direction::Read)?;
        self.check_layout(image)?;
        let value = image.read(field, index).map_err(|e| accessed(&e))?;
        self.optional(value.is_some())?;
        Ok(value)
    }

    /// Write one element, or mark it absent.
    /// # Errors
    /// Refuse a withdrawn writer, what [`Self::read`] refuses and a value
    /// outside the domain of the field. A refusal changes no byte.
    pub fn write<B: AsRef<[u8]> + AsMut<[u8]>>(
        &self,
        image: &mut StateImage<B>,
        field: FieldRef,
        index: u64,
        value: Option<Value<'_>>,
    ) -> Result<(), Error> {
        self.plan(Direction::Write)?;
        self.check_layout(image)?;
        self.optional(value.is_some())?;
        image
            .write(field, index, value)
            .map_err(|e| accessed(&e).into())
    }

    /// Check a presence against the exclusions of the definition.
    /// # Errors
    /// Refuse an absent element that the definition excludes.
    pub fn optional(&self, present: bool) -> Result<(), Error> {
        let plan = self.plan(Direction::Read)?;
        // Presence needs no operation of its own, so only a definition refuses it.
        if !present
            && plan
                .definition()
                .storage
                .exclusions()
                .contains(&Feature::OptionalValue)
        {
            return Err(refusal(plan, Feature::OptionalValue));
        }
        Ok(())
    }

    /// Copy an image of this layout into the layout of `target`.
    /// # Errors
    /// Refuse a withdrawn direction, another source layout, a field whose
    /// domain differs or an absent element excluded by either definition.
    pub fn relayout<B: AsRef<[u8]>>(
        &self,
        image: &StateImage<B>,
        target: &Self,
        stop: &Cancellation,
    ) -> Result<(StateImage<Vec<u8>>, RelayoutReport), Error> {
        self.present(image, stop)?;
        target.plan(Direction::Write)?;
        let (moved, report) = image.relayout(&target.extent).map_err(|e| accessed(&e))?;
        target.present(&moved, stop)?;
        Ok((moved, report))
    }
}
