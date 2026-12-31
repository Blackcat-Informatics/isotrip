// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The declaration of the losses between pairs of representations.

use crate::LossDefinition;
use isotrip_format::{Amounts, Cancellation, Code, Quantity};
use isotrip_value::Model;
use std::borrow::Cow;
use std::collections::BTreeSet;

/// One loss of every pair of a source and another target of the rule.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct PairRule<'a> {
    /// The stable machine code.
    pub code: Cow<'a, str>,
    /// What is dropped and why.
    pub note: Cow<'a, str>,
    /// The source representations.
    pub from: BTreeSet<Cow<'a, str>>,
    /// The target representations. A pair of one name is no conversion.
    pub to: BTreeSet<Cow<'a, str>>,
}

/// The losses of the pairs that one registry knows.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct PairSpec<'a> {
    /// Declaration language edition.
    pub language: u8,
    /// The rules. No pair can have one code twice.
    pub rules: Vec<PairRule<'a>>,
}

impl<'a> PairSpec<'a> {
    /// Read a declaration in its canonical form.
    /// # Errors
    /// Refuse a malformed declaration, an unknown language, a rule with an
    /// empty text or without a pair, an exhausted account and cancellation.
    /// Each pair of a rule costs one field and the declaration bytes of its two
    /// names, its code and its note, since a profile holds them for each pair.
    pub fn read(bytes: &'a [u8], left: &mut Amounts, stop: &Cancellation) -> Result<Self, Code> {
        left.spend(Quantity::DeclarationBytes, bytes.len())
            .map_err(|_quantity| Code::Limit)?;
        let spec: Self = isotrip_format::unpack_with(bytes, left, stop)?;
        if spec.language != 1 {
            return Err(Code::Schema);
        }
        for rule in &spec.rules {
            let (from, to) = (rule.from.len(), rule.to.len());
            let pairs = from.saturating_mul(to);
            let unnamed = rule.from.iter().chain(&rule.to).any(|name| name.is_empty());
            if pairs == 0
                || (from == 1 && rule.from == rule.to)
                || unnamed
                || rule.code.is_empty()
                || rule.note.is_empty()
            {
                return Err(Code::Schema);
            }
            let length = |names: &BTreeSet<Cow<'_, str>>| {
                names
                    .iter()
                    .fold(0_usize, |sum, name| sum.saturating_add(name.len()))
            };
            let texts = pairs
                .saturating_mul(rule.code.len().saturating_add(rule.note.len()))
                .saturating_add(to.saturating_mul(length(&rule.from)))
                .saturating_add(from.saturating_mul(length(&rule.to)));
            left.spend(Quantity::Fields, pairs)
                .and_then(|()| left.spend(Quantity::DeclarationBytes, texts))
                .map_err(|_quantity| Code::Limit)?;
        }
        Ok(spec)
    }

    /// Each pair and code with its meaning.
    pub(crate) fn definitions(&self) -> impl Iterator<Item = LossDefinition> {
        let owned = |text: &Cow<'a, str>| Cow::Owned(text.clone().into_owned());
        self.rules.iter().flat_map(move |rule| {
            rule.from.iter().flat_map(move |from| {
                rule.to
                    .iter()
                    .filter(move |to| *to != from)
                    .map(move |to| LossDefinition {
                        from: owned(from),
                        to: owned(to),
                        code: owned(&rule.code),
                        description: owned(&rule.note),
                    })
            })
        })
    }
}
