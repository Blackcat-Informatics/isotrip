// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The typed documents of the loss registry and of a loss ledger. A
//! registered definition owns their bytes: this crate states the records and
//! the identity of the definition, and writes nothing.

use std::borrow::Cow;

use isotrip_value::Model;

use crate::{LossDetail, LossEntry, LossProfile, LossSite, LossSubject};

/// One loss that a static contract states.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct ContractLoss<'a> {
    /// The stable machine code.
    pub code: Cow<'a, str>,
    /// The source representation.
    pub from: Cow<'a, str>,
    /// The target representation.
    pub to: Cow<'a, str>,
    /// Whether the profile of the pair lists the code.
    pub intentional: bool,
    /// What is dropped and why.
    pub note: Cow<'a, str>,
}

/// The losses of static contracts, in the order that the document states them.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
#[model(transparent)]
pub struct LossMatrix<'a> {
    /// The rows.
    pub losses: Vec<ContractLoss<'a>>,
}

impl LossMatrix<'_> {
    /// The identity of the definition that owns the bytes of this document.
    pub const DEFINITION: &'static str = "https://isotrip.dev/format/loss-matrix-1";
}

impl LossMatrix<'static> {
    pub(crate) fn of(entries: Vec<LossEntry>, profile: &LossProfile) -> Self {
        let losses = entries
            .into_iter()
            .map(|entry| ContractLoss {
                intentional: intentional(&entry, profile),
                code: entry.code,
                from: entry.from,
                to: entry.to,
                note: entry.note,
            })
            .collect();
        Self { losses }
    }
}

/// One loss that a conversion recorded or forecast, with its occurrence.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct ObservedLoss<'a> {
    /// The stable machine code.
    pub code: Cow<'a, str>,
    /// The source representation.
    pub from: Cow<'a, str>,
    /// The target representation.
    pub to: Cow<'a, str>,
    /// Whether the profile of the pair lists the code.
    pub intentional: bool,
    /// What is dropped and why.
    pub note: Cow<'a, str>,
    /// Where the loss occurred.
    pub site: LossSite,
    /// What the loss concerns.
    pub subject: LossSubject,
    /// The facts that qualify the occurrence.
    pub detail: Vec<LossDetail>,
}

/// The versioned document of a runtime ledger.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct LedgerDocument<'a> {
    /// The version of the document's shape.
    pub schema_version: u32,
    /// The losses in the order `(from, to, code, site, subject, detail)`.
    pub losses: Vec<ObservedLoss<'a>>,
}

impl<'a> LedgerDocument<'a> {
    /// The identity of the definition that owns the bytes of this document.
    pub const DEFINITION: &'static str = "https://isotrip.dev/format/loss-ledger-1";

    /// The version of the shape that this crate states.
    pub const SCHEMA_VERSION: u32 = 2;

    pub(crate) fn of(entries: &'a [LossEntry], profile: &LossProfile) -> Self {
        let mut sorted: Vec<_> = entries.iter().collect();
        sorted.sort_by(|a, b| {
            (&a.from, &a.to, &a.code, &a.site, &a.subject, &a.detail)
                .cmp(&(&b.from, &b.to, &b.code, &b.site, &b.subject, &b.detail))
        });
        let losses = sorted
            .into_iter()
            .map(|entry| ObservedLoss {
                code: Cow::Borrowed(&entry.code),
                from: Cow::Borrowed(&entry.from),
                to: Cow::Borrowed(&entry.to),
                intentional: intentional(entry, profile),
                note: Cow::Borrowed(&entry.note),
                site: entry.site.clone(),
                subject: entry.subject.clone(),
                detail: entry.detail.clone(),
            })
            .collect();
        Self {
            schema_version: Self::SCHEMA_VERSION,
            losses,
        }
    }
}

fn intentional(entry: &LossEntry, profile: &LossProfile) -> bool {
    profile
        .description(&entry.from, &entry.to, &entry.code)
        .is_some()
}
