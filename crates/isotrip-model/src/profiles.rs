// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Profile U §U.4 ground statements, emitted only after source admission.

use isotrip_gpd::{Engine, Error as GpdError, MAPPING, Typed};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::{Arguments, Write as _},
    hash::Hash,
};

use isotrip_core::{Budget, Interrupt};
use isotrip_format::{AssetContent, AssetRule};
use purrdf_core::{ContentDigest, FastMap, RdfDatasetBuilder, TermId, datatype::XSD_INTEGER};
use purrdf_lex::allocation::{Memory, Resident, StorageError};

use crate::{Asset, LineOperation, LinesError, UnitError, UnitOptions};

pub(super) struct Generated {
    pub(super) names: Vec<String>,
    pub(super) typed: BTreeMap<usize, Typed>,
}

// Generated terms by their source spelling, filled at first use. A first use
// interns where it always did, so the builder assigns identical term IDs.
#[derive(Default)]
struct Terms {
    predicates: FastMap<&'static str, TermId>,
    integers: FastMap<usize, TermId>,
    kinds: FastMap<&'static str, TermId>,
    // Node IRIs are spelled here before interning.
    node: String,
}

fn recall<K: Eq + Hash>(
    known: &mut FastMap<K, TermId>,
    key: K,
    intern: impl FnOnce() -> Result<TermId, UnitError>,
) -> Result<TermId, UnitError> {
    if let Some(&id) = known.get(&key) {
        return Ok(id);
    }
    let id = intern()?;
    known.try_reserve(1)?;
    known.insert(key, id);
    Ok(id)
}

// Intern a literal from borrowed parts under the builder's resident account.
fn literal(
    builder: &mut RdfDatasetBuilder,
    lexical: &str,
    datatype: Option<&str>,
) -> Result<TermId, StorageError> {
    let live = builder.native_buffer_bytes()?;
    builder.intern_literal_parts_with_memory(
        lexical,
        datatype,
        None,
        None,
        &mut Memory::resume(&mut Resident, live),
    )
}

impl Asset {
    /// Wrap a source as the first asset kind that reads `content`. Unit
    /// admission checks the source. `None` if no rule reads it or the rule
    /// names no media type.
    #[must_use]
    pub fn reading(rules: &[AssetRule], content: AssetContent, source: Vec<u8>) -> Option<Self> {
        let rule = AssetRule::reading(rules, content)?;
        Some(Self {
            profile: rule.profile,
            media: rule.media.as_ref()?.first()?.clone(),
            source,
        })
    }

    /// How the rules read this asset, or `None` if they do not admit it.
    #[must_use]
    pub fn content(&self, rules: &[AssetRule]) -> Option<AssetContent> {
        AssetRule::admitting(rules, self.profile, &self.media).map(|rule| rule.content)
    }
}

pub(super) fn generate(
    assets: &[Asset],
    builder: &mut RdfDatasetBuilder,
    budget: &mut Budget<'_>,
    options: UnitOptions<'_>,
    stop: &isotrip_core::Cancellation,
) -> Result<Generated, UnitError> {
    let mut typed = BTreeMap::new();
    let mut names = Vec::new();
    let mut digests = Vec::new();
    let mut terms = Terms::default();
    for (key, asset) in (1..).zip(assets) {
        asset.charge(budget)?;
        let profile_error = |reason| UnitError::Profile { key, reason };
        let rule = AssetRule::admitting(options.profiles, asset.profile, &asset.media)
            .ok_or_else(|| profile_error("unknown profile or incompatible media"))?;
        let digest = ContentDigest::of(&asset.source).to_hex();
        let iri = format!("https://isotrip.dev/0.2/a/{key}/{digest}");
        let name = format!("{iri}/view");
        let root = builder.intern_iri(&iri)?;
        let graph = builder.intern_iri(&name)?;
        let mut out = Emitter {
            builder,
            budget,
            terms: &mut terms,
            graph,
            iri: &iri,
            root,
            key,
        };
        out.integer(root, "profile", usize::from(asset.profile))?;
        out.string(root, "media", &asset.media)?;
        out.string(root, "sha256", &digest)?;
        out.integer(root, "bytes", asset.source.len())?;
        let text = || {
            let text =
                str::from_utf8(&asset.source).map_err(|source| UnitError::Utf8 { key, source })?;
            if !rule.mark && text.starts_with('\u{feff}') {
                return Err(profile_error("initial byte order mark"));
            }
            Ok(text)
        };
        match rule.content {
            AssetContent::Opaque => {}
            AssetContent::Values => out.tree(text()?, options.tree, stop)?,
            AssetContent::Rows => out.csv(text()?, options.matrix, stop)?,
            AssetContent::Lines => out.lines(text()?, options.lines)?,
            AssetContent::Typed => {
                text()?;
                out.bind(asset, assets, &digests, &mut typed, options, stop)?;
            }
        }
        names.try_reserve(1)?;
        names.push(name);
        digests.try_reserve(1)?;
        digests.push(digest);
    }
    let mut seen = BTreeSet::new();
    for &(target, pin) in options.expected {
        budget.charge(1, pin.len())?;
        if !seen.insert(target)
            || typed
                .get(&target)
                .is_none_or(|value| value.declaration().pin() != pin)
        {
            return Err(GpdError::Bind("missing, repeated or mismatched pin").into());
        }
    }
    Ok(Generated { names, typed })
}

struct Emitter<'a, 'stop> {
    builder: &'a mut RdfDatasetBuilder,
    budget: &'a mut Budget<'stop>,
    terms: &'a mut Terms,
    graph: TermId,
    iri: &'a str,
    root: TermId,
    key: usize,
}

impl Emitter<'_, '_> {
    // `digests` holds the hexadecimal source digest of every earlier asset.
    fn bind(
        &mut self,
        asset: &Asset,
        assets: &[Asset],
        digests: &[String],
        typed: &mut BTreeMap<usize, Typed>,
        options: UnitOptions<'_>,
        stop: &isotrip_core::Cancellation,
    ) -> Result<(), UnitError> {
        let binding =
            Engine::new(self.budget, options.bounds).read_binding(&asset.source, self.key)?;
        let target = &assets[binding.key - 1];
        let content = AssetRule::admitting(options.profiles, target.profile, &target.media)
            .map(|rule| rule.content)
            .filter(|content| matches!(content, AssetContent::Values | AssetContent::Rows));
        if target.profile != binding.profile
            || content.is_none()
            || typed.contains_key(&binding.key)
        {
            return Err(GpdError::Bind("duplicate binding or wrong source profile").into());
        }
        self.budget.charge(1, target.source.len())?;
        if digests[binding.key - 1] != binding.source_hash {
            return Err(GpdError::Bind("source digest mismatch").into());
        }
        let value = if content == Some(AssetContent::Values) {
            Engine::new(self.budget, options.bounds).from_json(&binding.schema, &target.source)?
        } else {
            let invalid = |code| matrix_error(binding.key, code);
            let selected = options
                .matrix
                .ok_or_else(|| invalid(isotrip_matrix::Code::Capability))?;
            let (rows, _) = selected
                .asset()
                .map_err(invalid)?
                .within(target.source.len(), self.budget.remaining().items)
                .read(&target.source, false, stop)
                .map_err(invalid)?;
            for row in &rows {
                self.budget.charge(row.len(), 0)?;
            }
            Engine::new(self.budget, options.bounds).from_cells(&binding.schema, &rows)?
        };
        let iri = format!(
            "https://isotrip.dev/0.2/a/{}/{}",
            binding.key, binding.source_hash
        );
        let source = self.builder.intern_iri(&iri)?;
        let mapping = self.builder.intern_iri(MAPPING)?;
        self.emit(self.root, "binds", source)?;
        self.emit(self.root, "mapping", mapping)?;
        self.integer(self.root, "sourceProfile", usize::from(binding.profile))?;
        self.string(self.root, "schemaHash", &binding.schema_hash)?;
        self.string(self.root, "schema", &binding.schema)?;
        typed.insert(binding.key, value);
        Ok(())
    }

    fn emit(
        &mut self,
        subject: TermId,
        predicate: &'static str,
        object: TermId,
    ) -> Result<(), UnitError> {
        self.budget.charge(1, 0)?;
        let builder = &mut *self.builder;
        let p = recall(&mut self.terms.predicates, predicate, || {
            let iri = format!("https://isotrip.dev/0.2/v#{predicate}");
            Ok(builder.intern_iri(&iri)?)
        })?;
        self.builder
            .push_quad(subject, p, object, Some(self.graph))?;
        Ok(())
    }

    fn integer(
        &mut self,
        subject: TermId,
        predicate: &'static str,
        value: usize,
    ) -> Result<(), UnitError> {
        let builder = &mut *self.builder;
        let text = &mut self.terms.node;
        let id = recall(&mut self.terms.integers, value, || {
            text.clear();
            write!(text, "{value}").map_err(|_format| StorageError::FormattingFailed)?;
            Ok(literal(builder, text, Some(XSD_INTEGER))?)
        })?;
        self.emit(subject, predicate, id)
    }

    fn string(
        &mut self,
        subject: TermId,
        predicate: &'static str,
        value: &str,
    ) -> Result<(), UnitError> {
        let id = literal(self.builder, value, None)?;
        self.emit(subject, predicate, id)
    }

    fn kind(&mut self, node: TermId, kind: &'static str) -> Result<(), UnitError> {
        let builder = &mut *self.builder;
        let id = recall(&mut self.terms.kinds, kind, || {
            Ok(literal(builder, kind, None)?)
        })?;
        self.emit(node, "kind", id)
    }

    // Intern this asset's IRI followed by `path`, spelled in the node buffer.
    fn node(&mut self, path: Arguments<'_>) -> Result<TermId, UnitError> {
        let text = &mut self.terms.node;
        text.clear();
        text.push_str(self.iri);
        text.write_fmt(path)
            .map_err(|_format| StorageError::FormattingFailed)?;
        Ok(self.builder.intern_iri(text)?)
    }

    fn lines(
        &mut self,
        text: &str,
        operation: Option<&dyn LineOperation>,
    ) -> Result<(), UnitError> {
        let key = self.key;
        let refused = |source| match source {
            LinesError::Interrupted(interrupt) => UnitError::Interrupted(interrupt),
            source => UnitError::Lines { key, source },
        };
        let lines = operation
            .ok_or_else(|| {
                LinesError::Capability("E_CAPABILITY: no operation of lines is supplied".into())
            })
            .and_then(|operation| operation.split(text))
            .map_err(refused)?;
        for line in &lines {
            let id = self.node(format_args!("/l/{}", line.index))?;
            self.integer(id, "index", line.index)?;
            self.integer(id, "start", line.start)?;
            self.integer(id, "end", line.end)?;
            self.string(id, "value", line.value)?;
        }
        self.integer(self.root, "lines", lines.len())
    }

    fn csv(
        &mut self,
        text: &str,
        binding: Option<&isotrip_matrix::Binding>,
        stop: &isotrip_core::Cancellation,
    ) -> Result<(), UnitError> {
        let key = self.key;
        let invalid = |code| matrix_error(key, code);
        let binding = binding
            .ok_or_else(|| invalid(isotrip_matrix::Code::Capability))?
            .asset()
            .map_err(invalid)?;
        let mut parent = self.root;
        let summary = binding.visit(
            text.as_bytes(),
            false,
            stop,
            |problem| invalid(problem.code()),
            |field| {
                let (i, j) = (field.row, field.column);
                if j == 0 {
                    parent = self.node(format_args!("/r/{i}"))?;
                    self.integer(parent, "index", i)?;
                }
                let cell = self.node(format_args!("/r/{i}/c/{j}"))?;
                self.emit(cell, "parent", parent)?;
                self.integer(cell, "index", j)?;
                self.string(cell, "value", field.value)
            },
        )?;
        self.integer(self.root, "rows", summary.records)?;
        self.integer(self.root, "columns", summary.width.unwrap_or(0))
    }

    fn tree(
        &mut self,
        text: &str,
        binding: Option<&isotrip_tree::Binding>,
        stop: &isotrip_core::Cancellation,
    ) -> Result<(), UnitError> {
        use isotrip_tree::{Code, Kind};
        let key = self.key;
        let invalid = |source: isotrip_tree::Error| match source.code() {
            Code::Limit => UnitError::Interrupted(Interrupt::Bytes),
            Code::Cancel => UnitError::Interrupted(Interrupt::Cancelled),
            _ => UnitError::Tree { key, source },
        };
        let binding = binding.ok_or_else(|| invalid(Code::Capability.into()))?;
        let values = binding.asset(text, stop).map_err(invalid)?;
        let mut nodes = Vec::new();
        nodes.try_reserve_exact(values.len())?;
        for (index, value) in values.enumerate() {
            self.budget.charge(0, 0)?;
            let item = value.map_err(invalid)?;
            let node = self.node(format_args!("/j/{index}"))?;
            if let Some(parent) = item.parent {
                self.emit(node, "parent", nodes[parent])?;
                self.integer(node, "index", item.ordinal)?;
                if let Some(label) = item.key {
                    self.string(node, "key", &label)?;
                }
            } else {
                self.emit(self.root, "root", node)?;
            }
            nodes.push(node);
            let kind = match item.kind {
                Kind::True | Kind::False => "boolean",
                kind => kind.name(),
            };
            self.kind(node, kind)?;
            if let Some(content) = item.content {
                self.string(node, "value", &content)?;
            }
        }
        Ok(())
    }
}

fn matrix_error(key: usize, source: isotrip_matrix::Code) -> UnitError {
    match source {
        isotrip_matrix::Code::Limit => UnitError::Interrupted(Interrupt::Bytes),
        isotrip_matrix::Code::Cancel => UnitError::Interrupted(Interrupt::Cancelled),
        _ => UnitError::Matrix { key, source },
    }
}
