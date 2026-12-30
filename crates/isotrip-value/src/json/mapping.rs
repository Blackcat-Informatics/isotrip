// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Map refused representations to the typed model's located diagnostics.
use super::{
    Codec, ErrorKind, Json, Layout, ModelError, ModelPath, ObjectMapping, Representation, lex,
};
use crate::{Detail, ModelErrorKind};

impl ObjectMapping {
    /// Construct a typed object codec with unique names under the supplied
    /// depth and occurrence ceilings. Unsupported representations retain
    /// their exclusion status in the model error.
    #[must_use]
    pub fn codec(self, depth: usize, values: u64) -> impl Codec {
        self.with_layout(depth, values, Layout::Compact)
    }

    /// The codec of [`Self::codec`] whose writer breaks `levels` levels into
    /// lines with `indent` spaces for each, as [`Layout::Pretty`] states.
    #[must_use]
    pub fn lines(self, depth: usize, values: u64, indent: u8, levels: u8) -> impl Codec {
        self.with_layout(depth, values, Layout::Pretty { indent, levels })
    }

    /// The codec of [`Self::codec`] whose writer breaks every level into lines
    /// with `indent` spaces for each, as [`Layout::Indented`] states.
    #[must_use]
    pub fn indented(self, depth: usize, values: u64, indent: u8) -> impl Codec {
        self.with_layout(depth, values, Layout::Indented { indent })
    }

    fn with_layout(self, depth: usize, values: u64, layout: Layout) -> Json {
        let mut codec = Json::new(lex::Limits {
            max_depth: depth,
            max_values: values,
            ..lex::Limits::DEFAULT
        });
        codec.mapping = self;
        codec.layout = layout;
        codec
    }

    pub(super) fn mismatch(self, path: &ModelPath<'_>, feature: Representation) -> ModelError {
        let expected = match feature {
            Representation::NonTextKey => "text JSON map key",
            Representation::Bytes => "JSON value other than bytes",
            Representation::Temporal => "explicit JSON representation for temporal values",
            Representation::OtherTag => "enum with an external or internal tag",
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

impl ModelError {
    /// Whether the reader of an object mapping refused more depth, values or
    /// string bytes than its limits admit.
    #[must_use]
    pub fn is_reader_limit(&self) -> bool {
        let ModelErrorKind::Malformed { cause, .. } = &self.kind else {
            return false;
        };
        let cause: &(dyn std::error::Error + 'static) = cause.as_ref();
        cause.downcast_ref::<lex::Error>().is_some_and(|error| {
            matches!(
                error.kind(),
                ErrorKind::Depth { .. } | ErrorKind::Values { .. } | ErrorKind::StringBytes { .. }
            )
        })
    }
}
