// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Explicit loss-code meanings and projection-pair membership.

use crate::{ContractLoss, LossEntry, LossLedger, LossMatrix, LossSite, LossSubject, PairSpec};
use isotrip_format::{Amounts, Cancellation, Code};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::OnceLock;

type Descriptions = BTreeMap<Cow<'static, str>, Cow<'static, str>>;
type Targets = BTreeMap<Cow<'static, str>, Descriptions>;
type Registry = BTreeMap<Cow<'static, str>, Targets>;

/// One registered loss meaning for a particular projection pair.
///
/// The description defines the code; a runtime occurrence's `LossEntry::note`
/// may instead explain the particular input that caused that loss.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LossDefinition {
    /// Source representation.
    pub from: Cow<'static, str>,
    /// Target representation.
    pub to: Cow<'static, str>,
    /// Stable machine code.
    pub code: Cow<'static, str>,
    /// Registered meaning of this code for this pair.
    pub description: Cow<'static, str>,
}

impl thin_rust_error::StructuredError for LossDefinition {
    thin_rust_error::error_visit! {
        @record self { from, to, code, description } => "loss-definition" {
            "from" => Code(self.from.as_ref()), "to" => Code(self.to.as_ref()),
            "code" => Code(self.code.as_ref()), "description" => Text(self.description.as_ref()),
        }
    }
}

/// A registration tried to give an existing code a conflicting meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LossProfileError {
    /// Original rejected registration, including its owned strings.
    pub definition: LossDefinition,
}

impl thin_rust_error::StructuredError for LossProfileError {
    thin_rust_error::error_visit! {
        @record self { definition } => "loss-profile-conflict" {
            "definition" => Record(&self.definition),
        }
    }
}

impl std::fmt::Display for LossProfileError {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            output,
            "loss code {:?} has a conflicting registered description for ({:?}, {:?})",
            self.definition.code, self.definition.from, self.definition.to
        )
    }
}

impl std::error::Error for LossProfileError {}

/// Caller-owned loss meanings and projection pairs, selected explicitly.
///
/// Builtin profiles borrow the immutable builtin registry. Extending one owns
/// its registry; no custom registration changes another caller or process state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LossProfile {
    registry: Cow<'static, Registry>,
}

impl LossProfile {
    /// Select the complete builtin registry without copying its rows.
    #[must_use]
    pub fn builtin() -> Self {
        Self {
            registry: Cow::Borrowed(builtin_registry()),
        }
    }

    /// Select these definitions alone.
    /// # Errors
    /// Reject two meanings of one code, as [`Self::extend`] does.
    pub fn of(
        definitions: impl IntoIterator<Item = LossDefinition>,
    ) -> Result<Self, LossProfileError> {
        Self::default().extend(definitions)
    }

    /// Select the pairs that a caller declares, alone. One code can have
    /// another meaning for another pair, which [`Self::extend`] refuses.
    /// # Errors
    /// Refuse a pair that has one code twice with [`Code::Conflict`].
    pub fn declared(pairs: &PairSpec<'_>) -> Result<Self, Code> {
        let mut registry = Registry::new();
        for definition in pairs.definitions() {
            if !insert(&mut registry, definition) {
                return Err(Code::Conflict);
            }
        }
        Ok(Self {
            registry: Cow::Owned(registry),
        })
    }

    /// The losses that a conversion of this pair can state, as a contract. A
    /// pair that the profile does not register has none.
    #[must_use]
    pub fn contract(&self, from: &str, to: &str) -> LossLedger {
        let codes = self.registry.get(from).and_then(|targets| targets.get(to));
        let entries = codes.into_iter().flatten().map(|(code, note)| LossEntry {
            code: code.clone(),
            from: from.to_owned().into(),
            to: to.to_owned().into(),
            note: note.clone(),
            site: LossSite::Unspecified,
            subject: LossSubject::Absent,
            detail: Vec::new(),
        });
        LossLedger::contract(entries.collect())
    }

    /// Each registered loss as a document, in the order of its source, target
    /// and code.
    #[must_use]
    pub fn matrix(&self) -> LossMatrix<'static> {
        let mut losses = Vec::new();
        for (from, targets) in self.registry.as_ref() {
            for (to, codes) in targets {
                losses.extend(codes.iter().map(|(code, note)| ContractLoss {
                    code: code.clone(),
                    from: from.clone(),
                    to: to.clone(),
                    intentional: true,
                    note: note.clone(),
                }));
            }
        }
        LossMatrix { losses }
    }

    /// Add projection pairs and codes, returning a new complete profile.
    ///
    /// An exact repeated definition is idempotent. An existing pair/code may
    /// not change description. Reusing a code on another pair requires one of
    /// that code's existing descriptions, preserving builtin pair-specific
    /// meanings. Failure returns the original rejected definition and exposes
    /// no partially extended profile.
    /// # Errors
    /// Reject definitions that change the registered meaning of a code.
    pub fn extend(
        mut self,
        definitions: impl IntoIterator<Item = LossDefinition>,
    ) -> Result<Self, LossProfileError> {
        for definition in definitions {
            let exact = self.description(&definition.from, &definition.to, &definition.code);
            if exact == Some(definition.description.as_ref()) {
                continue;
            }
            let mut known = false;
            let mut same_meaning = false;
            for targets in self.registry.values() {
                for codes in targets.values() {
                    if let Some(description) = codes.get(definition.code.as_ref()) {
                        known = true;
                        same_meaning |= description == &definition.description;
                    }
                }
            }
            if exact.is_some() || (known && !same_meaning) {
                return Err(LossProfileError { definition });
            }
            self.registry
                .to_mut()
                .entry(definition.from)
                .or_default()
                .entry(definition.to)
                .or_default()
                .insert(definition.code, definition.description);
        }
        Ok(self)
    }

    /// Registered meaning for exactly this projection pair and code.
    pub fn description(&self, from: &str, to: &str, code: &str) -> Option<&str> {
        self.registry
            .get(from)?
            .get(to)?
            .get(code)
            .map(AsRef::as_ref)
    }

    /// Enumerate registered pairs in canonical source/target order.
    pub fn registered_pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        pairs(&self.registry)
    }

    /// Enumerate this pair's codes in canonical order; unknown pairs are empty.
    pub fn codes_for(&self, from: &str, to: &str) -> impl Iterator<Item = &str> {
        codes(&self.registry, from, to)
    }
}

#[expect(
    clippy::expect_used,
    reason = "A damaged installed declaration is a broken invariant of the crate."
)]
fn builtin_registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let bytes = include_bytes!("../pairs.bin");
        let pairs = PairSpec::read(bytes, &mut Amounts::MAX.clone(), &Cancellation::default())
            .expect("the installed pairs are a valid declaration");
        let mut registry = Registry::new();
        for definition in pairs.definitions().chain(super::unit_definitions()) {
            assert!(
                insert(&mut registry, definition),
                "builtin pair/code definitions must be unique"
            );
        }
        registry
    })
}

/// Add a definition and give whether its pair had no meaning for its code.
fn insert(registry: &mut Registry, definition: LossDefinition) -> bool {
    registry
        .entry(definition.from)
        .or_default()
        .entry(definition.to)
        .or_default()
        .insert(definition.code, definition.description)
        .is_none()
}

fn pairs(registry: &Registry) -> impl Iterator<Item = (&str, &str)> {
    registry
        .iter()
        .flat_map(|(from, targets)| targets.keys().map(move |to| (from.as_ref(), to.as_ref())))
}

fn codes<'a>(registry: &'a Registry, from: &str, to: &str) -> impl Iterator<Item = &'a str> {
    registry
        .get(from)
        .and_then(|targets| targets.get(to))
        .into_iter()
        .flat_map(BTreeMap::keys)
        .map(AsRef::as_ref)
}

pub(super) fn builtin_pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    pairs(builtin_registry())
}

pub(super) fn builtin_codes(from: &str, to: &str) -> impl Iterator<Item = &'static str> {
    codes(builtin_registry(), from, to)
}

/// Original code/pair operands of an unsound ledger entry.
/// Checks borrow these strings; `into_owned` retains them beyond the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LossSoundnessError<S = String> {
    /// The entry belongs to a different conversion than the one being checked.
    PairMismatch {
        /// Original recorded code.
        code: S,
        /// Original recorded source.
        actual_from: S,
        /// Original recorded target.
        actual_to: S,
        /// Requested source.
        expected_from: S,
        /// Requested target.
        expected_to: S,
    },
    /// This code is not registered for its conversion pair.
    UnregisteredCode {
        /// Original recorded code.
        code: S,
        /// Original recorded source.
        from: S,
        /// Original recorded target.
        to: S,
    },
}

impl<S: AsRef<str>> thin_rust_error::StructuredError for LossSoundnessError<S> {
    thin_rust_error::error_visit! {
        PairMismatch { code, actual_from, actual_to, expected_from, expected_to } => "loss-pair-mismatch" {
            "code" => Code(code.as_ref()), "actual_from" => Code(actual_from.as_ref()), "actual_to" => Code(actual_to.as_ref()),
            "expected_from" => Code(expected_from.as_ref()), "expected_to" => Code(expected_to.as_ref()),
        },
        UnregisteredCode { code, from, to } => "loss-unregistered-code" {
            "code" => Code(code.as_ref()), "from" => Code(from.as_ref()), "to" => Code(to.as_ref()),
        },
    }
}

impl<S: AsRef<str>> std::fmt::Display for LossSoundnessError<S> {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PairMismatch {
                code,
                actual_from,
                actual_to,
                expected_from,
                expected_to,
            } => write!(
                output,
                "loss ledger code {:?} belongs to ({:?}, {:?}), expected ({:?}, {:?})",
                code.as_ref(),
                actual_from.as_ref(),
                actual_to.as_ref(),
                expected_from.as_ref(),
                expected_to.as_ref()
            ),
            Self::UnregisteredCode { code, from, to } => write!(
                output,
                "loss ledger unsound for ({:?}, {:?}): code {:?} is not in the declared profile",
                from.as_ref(),
                to.as_ref(),
                code.as_ref()
            ),
        }
    }
}

impl<S: AsRef<str> + std::fmt::Debug> std::error::Error for LossSoundnessError<S> {}

impl LossSoundnessError<&str> {
    /// Own the original operands so the refusal outlives its ledger and pair strings.
    #[must_use]
    pub fn into_owned(self) -> LossSoundnessError {
        match self {
            Self::PairMismatch {
                code,
                actual_from,
                actual_to,
                expected_from,
                expected_to,
            } => LossSoundnessError::PairMismatch {
                code: code.to_owned(),
                actual_from: actual_from.to_owned(),
                actual_to: actual_to.to_owned(),
                expected_from: expected_from.to_owned(),
                expected_to: expected_to.to_owned(),
            },
            Self::UnregisteredCode { code, from, to } => LossSoundnessError::UnregisteredCode {
                code: code.to_owned(),
                from: from.to_owned(),
                to: to.to_owned(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PairRule, check_ledger_sound_in};
    use isotrip_format::canonical;

    fn rule(code: &'static str, from: &[&'static str], to: &[&'static str]) -> PairRule<'static> {
        PairRule {
            code: code.into(),
            note: "A stated loss.".into(),
            from: from.iter().map(|&name| name.into()).collect(),
            to: to.iter().map(|&name| name.into()).collect(),
        }
    }

    fn read(rules: Vec<PairRule<'static>>, left: &mut Amounts) -> Result<LossProfile, Code> {
        let bytes = canonical(&PairSpec { language: 1, rules })?;
        let pairs = PairSpec::read(&bytes, left, &Cancellation::default())?;
        LossProfile::declared(&pairs)
    }

    /// Pairs that a caller declares decide which losses are sound and
    /// intentional, and a narrower declaration refuses one of them.
    #[test]
    fn declared_pairs_decide_what_a_ledger_can_state() -> Result<(), Code> {
        let wide = vec![
            rule("order-dropped", &["a", "b"], &["a", "b", "c"]),
            rule("note-dropped", &["a"], &["c"]),
        ];
        let narrow = wide[1..].to_vec();
        let wide = read(wide, &mut Amounts::PORTABLE.clone())?;
        let narrow = read(narrow, &mut Amounts::PORTABLE.clone())?;
        let pairs: Vec<_> = wide.registered_pairs().collect();
        assert_eq!(pairs, [("a", "b"), ("a", "c"), ("b", "a"), ("b", "c")]);
        let ledger = wide.contract("a", "c");
        for (profile, sound) in [(&wide, true), (&narrow, false)] {
            assert_eq!(
                check_ledger_sound_in(profile, &ledger, "a", "c").is_ok(),
                sound
            );
            let document = ledger.document_in(profile);
            let flags: Vec<_> = document
                .losses
                .iter()
                .map(|loss| loss.intentional)
                .collect();
            assert_eq!(flags, [true, sound]);
        }
        assert!(LossProfile::builtin().contract("a", "c").is_empty());
        Ok(())
    }

    #[test]
    fn malformed_pairs_and_an_exhausted_account_are_refused() {
        let twice = vec![
            rule("lost", &["a"], &["c"]),
            rule("lost", &["a", "b"], &["c"]),
        ];
        assert_eq!(
            read(twice, &mut Amounts::PORTABLE.clone()),
            Err(Code::Conflict)
        );
        for bad in [
            rule("", &["a"], &["b"]),
            rule("lost", &[], &["b"]),
            rule("lost", &["a"], &[]),
            rule("lost", &["a"], &["a"]),
            rule("lost", &["a", ""], &["b"]),
        ] {
            assert_eq!(
                read(vec![bad], &mut Amounts::PORTABLE.clone()),
                Err(Code::Schema)
            );
        }
        // Each pair of a rule costs one field.
        let mut left = Amounts::PORTABLE;
        left.set(isotrip_format::Quantity::Fields, 3);
        let wide = vec![rule("lost", &["a", "b"], &["c", "d"])];
        assert_eq!(read(wide, &mut left), Err(Code::Limit));
        // A profile holds the note for each pair, so a short declaration of
        // many pairs costs what they hold.
        let names: Vec<String> = (0..60).map(|index| format!("name-{index}")).collect();
        let names = || names.iter().map(|name| name.clone().into()).collect();
        let long = PairRule {
            code: "lost".into(),
            note: "x".repeat(60_000).into(),
            from: names(),
            to: names(),
        };
        let left = &mut Amounts::PORTABLE.clone();
        assert_eq!(read(vec![long], left), Err(Code::Limit));
    }
}
