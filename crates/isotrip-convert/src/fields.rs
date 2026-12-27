// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Resolution of declared fields over the predicates of a dataset.

use super::{Cancellation, Error, Result};
use purrdf_core::RdfDataset;
use std::collections::BTreeSet;

/// The most fields, source predicates or bindings one declaration admits.
pub(super) const MOST: usize = 1024;

/// Field names and RDF properties bound by a target declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// Output name. Names must be unique and nonempty.
    pub name: String,
    /// IRI of an accepted predicate or superproperty, compared as written.
    pub property: String,
}

/// A caller's statement that one field reads one source predicate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// IRI of the source predicate, compared as written.
    pub source: String,
    /// Name of the declared [`Field`] that reads the predicate.
    pub field: String,
}

/// How declared fields find their source predicates.
/// The default accepts exact predicates only.
#[derive(Debug, Default, Clone, Copy)]
pub struct Resolution<'a> {
    /// Explicit correspondences, at most one for each field.
    pub bindings: &'a [Binding],
    /// The inference to request for a field that neither a binding nor an exact
    /// predicate resolves. Absent means that no inference runs.
    pub inference: Option<Semantics<'a>>,
}

/// An inference that the caller selects and supplies.
#[derive(Debug, Clone, Copy)]
pub struct Semantics<'a> {
    /// The evaluator.
    pub operation: &'a dyn Inference,
    /// The statements it reasons over.
    pub schema: &'a RdfDataset,
    /// The limits it runs under.
    pub limits: InferenceLimits,
}

/// Limits on one inference. An evaluator states how it counts against them,
/// and one that would exceed a limit reports [`InferenceError::Incomplete`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InferenceLimits {
    /// Stored facts.
    pub stored_facts: u64,
    /// Join steps.
    pub join_steps: u64,
    /// Bytes of retained term text.
    pub term_bytes: u64,
}

/// Why a requested inference gave no complete answer.
#[derive(Debug)]
pub enum InferenceError {
    /// The evaluator cannot serve this request, for example because it is not
    /// installed, it refuses the schema or its answer names an unknown position.
    Unavailable(Error),
    /// The caller cancelled the operation.
    Cancelled,
    /// The evaluator ended before its answer was complete, for example at a
    /// limit.
    Incomplete(Error),
}

impl std::fmt::Display for InferenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(cause) => write!(f, "inference unavailable: {cause}"),
            Self::Cancelled => f.write_str("inference cancelled"),
            Self::Incomplete(cause) => write!(f, "inference incomplete: {cause}"),
        }
    }
}

impl std::error::Error for InferenceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unavailable(cause) | Self::Incomplete(cause) => Some(cause.as_ref()),
            Self::Cancelled => None,
        }
    }
}

/// An evaluator of property inclusion.
pub trait Inference: std::fmt::Debug {
    /// Return every pair of positions `(source, property)` for which `schema`
    /// entails, in its default graph, that `sources[source]` is a subproperty
    /// of `properties[property]`. Statements in a named graph do not count.
    ///
    /// Stay within `limits` and observe `stop` while running. A returned set
    /// holds every such pair under the semantics that the implementation
    /// states, and an implementation states which entailments it leaves out.
    /// # Errors
    /// Return the [`InferenceError`] that states why no such set exists.
    fn subproperties(
        &self,
        schema: &RdfDataset,
        sources: &[String],
        properties: &[&str],
        limits: InferenceLimits,
        stop: &Cancellation,
    ) -> std::result::Result<BTreeSet<(usize, usize)>, InferenceError>;
}

fn validate(bindings: &[Binding], source: &[String], target: &[Field]) -> Result<()> {
    let mut names = BTreeSet::new();
    if target.is_empty()
        || target.len() > MOST
        || source.len() > MOST
        || bindings.len() > MOST
        || target
            .iter()
            .any(|f| f.name.is_empty() || !names.insert(f.name.as_str()))
    {
        return Err("invalid field declaration".into());
    }
    let mut bound = BTreeSet::new();
    if bindings
        .iter()
        .any(|b| !names.contains(b.field.as_str()) || !bound.insert(b.field.as_str()))
    {
        return Err("invalid field binding".into());
    }
    let mut iris = purrdf_core::RdfDatasetBuilder::new();
    for iri in source
        .iter()
        .chain(target.iter().map(|f| &f.property))
        .chain(bindings.iter().map(|b| &b.source))
    {
        iris.intern_iri(iri)?;
    }
    Ok(())
}

fn infer(
    semantics: Semantics<'_>,
    sources: &[String],
    properties: &[&str],
    stop: &Cancellation,
) -> std::result::Result<BTreeSet<(usize, usize)>, InferenceError> {
    if stop.requested() {
        return Err(InferenceError::Cancelled);
    }
    let pairs = semantics.operation.subproperties(
        semantics.schema,
        sources,
        properties,
        semantics.limits,
        stop,
    )?;
    if stop.requested() {
        return Err(InferenceError::Cancelled);
    }
    if pairs
        .iter()
        .any(|&(source, property)| source >= sources.len() || property >= properties.len())
    {
        return Err(InferenceError::Unavailable(
            "the answer names an unknown position".into(),
        ));
    }
    Ok(pairs)
}

/// Resolve each field of `target` to the index of one predicate in `source`,
/// in declaration order.
///
/// A field with a binding reads the bound predicate and nothing else. Any other
/// field reads the predicate equal to its property. A field with neither
/// resolves through the selected inference, which runs at most once per call and
/// not at all when every field has a binding or an exact predicate. Without a
/// selected inference no reasoning happens.
/// # Errors
/// Reject a malformed declaration: no fields, more than 1024 fields, predicates
/// or bindings, an empty or repeated field name, a binding that names no field
/// or a bound field, or an IRI that the RDF model refuses. Reject a field with
/// no correspondence
/// and a field with several inferred candidates. Return [`InferenceError`] when
/// the requested inference fails or `stop` is set around it.
pub fn correspond(
    resolution: &Resolution<'_>,
    source: &[String],
    target: &[Field],
    stop: &Cancellation,
) -> Result<Vec<usize>> {
    validate(resolution.bindings, source, target)?;
    let missing = |field: &Field| Error::from(format!("no correspondence for {}", field.name));
    let position = |iri: &str| source.iter().position(|s| s == iri);
    let direct = target
        .iter()
        .map(
            |field| match resolution.bindings.iter().find(|b| b.field == field.name) {
                Some(binding) => position(&binding.source)
                    .map(Some)
                    .ok_or_else(|| missing(field)),
                None => Ok(position(&field.property)),
            },
        )
        .collect::<Result<Vec<_>>>()?;
    // The properties of the fields that are still open, in declaration order.
    let open: Vec<&str> = target
        .iter()
        .zip(&direct)
        .filter(|(_, index)| index.is_none())
        .map(|(field, _)| field.property.as_str())
        .collect();
    let pairs = match resolution.inference {
        Some(semantics) if !open.is_empty() => infer(semantics, source, &open, stop)?,
        _ => BTreeSet::new(),
    };
    let mut property = 0..open.len();
    target
        .iter()
        .zip(direct)
        .map(|(field, direct)| {
            if let Some(index) = direct {
                return Ok(index);
            }
            let property = property.next().ok_or_else(|| missing(field))?;
            let mut matches = (0..source.len()).filter(|&index| pairs.contains(&(index, property)));
            let Some(index) = matches.next() else {
                return Err(missing(field));
            };
            if matches.next().is_some() {
                return Err(format!("ambiguous correspondence for {}", field.name).into());
            }
            Ok(index)
        })
        .collect()
}
