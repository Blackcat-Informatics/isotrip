// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The RDF form of a conversion report, written with the terms of the
//! interchange vocabulary.

use super::report::{self, E_LOSS, Ledger, Refusal, occurrences};
use super::{Cancellation, Result, portable_limits};
use isotrip_ledger::LossLedger;
use isotrip_rdf::Adapter;
use purrdf_core::{RdfDatasetBuilder, RdfLiteral, TermId};
use std::collections::BTreeSet;
use std::fmt::Write as _;

const GMEOW: &str = "https://blackcatinformatics.ca/gmeow/";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const NON_NEGATIVE: &str = "http://www.w3.org/2001/XMLSchema#nonNegativeInteger";
const GRAPH: &str = "urn:isotrip:ledger";
/// The prefix of a report's own nodes. The identity of the report follows it.
const REPORT: &str = "urn:isotrip:report";
/// The prefix of a format profile. Every report names the same profiles.
const PROFILE: &str = "urn:isotrip:profile";

/// The distinction that each registered code takes away. The registry names
/// losses, not distinctions, so the report classifies them here. A code
/// outside the table names no distinction.
const DISTINCTIONS: [(report::Definition, &str); 14] = [
    (report::ASSET, "distinctionPhysical"),
    (report::TERM, "distinctionLexical"),
    (report::DATATYPE, "distinctionDatatype"),
    (report::LANGUAGE, "distinctionContextual"),
    (report::DIRECTION, "distinctionContextual"),
    (report::EMPTY, "distinctionStructural"),
    (report::TRIPLE, "distinctionStructural"),
    (report::UNMAPPED, "distinctionStructural"),
    (report::IDENTITY, "distinctionStructural"),
    (report::MISSING, "distinctionStructural"),
    (report::SCHEMA, "distinctionDatatype"),
    (report::NULL, "distinctionStructural"),
    (report::LIST, "distinctionStructural"),
    (report::SCALE, "distinctionLexical"),
];

fn distinction(code: &str) -> Option<&'static str> {
    DISTINCTIONS
        .iter()
        .find(|((known, _), _)| *known == code)
        .map(|&(_, kind)| kind)
}

/// One aggregated entry: the occurrences of one code in one record.
struct Entry<'a> {
    /// The ordinal of the step whose ledger holds the entry.
    step: usize,
    /// `contract`, `projected`, `realized` or `carried`.
    stage: &'static str,
    /// The ordinal of the step where the loss occurred.
    origin: usize,
    code: &'a str,
    count: Option<u64>,
    recovery: Option<&'static str>,
    /// The digest of the archive of the originating step, when that archive
    /// recovers the occurrences.
    archive: Option<&'a str>,
}

struct Writer {
    builder: RdfDatasetBuilder,
    graph: TermId,
    /// The IRI of the report, which prefixes each of its nodes.
    base: String,
    report: TermId,
    /// Distinctions lost beyond recovery in the delivered product.
    authorized: BTreeSet<&'static str>,
    /// The steps whose archive is already stated.
    witnesses: BTreeSet<usize>,
    /// The registration that reads the archive of each step, if it has one.
    formats: Vec<Option<String>>,
}

impl Writer {
    fn iri(&mut self, iri: &str) -> Result<TermId> {
        Ok(self.builder.intern_iri(iri)?)
    }

    fn term(&mut self, local: &str) -> Result<TermId> {
        self.iri(&format!("{GMEOW}{local}"))
    }

    fn emit(&mut self, subject: TermId, property: &str, object: TermId) -> Result<()> {
        let property = self.term(property)?;
        Ok(self
            .builder
            .push_quad(subject, property, object, Some(self.graph))?)
    }

    fn link(&mut self, subject: TermId, property: &str, local: &str) -> Result<()> {
        let object = self.term(local)?;
        self.emit(subject, property, object)
    }

    fn class(&mut self, subject: TermId, class: &str) -> Result<()> {
        let property = self.iri(RDF_TYPE)?;
        let object = self.term(class)?;
        Ok(self
            .builder
            .push_quad(subject, property, object, Some(self.graph))?)
    }

    fn literal(
        &mut self,
        subject: TermId,
        property: &str,
        lexical: String,
        datatype: Option<String>,
    ) -> Result<()> {
        let object = self.builder.intern_literal(RdfLiteral {
            lexical_form: lexical,
            datatype,
            language: None,
            direction: None,
        })?;
        self.emit(subject, property, object)
    }

    fn digest(&mut self, subject: TermId, property: &str, hex: &str) -> Result<()> {
        self.literal(
            subject,
            property,
            hex.to_owned(),
            Some(format!("{GMEOW}sha256Digest")),
        )
    }

    fn mapping(&mut self, step: usize) -> Result<TermId> {
        self.iri(&format!("{}:step:{step}", self.base))
    }

    fn profile(&mut self, name: &str) -> Result<TermId> {
        let profile = self.iri(&format!("{PROFILE}:{name}"))?;
        self.class(profile, "ProfileRevision")?;
        Ok(profile)
    }

    /// State the archive of `step` as a witness with its format and digest.
    fn witness(&mut self, step: usize, digest: &str) -> Result<TermId> {
        let witness = self.iri(&format!("{}:step:{step}:witness", self.base))?;
        if self.witnesses.insert(step) {
            self.class(witness, "RecoveryWitness")?;
            if let Some(format) = self.formats.get(step).cloned().flatten() {
                self.literal(witness, "witnessFormat", format, None)?;
            }
            self.digest(witness, "witnessDigest", digest)?;
        }
        Ok(witness)
    }

    fn entry(&mut self, entry: &Entry<'_>) -> Result<()> {
        if !entry
            .code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(format!("loss code {:?} cannot name a report entry", entry.code).into());
        }
        let node = if entry.stage == "carried" {
            format!(
                "{}:step:{}:carried:{}:{}",
                self.base, entry.step, entry.origin, entry.code
            )
        } else {
            format!(
                "{}:step:{}:{}:{}",
                self.base, entry.step, entry.stage, entry.code
            )
        };
        let node = self.iri(&node)?;
        let report = self.report;
        self.emit(report, "reportEntry", node)?;
        self.class(node, "FidelityLossEntry")?;
        let stage = match entry.stage {
            "contract" => "stageContract",
            "projected" => "stageProjected",
            _ => "stageRealized",
        };
        self.link(node, "ledgerStage", stage)?;
        self.link(node, "entryKind", "entryLoss")?;
        let mapping = self.mapping(entry.step)?;
        self.emit(node, "entryMapping", mapping)?;
        let origin = self.mapping(entry.origin)?;
        self.emit(node, "originatingStep", origin)?;
        if let Some(kind) = distinction(entry.code) {
            self.link(node, "affectedFeature", kind)?;
            if entry.recovery == Some("recoveryIrreversible") {
                self.authorized.insert(kind);
            }
        }
        self.literal(node, "lossCondition", entry.code.to_owned(), None)?;
        match entry.count {
            Some(count) => {
                self.link(node, "countKnowledge", "countKnown")?;
                self.literal(
                    node,
                    "lossCount",
                    count.to_string(),
                    Some(NON_NEGATIVE.to_owned()),
                )?;
            }
            None => self.link(node, "countKnowledge", "countUnknown")?,
        }
        if let Some(recovery) = entry.recovery {
            self.link(node, "recoveryMethod", recovery)?;
        }
        if let Some(digest) = entry.archive {
            let witness = self.witness(entry.origin, digest)?;
            self.emit(node, "lossEvidence", witness)?;
        }
        Ok(())
    }
}

/// The codes that a step's records name: the contract first, then any
/// observed code outside it, each once.
fn codes(step: &report::Step) -> Vec<&str> {
    let mut codes: Vec<&str> = Vec::new();
    let named = step
        .contract
        .entries()
        .iter()
        .chain(step.realized.iter().flat_map(|ledger| ledger.entries()));
    for entry in named {
        if !codes.contains(&entry.code.as_ref()) {
            codes.push(&entry.code);
        }
    }
    codes
}

/// How the occurrences of `code` that `realized` holds are recovered: by the
/// verified archive when none remains, and not at all when they remain. An
/// absent or zero count leaves nothing to recover.
fn recovery(
    realized: &LossLedger,
    returned: Option<&LossLedger>,
    code: &str,
) -> Option<&'static str> {
    if occurrences(realized, code) == Some(0) {
        return None;
    }
    let remaining = occurrences(returned?, code);
    Some(if remaining == Some(0) {
        "recoveryArchival"
    } else {
        "recoveryIrreversible"
    })
}

impl Writer {
    /// State one step as a directional mapping with the entries of its four
    /// records and the losses that earlier steps leave standing at it.
    fn step(&mut self, ledger: &Ledger, i: usize) -> Result<()> {
        let step = &ledger.steps[i];
        let mapping = self.mapping(i)?;
        self.class(mapping, "DirectionalMapping")?;
        let source = self.profile(&step.from)?;
        self.emit(mapping, "mappingSource", source)?;
        let target = self.profile(&step.to)?;
        self.emit(mapping, "mappingTarget", target)?;
        self.link(mapping, "conversionDirection", "conversionForward")?;
        self.emit(self.report, "reportMapping", mapping)?;
        let at = |stage, code, count, recovery, archive| Entry {
            step: i,
            stage,
            origin: i,
            code,
            count,
            recovery,
            archive,
        };
        for entry in step.contract.entries() {
            self.entry(&at("contract", &entry.code, None, None, None))?;
        }
        let realized = step.realized.as_deref();
        for code in codes(step) {
            let projected = step.projected.as_deref();
            let predicted = projected.and_then(|projected| occurrences(projected, code));
            self.entry(&at("projected", code, predicted, None, None))?;
            let observed = realized.and_then(|realized| occurrences(realized, code));
            let recovered =
                realized.and_then(|realized| recovery(realized, step.returned.as_deref(), code));
            // The step's own archive is the evidence of what it returns.
            let archive = step
                .witness
                .as_deref()
                .filter(|_| recovered == Some("recoveryArchival"));
            self.entry(&at("realized", code, observed, recovered, archive))?;
        }
        for group in ledger.carried(i) {
            // An occurrence that the archive of an earlier operation returns
            // is recoverable only by the holder of that archive.
            let recovery = if group.archive.is_some() {
                "recoveryArchival"
            } else {
                "recoveryIrreversible"
            };
            self.entry(&Entry {
                step: i,
                stage: "carried",
                origin: group.origin,
                code: group.code,
                count: group.count,
                recovery: Some(recovery),
                archive: group.archive,
            })?;
        }
        Ok(())
    }

    /// State a committed report: the delivered product, each witness that
    /// the operation delivered with it and the distinctions lost beyond
    /// recovery. The archive of an earlier operation is not delivered.
    fn committed(&mut self, ledger: &Ledger) -> Result<()> {
        let report = self.report;
        self.link(report, "reportStatus", "reportCommitted")?;
        if let Some(last) = ledger.steps.last() {
            let product = self.iri(&format!("{}:product", self.base))?;
            self.class(product, "InformationObject")?;
            self.digest(product, "contentDigest", &last.primary)?;
            self.emit(report, "deliveredProduct", product)?;
        }
        for (i, step) in ledger.steps.iter().enumerate().skip(ledger.operation()) {
            if let Some(digest) = &step.witness {
                let witness = self.witness(i, digest)?;
                self.emit(report, "deliveredWitness", witness)?;
                self.digest(report, "committedWitnessDigest", digest)?;
            }
        }
        for kind in std::mem::take(&mut self.authorized) {
            self.link(report, "authorizedLoss", kind)?;
        }
        Ok(())
    }
}

/// The identity of a report: the SHA-256 of what it states. Its steps count
/// by pair, policy, digests and the occurrences of each code in each record,
/// with the first step of the operation and the refusal. Reports that state
/// different things have different identities, so their nodes never meet in
/// one store.
fn identity(ledger: &Ledger, refusal: Option<&Refusal>) -> Result<String> {
    let mut text = format!("{:?}\n", ledger.boundaries);
    for step in &ledger.steps {
        write!(
            text,
            "{}\t{}\t{:?}\t{}\t{}",
            step.from,
            step.to,
            step.preset,
            step.primary,
            step.witness.as_deref().unwrap_or_default()
        )?;
        let named = codes(step);
        for record in [&step.projected, &step.realized, &step.returned] {
            let Some(record) = record else {
                text.push_str("\t-");
                continue;
            };
            text.push('\t');
            for code in &named {
                write!(text, "{code}={:?};", occurrences(record, code))?;
            }
        }
        text.push('\n');
    }
    if let Some(refusal) = refusal {
        // Quoted, so that no text of the refusal can imitate a separator.
        writeln!(
            text,
            "{}\t{}\t{:?}\t{:?}\t{:?}",
            refusal.code, refusal.step, refusal.loss, refusal.occurrence, refusal.reason
        )?;
    }
    Ok(report::digest(text.as_bytes()))
}

/// Serialize the ledger, and the refusal when there is one, through the
/// installed definition of the exchange dataset. The named graph
/// `urn:isotrip:ledger` holds one aggregated entry for each code of each
/// record of each step. The report and its nodes are named by the
/// identity of the report. A refused report delivers nothing and names the
/// refused step as its subject.
pub(super) fn dataset(ledger: &Ledger, refusal: Option<&Refusal>) -> Result<String> {
    let mut builder = RdfDatasetBuilder::new();
    let graph = builder.intern_iri(GRAPH)?;
    let base = format!("{REPORT}:{}", identity(ledger, refusal)?);
    let report = builder.intern_iri(&base)?;
    let mut w = Writer {
        builder,
        graph,
        base,
        report,
        authorized: BTreeSet::new(),
        witnesses: BTreeSet::new(),
        formats: ledger
            .steps
            .iter()
            .map(|s| s.witness_file.as_ref().map(|(name, _)| name.clone()))
            .collect(),
    };
    w.class(report, "ExchangeReport")?;
    for i in 0..ledger.steps.len() {
        w.step(ledger, i)?;
    }
    if let Some(refusal) = refusal {
        w.link(report, "reportStatus", "reportRefused")?;
        let code = if refusal.code == E_LOSS {
            "refusalLoss"
        } else {
            "refusalEvidence"
        };
        w.link(report, "refusalCode", code)?;
        let subject = w.mapping(refusal.step)?;
        w.emit(report, "reportSubject", subject)?;
    } else {
        w.committed(ledger)?;
    }
    let data = w.builder.freeze()?;
    let stop = Cancellation::default();
    let bytes = Adapter {
        limits: portable_limits().1,
        stop: &stop,
    }
    .write(
        data.as_ref(),
        isotrip_rdf::internal(isotrip_format::DatasetUse::Exchange),
    )?;
    Ok(String::from_utf8(bytes)?)
}
