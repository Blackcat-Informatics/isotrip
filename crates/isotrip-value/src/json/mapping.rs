// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Map refused representations to the typed model's located diagnostics.
use super::{Codec, Json, ModelError, ModelPath, ObjectMapping, Representation, lex};
use crate::Detail;

impl ObjectMapping {
    /// Construct a typed object codec with unique names under the supplied
    /// depth and occurrence ceilings. Unsupported representations retain
    /// their exclusion status in the model error.
    #[must_use]
    pub fn codec(self, depth: usize, values: u64) -> impl Codec {
        let mut codec = Json::new(lex::Limits {
            max_depth: depth,
            max_values: values,
            ..lex::Limits::DEFAULT
        });
        codec.mapping = self;
        codec
    }

    pub(super) fn mismatch(self, path: &ModelPath<'_>, feature: Representation) -> ModelError {
        let expected = match feature {
            Representation::NonTextKey => "text JSON map key",
            Representation::Bytes => "JSON value other than bytes",
            Representation::Temporal => "explicit JSON representation for temporal values",
            Representation::OtherTag => "external enum representation",
            Representation::PresentNull => "non-null present JSON option",
            Representation::CollectionKey
            | Representation::WideInteger
            | Representation::NonTableRoot
            | Representation::NullValue => "supported object value",
            Representation::NonFinite => "finite JSON float",
        };
        self.refused(feature, ModelError::mismatch(path, expected))
    }

    pub(super) fn nonfinite(self, path: &ModelPath<'_>, detail: Detail) -> ModelError {
        self.refused(
            Representation::NonFinite,
            ModelError::detailed(path, "finite JSON float", detail),
        )
    }
}
