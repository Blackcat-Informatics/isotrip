// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! RDFS property inference for isotrip field mappings.
//!
//! Supply an [`Rdfs`] and [`LIMITS`] in the
//! [`Semantics`](isotrip_convert::Semantics) of a
//! [`Resolution`](isotrip_convert::Resolution). The `PurRDF` entailment engine
//! computes the closure.

use isotrip_convert::{Cancellation, Error, Inference, InferenceError, InferenceLimits, Stop};
use purrdf_core::{RdfDataset, TermRef};
use purrdf_datalog::StopSignal;
use purrdf_datalog::seminaive::EvalOptions;
use purrdf_entail::{Construct, EntailError, ImportMap, Materialization, materialize_with_imports};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The limits for a portable field mapping: 100,000 stored facts, 2,000,000
/// join steps and 8 MiB of term text.
pub const LIMITS: InferenceLimits = InferenceLimits {
    stored_facts: 100_000,
    join_steps: 2_000_000,
    term_bytes: 8 << 20,
};

const SUB_PROPERTY_OF: &str = "http://www.w3.org/2000/01/rdf-schema#subPropertyOf";

/// Property inclusion under the RDFS closure that the `PurRDF` engine
/// materializes over the statements of the schema.
///
/// The answer holds every inclusion between IRIs that the engine derives in
/// the default graph from the statements of the schema and the finite RDF and
/// RDFS axiomatic triples. RDFS entails two kinds of inclusion that the answer
/// lacks:
///
/// - `rdfs:isDefinedBy` below `rdfs:seeAlso`. The engine uses this axiom as a
///   premise and does not restate it, so every inclusion that follows from it
///   is present.
/// - Every inclusion that depends on the axioms of a container membership
///   property, such as `rdf:_1`, unless the schema types that property as
///   `rdfs:ContainerMembershipProperty`. For an untyped property the answer
///   holds only the inclusions that the schema states or that follow from
///   stated ones. A predicate that only an axiom relates to a field neither
///   matches the field nor makes it ambiguous.
///
/// A schema that needs one of them states it. The engine passes the limits to
/// the closure of the default graph and of each named graph, although a named
/// graph adds no inclusion.
///
/// Cancellation reports [`InferenceError::Cancelled`]. A passed limit, a
/// closure that the engine cannot store or build and a closure without the
/// complete rule table report [`InferenceError::Incomplete`].
///
/// The closure covers the schema together with every document that it
/// imports. An import is an `owl:imports` statement, in the schema or in an
/// imported document, about one of these nodes: an ontology header, a SHACL
/// shapes graph, a node whose `owl:versionIRI` names one of the two, or the
/// IRI under which a document is supplied. The schema holds a document when
/// it holds the `owl:Ontology` header, the shapes graph declaration or the
/// `owl:versionIRI` of that name, and [`Rdfs::import`] supplies one. The
/// evaluator reads no file and no network location. An import of a document
/// that neither the schema nor the evaluator holds reports
/// [`InferenceError::Incomplete`]. An `owl:imports` statement about any other
/// node is data and refuses nothing.
///
/// A request under another token than the one this evaluator holds, a
/// supplied document that the schema does not import and every other refusal
/// of the engine report [`InferenceError::Unavailable`].
#[derive(Debug, Clone)]
pub struct Rdfs {
    stop: Arc<Cancellation>,
    imports: ImportMap,
}

impl Rdfs {
    /// Evaluate under `stop`, which also stops a closure that is running.
    /// Pass the token of the engine that requests the inference. A second
    /// engine with its own token needs its own evaluator.
    #[must_use]
    pub fn new(stop: Arc<Cancellation>) -> Self {
        Self {
            stop,
            imports: ImportMap::default(),
        }
    }

    /// Supply `document` as the document that a schema imports under `iri`.
    /// # Errors
    /// Reject an `iri` that is not absolute or that already names a supplied
    /// document.
    pub fn import(mut self, iri: &str, document: Arc<RdfDataset>) -> Result<Self, Error> {
        self.imports.try_insert(iri, document)?;
        Ok(self)
    }
}

impl Inference for Rdfs {
    fn subproperties(
        &self,
        schema: &RdfDataset,
        sources: &[String],
        properties: &[&str],
        limits: InferenceLimits,
        stop: &Cancellation,
    ) -> Result<BTreeSet<(usize, usize)>, InferenceError> {
        if !std::ptr::eq(Arc::as_ptr(&self.stop), stop) {
            return Err(InferenceError::Unavailable(
                "the evaluator holds another cancellation token than the engine".into(),
            ));
        }
        let options = EvalOptions::default()
            .with_max_stored_facts(limits.stored_facts)
            .with_max_join_steps(limits.join_steps)
            .with_max_term_arena_bytes(limits.term_bytes);
        let signal: Arc<dyn StopSignal> = Arc::new(Stop(Arc::clone(&self.stop)));
        let (closure, report) = materialize_with_imports(
            schema,
            Materialization::Rdfs,
            &self.imports,
            &options,
            Some(&signal),
        )
        .map_err(|error| match error {
            EntailError::Stopped => InferenceError::Cancelled,
            EntailError::UnresolvedImport(iri) => InferenceError::Incomplete(
                format!(
                    "no document for the import of <{iri}>: neither the schema nor the evaluator holds it"
                )
                .into(),
            ),
            EntailError::Evaluate(_)
            | EntailError::Chase(_)
            | EntailError::Storage(_)
            | EntailError::Build(_)
            | EntailError::Dataset { .. } => InferenceError::Incomplete(error.into()),
            _ => InferenceError::Unavailable(error.into()),
        })?;
        if !report.completeness().is_exact() {
            return Err(InferenceError::Incomplete(
                "the closure lacks rules of the RDFS table".into(),
            ));
        }
        for boundary in report.boundaries() {
            match boundary.construct() {
                // None of these withholds an inclusion between IRIs in the
                // default graph, apart from those that the contract of `Rdfs`
                // names. A resolved import is one whose document the schema
                // or the evaluator holds.
                Construct::ResolvedOntologyImport
                | Construct::NamedGraph
                | Construct::TripleTerm
                | Construct::GeneralizedRdf
                | Construct::AxiomaticTriples
                | Construct::DatatypeValueSpace
                | Construct::Surrogate => {}
                other => {
                    return Err(InferenceError::Incomplete(
                        format!("the closure stops at {}", other.as_str()).into(),
                    ));
                }
            }
        }
        let mut entailed = BTreeSet::new();
        for q in closure.quads() {
            if q.g.is_none()
                && matches!(closure.resolve(q.p), TermRef::Iri(SUB_PROPERTY_OF))
                && let (TermRef::Iri(a), TermRef::Iri(b)) =
                    (closure.resolve(q.s), closure.resolve(q.o))
            {
                entailed.insert((a, b));
            }
        }
        let mut pairs = BTreeSet::new();
        for (source, predicate) in sources.iter().enumerate() {
            for (property, superproperty) in properties.iter().enumerate() {
                if entailed.contains(&(predicate.as_str(), *superproperty)) {
                    pairs.insert((source, property));
                }
            }
        }
        Ok(pairs)
    }
}

#[cfg(test)]
mod tests;
