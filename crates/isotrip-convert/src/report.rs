// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::report_document::{
    self, CarriedRecord, CountRecord, PinRecord, ReaderRecord, RefusalRecord, Report, Returned,
    StepRecord,
};
use super::{Preset, Result};
use isotrip_format::{LossPlan, LossRule, LossTarget};
use isotrip_ledger::{
    LossDefinition, LossDetail, LossEntry, LossGraphName, LossLedger, LossProfile, LossSite,
    LossSubject, LossValue,
};
use isotrip_tree::events;
use isotrip_wire::Hex;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};
use thin_rust_sha2::Sha256;

pub(super) use isotrip_format::ConversionLoss as Loss;

/// The losses that a newly bound typed file can realize, written from a unit
/// or from another typed file.
pub(super) const TYPED_FILE: &[Loss] = &[
    Loss::Asset,
    Loss::Term,
    Loss::Datatype,
    Loss::Language,
    Loss::Direction,
    Loss::EmptyGraph,
    Loss::TripleTerm,
    Loss::Unmapped,
    Loss::Identity,
    Loss::Scale,
];

/// The loss definition of a receiver that selects none.
pub(super) static INSTALLED_LOSSES: LazyLock<LossPlan> =
    LazyLock::new(|| isotrip_format::Registry::default().losses());

/// The installed code of a loss.
#[cfg(test)]
pub(super) fn code(loss: Loss) -> &'static str {
    let mut rules = INSTALLED_LOSSES.rules().losses.iter();
    rules
        .find(|rule| rule.loss == loss)
        .map_or("", |rule| rule.code.as_str())
}

/// The losses that the selected definition states for the target of a step.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stated {
    plan: LossPlan,
    target: LossTarget,
    profile: LossProfile,
}

/// The member of a loss entry that states how many occurrences it covers.
const COUNT: &str = "count";

pub(super) fn digest(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    Hex(&h.finalize()).to_string()
}

/// What a step delivers. Of the steps that deliver from a unit, only
/// [`Operation::Original`] claims byte equality with an admitted file, and only
/// after the source was reopened and matched the unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// A byte-level admission or encoding step. The records of the step state
    /// whether its output was compared.
    Exact,
    /// The admitted file's own bytes, delivered after the source was reopened
    /// and matched the unit. A matching table alone never selects it.
    Original,
    /// A readable or encoded view derived from the unit. It promises no
    /// bytes of any admitted file.
    Projection,
    /// A newly bound typed file. Its rows are the promise; its bytes are new.
    Typed,
}

impl Operation {
    /// Stable identifier in the rendered report.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Original => "original",
            Self::Projection => "projection",
            Self::Typed => "typed",
        }
    }
}

/// One loss at a place in the selected source: what was lost, what it
/// concerned and the graph that held it.
pub(super) struct Occurrence {
    pub(super) loss: Loss,
    pub(super) subject: LossSubject,
    pub(super) graph: Option<LossGraphName>,
}

impl Occurrence {
    /// One occurrence at a numbered place of the source, such as an assertion
    /// row or an asset, counted from one.
    pub(super) fn at(loss: Loss, kind: &str, index: usize, graph: Option<LossGraphName>) -> Self {
        Self {
            loss,
            subject: LossSubject::Resource {
                kind: kind.to_owned(),
                identifier: index.to_string(),
            },
            graph,
        }
    }
}

/// One occurrence for each of `count` omitted assets.
pub(super) fn omitted(count: usize) -> impl Iterator<Item = Occurrence> {
    (1..=count).map(|index| Occurrence::at(Loss::Asset, "asset", index, None))
}

/// The number that an entry states, when it states one.
fn counted(entry: &LossEntry) -> Option<u64> {
    entry.detail.iter().find_map(|detail| match detail.value {
        LossValue::Count { count } if detail.name == COUNT => Some(count),
        _ => None,
    })
}

/// The sum of the stated counts. An entry that states none makes the sum
/// unknown, because an unknown count is never zero.
fn total<'a>(mut entries: impl Iterator<Item = &'a LossEntry>) -> Option<u64> {
    entries.try_fold(0_u64, |sum, entry| {
        counted(entry).and_then(|count| sum.checked_add(count))
    })
}

/// The occurrences of `code` that a record states: zero when it holds none,
/// and unknown when one of its entries states no count.
pub(super) fn occurrences(ledger: &LossLedger, code: &str) -> Option<u64> {
    total(ledger.entries().iter().filter(|entry| entry.code == code))
}

/// Why a step cannot be committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Finding {
    pub(super) code: &'static str,
    pub(super) loss: String,
    pub(super) occurrence: String,
    pub(super) reason: String,
}

/// The `E_LOSS` diagnostic code: a loss that no permission covers.
pub(super) const E_LOSS: &str = "E_LOSS";
/// The `E_EVIDENCE` diagnostic code: a claim that the evidence contradicts.
pub(super) const E_EVIDENCE: &str = "E_EVIDENCE";

/// The pins of the definitions that select a reader or a writer, each with
/// the direction it serves.
pub type Definitions = Vec<(super::Direction, Arc<super::Pin>)>;

/// One transition. The index of a step in its ledger identifies its original
/// location.
///
/// A step holds four records, each written at its own moment:
///
/// 1. `contract` is what the selected loss definition states for the target,
///    of the losses that the route can cause, written before the input is
///    read.
/// 2. `projected` is what inspection of the admitted input predicts, one entry
///    for each code with the number of occurrences, written before the target
///    exists.
/// 3. `realized` is what the written target is observed to have lost, one
///    entry for each occurrence, written after the target was reopened and
///    read against the source.
/// 4. `returned` is what remains lost after recovery, written once the
///    witness is decided. A witness that the archive writer reopened and
///    compared with the source unit returns every occurrence. Without one
///    nothing returns, and `returned` shares the entries of `realized`.
///
/// A record that was never written is `None`. It is never an empty ledger,
/// because an empty ledger states that nothing was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Source interpretation.
    pub from: String,
    /// Target interpretation.
    pub to: String,
    stated: Option<Arc<Stated>>,
    /// The exact definitions that select the readers and writers of the step,
    /// in the order they apply.
    pub definitions: Definitions,
    /// Explicit permission policy. Each realized entry names it.
    pub preset: Preset,
    /// What this step delivers.
    pub operation: Operation,
    /// Potential losses, unique by machine code. An empty contract claims
    /// that the step is exact.
    pub contract: LossLedger,
    /// Predicted occurrences. An absent projection means unknown.
    pub projected: Option<Arc<LossLedger>>,
    /// Occurrences observed in the target. Absent while the target was not
    /// examined. An entry states its count, its stage, the source term or
    /// resource, the graph and the permission.
    pub realized: Option<Arc<LossLedger>>,
    /// Occurrences that remain after recovery by this step's own witness.
    /// Absent while no recovery was decided. Every entry originates at this
    /// step.
    pub returned: Option<Arc<LossLedger>>,
    /// SHA-256 of the checked artifact.
    pub primary: String,
    /// SHA-256 of the recovery archive, if any.
    pub witness: Option<String>,
    /// The name of the registration that writes the recovery archive and the
    /// pin of its definition, if there is an archive.
    pub witness_file: Option<(String, Arc<super::Pin>)>,
}

impl Step {
    pub(super) fn new(from: &str, to: &str, preset: Preset) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            stated: None,
            definitions: Vec::new(),
            preset,
            operation: Operation::Projection,
            contract: LossLedger::new(),
            projected: None,
            realized: None,
            returned: None,
            primary: String::new(),
            witness: None,
            witness_file: None,
        }
    }

    /// Begin a step whose target realizes the losses that `plan` states for it.
    pub(super) fn stated(
        from: &str,
        to: &str,
        preset: Preset,
        plan: &LossPlan,
        target: LossTarget,
    ) -> Result<Self> {
        let rules = plan.rules().losses.iter();
        let definitions = rules
            .filter(|rule| rule.targets.contains(&target))
            .map(|rule| LossDefinition {
                from: from.to_owned().into(),
                to: to.to_owned().into(),
                code: rule.code.clone().into(),
                description: rule.note.clone().into(),
            });
        let mut step = Self::new(from, to, preset);
        step.stated = Some(Arc::new(Stated {
            plan: plan.clone(),
            target,
            profile: LossProfile::of(definitions)?,
        }));
        Ok(step)
    }

    pub(super) fn for_target(
        format: &super::Format,
        preset: Preset,
        plan: &LossPlan,
    ) -> Result<Self> {
        match format.loss_target() {
            Some(target) => Self::stated("unit", format.name(), preset, plan, target),
            None => Ok(Self::new("unit", format.name(), preset)),
        }
    }

    /// State the installed losses for a target of a fixed name.
    pub(super) fn state_installed(&mut self, target: LossTarget) {
        self.stated = Some(Arc::new(Stated {
            plan: INSTALLED_LOSSES.clone(),
            target,
            profile: LossProfile::builtin(),
        }));
    }

    fn profile(&self) -> &LossProfile {
        static NONE: LazyLock<LossProfile> = LazyLock::new(LossProfile::default);
        self.stated.as_deref().map_or(&NONE, |s| &s.profile)
    }

    /// The code and the note of `loss`. A loss without a rule has the name of
    /// its variant, so that its refusal can state it. That name starts with a
    /// capital letter, which no code of a definition can hold, so no other rule
    /// admits the loss.
    pub(super) fn spelled(&self, loss: Loss) -> (Cow<'static, str>, Cow<'static, str>) {
        fn rule(plan: &LossPlan, loss: Loss) -> Option<&LossRule> {
            plan.rules().losses.iter().find(|rule| rule.loss == loss)
        }
        let plan = self.stated.as_deref().map(|stated| &stated.plan);
        // The installed text lives as long as the program, so a large dataset
        // copies it for no occurrence.
        if plan.is_some_and(|plan| plan.explicit_pin().is_none())
            && let Some(rule) = rule(&INSTALLED_LOSSES, loss)
        {
            return (rule.code.as_str().into(), rule.note.as_str().into());
        }
        match plan.and_then(|plan| rule(plan, loss)) {
            Some(rule) => (rule.code.clone().into(), rule.note.clone().into()),
            None => (
                format!("{loss:?}").into(),
                "The loss definition has no rule for this loss.".into(),
            ),
        }
    }

    /// The distinction that the loss with `code` takes away.
    pub(super) fn distinction(&self, code: &str) -> Option<isotrip_format::Distinction> {
        let stated = self.stated.as_deref()?;
        stated
            .plan
            .rules()
            .stated(code)
            .map(|rule| rule.distinction)
    }

    /// Write the contract and begin an empty prediction. The contract permits
    /// those of `losses` that the definition states for the target.
    pub(super) fn permit(&mut self, losses: &[Loss]) {
        let admitted = |loss: &&Loss| {
            let stated = self.stated.as_deref();
            stated.is_some_and(|s| s.plan.rules().rule(**loss, s.target).is_some())
        };
        self.contract = LossLedger::contract(
            losses
                .iter()
                .filter(admitted)
                .map(|&loss| self.spelled(loss))
                .map(|(code, note)| LossEntry {
                    from: self.from.clone().into(),
                    to: self.to.clone().into(),
                    code,
                    note,
                    site: LossSite::Unspecified,
                    subject: LossSubject::Absent,
                    detail: Vec::new(),
                })
                .collect(),
        );
        self.projected = Some(Arc::default());
    }

    /// Add `count` predicted occurrences of one loss. A prediction of none
    /// states nothing, because the projection already says that it is empty.
    pub(super) fn predict(&mut self, loss: Loss, count: usize) {
        let Ok(count) = u64::try_from(count) else {
            return;
        };
        if count == 0 {
            return;
        }
        let (code, note) = self.spelled(loss);
        let projected = Arc::make_mut(self.projected.get_or_insert_default());
        let mut entries = projected.entries().to_vec();
        if let Some(entry) = entries.iter_mut().find(|entry| entry.code == code) {
            if let Some(detail) = entry.detail.iter_mut().find(|detail| detail.name == COUNT)
                && let LossValue::Count { count: known } = &mut detail.value
            {
                *known = known.saturating_add(count);
            }
        } else {
            entries.push(LossEntry {
                from: self.from.clone().into(),
                to: self.to.clone().into(),
                code,
                note,
                site: LossSite::Stage {
                    name: self.to.clone(),
                },
                subject: LossSubject::Absent,
                detail: vec![LossDetail::count(COUNT, count)],
            });
        }
        let mut rebuilt = LossLedger::new();
        for entry in entries {
            rebuilt.record(entry);
        }
        *projected = rebuilt;
    }

    /// Record what the examined target lost: one entry for each occurrence.
    pub(super) fn observe(&mut self, occurrences: impl IntoIterator<Item = Occurrence>) {
        let permission = self.preset.name();
        let mut observed = LossLedger::new();
        for occurrence in occurrences {
            let (code, note) = self.spelled(occurrence.loss);
            let mut detail = vec![LossDetail::count(COUNT, 1)];
            if let Some(graph) = occurrence.graph {
                detail.push(LossDetail::graph("graph", graph));
            }
            detail.push(LossDetail::identifier("permission", permission));
            observed.record(LossEntry {
                from: self.from.clone().into(),
                to: self.to.clone().into(),
                code,
                note,
                site: LossSite::Stage {
                    name: self.to.clone(),
                },
                subject: occurrence.subject,
                detail,
            });
        }
        self.realized = Some(Arc::new(observed));
    }

    /// Record that the target was examined and nothing was lost. The caller
    /// derived this from a reopened or compared target.
    pub(super) fn exact(&mut self) {
        self.projected.get_or_insert_default();
        self.realized = Some(Arc::default());
        self.returned = Some(Arc::default());
    }

    /// Decide what remains lost. A witness that was read back and compared with
    /// the source unit returns everything. Without one nothing is recovered, so
    /// every realized occurrence remains.
    pub(super) fn recover(&mut self, archive: bool) {
        if let Some(realized) = &self.realized {
            self.returned = Some(if archive {
                Arc::default()
            } else {
                Arc::clone(realized)
            });
        }
    }

    /// Record the digests of the checked artifacts.
    pub(super) fn seal(&mut self, primary: &[u8], witness: Option<&[u8]>) {
        self.primary = digest(primary);
        self.witness = witness.map(digest);
    }

    /// Whether the examined target lost anything.
    pub(super) fn lossy(&self) -> bool {
        self.realized
            .as_ref()
            .is_some_and(|realized| !realized.is_empty())
    }

    fn finding(
        code: &'static str,
        entry: &LossEntry,
        reason: &'static str,
        occurrence: Option<String>,
    ) -> Finding {
        Finding {
            code,
            loss: entry.code.to_string(),
            occurrence: occurrence.unwrap_or_else(|| {
                entry
                    .subject
                    .text()
                    .unwrap_or_else(|| "the step".to_owned())
            }),
            reason: reason.to_owned(),
        }
    }

    /// Compare the observation with the contract, the prediction and the
    /// permission, and refuse a step that exceeds any of them.
    ///
    /// A step with an empty contract claims exactness, and an observed loss
    /// falsifies the claim. A loss outside a non-empty contract is undeclared.
    /// A loss that occurs more often than predicted exceeds the prediction. A
    /// predicted loss that did not occur is not charged.
    pub(super) fn check(&self) -> std::result::Result<(), Finding> {
        self.check_contract()?;
        let Some(realized) = &self.realized else {
            return Err(Finding {
                code: E_EVIDENCE,
                loss: "observation".to_owned(),
                occurrence: "the target".to_owned(),
                reason: "the target was not examined".to_owned(),
            });
        };
        self.check_observed(realized)?;
        if self.preset == Preset::Strict
            && let Some(entry) = realized.entries().first()
        {
            return Err(Self::finding(
                E_LOSS,
                entry,
                "strict conversion would lose information",
                None,
            ));
        }
        Ok(())
    }

    fn permits(&self, code: &str) -> bool {
        self.contract
            .entries()
            .iter()
            .any(|allowed| allowed.code == code)
    }

    /// Require a registered contract that covers the prediction.
    fn check_contract(&self) -> std::result::Result<(), Finding> {
        if !self.contract.is_empty()
            && let Err(refused) = isotrip_ledger::check_ledger_sound_in(
                self.profile(),
                &self.contract,
                &self.from,
                &self.to,
            )
        {
            return Err(Finding {
                code: E_LOSS,
                loss: refused.into_owned().to_string(),
                occurrence: "the contract".to_owned(),
                reason: "the contract names a loss that the registry lacks".to_owned(),
            });
        }
        for entry in self.projected.iter().flat_map(|ledger| ledger.entries()) {
            if !self.permits(&entry.code) {
                return Err(Self::finding(
                    E_LOSS,
                    entry,
                    "undeclared loss predicted",
                    None,
                ));
            }
        }
        Ok(())
    }

    /// Require that every observed occurrence is permitted and, when a
    /// prediction exists, predicted.
    fn check_observed(&self, realized: &LossLedger) -> std::result::Result<(), Finding> {
        let mut observed: BTreeMap<&str, (u64, &LossEntry)> = BTreeMap::new();
        for entry in realized.entries() {
            if self.contract.is_empty() {
                return Err(Self::finding(
                    E_EVIDENCE,
                    entry,
                    "false claim of exactness",
                    None,
                ));
            }
            if !self.permits(&entry.code) {
                return Err(Self::finding(E_LOSS, entry, "undeclared loss", None));
            }
            let (sum, _) = observed.entry(&entry.code).or_insert((0, entry));
            *sum = sum.saturating_add(counted(entry).unwrap_or(1));
        }
        let Some(projected) = &self.projected else {
            return Ok(());
        };
        for (code, (seen, entry)) in observed {
            let predicted = occurrences(projected, code).unwrap_or(0);
            if seen > predicted {
                return Err(Self::finding(
                    E_LOSS,
                    entry,
                    "loss exceeds the prediction",
                    Some(format!("observed {seen}, predicted {predicted}")),
                ));
            }
        }
        Ok(())
    }
}

/// The refusal of a conversion that cannot be committed. It carries the
/// evidence gathered so far, and no product exists.
///
/// `code` is `E_LOSS` for a loss that no permission, contract or prediction
/// covers, and `E_EVIDENCE` for a claim that the evidence contradicts, such as
/// an exact step that lost something. `step` is the ordinal of the refused
/// step in `evidence`, and `occurrence` names the place in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// `E_LOSS` or `E_EVIDENCE`.
    pub code: &'static str,
    /// The loss code that was refused, or the name of the false claim.
    pub loss: String,
    /// The ordinal of the refused step in `evidence`.
    pub step: usize,
    /// The place of the first offending occurrence.
    pub occurrence: String,
    /// What was refused.
    pub reason: String,
    /// The steps that were gathered, including the refused step with the
    /// records that were written before the refusal.
    pub evidence: Box<Ledger>,
}

/// The most characters of each text that the message of a [`Refusal`] shows.
const MESSAGE_TEXT: usize = 160;

/// Write `text` on one line: a control character or a line separator is
/// written as its escape, and a text longer than [`MESSAGE_TEXT`] characters,
/// escapes counted, ends in an ellipsis in place of the rest.
fn one_line(f: &mut std::fmt::Formatter<'_>, text: &str) -> std::fmt::Result {
    use std::fmt::Write as _;
    let mut shown = 0;
    for c in text.chars() {
        let escaped = c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
        let width = if escaped { c.escape_default().len() } else { 1 };
        if shown + width > MESSAGE_TEXT {
            return f.write_char('\u{2026}');
        }
        shown += width;
        if escaped {
            write!(f, "{}", c.escape_default())?;
        } else {
            f.write_char(c)?;
        }
    }
    Ok(())
}

/// The message names the code, the reason, the loss, the step and the
/// occurrence on one line. The reason, the loss and the occurrence carry
/// text of the input, such as a column name, so each is shown in at most 160
/// characters with its control characters escaped. The fields of the
/// refusal keep the exact text.
impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: ", self.code)?;
        one_line(f, &self.reason)?;
        f.write_str(": ")?;
        one_line(f, &self.loss)?;
        write!(f, " at step {}", self.step)?;
        if let Some(step) = self.evidence.steps.get(self.step) {
            write!(f, " ({} to {})", step.from, step.to)?;
        }
        f.write_str(", ")?;
        one_line(f, &self.occurrence)
    }
}

impl std::error::Error for Refusal {}

impl Refusal {
    /// Place the steps of `prior` before the evidence, so that the ordinals
    /// count from the start of the complete path.
    #[must_use]
    pub(super) fn after(mut self, prior: &Ledger) -> Self {
        let mut steps = prior.steps.clone();
        steps.append(&mut self.evidence.steps);
        self.evidence.steps = steps;
        self.evidence.boundaries.clone_from(&prior.boundaries);
        self.step = self.step.saturating_add(prior.steps.len());
        self
    }

    /// Render the evidence and the refusal as a JSON report.
    /// # Errors
    /// Reject occurrences that cannot be rendered.
    pub fn json(&self) -> Result<String> {
        render(installed()?, &self.evidence, Some(self))
    }

    /// Render the evidence and the refusal as [`Ledger::records_under`] does.
    /// # Errors
    /// Reject occurrences that cannot be rendered and a withdrawn writer.
    pub fn records_under(&self, definition: &events::Binding) -> Result<String> {
        render(definition, &self.evidence, Some(self))
    }

    /// Render the evidence and the refusal as an RDF report.
    /// # Errors
    /// Reject a report that the RDF writer cannot verify.
    pub fn trig(&self) -> Result<String> {
        crate::rdf_report::dataset(&self.evidence, Some(self))
    }
}

/// Turn the refusal of a writer into a [`Refusal`] whose evidence is `step`
/// as far as it was written: the contract and the prediction. The writer
/// refused a loss that no registered code names, so the refused step states
/// no observation, and the reason and occurrence name what the writer
/// refused. Any other error passes through unchanged.
pub(super) fn refused_by_writer(error: super::Error, step: &Step) -> super::Error {
    let (code, loss, reason) = match error.downcast_ref::<isotrip_rdf::Error>() {
        Some(isotrip_rdf::Error::Graphs { feature, .. }) => (
            E_LOSS,
            *feature,
            "the target cannot represent a part of the selection",
        ),
        Some(isotrip_rdf::Error::Mismatch) => (
            E_EVIDENCE,
            "dataset",
            "the written target does not reproduce the selection",
        ),
        _ => return error,
    };
    let message = error.to_string();
    let occurrence = message
        .split_once(": ")
        .map_or(message.as_str(), |(_, rest)| rest)
        .to_owned();
    let mut step = step.clone();
    step.realized = None;
    step.returned = None;
    Ledger::default()
        .refuse(
            step,
            Finding {
                code,
                loss: loss.to_owned(),
                occurrence,
                reason: reason.to_owned(),
            },
        )
        .into()
}

/// The number of occurrences of one loss code, or none when it was not counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Count {
    /// Source representation.
    pub from: String,
    /// Target representation.
    pub to: String,
    /// Machine code.
    pub code: String,
    /// What the code means for the pair.
    pub note: String,
    /// The observed number of occurrences. It is `Some(0)` when the target was
    /// examined and the loss did not occur, and `None` when the number was not
    /// observed. Unknown is never zero.
    pub count: Option<u64>,
}

/// An earlier step's loss that still stands after a later step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Carried<'a> {
    /// The ordinal of the step where the loss originated.
    pub origin: usize,
    /// The remaining occurrence, as that step recorded it.
    pub entry: &'a LossEntry,
    /// The SHA-256 of the archive that recovers the occurrence, when an
    /// earlier operation delivered one. The holder of a later product needs
    /// that archive, because the later operation does not deliver it.
    pub archive: Option<&'a str>,
}

/// Earlier losses standing at a step: one origin, one code and the archive
/// that recovers them, if an earlier operation delivered one.
pub(super) struct Group<'a> {
    pub(super) origin: usize,
    pub(super) code: &'a str,
    pub(super) count: Option<u64>,
    pub(super) archive: Option<&'a str>,
}

/// Ordered evidence, including exact and encoding steps.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Ledger {
    /// Steps in execution order.
    pub(super) steps: Vec<Step>,
    /// The ordinal of the first step of each operation after the first.
    /// Each operation delivers its own product and witness, and a ledger
    /// that continues earlier products holds their steps before its own.
    pub(super) boundaries: Vec<usize>,
    /// The exact reader of the source document, when the source has one. A
    /// later process recovers the source with this reader only.
    pub(super) reader: Option<(isotrip_format::Alias, isotrip_format::Pin)>,
}

impl Ledger {
    /// The ordinal of the first step of the operation that produced the
    /// ledger. Earlier steps belong to the operations whose products it
    /// continues, and their witnesses are not delivered with this one.
    pub(super) fn operation(&self) -> usize {
        self.boundaries.last().copied().unwrap_or(0)
    }

    /// The number of the operation that holds `step`, counting from zero.
    fn operation_of(&self, step: usize) -> usize {
        self.boundaries
            .iter()
            .filter(|&&first| first <= step)
            .count()
    }

    /// Begin a new operation at the next step. An empty ledger has none to
    /// separate from.
    pub(super) fn begin_operation(&mut self) {
        // The reader belongs to one product.
        self.reader = None;
        if !self.steps.is_empty() {
            self.boundaries.push(self.steps.len());
        }
    }

    /// Add an exact step. `verified` is the outcome of the comparison that the
    /// caller made between the step's input and the bytes it recovered from
    /// the output. A step that did not reproduce its input is refused.
    /// # Errors
    /// Refuse a false claim of exactness with the evidence gathered so far.
    pub(super) fn exact(
        &mut self,
        from: &str,
        to: &str,
        data: &[u8],
        verified: bool,
    ) -> std::result::Result<(), Refusal> {
        let mut step = Step::new(from, to, Preset::Strict);
        step.operation = Operation::Exact;
        if !verified {
            step.projected = Some(Arc::default());
            return Err(self.refuse(
                step,
                Finding {
                    code: E_EVIDENCE,
                    loss: "exactness".to_owned(),
                    occurrence: "the output does not reproduce the input".to_owned(),
                    reason: "false claim of exactness".to_owned(),
                },
            ));
        }
        step.exact();
        step.seal(data, None);
        self.check(&step)?;
        self.steps.push(step);
        Ok(())
    }

    /// Add a step that reads `data` without comparing the result with it. The
    /// step states no prediction, observation or recovery, so it claims
    /// nothing about what the reading kept.
    pub(super) fn unobserved(&mut self, from: &str, to: &str, data: &[u8]) {
        let mut step = Step::new(from, to, Preset::Strict);
        step.operation = Operation::Exact;
        step.seal(data, None);
        self.steps.push(step);
    }

    /// Seal the last step with the digest that a delivered report claims for
    /// data that is not at hand.
    /// # Errors
    /// Refuse text that is not a lowercase hexadecimal SHA-256.
    pub(super) fn claim(&mut self, primary: &str) -> Result<()> {
        let step = self
            .steps
            .last_mut()
            .filter(|_| digest_text(primary))
            .ok_or(isotrip_format::Code::Evidence)?;
        primary.clone_into(&mut step.primary);
        Ok(())
    }

    /// Name the definitions that selected the last step.
    pub(super) fn define(&mut self, definitions: Definitions) -> Result<()> {
        self.steps
            .last_mut()
            .ok_or(isotrip_format::Code::Evidence)?
            .definitions = definitions;
        Ok(())
    }

    /// Require that `bytes` is the product whose digest the last step records.
    /// An empty ledger accepts any input.
    /// # Errors
    /// Refuse any other input with `E_EVIDENCE` at the last step.
    pub(super) fn continues(&self, bytes: &[u8]) -> std::result::Result<(), Refusal> {
        match self.steps.last() {
            Some(last) if last.primary != digest(bytes) => Err(Refusal {
                code: E_EVIDENCE,
                loss: "product".to_owned(),
                step: self.steps.len() - 1,
                occurrence: "the input".to_owned(),
                reason: "the input is not the product that the ledger records".to_owned(),
                evidence: Box::new(self.clone()),
            }),
            _ => Ok(()),
        }
    }

    /// Refuse a step: the evidence is every step so far and the refused one.
    pub(super) fn refuse(&self, step: Step, finding: Finding) -> Refusal {
        let ordinal = self.steps.len();
        let mut evidence = Box::new(self.clone());
        evidence.steps.push(step);
        Refusal {
            code: finding.code,
            loss: finding.loss,
            step: ordinal,
            occurrence: finding.occurrence,
            reason: finding.reason,
            evidence,
        }
    }

    /// Check a step against the steps before it.
    /// # Errors
    /// Refuse a step that [`Step::check`] refuses.
    pub(super) fn check(&self, step: &Step) -> std::result::Result<(), Refusal> {
        step.check()
            .map_err(|finding| self.refuse(step.clone(), finding))
    }

    /// Borrow every step in execution order.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Count located primary losses, retaining repetitions across steps. Each
    /// occurrence is charged once, in the step where it was observed.
    #[must_use]
    pub fn count(&self) -> usize {
        self.steps
            .iter()
            .filter_map(|s| s.realized.as_ref())
            .map(|realized| realized.entries().len())
            .sum()
    }

    /// The count view: for each pair and code the number of observed
    /// occurrences, summed over the steps and sorted by source, target and
    /// code. A code that a contract permits and that did not occur has a count
    /// of zero. A code in a step that was not examined has no count.
    #[must_use]
    pub fn counts(&self) -> Vec<Count> {
        let mut rows: BTreeMap<(&str, &str, &str), (String, Option<u64>)> = BTreeMap::new();
        for step in &self.steps {
            let realized = step.realized.as_deref();
            let mut codes: BTreeMap<&str, &str> = BTreeMap::new();
            for entry in step
                .contract
                .entries()
                .iter()
                .chain(realized.into_iter().flat_map(LossLedger::entries))
            {
                codes.entry(&entry.code).or_insert(&entry.note);
            }
            for (code, note) in codes {
                let known = realized.map(|ledger| occurrences(ledger, code));
                let row = rows
                    .entry((&step.from, &step.to, code))
                    .or_insert_with(|| (note.to_owned(), Some(0)));
                row.1 = match (row.1, known) {
                    (Some(sum), Some(Some(count))) => sum.checked_add(count),
                    _ => None,
                };
            }
        }
        rows.into_iter()
            .map(|((from, to, code), (note, count))| Count {
                from: from.to_owned(),
                to: to.to_owned(),
                code: code.to_owned(),
                note,
                count,
            })
            .collect()
    }

    /// The losses that stand after `step` for the holder of its product: every
    /// remaining occurrence of that step and of each step before it, each with
    /// the ordinal of the step where it originated. A witness belongs to the
    /// operation that delivered it. An occurrence that it returns still stands
    /// for the product of every later operation, with the digest of the
    /// archive that recovers it, because those products do not carry the
    /// archive. Nothing is copied, so no occurrence is charged twice.
    #[must_use]
    pub fn standing(&self, step: usize) -> Vec<Carried<'_>> {
        let holder = self.operation_of(step);
        let mut standing = Vec::new();
        for (origin, earlier) in self.steps.iter().enumerate().take(step.saturating_add(1)) {
            let archive = earlier
                .witness
                .as_deref()
                .filter(|_| self.operation_of(origin) < holder);
            let remaining = if archive.is_some() {
                earlier.realized.as_deref()
            } else {
                earlier.returned.as_deref()
            };
            for entry in remaining.into_iter().flat_map(LossLedger::entries) {
                standing.push(Carried {
                    origin,
                    entry,
                    archive,
                });
            }
        }
        standing
    }

    /// The losses that an earlier step left standing at `step`, grouped by the
    /// step of origin, the code and the archive, with the count when every
    /// entry has one.
    pub(super) fn carried(&self, step: usize) -> Vec<Group<'_>> {
        type Key<'a> = (usize, &'a str, Option<&'a str>);
        let mut groups: BTreeMap<Key<'_>, Vec<&LossEntry>> = BTreeMap::new();
        for carried in self.standing(step) {
            if carried.origin != step {
                groups
                    .entry((carried.origin, &carried.entry.code, carried.archive))
                    .or_default()
                    .push(carried.entry);
            }
        }
        groups
            .into_iter()
            .map(|((origin, code, archive), entries)| Group {
                origin,
                code,
                count: total(entries.into_iter()),
                archive,
            })
            .collect()
    }

    /// Render the ordered report: the operation and the four records of each
    /// step, the losses that stand from earlier steps and the count view. A
    /// `returned` record with the same entries as `realized` is the string
    /// `"realized"`. Each step is checked and rendered in the losses that its
    /// own definition states.
    /// # Errors
    /// Reject occurrences that the definition of their step does not state.
    pub fn json(&self) -> Result<String> {
        render(installed()?, self, None)
    }

    /// Render the report of [`Ledger::json`] through `definition`, which a
    /// receiver selected in place of the installed one. A recovery needs the
    /// same definition, since it compares the exact bytes.
    /// # Errors
    /// Reject occurrences that the definition of their step does not state and
    /// a withdrawn writer.
    pub fn records_under(&self, definition: &events::Binding) -> Result<String> {
        render(definition, self, None)
    }
}

/// The installed definition of a conversion report.
pub(super) fn installed() -> std::result::Result<&'static events::Binding, isotrip_format::Code> {
    static INSTALLED: LazyLock<std::result::Result<events::Binding, isotrip_format::Code>> =
        LazyLock::new(|| events::installed(report_document::DEFINITION));
    INSTALLED.as_ref().map_err(|code| *code)
}

/// The `primary` of each step that `report` states under `definition`, in
/// order. A report that the definition does not read claims nothing true.
pub(super) fn step_digests(
    definition: &events::Binding,
    report: &[u8],
    stop: &isotrip_format::Cancellation,
) -> Result<impl Iterator<Item = String> + use<>> {
    let claims: report_document::Claims =
        definition
            .decode(report, stop)
            .map_err(|error| match error.code() {
                isotrip_format::Code::Type => isotrip_format::Code::Evidence.into(),
                _ => super::Error::from(error),
            })?;
    Ok(claims.steps.into_iter().map(|step| step.primary))
}

/// Whether `text` spells a SHA-256 in lowercase hexadecimal.
fn digest_text(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The records of the definitions that select a step, each with its direction
/// and canonical pin.
fn pin_records(step: &Step) -> Result<Vec<PinRecord>> {
    // A target that is an archive already names the definition of its witness.
    let witness = step
        .witness_file
        .iter()
        .map(|(_, pin)| (super::Direction::Write, Arc::clone(pin)))
        .filter(|written| !step.definitions.contains(written));
    step.definitions
        .iter()
        .cloned()
        .chain(witness)
        .map(|(direction, pin)| {
            let direction = match direction {
                super::Direction::Read => "read",
                super::Direction::Write => "write",
                super::Direction::Edit => "edit",
            };
            Ok(PinRecord {
                direction: direction.to_owned(),
                pin: Hex(&isotrip_format::canonical(pin.as_ref())?).to_string(),
            })
        })
        .collect()
}

fn step_record<'a>(
    ledger: &'a Ledger,
    i: usize,
    step: &'a Step,
    checked: bool,
) -> Result<StepRecord<'a>> {
    let profile = step.profile();
    // Refusal evidence may hold the very loss that the registry lacks.
    if checked {
        for observed in [&step.realized, &step.returned].into_iter().flatten() {
            isotrip_ledger::check_ledger_sound_in(profile, observed, &step.from, &step.to)
                .map_err(isotrip_ledger::LossSoundnessError::into_owned)?;
        }
    }
    let document = |record: Option<&'a Arc<LossLedger>>| record.map(|r| r.document_in(profile));
    let returned = if step.returned.is_some() && step.returned == step.realized {
        Returned::Realized
    } else {
        Returned::Record(document(step.returned.as_ref()))
    };
    let carried = ledger
        .carried(i)
        .into_iter()
        .map(|group| {
            Ok(CarriedRecord {
                origin: u64::try_from(group.origin)?,
                code: group.code.to_owned(),
                count: group.count,
                archive: group.archive.map(str::to_owned),
            })
        })
        .collect::<Result<_>>()?;
    Ok(StepRecord {
        from: step.from.clone(),
        to: step.to.clone(),
        preset: format!("{:?}", step.preset),
        operation: step.operation.name().to_owned(),
        primary: step.primary.clone(),
        witness: step.witness.clone(),
        pins: pin_records(step)?,
        contract: step.contract.document_in(profile),
        projected: document(step.projected.as_ref()),
        realized: document(step.realized.as_ref()),
        returned,
        carried,
    })
}

/// The bytes that `definition` gives the report of `ledger`.
fn render(
    definition: &events::Binding,
    ledger: &Ledger,
    refusal: Option<&Refusal>,
) -> Result<String> {
    let steps = ledger
        .steps
        .iter()
        .enumerate()
        .map(|(i, step)| step_record(ledger, i, step, refusal.is_none()))
        .collect::<Result<_>>()?;
    let reader = match &ledger.reader {
        None => None,
        Some((alias, pin)) => Some(ReaderRecord {
            carrier: alias.name.clone(),
            pin: Hex(&isotrip_format::canonical(pin)?).to_string(),
        }),
    };
    let report = Report {
        version: report_document::VERSION,
        status: if refusal.is_none() {
            "committed"
        } else {
            "refused"
        }
        .to_owned(),
        refusal: match refusal {
            None => None,
            Some(refusal) => Some(RefusalRecord {
                code: refusal.code.to_owned(),
                loss: refusal.loss.clone(),
                step: u64::try_from(refusal.step)?,
                occurrence: refusal.occurrence.clone(),
                reason: refusal.reason.clone(),
            }),
        },
        steps,
        reader,
        counts: ledger
            .counts()
            .into_iter()
            .map(|row| CountRecord {
                from: row.from,
                to: row.to,
                code: row.code,
                note: row.note,
                count: row.count,
            })
            .collect(),
    };
    let bytes = definition.encode(&report, &isotrip_format::Cancellation::default())?;
    Ok(String::from_utf8(bytes)?)
}

impl Ledger {
    /// Serialize the ordered evidence as an RDF report in a named graph, with
    /// the terms of the interchange vocabulary for the stages, the counts and
    /// the originating step.
    /// # Errors
    /// Reject a report that the RDF writer cannot verify.
    pub fn trig(&self) -> Result<String> {
        crate::rdf_report::dataset(self, None)
    }
}

/// A form of a report, which a registered definition names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportForm {
    /// Records with named members.
    Records,
    /// An RDF dataset with a named graph.
    Dataset,
}

impl ReportForm {
    /// The form that `name` states: a name of the registered dataset grammar, or
    /// a name or the media type suffix of the registered report.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let dataset = isotrip_rdf::internal(isotrip_format::DatasetUse::Exchange);
        if dataset.alias().recognizes(name) {
            return Some(Self::Dataset);
        }
        isotrip_format::catalog()
            .carriers()
            .filter(|(_, spec)| spec.id == report_document::DEFINITION)
            .any(|(alias, _)| {
                let suffix = alias.media.rsplit_once('+').map(|(_, suffix)| suffix);
                alias.recognizes(name) || suffix == Some(name)
            })
            .then_some(Self::Records)
    }
}

fn formed(form: ReportForm, ledger: &Ledger, refusal: Option<&Refusal>) -> Result<String> {
    match form {
        ReportForm::Records => render(installed()?, ledger, refusal),
        ReportForm::Dataset => crate::rdf_report::dataset(ledger, refusal),
    }
}

impl Ledger {
    /// Render the report in `form` under the installed definition. A receiver
    /// that selected another one uses [`Ledger::records_under`].
    /// # Errors
    /// Reject occurrences that cannot be rendered and a dataset that its writer
    /// cannot verify.
    pub fn report(&self, form: ReportForm) -> Result<String> {
        formed(form, self, None)
    }
}

impl Refusal {
    /// Render the evidence and the refusal in `form` under the installed
    /// definition. A receiver that selected another one uses
    /// [`Refusal::records_under`].
    /// # Errors
    /// Reject occurrences that cannot be rendered and a dataset that its writer
    /// cannot verify.
    pub fn report(&self, form: ReportForm) -> Result<String> {
        formed(form, &self.evidence, Some(self))
    }
}
