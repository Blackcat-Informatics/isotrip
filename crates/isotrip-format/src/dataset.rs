// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One document with a shared blank node scope and dataset comparison.
use super::{Algorithm, Code, Feature};
use isotrip_value::Model;
use std::collections::BTreeSet;

/// A set of statements together with the declarations of named graphs.
/// Compare by one blank node bijection across the entire document.
pub const DATASET: &str = "https://isotrip.dev/model/dataset/1";

/// The graph declarations the physical grammar can express.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum Graphs {
    /// The default graph alone.
    Default,
    /// A name requires at least one statement.
    Occupied,
    /// Empty named graphs have their own spelling.
    Declared,
}

impl Graphs {
    /// Loss reported when a declaration exceeds this graph inventory.
    #[must_use]
    pub const fn loss(self) -> Option<&'static str> {
        match self {
            Self::Default => Some("named-graph"),
            Self::Occupied => Some("empty-named-graph"),
            Self::Declared => None,
        }
    }
}

/// A document selected by the installed distribution for an internal exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum DatasetUse {
    /// Full dataset with explicit graph declarations.
    Exchange,
    /// One independent statement per line in the default graph.
    Claims,
}

/// A grammar and the admission rules for an entire document. Source capture
/// retains the original independently of the dataset comparison.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct DatasetBinding {
    /// Canonical media type of the native grammar.
    pub grammar: String,
    /// Shared route for dataset comparisons.
    pub route: String,
    /// Role of the installed carrier, if any.
    pub usage: Option<DatasetUse>,
    /// Whether the grammar resolves relative references against a base.
    pub relative: bool,
    /// Graphs expressible by this grammar.
    pub graphs: Graphs,
    /// Source and product ceiling in bytes per traversal.
    pub bytes: u32,
    /// Required for controlled parsers. A line grammar cannot enforce a
    /// storage ceiling and must leave this absent.
    pub parser_memory: Option<u32>,
    /// Progress units for the parser and credit for each comparison.
    pub work: u32,
    /// Maximum named graph declarations, including empty ones.
    pub graphs_limit: u32,
    /// Operations for reading the document.
    pub read: Vec<Algorithm>,
    /// Operations for writing a document and reopening it.
    pub write: Vec<Algorithm>,
    /// Optional representations outside the admitted dataset.
    pub exclusions: BTreeSet<Feature>,
}

impl DatasetBinding {
    pub(crate) fn check(&self) -> Result<(), Code> {
        if self.route.is_empty()
            || self.route.chars().any(char::is_control)
            || !self.grammar.contains('/')
            || [self.bytes, self.work].contains(&0)
            || self.parser_memory == Some(0)
            || self.exclusions.iter().any(|f| {
                !matches!(
                    f,
                    Feature::TripleTerm
                        | Feature::LiteralDirection
                        | Feature::NamedGraph
                        | Feature::SourceCapture
                        | Feature::ExternalBase
                )
            })
            || matches!(self.usage, Some(DatasetUse::Exchange)) && self.graphs != Graphs::Declared
            || matches!(self.usage, Some(DatasetUse::Claims))
                && (self.graphs != Graphs::Default || self.relative)
        {
            return Err(Code::Schema);
        }
        Ok(())
    }
}
