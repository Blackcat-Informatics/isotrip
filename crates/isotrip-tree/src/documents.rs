// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Registered document trees, lexical streams and typed application values.
mod edit;
mod typed;
use crate::{Error, assignment, operation::flow::lex, refusal, stream};
use isotrip_format::{
    Alias, Amounts, Cancellation, Code, Direction, DocumentBinding, DocumentRules, Feature,
    FormatSpec, Quantity, Registry, Storage, StreamExtent,
};
use std::sync::{Arc, LazyLock};

#[expect(
    clippy::expect_used,
    reason = "The distribution test checks the installed traversals."
)]
fn installed<T>(choose: impl Fn(&'static DocumentBinding) -> Option<T>) -> T {
    isotrip_format::catalog()
        .carriers()
        .find_map(|(_, spec)| match &spec.storage {
            Storage::Documents(d) => choose(d),
            _ => None,
        })
        .expect("the catalog contains the required document traversal")
}

/// Installed controls for table assignments.
/// # Panics
/// Panics if the distribution lacks the table traversal.
#[must_use]
pub fn assignments() -> &'static DocumentBinding {
    installed(|d| matches!(d.rules, DocumentRules::Assignments).then_some(d))
}

/// Installed controls for independent document roots.
/// # Panics
/// Panics if the distribution lacks a stream traversal.
#[must_use]
pub fn streams() -> (&'static DocumentBinding, &'static StreamExtent) {
    installed(|d| match &d.rules {
        DocumentRules::Stream(s) => Some((d, s)),
        DocumentRules::Assignments => None,
    })
}

/// Receiver ceilings that accommodate each installed document extent.
/// # Panics
/// Panics if the distribution lacks a document traversal.
#[must_use]
pub fn ceilings() -> Amounts {
    let mut limits = Amounts::PORTABLE;
    let (d, s) = streams();
    let a = assignments();
    for (q, amount) in [
        (Quantity::Input, a.bytes.max(d.bytes)),
        (Quantity::Product, a.bytes.max(d.bytes)),
        (Quantity::Values, a.nodes.max(d.nodes)),
        (Quantity::Depth, a.depth.max(d.depth)),
        (Quantity::Quads, s.statements),
        (
            Quantity::Scratch,
            a.model_bytes
                .max(d.model_bytes)
                .max(s.projection_bytes)
                .max(s.decode_bytes)
                .max(s.partition_bytes)
                .max(s.numeric_bytes),
        ),
        (Quantity::Work, s.numeric_work),
    ] {
        limits.set(q, amount as usize);
    }
    limits
}

/// Installed document registrations and their compiled operations.
/// # Panics
/// Panics on an invalid distribution.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "The distribution test checks the installed traversals."
)]
pub fn portable() -> &'static [Binding] {
    static BINDINGS: LazyLock<Vec<Binding>> = LazyLock::new(|| {
        let registry = crate::registry();
        isotrip_format::catalog()
            .carriers()
            .filter(|(_, s)| matches!(s.storage, Storage::Documents(_)))
            .map(|(a, s)| {
                Binding::compile(&registry, a.clone(), Arc::clone(s), ceilings())
                    .expect("installed document traversal compiles")
            })
            .collect()
    });
    &BINDINGS
}

/// Stream syntax ceilings committed to the source identity.
#[must_use]
pub fn syntax(d: &DocumentBinding, s: &StreamExtent) -> lex::SyntaxStreamLimits {
    lex::SyntaxStreamLimits {
        syntax: lex::SyntaxLimits {
            max_input_bytes: d.bytes as usize,
            max_allocation_bytes: d.model_bytes as usize,
            max_occurrences: u64::from(d.nodes),
            max_depth: d.depth as usize,
            aliases: s.aliases,
        },
        max_documents: s.documents as usize,
    }
}

fn typed(
    mut syntax: lex::SyntaxStreamLimits,
    s: &StreamExtent,
    limits: &Amounts,
) -> (stream::ReadLimits, stream::WriteLimits) {
    syntax.max_documents = syntax.max_documents.min(s.typed_documents as usize);
    let scan = syntax.syntax;
    (
        stream::ReadLimits {
            syntax,
            core: lex::SyntaxProjectionLimits {
                max_allocation_bytes: scan.max_allocation_bytes,
                max_nodes: scan.max_occurrences,
                max_depth: scan.max_depth,
                max_numeric_work: u64::from(s.numeric_work).min(limits[Quantity::Work] as u64),
                max_numeric_bytes: (s.numeric_bytes as usize).min(limits[Quantity::Scratch]),
            },
        },
        stream::WriteLimits {
            max_documents: syntax.max_documents,
            max_depth: scan.max_depth,
            max_document_bytes: scan.max_input_bytes.min(limits[Quantity::Product]),
            max_allocation_bytes: scan.max_allocation_bytes,
        },
    )
}

pub(crate) fn stream_limits() -> (stream::ReadLimits, stream::WriteLimits) {
    let (d, s) = streams();
    typed(syntax(d, s), s, &ceilings())
}

/// The selected traversal and the receiving application's ceilings.
pub type Binding = crate::Registration<()>;

/// The native occurrences of an admitted source. A stream retains deferred keys.
#[derive(Debug)]
pub enum Source<'a> {
    /// Full table, statement and key occurrence lists.
    Assignments(&'a str, assignment::Parsed),
    /// Original syntax, markers and aliases without scalar resolution.
    Stream(lex::SyntaxStream<'a>),
}

pub(super) const fn scan_error(error: &lex::Error) -> Code {
    use lex::ErrorKind as Kind;
    match error.kind() {
        Kind::Allocation { .. }
        | Kind::Depth { .. }
        | Kind::Nodes { .. }
        | Kind::Input { .. }
        | Kind::Documents { .. }
        | Kind::Storage(_)
        | Kind::NumericWork { .. }
        | Kind::NumericOutput { .. } => Code::Limit,
        _ => Code::Type,
    }
}

impl Binding {
    /// Compile the available directions of one document registration.
    /// # Errors
    /// Reject an incompatible registration or malformed declaration.
    pub fn compile(
        registry: &Registry,
        alias: Alias,
        spec: Arc<FormatSpec>,
        limits: Amounts,
    ) -> Result<Self, Code> {
        if !matches!(spec.storage, Storage::Documents(_)) {
            return Err(Code::Bind);
        }
        Self::registered(registry, alias, spec, limits, ())
    }

    /// Compile caller-supplied cover controls under the matching installed reader.
    /// The declaration supplies the extent when there are no receiver ceilings.
    /// # Errors
    /// Refuse an unknown traversal, incompatible binding or invalid declaration.
    pub fn standalone(controls: DocumentBinding) -> Result<Self, Code> {
        let base = portable()
            .iter()
            .find(|binding| {
                binding.controls().is_ok_and(|d| {
                    std::mem::discriminant(&d.rules) == std::mem::discriminant(&controls.rules)
                })
            })
            .ok_or(Code::Capability)?;
        if base.controls()? == &controls {
            return Ok(base.clone());
        }
        let mut spec = base.plan(Direction::Read)?.definition();
        let mut limits = base.receiver.limits;
        for (quantity, bound) in [
            (Quantity::Input, controls.bytes),
            (Quantity::Product, controls.bytes),
            (Quantity::Values, controls.nodes),
            (Quantity::Depth, controls.depth),
            (Quantity::Work, controls.nodes),
            (Quantity::Scratch, controls.model_bytes),
        ] {
            limits.set(quantity, limits[quantity].max(bound as usize));
        }
        if let DocumentRules::Stream(s) = &controls.rules {
            let scratch = s
                .partition_bytes
                .max(s.decode_bytes)
                .max(s.projection_bytes)
                .max(s.numeric_bytes);
            limits.set(
                Quantity::Work,
                limits[Quantity::Work].max(s.numeric_work as usize),
            );
            limits.set(
                Quantity::Scratch,
                limits[Quantity::Scratch].max(scratch as usize),
            );
            limits.set(Quantity::Quads, s.statements as usize);
        }
        Arc::make_mut(&mut spec).storage = Storage::Documents(controls);
        Self::compile(&crate::registry(), base.alias().clone(), spec, limits)
    }

    /// Declared identity and extent, before applying receiver ceilings.
    /// # Errors
    /// Refuse an unavailable reader.
    pub fn controls(&self) -> Result<&DocumentBinding, Code> {
        match self.plan(Direction::Read)?.storage() {
            Storage::Documents(binding) => Ok(binding),
            _ => Err(Code::Bind),
        }
    }

    /// Check whether earlier admission of this source also covers this receiver.
    /// A fresh compilation or different ceilings require a fresh scan, even for
    /// an identical definition, because operations can be withdrawn separately.
    /// # Errors
    /// Refuse a different registration or pin, or a missing reader.
    pub fn admits_scan_from(&self, previous: &Self) -> Result<bool, Error> {
        if self.alias() != previous.alias()
            || self.plan(Direction::Read)?.pin() != previous.plan(Direction::Read)?.pin()
        {
            return Err(Code::Bind.into());
        }
        Ok(Arc::ptr_eq(&self.receiver, &previous.receiver))
    }

    /// Admit the length of the original source before reconstructing its cover.
    /// # Errors
    /// Refuse a missing reader or a source exceeding the input or product ceiling.
    pub fn admit_reconstruction(&self, bytes: u64) -> Result<(), Error> {
        let limit = self.receiver.limits[Quantity::Input]
            .min(self.receiver.limits[Quantity::Product])
            .min(self.controls()?.bytes as usize);
        if bytes > limit as u64 {
            return Err(Code::Limit.into());
        }
        Ok(())
    }

    fn assignment_bounds(d: &DocumentBinding, left: &Amounts) -> assignment::Bounds {
        let mut b = assignment::Bounds::from(d);
        b.max_source_bytes = b.max_source_bytes.min(left[Quantity::Input] as u64);
        b.max_nodes = b.max_nodes.min(
            u32::try_from(left[Quantity::Values].min(left[Quantity::Work])).unwrap_or(u32::MAX),
        );
        b.max_depth = b
            .max_depth
            .min(u32::try_from(left[Quantity::Depth]).unwrap_or(u32::MAX));
        b.max_model_bytes = b.max_model_bytes.min(left[Quantity::Scratch] as u64);
        b
    }

    fn stream_bounds(
        d: &DocumentBinding,
        s: &StreamExtent,
        left: &Amounts,
    ) -> lex::SyntaxStreamLimits {
        let mut bounds = syntax(d, s);
        let scan = &mut bounds.syntax;
        scan.max_input_bytes = scan.max_input_bytes.min(left[Quantity::Input]);
        scan.max_allocation_bytes = scan.max_allocation_bytes.min(left[Quantity::Scratch]);
        scan.max_occurrences = scan
            .max_occurrences
            .min(left[Quantity::Values].min(left[Quantity::Work]) as u64);
        scan.max_depth = scan.max_depth.min(left[Quantity::Depth]);
        bounds.max_documents = bounds
            .max_documents
            .min(left[Quantity::Values])
            .min(left[Quantity::Work]);
        bounds
    }

    /// Admit the entire lexical source under the selected reader.
    /// # Errors
    /// Reject invalid syntax, exclusions, missing capabilities, limits and cancellation.
    pub fn read<'a>(&self, bytes: &'a [u8], stop: &Cancellation) -> Result<Source<'a>, Error> {
        let mut left = self.receiver.limits;
        self.scan(bytes, &mut left, stop, assignment::Retain::Source)
    }

    fn scan<'a>(
        &self,
        bytes: &'a [u8],
        left: &mut Amounts,
        stop: &Cancellation,
        retain: assignment::Retain,
    ) -> Result<Source<'a>, Error> {
        let plan = self.plan(Direction::Read)?;
        let d = self.controls()?;
        let check = || stop.check().map_err(|_stop| Code::Cancel);
        check()?;
        let available = *left;
        let mut charge = || {
            check()?;
            left.spend(Quantity::Work, 1).map_err(|_q| Code::Limit)
        };
        let require = |feature| {
            plan.feature(feature)
                .map_err(|_code| refusal(plan, feature))
        };
        let source = match &d.rules {
            DocumentRules::Assignments => {
                use assignment::{Float, Integers, Kind, Scalar};
                let bounds = Self::assignment_bounds(d, &available);
                // The scan takes the widest range. The definition decides below
                // whether an integer beyond the signed range is admitted.
                let (text, parsed) =
                    assignment::parse_bytes(bytes, bounds, Integers::Unsigned, retain)
                        .map_err(Error::Assignment)?;
                for node in &parsed.0 {
                    charge()?;
                    match node.kind {
                        Kind::Scalar(
                            Scalar::LocalTime(_)
                            | Scalar::OffsetDateTime(_)
                            | Scalar::LocalDateTime(_)
                            | Scalar::LocalDate(_),
                        ) => {
                            require(Feature::TemporalValue)?;
                        }
                        Kind::Scalar(Scalar::Unsigned(_)) => {
                            require(Feature::WideInteger)?;
                        }
                        Kind::Scalar(Scalar::Float(Float::Infinity { .. } | Float::Nan { .. }))
                            if d.exclusions.contains(&Feature::NonFiniteNumber) =>
                        {
                            return Err(refusal(plan, Feature::NonFiniteNumber));
                        }
                        _ => (),
                    }
                }
                Source::Assignments(text, parsed)
            }
            DocumentRules::Stream(s) => {
                if bytes.len() > available[Quantity::Input].min(d.bytes as usize) {
                    return Err(Code::Limit.into());
                }
                let text = std::str::from_utf8(bytes).map_err(Error::Utf8)?;
                let syntax = lex::read_syntax_stream_with(
                    text,
                    Self::stream_bounds(d, s, &available),
                    lex::SyntaxKeyPolicy::Deferred,
                )
                .map_err(Error::Stream)?;
                if syntax.documents().len() > 1 {
                    require(Feature::FurtherDocument)?;
                }
                for (_, node) in syntax.nodes() {
                    charge()?;
                    if matches!(node.kind, lex::NodeKind::Alias { .. }) {
                        require(Feature::Alias)?;
                    }
                }
                Source::Stream(syntax)
            }
        };
        check()?;
        Ok(source)
    }
}
