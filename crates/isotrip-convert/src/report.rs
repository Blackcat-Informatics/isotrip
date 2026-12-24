// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Preset, Result};
use isotrip_ledger::{LossEntry, LossLedger, LossSite, LossSubject, isotrip_profile};
use isotrip_wire::Hex;
use purrdf_hash::sha2::Sha256;
use std::{fmt::Write as _, sync::Arc};

pub(super) use isotrip_ledger::conversion::{
    ASSET, DATATYPE, DIRECTION, EMPTY, IDENTITY, LANGUAGE, LIST, MISSING, NULL, SCHEMA, TERM,
    TRIPLE, UNMAPPED,
};
pub(super) use isotrip_ledger::{SCALE, TYPED_FILE};

fn digest(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    Hex(&h.finalize()).to_string()
}

/// What a step delivers. Only [`Operation::Original`] claims byte equality
/// with an admitted file, and only after the delivered bytes are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// A byte-level admission or encoding step.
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

/// One transition. The step index in the ledger identifies its original location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Source interpretation.
    pub from: &'static str,
    /// Target interpretation.
    pub to: &'static str,
    /// Explicit permission policy.
    pub preset: Preset,
    /// What this step delivers.
    pub operation: Operation,
    /// Potential losses, unique by machine code.
    pub contract: LossLedger,
    /// Predicted occurrences. An absent projection means unknown.
    pub projected: Option<Arc<LossLedger>>,
    /// Occurrences confirmed by forward verification.
    pub realized: Arc<LossLedger>,
    /// Remaining losses on the return path, after recovery evidence.
    pub returned: Arc<LossLedger>,
    /// SHA-256 of the checked artifact.
    pub primary: String,
    /// SHA-256 of the recovery archive, if any.
    pub witness: Option<String>,
}

impl Step {
    pub(super) fn new(from: &'static str, to: &'static str, preset: Preset) -> Self {
        Self {
            from,
            to,
            preset,
            operation: Operation::Projection,
            contract: LossLedger::new(),
            projected: None,
            realized: Arc::default(),
            returned: Arc::default(),
            primary: String::new(),
            witness: None,
        }
    }

    pub(super) fn permit(&mut self, definitions: &[(&'static str, &'static str)]) {
        self.contract = LossLedger::contract(
            definitions
                .iter()
                .map(|&(code, note)| LossEntry {
                    from: self.from.into(),
                    to: self.to.into(),
                    code: code.into(),
                    note: note.into(),
                    site: LossSite::Unspecified,
                    subject: LossSubject::Absent,
                    detail: Vec::new(),
                })
                .collect(),
        );
        self.projected = Some(Arc::default());
    }

    pub(super) fn record(
        &mut self,
        (code, note): (&'static str, &'static str),
        kind: &str,
        id: usize,
    ) {
        let entry = LossEntry {
            from: self.from.into(),
            to: self.to.into(),
            code: code.into(),
            note: note.into(),
            site: LossSite::Stage {
                name: self.to.to_owned(),
            },
            subject: LossSubject::Resource {
                kind: kind.to_owned(),
                identifier: id.to_string(),
            },
            detail: Vec::new(),
        };
        Arc::make_mut(self.projected.get_or_insert_default()).record(entry);
    }

    pub(super) fn assets(&mut self, count: usize) {
        if self.contract.is_empty() {
            self.permit(&[ASSET]);
        }
        for id in 1..=count {
            self.record(ASSET, "asset", id);
        }
    }

    pub(super) fn finish(&mut self, primary: &[u8], witness: Option<&[u8]>) -> Result<()> {
        let projected = self.projected.get_or_insert_default();
        if !self.contract.is_empty() {
            isotrip_ledger::check_ledger_sound_in(
                isotrip_profile(),
                &self.contract,
                self.from,
                self.to,
            )
            .map_err(isotrip_ledger::LossSoundnessError::into_owned)?;
        }
        for loss in projected.entries() {
            if !self
                .contract
                .entries()
                .iter()
                .any(|entry| entry.code == loss.code)
            {
                return Err(format!("unregistered loss {}", loss.code).into());
            }
        }
        self.realized = Arc::clone(projected);
        if witness.is_none() {
            self.returned = Arc::clone(&self.realized);
        }
        self.primary = digest(primary);
        self.witness = witness.map(digest);
        Ok(())
    }
}

/// Ordered evidence, including exact and encoding steps.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Ledger {
    /// Steps in execution order.
    pub(super) steps: Vec<Step>,
}

impl Ledger {
    pub(super) fn exact(
        &mut self,
        from: &'static str,
        to: &'static str,
        data: &[u8],
    ) -> Result<()> {
        let mut step = Step::new(from, to, Preset::Strict);
        step.operation = Operation::Exact;
        step.finish(data, None)?;
        self.steps.push(step);
        Ok(())
    }
    /// Borrow every step in execution order.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
    /// Count located primary losses, retaining repetitions across steps.
    #[must_use]
    pub fn count(&self) -> usize {
        self.steps.iter().map(|s| s.realized.entries().len()).sum()
    }
    /// Render the typed occurrence schema inside an ordered conversion report.
    /// Each step is checked and rendered in the isotrip loss profile.
    /// # Errors
    /// Reject occurrences outside the isotrip loss profile.
    pub fn json(&self) -> Result<String> {
        let mut out = String::from(r#"{"version":1,"steps":["#);
        let profile = isotrip_profile();
        for (i, s) in self.steps.iter().enumerate() {
            isotrip_ledger::check_ledger_sound_in(profile, &s.realized, s.from, s.to)
                .map_err(isotrip_ledger::LossSoundnessError::into_owned)?;
            if i > 0 {
                out.push(',');
            }
            let realized = s.realized.render_json_in(profile);
            let render = |ledger: &Arc<LossLedger>| {
                if Arc::ptr_eq(ledger, &s.realized) {
                    std::borrow::Cow::Borrowed(realized.as_str())
                } else {
                    std::borrow::Cow::Owned(ledger.render_json_in(profile))
                }
            };
            let projected = s.projected.as_ref().map_or("null".into(), render);
            let returned = render(&s.returned);
            let contract = s.contract.render_json_in(profile);
            let witness = s
                .witness
                .as_ref()
                .map_or_else(|| "null".into(), |v| format!(r#""{v}""#));
            out.reserve(projected.len() + realized.len() + returned.len() + contract.len() + 320);
            write!(
                out,
                r#"{{"from":"{}","to":"{}","preset":"{:?}","operation":"{}","primary":"{}","witness":{witness},"contract":{contract},"projected":{projected},"realized":{realized},"returned":{returned}}}"#,
                s.from,
                s.to,
                s.preset,
                s.operation.name(),
                s.primary
            )?;
        }
        out.push_str("]}");
        Ok(out)
    }
}

impl Ledger {
    /// Serialize the ordered evidence in an RDF JSON literal inside a named graph.
    /// # Errors
    /// Reject conflicting registry definitions or JSON encoding failures.
    pub fn trig(&self) -> Result<String> {
        const PREFIX: &[u8] =
            b"<urn:isotrip:ledger> { <urn:isotrip:conversion> <urn:isotrip:evidence> ";
        const SUFFIX: &[u8] = b"^^<http://www.w3.org/1999/02/22-rdf-syntax-ns#JSON> . }\n";
        let codec = isotrip_value::json::Json::default();
        let json = self.json()?;
        // Measure the escaped literal, then write the statement once at that size.
        let mut extent = super::limits::Extent(0);
        isotrip_value::encode(&codec, &json, &mut extent)?;
        let mut statement = Vec::new();
        statement.reserve_exact(
            extent
                .0
                .saturating_add(PREFIX.len())
                .saturating_add(SUFFIX.len()),
        );
        statement.extend_from_slice(PREFIX);
        isotrip_value::encode(&codec, &json, &mut statement)?;
        statement.extend_from_slice(SUFFIX);
        Ok(String::from_utf8(statement)?)
    }
}
