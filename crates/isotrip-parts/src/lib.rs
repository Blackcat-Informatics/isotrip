// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Declared header and body traversals independent of the document projection.
mod operation;
use isotrip_format::{
    Algorithm, Alias, Amounts, Cancellation, Code, Direction, Feature, FormatSpec, PartBinding,
    PartExtent, Plan, Quantity, Registry, Storage, Traversals,
};
pub use operation::transfer::DecodeError;
pub use operation::{
    Base64Refusal, Document, Header, MediaType, Part, Problem, ProblemKind, Structure,
    StructureKind, TransferEncoding, TransferFailure,
};
use std::{
    ops::Range,
    sync::{Arc, LazyLock},
};

/// Local part scanning and transfer implementations.
#[must_use]
pub fn registry() -> Registry {
    use Algorithm::{
        Base64Body, BinaryBody, EightBitBody, HeaderParts, PrintableBody, SevenBitBody,
    };
    Registry::new([
        HeaderParts,
        SevenBitBody,
        EightBitBody,
        BinaryBody,
        Base64Body,
        PrintableBody,
    ])
}

/// A registration and the resources its host makes available.
#[derive(Clone, Debug)]
pub struct Binding {
    selected: Arc<Traversals>,
    limits: Amounts,
    extent: PartExtent,
}

/// A refusal before a complete part tree can be returned.
#[derive(Debug)]
pub enum Error {
    /// A declared ceiling and the first refused use.
    Limit(&'static str, u64, u64),
    /// The selected declaration excludes this observation.
    Excluded(Arc<isotrip_format::Pin>),
    /// The host cannot complete the requested traversal.
    Contract(Code),
}

impl Error {
    /// Machine-readable refusal for the host.
    #[must_use]
    pub const fn code(&self) -> Code {
        match self {
            Self::Limit(..) => Code::Limit,
            Self::Excluded(_) => Code::Excluded,
            Self::Contract(code) => *code,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Limit(name, limit, actual) => write!(f, "{name} use {actual} exceeds {limit}"),
            Self::Excluded(pin) => write!(f, "{} excludes this part", pin.id),
            Self::Contract(code) => code.fmt(f),
        }
    }
}
impl std::error::Error for Error {}

#[expect(
    clippy::expect_used,
    reason = "Publication checks the embedded part traversal."
)]
fn standard() -> (
    &'static Alias,
    &'static Arc<FormatSpec>,
    &'static PartBinding,
) {
    isotrip_format::catalog()
        .carriers()
        .find_map(|(alias, spec)| {
            if let Storage::Parts(controls) = &spec.storage {
                Some((alias, spec, controls))
            } else {
                None
            }
        })
        .expect("the catalog has an ordered part traversal")
}

/// The receiver's document ceilings before local restrictions.
/// # Panics
/// Panics if the embedded catalog has no ordered part traversal.
#[must_use]
pub fn ceilings() -> Amounts {
    let mut limits = Amounts::PORTABLE;
    let extent = standard().2.extent;
    let bound = |limit: Option<u64>| {
        limit
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(usize::MAX)
    };
    for q in [Quantity::Input, Quantity::Product, Quantity::Decoded] {
        limits.set(q, bound(extent.source_bytes));
    }
    limits.set(Quantity::Depth, bound(extent.depth));
    limits.set(Quantity::Fields, bound(extent.headers));
    limits.set(Quantity::Values, bound(extent.parts));
    limits
}

/// The installed registration of the ordered part tree.
/// # Panics
/// Panics if the embedded distribution has no valid part traversal.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "Publication checks the installed part traversal."
)]
pub fn installed() -> &'static Binding {
    static BINDING: LazyLock<Binding> = LazyLock::new(|| {
        let (alias, spec, _) = standard();
        Binding::compile(&registry(), alias.clone(), Arc::clone(spec), ceilings())
            .expect("the installed part traversal compiles")
    });
    &BINDING
}

impl Binding {
    /// The local ceiling for a quantity, independent of the document identity.
    #[must_use]
    pub fn ceiling(&self, quantity: Quantity) -> usize {
        self.limits[quantity]
    }

    /// Match the source extents committed by a cover before reading its bytes.
    /// # Errors
    /// Refuse a different extent or an unavailable reader.
    pub fn check_extent(&self, extent: PartExtent) -> Result<(), Error> {
        self.plan(Direction::Read).map_err(Error::Contract)?;
        if extent != self.extent {
            return Err(Error::Contract(Code::Bind));
        }
        Ok(())
    }

    /// Compile a registered source traversal and its optional exact export.
    /// # Errors
    /// Reject a different model, invalid operations or incompatible registration.
    pub fn compile(
        registry: &Registry,
        alias: Alias,
        spec: Arc<FormatSpec>,
        limits: Amounts,
    ) -> Result<Self, Code> {
        let Storage::Parts(controls) = &spec.storage else {
            return Err(Code::Bind);
        };
        let extent = controls.extent;
        let selected = Arc::new(Traversals::compile(registry, alias, spec)?);
        Ok(Self {
            selected,
            limits,
            extent,
        })
    }

    /// Select the installed grammar with explicit caller bounds for an independent cover.
    /// The cover supplies its own limits for each resource.
    #[must_use]
    pub fn for_cover(extent: PartExtent) -> Self {
        let mut limits = Amounts::ZERO;
        for q in Quantity::ALL {
            limits.set(q, usize::MAX);
        }
        Self {
            selected: Arc::clone(&installed().selected),
            limits,
            extent,
        }
    }

    /// Registration of the source and its media type.
    #[must_use]
    pub fn alias(&self) -> &Alias {
        self.selected.alias()
    }

    /// Select a traversal before inspecting the source.
    /// # Errors
    /// Refuse a withdrawn direction or implementation.
    pub fn plan(&self, direction: Direction) -> Result<&Plan, Code> {
        self.selected.plan(direction)
    }

    /// Return the declared cover and transfer rules.
    /// # Errors
    /// Refuse a missing reader or incompatible model.
    pub fn controls(&self) -> Result<&PartBinding, Code> {
        match self.plan(Direction::Read)?.storage() {
            Storage::Parts(controls) => Ok(controls),
            _ => Err(Code::Bind),
        }
    }

    /// Check the size of the source reconstructed during cover verification.
    /// Exact export additionally requires a write traversal.
    /// # Errors
    /// Refuse a missing reader or a product over the receiver's ceiling.
    pub fn check_cover(&self, len: u64) -> Result<(), Code> {
        self.plan(Direction::Read)?;
        if len > self.limits[Quantity::Product].min(self.limits[Quantity::Input]) as u64 {
            return Err(Code::Limit);
        }
        Ok(())
    }

    /// Scan the complete source and yield physical line ranges to the cover.
    /// Discard all provisional ranges on error.
    /// # Errors
    /// Refuse unavailable or excluded operations, excessive input, cancellation
    /// or a refusal by the visitor. Syntax defects belong to the returned tree.
    pub fn scan<'a, E>(
        &self,
        bytes: &'a [u8],
        stop: &Cancellation,
        refuse: impl Fn(Error) -> E,
        mut line: impl FnMut(Range<usize>) -> Result<(), E>,
    ) -> Result<Document<'a>, E> {
        let plan = self
            .plan(Direction::Read)
            .map_err(|c| refuse(Error::Contract(c)))?;
        let controls = self.controls().map_err(|c| refuse(Error::Contract(c)))?;
        let cap = |v: Option<u64>, q| Some(v.unwrap_or(u64::MAX).min(self.limits[q] as u64));
        let limits = operation::Limits {
            source_bytes: cap(self.extent.source_bytes, Quantity::Input),
            line_bytes: self.extent.line_bytes,
            headers: cap(self.extent.headers, Quantity::Fields),
            parts: cap(self.extent.parts, Quantity::Values),
            depth: cap(self.extent.depth, Quantity::Depth),
        };
        let mut failed = None;
        let mut rules = Rules {
            plan,
            controls,
            limits,
            left: self.limits,
            queued: 1,
            stop,
            line: |range| {
                line(range).map_err(|error| {
                    failed = Some(error);
                    operation::Error::Missing
                })
            },
        };
        let result = operation::scan(bytes, limits, &mut rules);
        if let Some(error) = failed {
            return Err(error);
        }
        result.map_err(|error| {
            refuse(match error {
                operation::Error::Limit(name, limit, actual) => Error::Limit(name, limit, actual),
                operation::Error::Cancel => Error::Contract(Code::Cancel),
                operation::Error::Excluded => Error::Excluded(Arc::new(plan.pin().clone())),
                operation::Error::Missing => Error::Contract(Code::Capability),
            })
        })
    }

    /// Read a complete ordered source without collecting a separate cover.
    /// # Errors
    /// Return the first refusal of the traversal.
    pub fn read<'a>(&self, bytes: &'a [u8], stop: &Cancellation) -> Result<Document<'a>, Error> {
        self.scan(bytes, stop, std::convert::identity, |_| Ok(()))
    }
}

struct Rules<'a, F> {
    plan: &'a Plan,
    controls: &'a PartBinding,
    limits: operation::Limits,
    left: Amounts,
    queued: u64,
    stop: &'a Cancellation,
    line: F,
}

impl<F> Rules<'_, F> {
    fn resolve(&self, op: Algorithm) -> Result<TransferEncoding, operation::Error> {
        use operation::Error::{Excluded, Missing};
        let (_, feature) = op.contract().extension.ok_or(Missing)?;
        let decoder = self.plan.feature(feature).map_err(|e| {
            if e == Code::Excluded {
                Excluded
            } else {
                Missing
            }
        })?;
        Ok(match decoder {
            Algorithm::SevenBitBody => TransferEncoding::SevenBit,
            Algorithm::EightBitBody => TransferEncoding::EightBit,
            Algorithm::BinaryBody => TransferEncoding::Binary,
            Algorithm::Base64Body => TransferEncoding::Base64,
            Algorithm::PrintableBody => TransferEncoding::QuotedPrintable,
            _ => return Err(Missing),
        })
    }

    fn check(&self) -> Result<(), operation::Error> {
        self.stop
            .check()
            .map_err(|_cancelled| operation::Error::Cancel)
    }
}

impl<F: FnMut(Range<usize>) -> Result<(), operation::Error>> operation::Rules for Rules<'_, F> {
    fn line(&mut self, range: Range<usize>) -> Result<(), operation::Error> {
        self.check()?;
        (self.line)(range)
    }
    fn enter(&mut self, size: usize) -> Result<(), operation::Error> {
        self.check()?;
        let q = Quantity::Work;
        self.left.spend(q, size.max(1)).map_err(|_quantity| {
            operation::Error::Limit("work", self.left[q] as u64, size.max(1) as u64)
        })
    }
    fn decoded(&mut self, size: usize) -> Result<(), operation::Error> {
        self.check()?;
        let q = Quantity::Decoded;
        self.left.spend(q, size).map_err(|_quantity| {
            operation::Error::Limit("decoded bytes", self.left[q] as u64, size as u64)
        })
    }
    fn child(&mut self, depth: usize) -> Result<(), operation::Error> {
        self.check()?;
        if self.controls.exclusions.contains(&Feature::NestedParts) {
            return Err(operation::Error::Excluded);
        }
        if let Some(max) = self.limits.depth.filter(|&v| depth as u64 > v) {
            return Err(operation::Error::Limit("part depth", max, depth as u64));
        }
        self.queued += 1;
        if let Some(max) = self.limits.parts.filter(|&v| self.queued > v) {
            return Err(operation::Error::Limit("parts", max, self.queued));
        }
        Ok(())
    }
    fn declared(&self, token: Option<&[u8]>) -> Result<Option<TransferEncoding>, operation::Error> {
        let selected = token.and_then(|token| {
            self.controls
                .transfers
                .iter()
                .find(|r| token.eq_ignore_ascii_case(r.name.as_bytes()))
        });
        if let Some(rule) = selected {
            return self.resolve(rule.operation).map(Some);
        }
        if self.controls.exclusions.contains(&Feature::UnknownTransfer) {
            return Err(operation::Error::Excluded);
        }
        Ok(None)
    }
    fn implicit(&self) -> Result<TransferEncoding, operation::Error> {
        self.resolve(self.controls.implicit)
    }
}

impl Document<'_> {
    /// Part occurrences in source order.
    #[must_use]
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }
    /// Header occurrences including repeated and malformed lines.
    #[must_use]
    pub fn headers(&self) -> &[Header] {
        &self.headers
    }
    /// Preambles, boundaries and epilogues.
    #[must_use]
    pub const fn framing(&self) -> &[Structure] {
        self.framing.as_slice()
    }
    /// Defects in the admitted source.
    #[must_use]
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// Visit a part's decoded body without retaining the output. Discard
    /// provisional bytes on error.
    /// # Errors
    /// Return the declaration or syntax fault in the selected part.
    /// # Panics
    /// Panics if the index is outside the range of [`Self::parts`].
    pub fn visit(&self, index: usize, emit: impl FnMut(&[u8])) -> Result<(), DecodeError<'_>> {
        let part = &self.parts[index];
        operation::transfer::visit(
            &self.source[part.body.clone()],
            &part.transfer_encoding,
            emit,
        )
    }
    /// Return a decoded part or a failure at an absolute source offset.
    /// # Errors
    /// Refuse unsupported declarations and broken transfer syntax.
    /// # Panics
    /// Panics if the index is outside the range of [`Self::parts`].
    pub fn decode(&self, index: usize) -> Result<Vec<u8>, (usize, TransferFailure)> {
        let part = &self.parts[index];
        operation::transfer::decode(&self.source[part.body.clone()], &part.transfer_encoding)
            .map_err(|e| e.retain(part.body.start))
    }
}
