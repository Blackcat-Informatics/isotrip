// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Typed event traversals with explicit presence and scalar mappings.
use super::{Algorithm, Code, Feature};
use isotrip_events::elements::{self, Element};
use isotrip_value::Model;
use std::collections::BTreeSet;

/// One structured root carried as typed model events.
pub const EVENTS: &str = "https://isotrip.dev/model/structured-events/1";

pub use isotrip_events::items::Presence;

/// White space in a product with named members. It carries no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum MemberLayout {
    /// No white space between tokens.
    Compact,
    /// One element or member on each line down to a declared level.
    Lines {
        /// Spaces for each level.
        indent: u8,
        /// Levels that break into lines, the root being level one. A deeper
        /// array or object stays on one line.
        levels: u8,
    },
    /// One element or member on each line at every level. An empty array or
    /// object stays on one line.
    Indented {
        /// Spaces for each level.
        indent: u8,
    },
}

/// The grammar and application mapping of an event stream.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub enum EventRules {
    /// Typed keys, distinct text and bytes, and externally tagged variants.
    Items(Presence),
    /// Expanded names, attributes and grouped or ordered content. Entry zero is the root.
    Elements(Vec<Element>),
    /// Records as objects with named members, and the layout of the product.
    Members(MemberLayout),
}

/// Boundaries between the consecutive records of a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum RecordFraming {
    /// One record on each line. A reader accepts a carriage return before the
    /// line feed and a last line without one.
    Lines,
    /// Eight octets with the little-endian length of the record that follows.
    LengthPrefixed,
}

/// One read or write of a structured root. A fresh spelling preserves the mapped
/// values. No source spelling or byte recovery is promised.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct EventBinding {
    /// Maximum source or product bytes.
    pub bytes: u32,
    /// Physical depth including the root.
    pub depth: u32,
    /// Events including field names and compound ends per traversal.
    pub events: u32,
    /// Maximum staging allowance in bytes.
    pub model_bytes: u32,
    /// Presence and projection rules.
    pub rules: EventRules,
    /// Operations to read the root.
    pub read: Vec<Algorithm>,
    /// Operations to write the root.
    pub write: Vec<Algorithm>,
    /// Unavailable physical or model representations.
    pub exclusions: BTreeSet<Feature>,
    /// The boundaries of a stream of roots. Absent for a single root. The other
    /// ceilings then apply to each record.
    #[model(default, skip_if = Option::is_none)]
    pub framing: Option<RecordFraming>,
}

impl EventBinding {
    pub(crate) fn check(&self) -> Result<(), Code> {
        let allowed = |feature: &Feature| match self.rules {
            EventRules::Items(_) => matches!(
                feature,
                Feature::ByteString
                    | Feature::TemporalValue
                    | Feature::OtherTag
                    | Feature::SimpleValue
            ),
            EventRules::Elements(_) => matches!(
                feature,
                Feature::CharacterRun
                    | Feature::DocumentType
                    | Feature::ByteString
                    | Feature::TemporalValue
            ),
            EventRules::Members(_) => matches!(
                feature,
                Feature::ByteString
                    | Feature::TemporalValue
                    | Feature::OtherTag
                    | Feature::NonTextKey
                    | Feature::NonFiniteNumber
                    | Feature::PresentNull
            ),
        };
        if [self.bytes, self.events, self.depth, self.model_bytes].contains(&0)
            || !self.exclusions.iter().all(allowed)
            || match &self.rules {
                EventRules::Elements(layout) => !elements::valid(layout),
                // A record on one line has no line break of its own.
                EventRules::Members(MemberLayout::Lines { .. } | MemberLayout::Indented { .. })
                    if self.framing == Some(RecordFraming::Lines) =>
                {
                    true
                }
                EventRules::Members(MemberLayout::Lines { levels, .. }) => *levels == 0,
                EventRules::Items(_)
                | EventRules::Members(MemberLayout::Compact | MemberLayout::Indented { .. }) => {
                    false
                }
            }
        {
            return Err(Code::Schema);
        }
        Ok(())
    }

    pub(crate) fn admits(&self, steps: &[Algorithm]) -> bool {
        let root = match self.rules {
            EventRules::Items(_) => Algorithm::TypedItems,
            EventRules::Elements(_) => Algorithm::NamedElements,
            EventRules::Members(_) => Algorithm::NamedMembers,
        };
        match self.framing {
            Some(_) => steps == [Algorithm::FramedRecords, root],
            None => steps == [root],
        }
    }
}
