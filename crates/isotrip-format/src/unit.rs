// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A file that carries one complete unit in one of several envelopes.
use super::{Algorithm, Code, Feature};
use isotrip_value::Model;
use std::collections::BTreeSet;

/// One unit: its datasets, its assets and the records that bind them.
pub const UNIT: &str = "https://isotrip.dev/model/unit/1";

/// The first octets of each envelope. They state the edition and the envelope
/// of a file, and no header starts another one.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct EnvelopeHeaders {
    /// Records in the order of a closing directory.
    pub directory: Vec<u8>,
    /// Records that each commit to the one before.
    pub chain: Vec<u8>,
    /// One payload without records.
    pub single: Vec<u8>,
}

/// The storage of the model of complete units.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct UnitBinding {
    /// The first octets of each envelope.
    pub headers: EnvelopeHeaders,
    /// Ordered traversal. An empty sequence withdraws this direction.
    pub read: Vec<Algorithm>,
    /// The traversal of the envelope that a writer emits.
    pub write: Vec<Algorithm>,
    /// Envelopes that the definition refuses. `RecordChain` and
    /// `SinglePayload` name the two beside the directory.
    pub exclusions: BTreeSet<Feature>,
}

impl UnitBinding {
    pub(crate) fn check(&self) -> Result<(), Code> {
        let headers = &self.headers;
        let headers = [&headers.directory, &headers.chain, &headers.single];
        let ambiguous = headers.iter().enumerate().any(|(i, one)| {
            let others = headers.iter().enumerate().filter(|(j, _)| i != *j);
            one.is_empty() || others.into_iter().any(|(_, other)| other.starts_with(one))
        });
        let known = [Feature::RecordChain, Feature::SinglePayload];
        if ambiguous || !self.exclusions.iter().all(|f| known.contains(f)) {
            return Err(Code::Schema);
        }
        Ok(())
    }
}
