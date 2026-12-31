// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Compile the document grammar against the native codec registry.
use super::{Error, RdfLimits};
use isotrip_format::{
    Algorithm, Alias, Amounts, Code, DatasetBinding, DatasetUse, Direction, Feature, Graphs, Plan,
    Quantity, Registry, Storage, Traversals,
};
use purrdf_rdf::NativeRdfFormat;
use std::sync::{Arc, LazyLock};

/// Operations provided by the native dataset adapter.
#[must_use]
pub fn registry() -> Registry {
    Registry::new([
        Algorithm::DatasetText,
        Algorithm::QuotedObject,
        Algorithm::DirectionTag,
        Algorithm::GraphName,
        Algorithm::RetainSource,
        Algorithm::DocumentBase,
        Algorithm::FieldTerms,
    ])
}

/// A document grammar, exact storage selection and receiver permissions.
#[derive(Clone, Debug)]
pub struct Binding {
    plans: Arc<Traversals>,
    pub(super) format: NativeRdfFormat,
    route: String,
    limits: Amounts,
}

/// Resolve a declared grammar and check its graph and base capabilities.
/// # Errors
/// Return a capability refusal for an unavailable grammar or a binding
/// refusal for declarations that conflict with the grammar.
pub fn grammar(rules: &DatasetBinding) -> Result<NativeRdfFormat, Code> {
    let format = NativeRdfFormat::all()
        .find(|f| {
            f.media_type() == rules.grammar
                && f.tokenizer_carries_spans()
                && f.carries_star()
                && f.carries_direction()
        })
        .ok_or(Code::Capability)?;
    let graphs = if format.carries_empty_named_graphs() {
        Graphs::Declared
    } else if format.supports_datasets() {
        Graphs::Occupied
    } else {
        Graphs::Default
    };
    if rules.relative != format.admits_relative_iri()
        || rules.graphs != graphs
        || format.is_line_oriented() == rules.parser_memory.is_some()
    {
        return Err(Code::Bind);
    }
    Ok(format)
}

/// Resolve the selected plans once for discovery, conversion and verification.
/// # Errors
/// Refuse duplicate selections, incompatible pins and unsupported grammars.
pub fn bindings(
    registry: &Registry,
    storage: &[(Alias, Plan)],
    limits: Amounts,
) -> Result<Vec<Binding>, Code> {
    let mut result = Vec::new();
    for (alias, base) in registry.carriers() {
        if !matches!(base.storage, Storage::Dataset(_)) {
            continue;
        }
        let mut matches = storage.iter().filter(|(key, _)| key == alias);
        let spec = if let Some((_, plan)) = matches.next() {
            if matches.next().is_some() {
                return Err(Code::Conflict);
            }
            plan.require(Direction::Read)?;
            plan.check_alias(alias)?;
            plan.definition()
        } else {
            Arc::clone(base)
        };
        let Storage::Dataset(rules) = &spec.storage else {
            return Err(Code::Bind);
        };
        let format = grammar(rules)?;
        let route = rules.route.clone();
        let plans = Arc::new(Traversals::compile(registry, alias.clone(), spec)?);
        result.push(Binding {
            plans,
            format,
            route,
            limits,
        });
    }
    Ok(result)
}

/// Portable bindings for the installed catalog.
/// # Panics
/// Panics if the embedded distribution has an invalid native definition.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "The publication check validates the embedded definitions."
)]
pub fn installed() -> &'static [Binding] {
    static INSTALLED: LazyLock<Vec<Binding>> = LazyLock::new(|| {
        let limits = Amounts::MAX;
        bindings(&registry(), &[], limits).expect("invalid embedded dataset definitions")
    });
    &INSTALLED
}

/// Resolve one internal role from the trusted distribution. A supplied
/// catalog cannot take over an internal document by declaring the same role.
/// # Panics
/// Panics if the distribution lacks a unique carrier for the role.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "Internal roles are required in the embedded distribution."
)]
pub fn internal(role: DatasetUse) -> &'static Binding {
    let mut candidates = installed()
        .iter()
        .filter(|binding| binding.rules().is_ok_and(|r| r.usage == Some(role)));
    let binding = candidates.next().expect("missing internal dataset carrier");
    assert!(
        candidates.next().is_none(),
        "ambiguous internal dataset carrier"
    );
    binding
}

impl Binding {
    /// Name and original pin of this registration.
    #[must_use]
    pub fn alias(&self) -> &Alias {
        self.plans.alias()
    }

    /// Operation name shared by compatible dataset endpoints.
    #[must_use]
    pub fn route(&self) -> &str {
        &self.route
    }

    /// The reader or writer for the selected definition.
    /// # Errors
    /// Return a capability refusal for a withdrawn traversal.
    pub fn plan(&self, direction: Direction) -> Result<&Plan, Code> {
        self.plans.plan(direction)
    }

    /// The selected physical and logical rules.
    /// # Errors
    /// Refuse an unavailable reader or the wrong model.
    pub fn rules(&self) -> Result<&DatasetBinding, Code> {
        match self.plan(Direction::Read)?.storage() {
            Storage::Dataset(rules) => Ok(rules),
            _ => Err(Code::Bind),
        }
    }

    pub(super) fn feature(&self, f: Feature) -> Result<(), Error> {
        let reader = self.plan(Direction::Read)?;
        reader.feature(f).map(drop).map_err(|code| {
            if code == Code::Excluded {
                Error::Excluded(Box::new(reader.pin().clone()), f)
            } else {
                Error::Registration(code)
            }
        })
    }

    /// Lower the ceilings of all selected grammars to those of the receiver.
    pub fn constrain(bindings: &mut [Self], limits: Amounts) {
        for binding in bindings {
            binding.limits.intersect(limits);
        }
    }

    /// Intersect the declaration and receiver ceilings with the operation budget.
    /// # Errors
    /// Refuse a binding without an available reader.
    pub fn restrict(&self, mut limits: RdfLimits) -> Result<RdfLimits, Code> {
        let rules = self.rules()?;
        let cap = |q, declared: u32| self.limits[q].min(declared as usize);
        limits.input = limits.input.min(cap(Quantity::Input, rules.bytes));
        limits.output = limits.output.min(cap(Quantity::Product, rules.bytes));
        if let Some(memory) = rules.parser_memory {
            limits.parser_memory = limits.parser_memory.min(cap(Quantity::Scratch, memory));
        }
        let work = cap(Quantity::Work, rules.work) as u64;
        limits.parser_work = limits.parser_work.min(work);
        limits.comparison.credit = limits.comparison.credit.min(work);
        limits.comparison.label_bytes = limits
            .comparison
            .label_bytes
            .min(self.limits[Quantity::Scratch] as u64);
        for model in [&mut limits.model, &mut limits.comparison.input] {
            model.items = model.items.min(self.limits[Quantity::Values]);
            model.bytes = model.bytes.min(self.limits[Quantity::Scratch]);
        }
        Ok(limits)
    }

    pub(super) fn rows(&self) -> usize {
        self.limits[Quantity::Quads]
    }
}
