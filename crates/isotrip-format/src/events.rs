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

/// The grammar and application mapping of an event stream.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub enum EventRules {
    /// Typed keys, distinct text and bytes, and externally tagged variants.
    Items(Presence),
    /// Expanded names, attributes and grouped or ordered content. Entry zero is the root.
    Elements(Vec<Element>),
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
        };
        if [self.bytes, self.events, self.depth, self.model_bytes].contains(&0)
            || !self.exclusions.iter().all(allowed)
            || matches!(&self.rules, EventRules::Elements(layout) if !elements::valid(layout))
        {
            return Err(Code::Schema);
        }
        Ok(())
    }

    pub(crate) fn admits(&self, steps: &[Algorithm]) -> bool {
        steps
            == [match self.rules {
                EventRules::Items(_) => Algorithm::TypedItems,
                EventRules::Elements(_) => Algorithm::NamedElements,
            }]
    }
}
