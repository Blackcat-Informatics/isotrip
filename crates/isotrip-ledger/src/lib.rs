// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Directional conversion contracts, typed loss occurrences and verified feature accounting.

use std::borrow::Cow;
use std::collections::BTreeSet;

mod completeness;
mod documents;
#[cfg(test)]
mod matrix_tests;
mod occurrence;
mod pairs;
mod profile;
pub use completeness::LossCompletenessError;
pub use documents::{ContractLoss, LedgerDocument, LossMatrix, ObservedLoss};
pub use occurrence::{
    LossDetail, LossGraphName, LossPathStep, LossPointerError, LossSite, LossSubject, LossTerm,
    LossValue,
};
pub use pairs::{PairRule, PairSpec};
pub use profile::{LossDefinition, LossProfile, LossProfileError, LossSoundnessError};

/// One enumerated conversion loss between two representations.
///
/// Two construction disciplines share this type:
///
/// - **contract** (compile-time): built via [`LossLedger::contract`] from
///   `&'static str` literals wrapped in [`Cow::Borrowed`] — zero-alloc. Every
///   `code` in a contract ledger is unique (a duplicate panics at
///   construction). [`LossProfile::contract`] gives the one of a pair.
/// - **record** (runtime): built via [`LossLedger::record`] while an actual
///   conversion runs, using owned (`Cow::Owned`) strings. Duplicates are
///   expected — the same code can fire many times over one input — and each
///   entry MAY carry a [`site`](Self::site) and [`subject`](Self::subject) pinpointing where the loss
///   occurred.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LossEntry {
    /// Stable machine code, kebab-case (e.g. `direction-dropped`).
    pub code: Cow<'static, str>,
    /// Source representation (e.g. `"rdf-1.2-dataset"`).
    pub from: Cow<'static, str>,
    /// Target representation (e.g. `"gts"`).
    pub to: Cow<'static, str>,
    /// Human-readable explanation of what is dropped and why.
    pub note: Cow<'static, str>,
    /// Where the loss occurred. [`LossSite::Unspecified`] for every contract entry.
    pub site: LossSite,
    /// What the loss concerns. [`LossSubject::Absent`] for every contract entry.
    pub subject: LossSubject,
    /// Typed counts, identifiers and terms qualifying this occurrence, in the
    /// order the producer recorded them. Empty for every contract entry.
    pub detail: Vec<LossDetail>,
}

impl thin_rust_error::StructuredError for LossEntry {
    thin_rust_error::error_visit! {
        @record self { code, from, to, note, site, subject, detail } => "loss-entry" {
            "code" => Code(self.code.as_ref()),
            "from" => Code(self.from.as_ref()),
            "to" => Code(self.to.as_ref()),
            "note" => Text(self.note.as_ref()),
            "site" => Record(&self.site),
            "subject" => Record(&self.subject),
            "detail" => List(self.detail.iter().map(|detail| thin_rust_error::ErrorValue::Record(detail))),
        }
    }
}

impl LossEntry {
    /// The occurrence data as one human-readable line. Presentation only: the
    /// typed members are the stored and serialized form.
    #[must_use]
    pub fn presentation(&self) -> String {
        let mut out = String::from(self.note.as_ref());
        let mut part = String::new();
        self.site.present(&mut part);
        if part.is_empty() {
            self.subject.present(&mut part);
            if !part.is_empty() {
                out.push_str(" (");
                out.push_str(&part);
                out.push(')');
            }
        } else {
            out.push_str(" (");
            out.push_str(&part);
            part.clear();
            self.subject.present(&mut part);
            if !part.is_empty() {
                out.push_str(", ");
                out.push_str(&part);
            }
            out.push(')');
        }
        for detail in &self.detail {
            out.push_str("; ");
            detail.present(&mut out);
        }
        out
    }
}

/// An ordered, deterministic set of [`LossEntry`] for one conversion direction
/// (or the combined matrix).
///
/// Entries are kept sorted by `code` so every render is byte-identical regardless
/// of construction order. Codes are unique within a ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LossLedger {
    entries: Vec<LossEntry>,
}

purrdf_hash::default_from_new!(LossLedger);

impl LossLedger {
    /// An empty **runtime** ledger, ready to accumulate losses via
    /// [`Self::record`] as a conversion proceeds.
    ///
    /// `const`, so an empty ledger can initialise a `const` or `static` and sit in a
    /// struct literal evaluated at compile time; [`Default`] delegates here.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Build a **contract** ledger from static entries, sorting by `code` for
    /// determinism.
    ///
    /// Panics on a duplicate `code`: a contract ledger is a compiled-in
    /// promise and a collision is a programming error (hard-fail, per the
    /// no-optionality doctrine), not a runtime condition to tolerate.
    #[must_use]
    /// # Panics
    /// Panics if a code occurs more than once.
    pub fn contract(mut entries: Vec<LossEntry>) -> Self {
        entries.sort_by(|a, b| a.code.cmp(&b.code));
        for pair in entries.windows(2) {
            assert_ne!(
                pair[0].code, pair[1].code,
                "duplicate loss code `{}` in ledger",
                pair[0].code
            );
        }
        Self { entries }
    }

    /// Append a runtime loss entry.
    ///
    /// Unlike [`Self::contract`], duplicates are expected (the same code can
    /// fire many times over one input) and are never rejected; ordering for
    /// [`Self::document`] is computed when it is built, not at insertion.
    pub fn record(&mut self, entry: LossEntry) {
        self.entries.push(entry);
    }

    /// Append a runtime loss through the caller's storage admission.
    ///
    /// The entry's owned fields must already belong to this memory or an
    /// independent owner. Existing entries preserve their insertion order.
    ///
    /// # Errors
    /// Returns the original storage refusal before changing the ledger.
    pub fn record_with_memory<S: purrdf_lex::allocation::Admission + ?Sized>(
        &mut self,
        entry: LossEntry,
        memory: &mut purrdf_lex::allocation::Memory<'_, S>,
    ) -> Result<(), purrdf_lex::allocation::StorageError> {
        memory.push(&mut self.entries, entry)
    }

    /// Move actual runtime losses into this ledger without relabeling fields.
    /// Admission completes before either ledger's entries are appended.
    /// # Errors
    /// Return a storage error if the supplied memory cannot admit the entries.
    pub fn append_with_memory<S: purrdf_lex::allocation::Admission + ?Sized>(
        &mut self,
        other: Self,
        memory: &mut purrdf_lex::allocation::Memory<'_, S>,
    ) -> Result<(), purrdf_lex::allocation::StorageError> {
        memory.reserve(&mut self.entries, other.entries.len())?;
        self.entries.extend(other.entries);
        Ok(())
    }

    /// The ledger entries.
    ///
    /// For a [`Self::contract`] ledger this is sorted by `code` (the
    /// construction-time order). For a [`Self::record`]-built ledger this is
    /// insertion order; use [`Self::document`] for the canonical
    /// `(from, to, code, site, subject, detail)` sort.
    #[must_use]
    pub fn entries(&self) -> &[LossEntry] {
        &self.entries
    }

    /// `true` when no losses are recorded. Fidelity is asserted only here.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The versioned document of this ledger, with the built-in profile to
    /// judge each entry's intent.
    #[must_use]
    pub fn document(&self) -> LedgerDocument<'_> {
        self.document_in(&LossProfile::builtin())
    }

    /// The versioned document of this ledger: its entries sorted by
    /// `(from, to, code, site, subject, detail)`, each with its typed `site`,
    /// `subject` and `detail`. The caller's profile judges each entry's
    /// intent. [`LedgerDocument::DEFINITION`] names the definition that owns
    /// the bytes. [`LedgerDocument::SCHEMA_VERSION`] rises only with a
    /// breaking change of the shape.
    #[must_use]
    pub fn document_in(&self, profile: &LossProfile) -> LedgerDocument<'_> {
        LedgerDocument::of(&self.entries, profile)
    }
}

/// The losses of a conversion from a unit to each installed carrier of records
/// or of a dataset, and to the dataset itself, as the installed definition
/// states them. The published matrix lists no carrier of the rows model.
fn unit_definitions() -> Vec<LossDefinition> {
    use isotrip_format::LossTarget;
    let plan = isotrip_format::Registry::default().losses();
    let carriers = isotrip_format::catalog()
        .carriers()
        .filter_map(|(alias, spec)| Some((alias.name.as_str(), LossTarget::of(&spec.storage)?)));
    carriers
        .filter(|&(_, target)| target != LossTarget::Rows)
        .chain([("rdf-1.2-dataset", LossTarget::Dataset)])
        .flat_map(|(to, target)| {
            let rules = plan.rules().losses.iter();
            rules
                .filter(move |rule| rule.targets.contains(&target))
                .map(move |rule| LossDefinition {
                    from: "unit".into(),
                    to: to.into(),
                    code: rule.code.clone().into(),
                    description: rule.note.clone().into(),
                })
        })
        .collect()
}

/// The builtin registry as a document: each pair with a registered loss, in the
/// order of its source, target and code.
#[must_use]
pub fn loss_matrix() -> LossMatrix<'static> {
    LossProfile::builtin().matrix()
}

/// Every `(from, to)` pair of the builtin registry, in order.
pub fn registered_pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    profile::builtin_pairs()
}

/// The closed set of loss codes a `from -> to` conversion may drop, per the
/// enumerable registry.
///
/// Empty when the pair is unregistered (an identity pair, or one this crate
/// has no declared profile for) — never a panic, since callers may probe
/// arbitrary pairs to check whether a profile is known.
#[must_use]
pub fn profile_for(from: &str, to: &str) -> BTreeSet<&'static str> {
    profile::builtin_codes(from, to).collect()
}

// ── Sound + complete verification surface ────────────────────────────────────
//
// A runtime `record`-discipline [`LossLedger`] gives exactly three verifiable
// promises about one conversion, and every one of them is checkable with no
// dependency beyond this module:
//
// - **lossless**: [`LossLedger::is_empty`] — nothing was dropped at all. No
//   dedicated helper is needed; this is the existing method.
// - **complete**: [`check_ledger_complete`]/[`assert_ledger_complete`] — the
//   set of codes `ledger` actually recorded exactly matches the caller's
//   declared `expected_codes`. A code missing from `ledger` means a
//   construct vanished silently instead of being declared; a code `ledger`
//   recorded that is NOT in `expected_codes` means the caller's declaration
//   has drifted behind reality (a new/changed loss nobody updated the test
//   for) — both directions are "incomplete" in the sense this check cares
//   about.
// - **sound**: [`check_ledger_sound`]/[`assert_ledger_sound`] — every code the
//   ledger actually recorded is inside the declared [`profile_for`] contract
//   for that `(from, to)` pair. A recorded code OUTSIDE the profile is an
//   *unintentional* loss reaching the ledger — the live "this is a bug" case;
//   this is also the exact definition the rendered `"intentional"` JSON field
//   derives from (see [`render`]) — `intentional` is never stored, only
//   computed as membership in [`profile_for`].
//
// Each check has a `Result`-returning core (composable, testable without
// unwinding) and a panicking `assert_*` wrapper (for direct use in tests and
// call-site invariants) — the crate's existing style for hard-fail checks
// (e.g. [`LossLedger::contract`]'s duplicate-code assertion).

/// Verify the set of codes `ledger` actually recorded exactly matches
/// `expected_codes` — "complete" meaning every expected dropped construct is
/// recorded (no silent loss) AND nothing outside `expected_codes` slipped in
/// unnoticed (no undeclared drift). Order and duplicate occurrences in
/// `ledger` are irrelevant; only the set of distinct codes is compared.
///
/// # Errors
///
/// Returns `Err` naming every code missing from `ledger` and/or every code
/// `ledger` recorded that is not in `expected_codes`, when the two sets
/// differ. The owned refusal retains both distinct code lists in lexical order
/// and remains inspectable after the ledger and expected inputs are dropped.
pub fn check_ledger_complete(
    ledger: &LossLedger,
    expected_codes: &[&str],
) -> Result<(), LossCompletenessError> {
    let present: BTreeSet<&str> = ledger.entries().iter().map(|e| e.code.as_ref()).collect();
    let expected: BTreeSet<&str> = expected_codes.iter().copied().collect();
    let missing: Vec<String> = expected
        .difference(&present)
        .map(|code| (*code).to_owned())
        .collect();
    let unexpected: Vec<String> = present
        .difference(&expected)
        .map(|code| (*code).to_owned())
        .collect();
    if missing.is_empty() && unexpected.is_empty() {
        return Ok(());
    }
    Err(LossCompletenessError::new(missing, unexpected))
}

/// Panicking wrapper over [`check_ledger_complete`]: the set of codes
/// `ledger` recorded MUST exactly match `expected_codes`.
///
/// # Panics
///
/// Panics with the same message [`check_ledger_complete`] would return as
/// `Err`, when the two code sets differ in either direction.
#[expect(
    clippy::panic,
    reason = "The public assertion contract requires a hard failure for an invalid declaration."
)]
pub fn assert_ledger_complete(ledger: &LossLedger, expected_codes: &[&str]) {
    if let Err(message) = check_ledger_complete(ledger, expected_codes) {
        panic!("{message}");
    }
}

/// Verify every code `ledger` actually recorded is a member of
/// `profile_for(from, to)` — "sound" meaning nothing surprising reached the
/// ledger. A code outside the declared profile is flagged by name: it is an
/// undeclared, unintentional loss (a bug), never an accepted contract.
///
/// # Errors
///
/// Returns `Err` naming the first offending code when an entry has a different
/// conversion pair or a code outside `profile_for(from, to)`. The refusal
/// borrows its original operands from the ledger and requested pair, independently
/// of the temporary built-in profile. Use `into_owned()` to retain it beyond
/// those inputs.
pub fn check_ledger_sound<'a>(
    ledger: &'a LossLedger,
    from: &'a str,
    to: &'a str,
) -> Result<(), LossSoundnessError<&'a str>> {
    check_ledger_sound_in(&LossProfile::builtin(), ledger, from, to)
}

/// Check each original entry's pair and code against an explicit profile.
///
/// The first refusal borrows its original code and pair operands; it allocates
/// nothing and does not borrow the profile. Empty ledgers remain sound,
/// including for unregistered pairs.
/// # Errors
/// Return the first unregistered code or mismatched representation pair.
pub fn check_ledger_sound_in<'a>(
    profile: &LossProfile,
    ledger: &'a LossLedger,
    from: &'a str,
    to: &'a str,
) -> Result<(), LossSoundnessError<&'a str>> {
    for entry in ledger.entries() {
        if entry.from != from || entry.to != to {
            return Err(LossSoundnessError::PairMismatch {
                code: &entry.code,
                actual_from: &entry.from,
                actual_to: &entry.to,
                expected_from: from,
                expected_to: to,
            });
        }
        if profile.description(from, to, &entry.code).is_none() {
            return Err(LossSoundnessError::UnregisteredCode {
                code: &entry.code,
                from: &entry.from,
                to: &entry.to,
            });
        }
    }
    Ok(())
}

/// Panicking wrapper over [`check_ledger_sound`]: every code `ledger`
/// recorded MUST be a member of `profile_for(from, to)`.
///
/// # Panics
///
/// Panics with the same message [`check_ledger_sound`] would return as `Err`,
/// when `ledger` carries at least one code outside the declared profile.
#[expect(
    clippy::panic,
    reason = "The public assertion contract requires a hard failure for an invalid declaration."
)]
pub fn assert_ledger_sound(ledger: &LossLedger, from: &str, to: &str) {
    if let Err(message) = check_ledger_sound(ledger, from, to) {
        panic!("{message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix_tests::{ledger_json, matrix_json};

    /// The ledger's spelling, pinned: `\b` and `\f` short, DEL and the C1
    /// controls raw, non-ASCII and `/` as themselves.
    #[test]
    fn json_escape_spelling_is_pinned() {
        let mut matrix = loss_matrix();
        matrix.losses.truncate(1);
        matrix.losses[0].note =
            Cow::Borrowed("a\"b\\c\n\t\u{8}\u{c}\u{1f}\u{7f}\u{85}/caf\u{e9}\u{2028}");
        let json = matrix_json(&matrix);
        assert!(
            json.contains("\"a\\\"b\\\\c\\n\\t\\b\\f\\u001f\u{7f}\u{85}/caf\u{e9}\u{2028}\""),
            "{json}"
        );
    }

    #[test]
    fn runtime_ledger_renders_typed_occurrence_members() {
        let mut ledger = LossLedger::new();
        assert!(ledger.is_empty());

        ledger.record(LossEntry {
            code: Cow::Owned("runtime-code-1".to_owned()),
            from: Cow::Owned("some-runtime-from".to_owned()),
            to: Cow::Owned("some-runtime-to".to_owned()),
            note: Cow::Owned("a runtime-recorded loss, owned end to end".to_owned()),
            site: LossSite::Stage {
                name: "shapes:compile".to_owned(),
            },
            subject: LossSubject::Term {
                term: LossTerm::Literal {
                    lexical: "cat".to_owned(),
                    datatype: "http://www.w3.org/1999/02/22-rdf-syntax-ns#langString".to_owned(),
                    language: Some("en".to_owned()),
                    direction: None,
                },
            },
            detail: vec![LossDetail::count("rows", 3)],
        });
        assert!(!ledger.is_empty());

        let rendered = ledger_json(&ledger);
        assert_eq!(
            rendered,
            ledger_json(&ledger),
            "render must be deterministic"
        );
        assert!(rendered.contains("\"schema_version\": 2"), "{rendered}");
        assert!(
            rendered.contains("\"site\": {\"kind\": \"stage\", \"name\": \"shapes:compile\"}"),
            "{rendered}"
        );
        assert!(
            rendered.contains("\"lexical\": \"cat\"") && rendered.contains("\"language\": \"en\""),
            "a literal subject keeps its datatype and language: {rendered}"
        );
        assert!(
            rendered.contains("{\"kind\": \"detail\", \"name\": \"rows\", \"value\": {\"kind\": \"count\", \"count\": 3}}"),
            "{rendered}"
        );
    }

    fn entry(
        code: &str,
        site: LossSite,
        subject: LossSubject,
        detail: Vec<LossDetail>,
    ) -> LossEntry {
        LossEntry {
            code: Cow::Owned(code.to_owned()),
            from: Cow::Borrowed("f"),
            to: Cow::Borrowed("t"),
            note: Cow::Borrowed("n"),
            site,
            subject,
            detail,
        }
    }

    fn located_occurrences() -> LossLedger {
        let mut ledger = LossLedger::new();
        ledger.record(entry(
            "a",
            LossSite::Document {
                path: Some("x.ttl".to_owned()),
                line: Some(3),
                column: None,
            },
            LossSubject::Term {
                term: LossTerm::Literal {
                    lexical: "c\"a\u{1}t".to_owned(),
                    datatype: "http://example.org/dt".to_owned(),
                    language: Some("en".to_owned()),
                    direction: Some(purrdf_events::TextDirection::Rtl),
                },
            },
            vec![LossDetail::count("rows", 3)],
        ));
        ledger.record(entry(
            "b",
            LossSite::Gts {
                segment: Some(1),
                frame: Some(2),
                term: None,
                quad: None,
                reifier: None,
            },
            LossSubject::Row {
                kind: "quad".to_owned(),
                digest: [0xab; 32],
            },
            vec![LossDetail::identifier("head", "h1")],
        ));
        ledger.record(entry(
            "c",
            LossSite::Stage {
                name: "s".to_owned(),
            },
            LossSubject::Pointer {
                tokens: vec!["$defs".to_owned(), "a/b".to_owned()],
            },
            vec![LossDetail::term(
                "t",
                LossTerm::Triple {
                    subject: Box::new(LossTerm::Iri {
                        value: "s".to_owned(),
                    }),
                    predicate: Box::new(LossTerm::Iri {
                        value: "p".to_owned(),
                    }),
                    object: Box::new(LossTerm::Blank {
                        label: "b".to_owned(),
                        scope: Some("0".to_owned()),
                    }),
                },
            )],
        ));
        ledger
    }

    /// The runtime ledger's JSON shape is a public contract: every site, subject,
    /// term, graph and detail variant renders as a `kind`-tagged object, byte for
    /// byte. A change to any member name or nesting fails here.
    #[test]
    fn runtime_ledger_json_shape_is_pinned_for_every_occurrence_variant() {
        let mut ledger = located_occurrences();
        ledger.record(entry(
            "d",
            LossSite::Unspecified,
            LossSubject::Graph {
                graph: LossGraphName::Blank {
                    label: "g".to_owned(),
                    scope: None,
                },
            },
            vec![
                LossDetail::graph("g", LossGraphName::Default),
                LossDetail::term("i", LossTerm::Indexed { index: 7 }),
            ],
        ));
        ledger.record(entry(
            "e",
            LossSite::Unspecified,
            LossSubject::Resource {
                kind: "node".to_owned(),
                identifier: "n1".to_owned(),
            },
            Vec::new(),
        ));
        ledger.record(entry(
            "f",
            LossSite::Unspecified,
            LossSubject::Path {
                steps: vec![
                    LossPathStep::Element {
                        name: "resource".to_owned(),
                        position: 1,
                    },
                    LossPathStep::Attribute {
                        name: "lang".to_owned(),
                    },
                ],
            },
            Vec::new(),
        ));
        let expected = concat!(
            "{\n  \"schema_version\": 2,\n  \"losses\": [\n",
            "    {\n      \"code\": \"a\",\n      \"from\": \"f\",\n      \"to\": \"t\",\n      \"intentional\": false,\n      \"note\": \"n\",\n",
            "      \"site\": {\"kind\": \"document\", \"path\": \"x.ttl\", \"line\": 3, \"column\": null},\n",
            "      \"subject\": {\"kind\": \"term\", \"term\": {\"kind\": \"literal\", \"lexical\": \"c\\\"a\\u0001t\", \"datatype\": \"http://example.org/dt\", \"language\": \"en\", \"direction\": \"rtl\"}},\n",
            "      \"detail\": [{\"kind\": \"detail\", \"name\": \"rows\", \"value\": {\"kind\": \"count\", \"count\": 3}}]\n    },\n",
            "    {\n      \"code\": \"b\",\n      \"from\": \"f\",\n      \"to\": \"t\",\n      \"intentional\": false,\n      \"note\": \"n\",\n",
            "      \"site\": {\"kind\": \"gts\", \"segment\": 1, \"frame\": 2, \"term\": null, \"quad\": null, \"reifier\": null},\n",
            "      \"subject\": {\"kind\": \"row\", \"row_kind\": \"quad\", \"digest\": \"abababababababababababababababababababababababababababababababab\"},\n",
            "      \"detail\": [{\"kind\": \"detail\", \"name\": \"head\", \"value\": {\"kind\": \"identifier\", \"identifier\": \"h1\"}}]\n    },\n",
            "    {\n      \"code\": \"c\",\n      \"from\": \"f\",\n      \"to\": \"t\",\n      \"intentional\": false,\n      \"note\": \"n\",\n",
            "      \"site\": {\"kind\": \"stage\", \"name\": \"s\"},\n",
            "      \"subject\": {\"kind\": \"pointer\", \"tokens\": [\"$defs\", \"a/b\"]},\n",
            "      \"detail\": [{\"kind\": \"detail\", \"name\": \"t\", \"value\": {\"kind\": \"term\", \"term\": {\"kind\": \"triple\", \"subject\": {\"kind\": \"iri\", \"value\": \"s\"}, \"predicate\": {\"kind\": \"iri\", \"value\": \"p\"}, \"object\": {\"kind\": \"blank\", \"label\": \"b\", \"scope\": \"0\"}}}}]\n    },\n",
            "    {\n      \"code\": \"d\",\n      \"from\": \"f\",\n      \"to\": \"t\",\n      \"intentional\": false,\n      \"note\": \"n\",\n",
            "      \"site\": {\"kind\": \"unspecified\"},\n",
            "      \"subject\": {\"kind\": \"graph\", \"graph\": {\"kind\": \"blank\", \"label\": \"g\", \"scope\": null}},\n",
            "      \"detail\": [{\"kind\": \"detail\", \"name\": \"g\", \"value\": {\"kind\": \"graph\", \"graph\": {\"kind\": \"default\"}}}, {\"kind\": \"detail\", \"name\": \"i\", \"value\": {\"kind\": \"term\", \"term\": {\"kind\": \"indexed\", \"index\": 7}}}]\n    },\n",
            "    {\n      \"code\": \"e\",\n      \"from\": \"f\",\n      \"to\": \"t\",\n      \"intentional\": false,\n      \"note\": \"n\",\n",
            "      \"site\": {\"kind\": \"unspecified\"},\n",
            "      \"subject\": {\"kind\": \"resource\", \"resource_kind\": \"node\", \"identifier\": \"n1\"},\n",
            "      \"detail\": []\n    },\n",
            "    {\n      \"code\": \"f\",\n      \"from\": \"f\",\n      \"to\": \"t\",\n      \"intentional\": false,\n      \"note\": \"n\",\n",
            "      \"site\": {\"kind\": \"unspecified\"},\n",
            "      \"subject\": {\"kind\": \"path\", \"steps\": [{\"kind\": \"element\", \"name\": \"resource\", \"position\": 1}, {\"kind\": \"attribute\", \"name\": \"lang\"}]},\n",
            "      \"detail\": []\n    }\n",
            "  ]\n}\n",
        );
        assert_eq!(ledger_json(&ledger), expected);
    }

    /// RDF 1.2 base direction is part of a literal's identity: two literals
    /// that differ only in direction are distinct subjects, and two that agree
    /// in every part are equal.
    #[test]
    fn a_literal_subject_keeps_its_base_direction() {
        let literal = |direction| LossTerm::Literal {
            lexical: "x".to_owned(),
            datatype: "http://www.w3.org/1999/02/22-rdf-syntax-ns#dirLangString".to_owned(),
            language: Some("en".to_owned()),
            direction,
        };
        let ltr = literal(Some(purrdf_events::TextDirection::Ltr));
        let rtl = literal(Some(purrdf_events::TextDirection::Rtl));
        assert_ne!(ltr, rtl);
        assert_eq!(ltr, literal(Some(purrdf_events::TextDirection::Ltr)));
        assert_ne!(ltr.to_string(), rtl.to_string());
    }

    /// Only a JSON Pointer becomes a pointer subject: text that is not one is
    /// refused rather than stored as a one-token pointer.
    #[test]
    fn a_pointer_subject_is_parsed_from_pointer_text_only() {
        for refused in ["dataset:identifier:x", "a/b", "/a~2b"] {
            let error = LossSubject::parse_pointer(refused).unwrap_err();
            assert_eq!(error.text(), refused);
        }
        assert_eq!(
            LossSubject::parse_pointer("/$defs/a~1b").unwrap(),
            LossSubject::Pointer {
                tokens: vec!["$defs".to_owned(), "a/b".to_owned()]
            }
        );
        assert_eq!(
            LossSubject::parse_pointer("").unwrap(),
            LossSubject::Pointer { tokens: Vec::new() }
        );
    }

    /// Absence is an explicit variant, never an omitted member or a reserved value.
    #[test]
    fn an_entry_without_an_occurrence_renders_explicit_absence() {
        let mut ledger = LossLedger::new();
        ledger.record(LossEntry {
            code: Cow::Borrowed("c"),
            from: Cow::Borrowed("f"),
            to: Cow::Borrowed("t"),
            note: Cow::Borrowed("n"),
            site: LossSite::Unspecified,
            subject: LossSubject::Absent,
            detail: Vec::new(),
        });
        let rendered = ledger_json(&ledger);
        assert!(
            rendered.contains("\"site\": {\"kind\": \"unspecified\"}"),
            "{rendered}"
        );
        assert!(
            rendered.contains("\"subject\": {\"kind\": \"absent\"}"),
            "{rendered}"
        );
        assert!(rendered.contains("\"detail\": []"), "{rendered}");
    }

    /// Build a hand-rolled, owned runtime [`LossEntry`] for the mechanical
    /// helper tests below — no `RdfLocation`, since these tests exercise only
    /// `code`/`from`/`to`, never a subject.
    fn owned_entry(code: &str, from: &str, to: &str) -> LossEntry {
        LossEntry {
            code: Cow::Owned(code.to_owned()),
            from: Cow::Owned(from.to_owned()),
            to: Cow::Owned(to.to_owned()),
            note: Cow::Owned("mechanical test entry".to_owned()),
            site: LossSite::Unspecified,
            subject: LossSubject::Absent,
            detail: Vec::new(),
        }
    }

    #[test]
    fn check_ledger_complete_passes_when_all_expected_codes_present() {
        let mut ledger = LossLedger::new();
        ledger.record(owned_entry("a", "x", "y"));
        ledger.record(owned_entry("b", "x", "y"));
        assert!(check_ledger_complete(&ledger, &["a", "b"]).is_ok());
        // Order/duplicates in the ledger are irrelevant to completeness.
        ledger.record(owned_entry("a", "x", "y"));
        assert!(check_ledger_complete(&ledger, &["b", "a"]).is_ok());
    }

    #[test]
    #[should_panic(expected = "b")]
    fn assert_ledger_complete_panics_on_missing_code() {
        let ledger = LossLedger::new();
        assert_ledger_complete(&ledger, &["a", "b"]);
    }

    #[test]
    fn check_ledger_sound_passes_for_a_known_contract_ledger() {
        // Every code the real rdf-1.2-dataset -> gts contract ledger records is,
        // by construction, in its own declared profile.
        let ledger = LossProfile::builtin().contract("rdf-1.2-dataset", "gts");
        assert!(!ledger.is_empty());
        assert!(check_ledger_sound(&ledger, "rdf-1.2-dataset", "gts").is_ok());
    }

    /// Soundness RED case: a ledger carrying a code OUTSIDE the declared
    /// `("shacl", "json-schema")` profile must be flagged by name. No real
    /// `purrdf_shapes::json_schema::compile` path produces an out-of-profile
    /// code — that is the point of soundness — so this is a hand-built ledger.
    #[test]
    fn check_ledger_sound_flags_out_of_profile_code() {
        let mut ledger = LossLedger::new();
        ledger.record(owned_entry("not-a-real-code", "shacl", "json-schema"));
        let err = check_ledger_sound(&ledger, "shacl", "json-schema")
            .expect_err("`not-a-real-code` is outside the declared profile");
        assert!(
            err.to_string().contains("not-a-real-code"),
            "error must name the offending code: {err}"
        );
    }

    #[test]
    #[should_panic(expected = "not-a-real-code")]
    fn assert_ledger_sound_panics_on_out_of_profile_code() {
        let mut ledger = LossLedger::new();
        ledger.record(owned_entry("not-a-real-code", "shacl", "json-schema"));
        assert_ledger_sound(&ledger, "shacl", "json-schema");
    }

    /// A loss subject reports its stable codes and typed fields through
    /// `thin-rust-error`: each IRI is an identifier, an absent field is absent,
    /// and a nested term is entered as a record, with no rendered message.
    #[test]
    fn loss_subject_reports_stable_codes_and_typed_fields() {
        use std::fmt::Write as _;

        use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

        struct Shape(String);

        impl<'error> ErrorVisitor<'error> for Shape {
            fn variant(&mut self, code: &'static str) {
                self.0.push_str(code);
            }

            fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>) {
                write!(self.0, " {}=", name.unwrap_or("-")).expect("a string accepts text");
                match value {
                    ErrorValue::Absent => self.0.push('-'),
                    ErrorValue::Text(text) => write!(self.0, "t{text:?}").expect("a string"),
                    ErrorValue::Identifier(iri) => write!(self.0, "i{iri:?}").expect("a string"),
                    ErrorValue::Record(inner) => {
                        self.0.push('(');
                        inner.visit(self);
                        self.0.push(')');
                    }
                    _ => self.0.push('?'),
                }
            }

            fn begin_list(&mut self, _: Option<&'static str>, _: usize) {}

            fn end_list(&mut self) {}

            fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}

            fn end_record(&mut self) {}
        }

        let subject = LossSubject::Term {
            term: LossTerm::Literal {
                lexical: "a".to_owned(),
                datatype: "urn:d".to_owned(),
                language: Some("en".to_owned()),
                direction: None,
            },
        };
        let mut shape = Shape(String::new());
        subject.visit(&mut shape);
        assert_eq!(
            shape.0,
            "loss-subject-term term=(loss-term-literal lexical=t\"a\" datatype=i\"urn:d\" \
             language=t\"en\" direction=-)"
        );
    }
}
