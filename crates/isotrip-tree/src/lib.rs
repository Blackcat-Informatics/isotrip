// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ordered source occurrences and bounded mappings under a selected definition.
pub mod assignment;
pub mod documents;
mod edit;
pub mod events;
pub mod image;
mod operation;
pub mod stream;
pub use operation::Form;
mod records;
mod typed;
use isotrip_core::Cancellation;
use isotrip_format::{
    Algorithm, Alias, Amounts, Direction, Feature, FormatSpec, Pin, Plan, Quantity, Registry,
    Storage,
};
pub use isotrip_format::{Code, TreeExtent as Bounds};
pub use operation::{Item, Kind, ScanError, Value};
pub use records::Written;
use std::{
    collections::BTreeSet,
    ops::Range,
    sync::{Arc, LazyLock},
};

/// Operations implemented over ordered occurrences.
#[must_use]
pub fn registry() -> Registry {
    Registry::new([
        Algorithm::TypedItems,
        Algorithm::BinaryScalar,
        Algorithm::NamedElements,
        Algorithm::OrderedText,
        Algorithm::NamedMembers,
        Algorithm::FramedRecords,
        Algorithm::PlacedFields,
        Algorithm::TableAssignments,
        Algorithm::TemporalAssignment,
        Algorithm::WideAssignment,
        Algorithm::DocumentStream,
        Algorithm::AliasReference,
        Algorithm::NextDocument,
        Algorithm::OrderedValues,
        Algorithm::RepeatedKeys,
        Algorithm::ReplaceScalar,
        Algorithm::InsertMember,
        Algorithm::InsertEntry,
        Algorithm::InsertAssignment,
    ])
}

/// The installed binding with the full extent of its cover.
/// # Panics
/// Panics if the embedded distribution fails to compile.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "The distribution test verifies the installed catalog."
)]
pub fn installed() -> &'static Binding {
    static BINDING: LazyLock<Binding> = LazyLock::new(|| {
        let (alias, spec) = isotrip_format::catalog()
            .carriers()
            .find(|(alias, _)| *alias == isotrip_format::tree_definition().0)
            .expect("the installed tree registration exists");
        Binding::compile(&registry(), alias.clone(), Arc::clone(spec), ceilings())
            .expect("the installed tree compiles")
    });
    &BINDING
}

/// The document receiver's ceilings before a caller lowers them.
/// # Panics
/// Panics if the embedded catalog has no ordered value traversal.
#[must_use]
pub fn ceilings() -> Amounts {
    let mut limits = Amounts::PORTABLE;
    let extent = Bounds::standard();
    limits.set(Quantity::Values, extent.max_values as usize);
    let source = usize::try_from(extent.max_source_bytes).unwrap_or(usize::MAX);
    // An asset has at most one opening delimiter per byte. Cover reads
    // additionally apply the depth committed by the document profile.
    limits.set(Quantity::Depth, source);
    limits.set(Quantity::Input, source);
    limits.set(Quantity::Product, source);
    limits.set(
        Quantity::Scratch,
        usize::try_from(extent.max_pointer_bytes).unwrap_or(usize::MAX),
    );
    limits
}

/// A registered tree traversal and the optional extent of its ordered cover.
#[derive(Clone, Debug)]
pub struct Registration<E> {
    receiver: Arc<Receiver>,
    extent: E,
}

#[derive(Debug)]
struct Receiver {
    traversals: isotrip_format::Traversals,
    limits: Amounts,
}

/// A registered ordered tree with a path and occurrence extent.
pub type Binding = Registration<Bounds>;

impl<E> Registration<E> {
    fn registered(
        registry: &Registry,
        alias: Alias,
        spec: Arc<FormatSpec>,
        limits: Amounts,
        extent: E,
    ) -> Result<Self, Code> {
        let traversals = isotrip_format::Traversals::compile(registry, alias, spec)?;
        Ok(Self {
            receiver: Arc::new(Receiver { traversals, limits }),
            extent,
        })
    }

    /// Receiver ceilings independent of the declared identity.
    #[must_use]
    pub fn limits(&self) -> &Amounts {
        &self.receiver.limits
    }

    /// Registration used for discovery and retained media.
    #[must_use]
    pub fn alias(&self) -> &Alias {
        self.receiver.traversals.alias()
    }

    /// Check the write direction and byte ceiling of an exact source copy.
    /// # Errors
    /// Refuse a withdrawn writer or a product above the selected ceiling.
    pub fn check_product(&self, bytes: &[u8]) -> Result<(), Code> {
        self.receiver
            .traversals
            .check_product(bytes, &self.receiver.limits)
    }

    /// Get one admitted direction.
    /// # Errors
    /// Returns a missing capability when the definition or receiver withdraws it.
    pub fn plan(&self, direction: Direction) -> Result<&Plan, Code> {
        self.receiver.traversals.plan(direction)
    }
}

impl Binding {
    /// Compile the available directions under the selected registration.
    /// # Errors
    /// Reject a different model, incompatible registration or malformed traversal.
    pub fn compile(
        registry: &Registry,
        alias: Alias,
        spec: Arc<FormatSpec>,
        limits: Amounts,
    ) -> Result<Self, Code> {
        let Storage::Tree(declaration) = &spec.storage else {
            return Err(Code::Bind);
        };
        let extent = declaration.extent;
        Self::registered(registry, alias, spec, limits, extent)
    }

    /// Effective scan bounds after applying the receiver's ceilings.
    #[must_use]
    pub fn bounds(&self) -> Bounds {
        self.scan_bounds(&self.receiver.limits)
    }

    fn scan_bounds(&self, left: &Amounts) -> Bounds {
        use Quantity::{Depth, Input, Scratch, Values, Work};
        Bounds {
            max_source_bytes: self.extent.max_source_bytes.min(left[Input] as u64),
            max_depth: self
                .extent
                .max_depth
                .min(u16::try_from(left[Depth]).unwrap_or(u16::MAX)),
            max_values: self
                .extent
                .max_values
                .min(u32::try_from(left[Values].min(left[Work])).unwrap_or(u32::MAX)),
            max_pointer_bytes: self.extent.max_pointer_bytes.min(left[Scratch] as u64),
        }
    }

    /// Restrict this traversal to a smaller source cover.
    #[must_use]
    pub fn within(&self, extent: Bounds) -> Self {
        let mut limited = self.clone();
        let bound = &mut limited.extent;
        bound.max_depth = bound.max_depth.min(extent.max_depth);
        bound.max_values = bound.max_values.min(extent.max_values);
        bound.max_source_bytes = bound.max_source_bytes.min(extent.max_source_bytes);
        bound.max_pointer_bytes = bound.max_pointer_bytes.min(extent.max_pointer_bytes);
        limited
    }

    /// Traverse ordered asset values without constructing cover paths.
    /// Asset admission uses the receiver's depth and the source length. The
    /// cover's own depth describes documents of that profile alone.
    /// Consume the entire iterator before accepting the asset.
    /// # Errors
    /// Reject unavailable features, malformed values, exhausted ceilings or
    /// cancellation during admission or traversal.
    pub fn asset<'a>(
        &'a self,
        text: &'a str,
        stop: &'a Cancellation,
    ) -> Result<impl ExactSizeIterator<Item = Result<Item<'a>, Error>> + 'a, Error> {
        let plan = self.plan(Direction::Read)?;
        stop.check().map_err(|_stop| Code::Cancel)?;
        let limits = self.bounds();
        if text.len() as u64 > limits.max_source_bytes {
            return Err(Code::Limit.into());
        }
        let bounds = operation::Bounds {
            depth: self.receiver.limits[Quantity::Depth].min(text.len()),
            values: limits.max_values,
            pointer_bytes: limits.max_pointer_bytes,
        };
        let invalid = move |error| match error {
            ScanError::LoneSurrogate { .. } => refusal(plan, Feature::SurrogateName),
            _ => Error::Scan(error),
        };
        let unique = plan.feature(Feature::RepeatedKey).is_err();
        let mut seen = BTreeSet::new();
        let mut scratch = bounds.pointer_bytes;
        Ok(operation::items(text, bounds)
            .map_err(invalid)?
            .map(move |item| {
                stop.check().map_err(|_stop| Code::Cancel)?;
                let item = item.map_err(invalid)?;
                if unique && let Some(key) = &item.key {
                    scratch = scratch.checked_sub(key.len() as u64).ok_or(Code::Limit)?;
                    if !seen.insert((item.parent, key.clone())) {
                        return Err(refusal(plan, Feature::RepeatedKey));
                    }
                }
                Ok(item)
            }))
    }

    /// Read an ordered tree, preserving every scalar spelling and repeated name.
    /// # Errors
    /// Reject missing operations, excluded features, malformed sources and exhausted ceilings.
    pub fn read<'a>(&self, source: &'a [u8], stop: &Cancellation) -> Result<Tree<'a>, Error> {
        let mut left = self.receiver.limits;
        self.scan(source, &mut left, stop)
    }

    fn scan<'a>(
        &self,
        source: &'a [u8],
        left: &mut Amounts,
        stop: &Cancellation,
    ) -> Result<Tree<'a>, Error> {
        let plan = self.plan(Direction::Read)?;
        stop.check().map_err(|_stop| Code::Cancel)?;
        let admitted = self.scan_bounds(left);
        let limit = admitted.max_source_bytes;
        if source.len() as u64 > limit {
            return Err(Error::Scan(ScanError::Limit {
                resource: "source bytes",
                limit,
            }));
        }
        let text = std::str::from_utf8(source).map_err(|e| {
            Error::Scan(ScanError::InvalidUtf8 {
                valid_up_to: e.valid_up_to(),
            })
        })?;
        let bounds = operation::Bounds {
            depth: usize::from(admitted.max_depth),
            values: admitted.max_values,
            pointer_bytes: admitted.max_pointer_bytes,
        };
        let (values, runs) = operation::parse(text, bounds, || stop.check().is_err()).map_err(
            |error| match error {
                ScanError::LoneSurrogate { .. } => refusal(plan, Feature::SurrogateName),
                _ => Error::Scan(error),
            },
        )?;
        left.spend(Quantity::Work, values.len())
            .map_err(|_limit| Code::Limit)?;
        stop.check().map_err(|_stop| Code::Cancel)?;
        if plan.feature(Feature::RepeatedKey).is_err() {
            let mut seen = BTreeSet::new();
            for value in &values {
                if value
                    .parent()
                    .is_some_and(|i| values[i].kind() == Kind::Object)
                    && !seen.insert((value.parent(), value.path()))
                {
                    return Err(refusal(plan, Feature::RepeatedKey));
                }
            }
        }
        Ok(Tree {
            source_text: text,
            values,
            runs,
        })
    }
}

/// A validated source in preorder. Indices always name original occurrences.
#[derive(Clone, Debug)]
pub struct Tree<'a> {
    source_text: &'a str,
    values: Vec<Value>,
    runs: Vec<Range<usize>>,
}

impl<'a> Tree<'a> {
    /// The original text.
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.source_text
    }
    /// Values in source order.
    #[must_use]
    pub fn values(&self) -> &[Value] {
        &self.values
    }
    /// Ranges between the scalar spans, in source order.
    #[must_use]
    pub fn structure(&self) -> &[Range<usize>] {
        &self.runs
    }
    /// The original key and scalar text with escapes decoded.
    /// # Errors
    /// Reject an absent occurrence or text outside the Unicode scalar repertoire.
    pub fn item(&self, index: usize) -> Result<Item<'a>, Error> {
        let value = self.values.get(index).ok_or(Error::Selection)?;
        operation::item(self.source_text, value).map_err(Error::Scan)
    }
}

/// A failed traversal or typed mapping.
#[derive(Debug)]
pub enum Error {
    /// A missing operation, exhausted ceiling or invalid value.
    Contract(Code),
    /// Invalid grammar or exceeded source extent.
    Scan(ScanError),
    /// A table declaration or assignment with its native source location.
    Assignment(assignment::Error),
    /// A document stream with its native source location.
    Stream(operation::flow::lex::Error),
    /// Typed failure with its document number and read position or write progress.
    TypedStream(Box<stream::Error>),
    /// The first invalid byte sequence of a stream.
    Utf8(std::str::Utf8Error),
    /// Explicit exclusion with the selected definition and feature.
    Excluded(Box<Pin>, Feature),
    /// The original typed codec diagnostic.
    Model(isotrip_value::ModelError),
    /// An ambiguous, overlapping or absent address.
    Selection,
    /// A change outside the request grammar.
    Route,
}

impl Error {
    /// The common contract code. Address and request errors have their own
    /// command codes and are invalid values at the structural boundary.
    #[must_use]
    pub const fn code(&self) -> Code {
        match self {
            Self::Contract(code) => *code,
            Self::Stream(error) => documents::scan_error(error),
            Self::Assignment(assignment::Error::Limit { .. } | assignment::Error::Storage(_))
            | Self::Scan(ScanError::Limit { .. } | ScanError::Storage(_)) => Code::Limit,
            Self::Scan(ScanError::Interrupted { .. }) => Code::Cancel,
            Self::Excluded(..) => Code::Excluded,
            _ => Code::Type,
        }
    }
}
impl From<Code> for Error {
    fn from(code: Code) -> Self {
        Self::Contract(code)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Excluded(pin, feature) => write!(f, "{} excludes {feature:?}", pin.id),
            Self::Scan(error) => error.fmt(f),
            Self::Assignment(error) => error.fmt(f),
            Self::Stream(error) => error.fmt(f),
            Self::Utf8(error) => error.fmt(f),
            Self::TypedStream(error) => error.fmt(f),
            Self::Model(error) => error.fmt(f),
            Self::Selection => f.write_str("invalid occurrence selection"),
            Self::Route => f.write_str("invalid change request"),
            Self::Contract(code) => code.fmt(f),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Scan(error) => Some(error),
            Self::Assignment(error) => Some(error),
            Self::Stream(error) => Some(error),
            Self::Utf8(error) => Some(error),
            Self::TypedStream(error) => Some(error.as_ref()),
            Self::Model(error) => Some(error),
            _ => None,
        }
    }
}
fn refusal(plan: &Plan, feature: Feature) -> Error {
    if plan.feature(feature) == Err(Code::Excluded) {
        Error::Excluded(Box::new(plan.pin().clone()), feature)
    } else {
        Code::Capability.into()
    }
}
