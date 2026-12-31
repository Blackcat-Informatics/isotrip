// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Fields at pinned bit positions of a fixed image, and their RDF terms.
use super::{Algorithm, Code, Feature};
use isotrip_value::{Model, layout::LayoutSpec};
use std::collections::BTreeSet;

/// One image whose layout states the domain and the position of each field.
pub const IMAGE: &str = "https://isotrip.dev/model/placed-fields/1";

/// The RDF form of the elements of one field.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub enum TermForm {
    /// A canonical literal.
    Literal {
        /// The IRI of an XSD datatype whose value space holds every stored value.
        datatype: String,
    },
    /// The IRI that names the entry of a dictionary.
    Reference,
}

/// The RDF term of one field of the layout.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct FieldTerm {
    /// The identifier of the field in the layout.
    pub field: u32,
    /// The term of each element.
    pub form: TermForm,
}

/// Whether a written literal can differ from its canonical spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum TermSpelling {
    /// Store the value of any spelling in the lexical space of the datatype.
    Value,
    /// Refuse a spelling that does not read back as the same term.
    Exact,
}

/// Direct reads and writes of the fields of an image.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct ImageBinding {
    /// The schema, the image size and the position of every field.
    pub layout: LayoutSpec,
    /// The fields that have an RDF form. Each field occurs once.
    pub terms: Vec<FieldTerm>,
    /// The literals that a write of a term admits.
    pub spelling: TermSpelling,
    /// Operations to open an image and read a field.
    pub read: Vec<Algorithm>,
    /// Operations to write a field.
    pub write: Vec<Algorithm>,
    /// Unavailable representations. `OptionalValue` refuses absent elements.
    pub exclusions: BTreeSet<Feature>,
}

impl ImageBinding {
    pub(crate) fn check(&self) -> Result<(), Code> {
        let fields: BTreeSet<_> = self.terms.iter().map(|term| term.field).collect();
        if fields.len() != self.terms.len()
            || self
                .exclusions
                .iter()
                .any(|feature| *feature != Feature::OptionalValue)
        {
            return Err(Code::Schema);
        }
        Ok(())
    }

    pub(crate) fn admits(&self, steps: &[Algorithm]) -> bool {
        if self.terms.is_empty() {
            steps == [Algorithm::PlacedFields]
        } else {
            steps == [Algorithm::PlacedFields, Algorithm::FieldTerms]
        }
    }
}
