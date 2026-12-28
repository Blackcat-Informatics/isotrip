// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Structural document scans, source ranges and checked edits.
pub mod dialect;
pub mod heading;
pub mod span;
pub mod split;
pub mod syntax;

use isotrip_format::{Amounts, Quantity};

impl syntax::SyntaxLimits {
    /// Bound a scan by a receiver's byte, scratch, work and nesting ceilings.
    #[must_use]
    pub fn within(limits: &Amounts) -> Self {
        Self {
            source_bytes: limits[Quantity::Input],
            auxiliary_bytes: limits[Quantity::Scratch],
            work: limits[Quantity::Work] as u64,
            containers: limits[Quantity::Depth],
            nesting: limits[Quantity::Depth],
            link_part_bytes: limits[Quantity::Text],
        }
    }

    /// Default admission for a standalone source.
    #[must_use]
    pub fn portable() -> Self {
        Self::within(&Amounts::PORTABLE)
    }
}

use isotrip_format::{
    Algorithm, Alias, BlockRules, Cancellation, Code, Direction, Feature, FormatSpec, HeadingRules,
    OutlineBinding, OutlineRules, Plan, Registry, Storage, Traversals,
};
use std::{borrow::Cow, sync::Arc};

/// Source operations offered by this receiver.
#[must_use]
pub fn registry() -> Registry {
    use Algorithm::{AuthorBlocks, BlockSpans, ChangeLines, DraftLines, HeadingLines, MaskCode};
    Registry::new([
        BlockSpans,
        AuthorBlocks,
        MaskCode,
        HeadingLines,
        ChangeLines,
        DraftLines,
    ])
}

fn installed<T>(select: impl Fn(&'static OutlineRules) -> Option<T>) -> T {
    #[expect(
        clippy::expect_used,
        reason = "The publisher verifies both installed outline traversals."
    )]
    isotrip_format::catalog()
        .carriers()
        .find_map(|(_, spec)| match &spec.storage {
            Storage::Outline(b) => select(&b.rules),
            _ => None,
        })
        .expect("the catalog contains the required outline traversal")
}

/// Installed block splitting and anchor bounds.
/// # Panics
/// Panics if the installed catalog lacks a block traversal.
#[must_use]
pub fn block_rules() -> &'static BlockRules {
    installed(|rules| match rules {
        OutlineRules::Blocks(b) => Some(b),
        OutlineRules::Headings(_) => None,
    })
}

/// Installed heading grammar limits.
/// # Panics
/// Panics if the installed catalog lacks a heading traversal.
#[must_use]
pub fn heading_rules() -> &'static HeadingRules {
    installed(|rules| match rules {
        OutlineRules::Headings(h) => Some(h),
        OutlineRules::Blocks(_) => None,
    })
}

/// An outline reader, its optional directions and the host ceilings.
#[derive(Debug, Clone)]
pub struct Binding(Arc<Source>);

#[derive(Debug)]
struct Source {
    traversals: Traversals,
    limits: Amounts,
}

impl Binding {
    /// Compile a source registration with caller ceilings.
    /// # Errors
    /// Refuse incompatible declarations and operations.
    pub fn compile(
        registry: &Registry,
        alias: Alias,
        spec: Arc<FormatSpec>,
        limits: Amounts,
    ) -> Result<Self, Code> {
        if !matches!(spec.storage, Storage::Outline(_)) {
            return Err(Code::Bind);
        }
        Ok(Self(Arc::new(Source {
            traversals: Traversals::compile(registry, alias, spec)?,
            limits,
        })))
    }

    /// Name and media of the selected source.
    #[must_use]
    pub fn alias(&self) -> &Alias {
        self.0.traversals.alias()
    }

    /// Local ceilings, independent of the declared identity.
    #[must_use]
    pub fn limits(&self) -> &Amounts {
        &self.0.limits
    }

    /// Select a direction.
    /// # Errors
    /// Refuse an unavailable traversal.
    pub fn plan(&self, direction: Direction) -> Result<&Plan, Code> {
        self.0.traversals.plan(direction)
    }

    /// Resolve the selected interpretation before reading a source.
    /// # Errors
    /// Refuse a missing reader or incompatible registration.
    pub fn controls(&self) -> Result<&OutlineBinding, Code> {
        match self.plan(Direction::Read)?.storage() {
            Storage::Outline(binding) => Ok(binding),
            _ => Err(Code::Bind),
        }
    }

    /// Admit a physical heading at its original level.
    /// # Errors
    /// Refuse a forbidden level or exhausted nesting depth.
    pub fn level(&self, level: u32) -> Result<(), Code> {
        if level as usize > self.0.limits[Quantity::Depth] {
            return Err(Code::Limit);
        }
        if self.controls()?.excluded_levels.contains(&level) {
            return Err(Code::Excluded);
        }
        Ok(())
    }

    fn blocks(&self, source: &str, stop: &Cancellation) -> Result<syntax::SyntaxLimits, Code> {
        stop.check().map_err(|_cause| Code::Cancel)?;
        if !matches!(self.controls()?.rules, OutlineRules::Blocks(_)) {
            return Err(Code::Capability);
        }
        if source.len() > self.0.limits[Quantity::Input] {
            return Err(Code::Limit);
        }
        Ok(syntax::SyntaxLimits::within(&self.0.limits))
    }

    /// Read source spans for exact reconstruction and projection.
    /// # Errors
    /// Reject an incompatible syntax, an excluded heading or exhausted resources.
    pub fn scan<'a>(
        &self,
        source: &'a str,
        stop: &Cancellation,
    ) -> Result<syntax::SyntaxDocument<'a>, Code> {
        let limits = self.blocks(source, stop)?;
        let doc = syntax::syntax_with(
            source,
            limits,
            Some(self.0.limits[Quantity::Values]),
            &|| stop.check().is_err(),
        )
        .map_err(|e| syntax_code(&e))?;
        for block in doc.blocks() {
            stop.check().map_err(|_cause| Code::Cancel)?;
            if let syntax::BlockKind::Heading { level, .. } = block.kind {
                self.level(level)?;
            }
        }
        Ok(doc)
    }

    /// Read a source with the authoring rules of its registration.
    /// # Errors
    /// Reject withdrawn features, excluded levels and exhausted resources.
    pub fn authoring<'a>(
        &self,
        source: &'a str,
        stop: &Cancellation,
    ) -> Result<syntax::AuthoringDocument<'a>, Code> {
        let limits = self.blocks(source, stop)?;
        self.plan(Direction::Read)?.feature(Feature::Authoring)?;
        let doc = syntax::authoring_with(
            source,
            limits,
            Some(self.0.limits[Quantity::Values]),
            &|| stop.check().is_err(),
        )
        .map_err(|e| syntax_code(&e))?;
        for heading in doc.headings() {
            stop.check().map_err(|_cause| Code::Cancel)?;
            self.level(heading.level)?;
        }
        Ok(doc)
    }

    /// Replace each complete code span of a decoded text value with one space.
    /// # Errors
    /// Reject a withdrawn feature or exhausted account.
    pub fn mask<'a>(&self, source: &'a str, stop: &Cancellation) -> Result<Cow<'a, str>, Code> {
        let limits = self.blocks(source, stop)?;
        self.plan(Direction::Read)?.feature(Feature::CodeSpans)?;
        let output = syntax::replace_code_spans_with(
            source,
            syntax::CodeSpanLimits {
                source_bytes: limits.source_bytes,
                auxiliary_bytes: limits.auxiliary_bytes,
                work: limits.work,
            },
            self.0.limits[Quantity::Product],
            &|| stop.check().is_err(),
        )
        .map_err(|e| syntax_code(&e))?;
        stop.check().map_err(|_cause| Code::Cancel)?;
        Ok(output)
    }
}

fn syntax_code(error: &syntax::SyntaxError) -> Code {
    match error {
        syntax::SyntaxError::Cancelled => Code::Cancel,
        syntax::SyntaxError::Reference { .. } => Code::Type,
        syntax::SyntaxError::Storage { .. } | syntax::SyntaxError::Limit { .. } => Code::Limit,
    }
}

/// Installed outline traversals for a portable document host.
/// # Panics
/// Panics if publication shipped an invalid outline.
#[must_use]
pub fn portable() -> &'static [Binding] {
    #[expect(
        clippy::expect_used,
        reason = "The publisher verifies each traversal in the installed catalog."
    )]
    static SOURCES: std::sync::LazyLock<Vec<Binding>> = std::sync::LazyLock::new(|| {
        let host = registry();
        isotrip_format::catalog()
            .carriers()
            .filter(|(_, spec)| matches!(spec.storage, Storage::Outline(_)))
            .map(|(alias, spec)| {
                Binding::compile(&host, alias.clone(), Arc::clone(spec), Amounts::PORTABLE)
                    .expect("checked outline registration")
            })
            .collect()
    });
    &SOURCES
}

/// Identity of the definition that refused a source occurrence.
#[derive(Debug)]
pub struct Excluded(pub isotrip_format::Pin);
impl std::fmt::Display for Excluded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} excludes this heading", self.0.id)
    }
}
impl std::error::Error for Excluded {}

/// A heading traversal with one work account across all its scans.
#[derive(Debug)]
pub struct Headings<'a> {
    binding: &'a Binding,
    rules: &'a HeadingRules,
    tags: &'static heading::TagClasses,
    tasks: Vec<&'a str>,
    left: std::cell::Cell<usize>,
    stop: &'a Cancellation,
}

impl Binding {
    /// Open the line traversal for one document.
    /// # Errors
    /// Refuse an incompatible grammar, absent direction or cancellation.
    pub fn headings<'a>(
        &'a self,
        tags: &'static heading::TagClasses,
        stop: &'a Cancellation,
    ) -> Result<Headings<'a>, Code> {
        stop.check().map_err(|_stop| Code::Cancel)?;
        let OutlineRules::Headings(rules) = &self.controls()?.rules else {
            return Err(Code::Capability);
        };
        Ok(Headings {
            binding: self,
            tags,
            rules,
            tasks: rules.tasks.iter().map(String::as_str).collect(),
            left: std::cell::Cell::new(self.0.limits[Quantity::Work]),
            stop,
        })
    }
}

impl<'a> Headings<'a> {
    /// The selected source and its vocabulary in declared order.
    #[must_use]
    pub fn selection(&self) -> (&'a Binding, &[&'a str]) {
        (self.binding, &self.tasks)
    }

    /// Apply the selected vocabulary and ceilings to a structural operation.
    /// # Errors
    /// Return the first admission or operation fault.
    pub fn run<T>(
        &self,
        run: impl FnOnce(&heading::Profile<'_>) -> Result<T, heading::Error>,
    ) -> Result<T, heading::Error> {
        use heading::Error;
        let limits = self.binding.limits();
        let bound = |extent: u32, q| extent.min(u32::try_from(limits[q]).unwrap_or(u32::MAX));
        let nodes = bound(self.rules.nodes, Quantity::Values);
        let check = |cost, level| {
            self.stop.check().map_err(|_cause| Error::Cancel)?;
            self.left.set(
                self.left
                    .get()
                    .checked_sub(cost)
                    .ok_or(Error::Limit("work", limits[Quantity::Work]))?,
            );
            if let Some(level) = level
                && self.binding.level(level).is_err()
            {
                return Err(Error::Excluded);
            }
            Ok(())
        };
        run(&heading::Profile {
            limits: heading::Limits {
                bytes: bound(self.rules.bytes, Quantity::Input),
                nodes: nodes.min(
                    u32::try_from(limits[Quantity::Scratch] / size_of::<heading::Node>())
                        .unwrap_or(u32::MAX),
                ),
                depth: bound(self.rules.depth, Quantity::Depth),
            },
            product: limits[Quantity::Product],
            scratch: limits[Quantity::Scratch],
            tags: self.tags,
            tasks: &self.tasks,
            check: &check,
        })
    }
}
