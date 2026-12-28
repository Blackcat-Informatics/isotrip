// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ordered source occurrences and their exact spelling.
use super::{Algorithm, Code, Direction, Feature};
use isotrip_value::Model;
use std::collections::BTreeSet;

/// Identity of the source outline model.
pub const OUTLINE: &str = "https://isotrip.dev/model/outline/1";

/// A block reading with a versioned splitting rule.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct BlockRules {
    /// Name committed to the chunking identity.
    pub profile: String,
    /// Chunking edition.
    pub version: u32,
    /// Largest piece of an oversized unit.
    pub max_bytes: u32,
    /// Maximum repeated prefix of a continuation.
    pub overlap: u32,
    /// Byte bound on either side of a text anchor.
    pub context_bytes: u32,
}

/// Ordered heading details and the extents committed by the cover.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct HeadingRules {
    /// Task markers in identity order.
    pub tasks: Vec<String>,
    /// Extent in source bytes.
    pub bytes: u32,
    /// Number of lines and details combined.
    pub nodes: u32,
    /// Maximum number of heading markers.
    pub depth: u32,
    /// Maximum namespace length in bytes.
    pub namespace_bytes: u32,
    /// Maximum source identifier length in bytes.
    pub source_id_bytes: u32,
    /// Maximum number of task markers.
    pub task_count: u32,
    /// Maximum length of a task marker in bytes.
    pub task_bytes: u32,
}

/// Operands for the selected source traversal.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub enum OutlineRules {
    /// Blocks, sections and overlapping pieces.
    Blocks(BlockRules),
    /// Lines and their nested details.
    Headings(HeadingRules),
}

/// Physical admission, interpretation and exact source cover.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct OutlineBinding {
    /// Source identifier of a standalone document.
    pub source: String,
    /// Vocabulary base for the projection.
    pub namespace: String,
    /// Structural interpretation.
    pub rules: OutlineRules,
    /// Heading levels refused by the selected interpretation.
    pub excluded_levels: BTreeSet<u32>,
    /// Ordered scan operations.
    pub read: Vec<Algorithm>,
    /// Checked source reconstruction.
    pub write: Vec<Algorithm>,
    /// Changes to original occurrences.
    pub edit: Vec<Algorithm>,
    /// Optional operations refused by the definition.
    pub exclusions: BTreeSet<Feature>,
}

impl OutlineBinding {
    pub(crate) fn check(&self) -> Result<(), Code> {
        let valid = match &self.rules {
            OutlineRules::Blocks(b) => {
                !b.profile.is_empty()
                    && !b.profile.chars().any(char::is_control)
                    && b.max_bytes as usize >= char::MAX.len_utf8()
                    && b.overlap < b.max_bytes
                    && self
                        .exclusions
                        .iter()
                        .all(|f| matches!(f, Feature::Authoring | Feature::CodeSpans))
            }
            OutlineRules::Headings(h) => {
                let mut words = BTreeSet::new();
                h.bytes > 0
                    && h.nodes > 0
                    && h.depth > 0
                    && self.source.len() <= h.source_id_bytes as usize
                    && self.namespace.len() <= h.namespace_bytes as usize
                    && h.tasks.len() <= h.task_count as usize
                    && h.tasks.iter().all(|word| {
                        !word.is_empty()
                            && word.len() <= h.task_bytes as usize
                            && !word.contains([' ', '\t', '\r', '\n'])
                            && words.insert(word)
                    })
                    && self.exclusions.iter().all(|f| *f == Feature::Draft)
            }
        };
        if !valid
            || self.source.is_empty()
            || !self.namespace.ends_with(['#', '/'])
            || self.excluded_levels.contains(&0)
        {
            return Err(Code::Schema);
        }
        Ok(())
    }

    pub(crate) fn admits(&self, direction: Direction, steps: &[Algorithm]) -> bool {
        match (&self.rules, direction) {
            (OutlineRules::Headings(_), Direction::Edit) => {
                self.read == [Algorithm::HeadingLines]
                    && steps == [Algorithm::HeadingLines, Algorithm::ChangeLines]
            }
            (OutlineRules::Blocks(_), Direction::Edit) => false,
            (OutlineRules::Blocks(_), _) => steps == [Algorithm::BlockSpans],
            (OutlineRules::Headings(_), _) => steps == [Algorithm::HeadingLines],
        }
    }
}
