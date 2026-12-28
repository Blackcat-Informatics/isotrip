// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The object mapping uses unique text keys and external tags.
use super::{Binding, Code, Error};
use isotrip_core::Cancellation;
use isotrip_format::{Direction, Feature, Plan, Quantity};
use isotrip_value::{
    Codec, Decode, Encode, InputLimits, ModelError, ObjectMapping, Representation, Sink,
};
use std::io;

pub(super) const REPRESENTATIONS: [(Representation, Feature); 10] = [
    (Representation::CollectionKey, Feature::CollectionKey),
    (Representation::WideInteger, Feature::WideInteger),
    (Representation::NonTableRoot, Feature::NonTableRoot),
    (Representation::NullValue, Feature::NullValue),
    (Representation::Bytes, Feature::ByteString),
    (Representation::Temporal, Feature::TemporalValue),
    (Representation::OtherTag, Feature::OtherTag),
    (Representation::NonTextKey, Feature::NonTextKey),
    (Representation::NonFinite, Feature::NonFiniteNumber),
    (Representation::PresentNull, Feature::PresentNull),
];

fn typed_error(plan: &Plan, error: ModelError) -> Error {
    if let Some((kind, excluded)) = error.representation() {
        if excluded && let Some((_, feature)) = REPRESENTATIONS.iter().find(|(r, _)| *r == kind) {
            return Error::Excluded(Box::new(plan.pin().clone()), *feature);
        }
        return Code::Capability.into();
    }
    Error::Model(error)
}

pub(super) struct Output {
    pub(super) bytes: Vec<u8>,
    pub(super) limit: usize,
    pub(super) exceeded: bool,
}
impl Sink for Output {
    fn write_some(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
            self.exceeded = true;
            return Err(io::Error::other("product limit"));
        }
        self.bytes
            .try_reserve(bytes.len())
            .map_err(io::Error::other)?;
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
}

impl Binding {
    fn codec(&self, plan: &Plan) -> impl Codec {
        let mut mapping = ObjectMapping::default();
        for (kind, feature) in REPRESENTATIONS {
            if plan.feature(feature) == Err(Code::Excluded) {
                mapping.exclude(kind);
            }
        }
        let bounds = self.bounds();
        mapping.codec(usize::from(bounds.max_depth), u64::from(bounds.max_values))
    }

    /// Decode one admitted tree with unique field names.
    /// # Errors
    /// Reject a structural refusal or a value outside the requested mapping.
    pub fn decode<'a, T: Decode<'a>>(
        &self,
        bytes: &'a [u8],
        stop: &Cancellation,
    ) -> Result<T, Error> {
        self.read(bytes, stop)?;
        self.decode_admitted(bytes)
    }

    pub(super) fn decode_admitted<'a, T: Decode<'a>>(&self, bytes: &'a [u8]) -> Result<T, Error> {
        let plan = self.plan(Direction::Read)?;
        isotrip_value::decode(
            &self.codec(plan),
            bytes,
            InputLimits {
                max_bytes: self.receiver.limits[Quantity::Input],
            },
        )
        .map_err(|error| typed_error(plan, error))
    }

    /// Encode a typed value within the smaller of the product and caller
    /// ceilings, then reopen it under the same definition.
    /// # Errors
    /// Reject unavailable or excluded representations, a failed write or a failed read.
    pub fn encode(
        &self,
        value: &(impl Encode + ?Sized),
        limit: usize,
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        let plan = self.plan(Direction::Write)?;
        stop.check().map_err(|_stop| Code::Cancel)?;
        let mut output = Output {
            bytes: Vec::new(),
            limit: limit.min(self.receiver.limits[Quantity::Product]),
            exceeded: false,
        };
        isotrip_value::encode(&self.codec(plan), value, &mut output).map_err(|error| {
            if output.exceeded {
                Code::Limit.into()
            } else {
                typed_error(plan, error)
            }
        })?;
        self.read(&output.bytes, stop)?;
        Ok(output.bytes)
    }

    /// Read an ordered, rectangular array of text arrays.
    /// # Errors
    /// Reject a non-text cell, zero-width row, uneven width or structural refusal.
    pub fn matrix(&self, bytes: &[u8], stop: &Cancellation) -> Result<Vec<Vec<String>>, Error> {
        let rows: Vec<Vec<String>> = self.decode(bytes, stop)?;
        let width = rows.first().map_or(0, Vec::len);
        if rows.iter().any(|row| width == 0 || row.len() != width) {
            return Err(Code::Type.into());
        }
        Ok(rows)
    }

    /// Write text rows and compare each reopened cell with the original.
    /// # Errors
    /// Reject a nonrectangular matrix, exceeded ceiling or changed cell.
    pub fn cells(
        &self,
        rows: &[Vec<String>],
        limit: usize,
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        let bytes = self.encode(&isotrip_value::Sequence(rows), limit, stop)?;
        let reopened: Vec<Vec<String>> = self.decode_admitted(&bytes)?;
        let width = rows.first().map_or(0, Vec::len);
        if rows.iter().any(|row| width == 0 || row.len() != width) || reopened != rows {
            return Err(Code::Type.into());
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use isotrip_format::{Storage, definition, tree_definition};

    #[test]
    fn typed_refusal_names_only_an_explicit_exclusion() -> Result<(), Code> {
        let alias = tree_definition().0;
        let mut spec = definition(alias).ok_or(Code::Bind)?;
        spec.id = "urn:test:ordered-values".into();
        let stop = Cancellation::default();
        for excluded in [true, false] {
            if !excluded {
                let Storage::Tree(binding) = &mut spec.storage else {
                    return Err(Code::Bind);
                };
                binding.exclusions.remove(&Feature::NonFiniteNumber);
            }
            let binding = Binding::compile(
                &crate::registry(),
                alias.clone(),
                spec.clone().into(),
                crate::ceilings(),
            )?;
            let error = binding
                .encode(&f64::INFINITY, 1024, &stop)
                .expect_err("no spelling");
            if excluded {
                assert!(
                    matches!(error, Error::Excluded(pin, Feature::NonFiniteNumber) if pin.id == spec.id)
                );
            } else {
                assert_eq!(error.code(), Code::Capability);
            }
        }
        Ok(())
    }
}
