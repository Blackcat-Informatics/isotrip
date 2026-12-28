// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! An explicit mapping between expanded names and typed records.
//! The first element is the root. Child indices refer to the same table.
//! The mapping guide is in [XML.md](https://github.com/Blackcat-Informatics/isotrip/blob/main/crates/isotrip-events/XML.md).

use crate::operation::elements::diagnostic;
use crate::operation::elements::valid_name;
use isotrip_value::{
    Codec, DocumentAccount, DocumentStorage, Model, ModelError, ModelPath, PathStep as Segment,
    Sink, StorageError,
};
use purrdf_lex::allocation::{Ceiling, Memory};
use std::collections::BTreeSet;

mod read;
mod write;

pub use read::Reader;
pub use write::Writer;

/// An XML expanded name, independent of the document's namespace prefixes.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Model)]
pub struct Name {
    /// Namespace name, or no namespace. The empty string is not a name.
    pub namespace: Option<String>,
    /// The XML local name, without a prefix.
    pub local: String,
}

impl Name {
    fn valid(&self, attribute: bool) -> bool {
        valid_name(self.namespace.as_deref(), &self.local, attribute)
    }

    fn matches(&self, namespace: Option<&str>, local: &str) -> bool {
        self.namespace.as_deref() == namespace && self.local == local
    }
}

/// The application field carrying one attribute value.
#[derive(Clone, Debug, Eq, PartialEq, Model)]
pub struct Attribute {
    /// Application record field. A missing attribute emits no field.
    pub field: String,
    /// Expanded attribute name. Unqualified attributes have no namespace,
    /// even on an element in a default namespace.
    pub name: Name,
}

/// One group of children of the same expanded name.
#[derive(Clone, Debug, Eq, PartialEq, Model)]
pub struct Child {
    /// Application record field.
    pub field: String,
    /// Layout of each child.
    pub element: u32,
    /// Map all occurrences to a sequence, including an empty sequence.
    /// Otherwise map at most one occurrence and omit an absent field.
    pub repeated: bool,
}

/// An alternative in an ordered-content sequence.
#[derive(Clone, Debug, Eq, PartialEq, Model)]
pub enum Item {
    /// A nonempty run of character data carried by a newtype variant.
    Text {
        /// Application variant name.
        variant: String,
    },
    /// A child carried by a newtype variant.
    Child {
        /// Application variant name.
        variant: String,
        /// Layout of the child inside the variant.
        element: u32,
    },
}

impl Item {
    fn variant(&self) -> &str {
        match self {
            Self::Text { variant } | Self::Child { variant, .. } => variant,
        }
    }

    fn child<'a>(&self, layout: &'a [Element]) -> Option<&'a Element> {
        match self {
            Self::Text { .. } => None,
            Self::Child { element, .. } => layout.get(*element as usize),
        }
    }
}

/// How an element record represents its content.
#[derive(Clone, Debug, Eq, PartialEq, Model)]
pub enum Content {
    /// Place the element's complete character data in one scalar field.
    /// Child elements are refused.
    Text {
        /// Application record field.
        field: String,
    },
    /// Place consecutive groups of child elements in separate fields, in
    /// this layout's order. XML whitespace between groups is formatting.
    /// Other character data or a child occurring out of order is refused.
    Children(Vec<Child>),
    /// Use one sequence of newtype variants. Each child or run of character
    /// data contributes one member in document order, including whitespace.
    Ordered {
        /// Application record field.
        field: String,
        /// The distinct XML children and optional text variant.
        items: Vec<Item>,
    },
}

/// The mapping for one element and its content.
#[derive(Clone, Debug, Eq, PartialEq, Model)]
pub enum Element {
    /// A scalar carried as character data, without attributes or children.
    Scalar(Name),
    /// A model record whose mapped attributes and content stay distinct.
    Record {
        /// Expanded element name.
        name: Name,
        /// Attributes in the order in which the writer emits them.
        attributes: Vec<Attribute>,
        /// How to represent the element's contents.
        content: Content,
    },
}

impl Element {
    const fn name(&self) -> &Name {
        match self {
            Self::Scalar(name) | Self::Record { name, .. } => name,
        }
    }

    fn valid(&self, layout: &[Element]) -> bool {
        if !self.name().valid(false) {
            return false;
        }
        let Self::Record {
            attributes,
            content,
            ..
        } = self
        else {
            return true;
        };
        let mut attributes_seen = BTreeSet::new();
        let mut fields = BTreeSet::new();
        for attr in attributes {
            if attr.field.is_empty()
                || !attr.name.valid(true)
                || !attributes_seen.insert(&attr.name)
                || !fields.insert(&attr.field)
            {
                return false;
            }
        }
        let mut names = BTreeSet::new();
        match content {
            Content::Text { field } => !field.is_empty() && fields.insert(field),
            Content::Children(children) => children.iter().all(|child| {
                !child.field.is_empty()
                    && fields.insert(&child.field)
                    && layout
                        .get(child.element as usize)
                        .is_some_and(|element| names.insert(Some(element.name())))
            }),
            Content::Ordered { field, items } => {
                let mut variants = BTreeSet::new();
                !field.is_empty()
                    && fields.insert(field)
                    && items.iter().all(|item| {
                        let child = item.child(layout);
                        !item.variant().is_empty()
                            && variants.insert(item.variant())
                            && (matches!(item, Item::Text { .. }) || child.is_some())
                            && names.insert(child.map(Element::name))
                    })
            }
        }
    }
}

/// Require a root, valid expanded names, unambiguous fields and resolved children.
#[must_use]
pub fn valid(layout: &[Element]) -> bool {
    !layout.is_empty() && layout.iter().all(|element| element.valid(layout))
}

/// Resource limits for one typed XML operation.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Deepest XML element accepted. The root has depth one.
    pub max_depth: usize,
    /// Maximum adapter storage for model events, their staging and text.
    /// This does not count Lex's native document or transcoded source.
    pub max_model_bytes: usize,
}

/// Maps one XML document to one typed application value and back.
///
/// The reader uses Lex's non-validating XML 1.0 processor with document type
/// declarations refused. It maps expanded names, never the authored prefix.
/// Comments and processing instructions are not model data. The writer
/// emits fresh UTF-8 with deterministic prefixes and no formatting indent.
#[derive(Clone, Copy, Debug)]
pub struct Elements<'a> {
    layout: &'a [Element],
    limits: Limits,
    runs: bool,
    comparisons: usize,
}

impl<'a> Elements<'a> {
    /// Select the explicit root layout and the operation's resource limits.
    #[must_use]
    pub const fn new(layout: &'a [Element], limits: Limits) -> Self {
        Self {
            layout,
            limits,
            runs: true,
            comparisons: usize::MAX,
        }
    }

    /// Control text runs in ordered content independently of scalar element text.
    #[must_use]
    pub const fn character_runs(mut self, allowed: bool) -> Self {
        self.runs = allowed;
        self
    }

    /// Limit the number of candidate names examined during a projection.
    #[must_use]
    pub const fn comparisons(mut self, maximum: usize) -> Self {
        self.comparisons = maximum;
        self
    }

    fn check(self) -> Result<(), ModelError> {
        if valid(self.layout) {
            Ok(())
        } else {
            Err(ModelError::mismatch(
                &ModelPath::root(),
                diagnostic::UNAMBIGUOUS_AND_VALID_LAYOUT,
            ))
        }
    }
}

pub use crate::operation::elements::MappingError;
impl Codec for Elements<'_> {
    type Reader<'codec, 'de>
        = Reader<'de>
    where
        Self: 'codec;
    type Writer<'codec, 'out, S: Sink + ?Sized + 'out>
        = Writer<'codec, 'out, S>
    where
        Self: 'codec;

    fn reader<'de>(&self, input: &'de [u8]) -> Result<Self::Reader<'_, 'de>, ModelError> {
        self.check()?;
        Reader::open(*self, input)
    }

    fn writer<'out, S: Sink + ?Sized + 'out>(
        &self,
        sink: &'out mut S,
    ) -> Result<Self::Writer<'_, 'out, S>, ModelError> {
        self.check()?;
        Ok(Writer::new(*self, sink))
    }
}

struct Account {
    storage: DocumentAccount<Ceiling>,
    comparisons: usize,
}

impl Account {
    const fn new(codec: Elements<'_>) -> Self {
        Self {
            storage: DocumentAccount::new(Ceiling(codec.limits.max_model_bytes)),
            comparisons: codec.comparisons,
        }
    }

    fn inspect(&mut self, path: &ModelPath<'_>, candidates: usize) -> Result<(), ModelError> {
        self.comparisons = self.comparisons.checked_sub(candidates).ok_or_else(|| {
            ModelError::malformed(path, "element layout work", crate::Refusal::Work)
        })?;
        Ok(())
    }

    fn admit<T>(
        &mut self,
        path: &ModelPath<'_>,
        apply: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<T, StorageError>,
    ) -> Result<T, ModelError> {
        self.storage
            .document_memory(apply)
            .map_err(|cause| ModelError::storage(path, cause))
    }
}
