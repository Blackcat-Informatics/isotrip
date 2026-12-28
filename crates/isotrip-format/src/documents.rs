// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ordered document trees with source ranges, typed mappings and edits.
use super::{Algorithm, Code, Direction, Feature};
use isotrip_value::Model;
use std::collections::BTreeSet;

/// Identity of a sequence of source documents.
pub const DOCUMENTS: &str = "https://isotrip.dev/model/document-trees/1";

/// Additional bounds of a document stream and its cover.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct StreamExtent {
    /// Maximum documents in a lexical stream.
    pub documents: u32,
    /// Maximum documents mapped to application values.
    pub typed_documents: u32,
    /// Permit acyclic references to earlier occurrences.
    pub aliases: bool,
    /// Maximum number of disjoint spans in the source partition.
    pub spans: u32,
    /// Working bytes permitted to establish coverage.
    pub partition_bytes: u32,
    /// Statement count in either direction.
    pub statements: u32,
    /// Total lexical and identifier bytes in the projection.
    pub payload_bytes: u32,
    /// Storage for building the projected graph.
    pub projection_bytes: u32,
    /// Storage for reconstructing the source.
    pub decode_bytes: u32,
    /// Classification and conversion steps for numeric scalars.
    pub numeric_work: u32,
    /// Spelling bytes allocated by numeric conversion.
    pub numeric_bytes: u32,
}

/// How ordered source occurrences form the root or roots of the document.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub enum DocumentRules {
    /// Table declarations and key assignments form one tree.
    Assignments,
    /// Document markers delimit independent trees with scalar resolution.
    Stream(StreamExtent),
}

/// The declared grammar, mapping and round trip of a source document.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct DocumentBinding {
    /// Identifier of a standalone source.
    pub source: String,
    /// Vocabulary base of the cover.
    pub namespace: String,
    /// Name committed to the cover identity.
    pub profile: String,
    /// Version of the cover.
    pub version: u32,
    /// Largest source identifier or term IRI in bytes.
    pub identifier_bytes: u32,
    /// Maximum vocabulary base length in bytes.
    pub namespace_bytes: u32,
    /// Maximum profile name length in bytes.
    pub profile_bytes: u32,
    /// Original input extent.
    pub bytes: u32,
    /// Occurrences, including keys.
    pub nodes: u32,
    /// Maximum nesting level of a value.
    pub depth: u32,
    /// Storage for source and model admission.
    pub model_bytes: u32,
    /// The structural reading selected by the definition.
    pub rules: DocumentRules,
    /// Parse the source in this order.
    pub read: Vec<Algorithm>,
    /// Verify or generate a source.
    pub write: Vec<Algorithm>,
    /// Resolve changes on the original occurrences.
    pub edit: Vec<Algorithm>,
    /// Optional features refused by this definition.
    pub exclusions: BTreeSet<Feature>,
}

impl DocumentBinding {
    pub(crate) fn check(&self) -> Result<(), Code> {
        if self.exclusions.iter().any(|feature| match feature {
            Feature::NonTableRoot
            | Feature::WideInteger
            | Feature::NullValue
            | Feature::NonTextKey => {
                matches!(self.rules, DocumentRules::Stream(_))
            }
            Feature::Alias | Feature::FurtherDocument | Feature::CollectionKey => {
                matches!(self.rules, DocumentRules::Assignments)
            }
            Feature::ByteString
            | Feature::PresentNull
            | Feature::TemporalValue
            | Feature::OtherTag
            | Feature::NonFiniteNumber
            | Feature::Insertion
            | Feature::Removal
            | Feature::CompositeTarget
            | Feature::NullContent => false,
            _ => true,
        }) || self.source.is_empty()
            || self.profile.is_empty()
            || self.version == 0
            || !self.namespace.ends_with(['#', '/'])
            || self.source.len() > self.identifier_bytes as usize
            || self.namespace.len() > self.namespace_bytes as usize
            || self.profile.len() > self.profile_bytes as usize
            || matches!(self.rules, DocumentRules::Assignments)
                && [self.bytes, self.nodes, self.depth, self.model_bytes].contains(&0)
        {
            return Err(Code::Schema);
        }
        Ok(())
    }

    pub(crate) fn admits(&self, direction: Direction, steps: &[Algorithm]) -> bool {
        let scan = match self.rules {
            DocumentRules::Assignments => Algorithm::TableAssignments,
            DocumentRules::Stream(_) => Algorithm::DocumentStream,
        };
        match direction {
            Direction::Read | Direction::Write => steps == [scan],
            Direction::Edit => self.read == [scan] && steps == [scan, Algorithm::ReplaceScalar],
        }
    }
}
