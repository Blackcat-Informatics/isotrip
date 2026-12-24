// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check all cells before constraints, and all constraints before assessing claims.

use super::{
    Amounts, Arc, Binding, Cancellation, Cell, Code, Codec, Contribution, Dependency, Digest,
    Direction, Field, Json, Location, Meter, Phase, Profile, Quantity, Result, Row, Table,
    grammar::valid_name,
    rdf,
    rule::{Check, Sum},
};
use isotrip_model::{ComparisonLimits, datasets_equal};
use purrdf_core::RdfDataset;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextSource {
    Cells,
    AlreadyDecoded,
}

/// Source bytes and independently selected commitment under one logical carrier.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// Actual complete input.
    pub bytes: &'a [u8],
    /// Required digest over exactly these bytes.
    pub digest: Digest,
    /// Selected registered binding.
    pub codec: Codec,
}

impl<'a> Source<'a> {
    /// Commit to the supplied bytes when the input has no independent digest.
    /// Use the original commitment for verification against an external source.
    #[must_use]
    pub fn from_bytes(codec: Codec, bytes: &'a [u8]) -> Self {
        Self {
            codec,
            bytes,
            digest: purrdf_hash::sha2::Sha256::digest(bytes),
        }
    }
}

/// Verified source awaiting a trusted physical decoder.
#[derive(Debug)]
pub struct Input<'a> {
    profile: &'a Profile,
    source: Source<'a>,
    meter: Meter<'a>,
}

/// A constant fact applicable to one row, after set union.
#[derive(Debug, PartialEq, Eq)]
pub struct Fact {
    /// Zero-based row ordinal.
    pub row: usize,
    /// Property IRI.
    pub predicate: Arc<str>,
    /// Object IRI.
    pub object: Arc<str>,
}

/// GMEOW logical information state under the admitted one-pass rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Applicable and exact.
    Supported,
    /// Applicable and contradicted.
    Opposed,
    /// A required premise or numeric operand is absent.
    Neither,
}

/// One rule application, including the premise link even on failed tests.
#[derive(Debug, PartialEq, Eq)]
pub struct Assessment {
    /// Rule IRI.
    pub rule: Arc<str>,
    /// Zero-based ordinal of the target.
    pub target: usize,
    /// Source ordinal when the lookup and source guard succeeded.
    pub premise: Option<usize>,
    /// Evidence from the declared rule.
    pub state: State,
}

/// Complete logical projection and occurrence evidence for the selected view.
/// Physical spelling and layout require separate accounting.
#[derive(Debug)]
pub struct Projection {
    closure: Arc<[Dependency]>,
    contributions: Arc<[Contribution]>,
    vocabulary: Option<Digest>,
    fields: Arc<[Field]>,
    source: Option<Digest>,
    rows: Table,
    facts: Vec<Fact>,
    assessments: Vec<Assessment>,
    dataset: Arc<RdfDataset>,
    charges: Amounts,
}

impl Projection {
    /// Declaration authority, including the exact carrier root.
    #[must_use]
    pub fn closure(&self) -> &[Dependency] {
        &self.closure
    }

    /// Source commitment on a forward read. An inverse uses RDF alone.
    #[must_use]
    pub const fn source(&self) -> Option<Digest> {
        self.source
    }

    /// Ordered field obligations, including predicates and distinctions.
    #[must_use]
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    /// Checked ordered cells, including every null and list occurrence.
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Release the checked rows and the RDF snapshot without copying them.
    /// Take the fields, facts and commitment first when they are needed.
    #[must_use]
    pub fn into_rows_and_dataset(self) -> (Table, Arc<RdfDataset>) {
        (self.rows, self.dataset)
    }

    /// Subject-bound fact occurrences.
    #[must_use]
    pub fn facts(&self) -> &[Fact] {
        &self.facts
    }

    /// All target assessments in source order.
    #[must_use]
    pub fn assessments(&self) -> &[Assessment] {
        &self.assessments
    }

    /// Complete generated dataset with both graph declarations.
    #[must_use]
    pub const fn dataset(&self) -> &Arc<RdfDataset> {
        &self.dataset
    }

    /// Logical costs for the operation.
    #[must_use]
    pub const fn charges(&self) -> &Amounts {
        &self.charges
    }

    /// Require identical field authority, including the selected root.
    /// This tests identity only. Compare cells and evidence separately.
    #[must_use]
    pub fn same_authority(&self, other: &Self) -> bool {
        self.closure.last().map(|n| &n.pin) == other.closure.last().map(|n| &n.pin)
            && self.vocabulary == other.vocabulary
    }

    /// Compare the §6 semantic view across carriers. The authority of a
    /// separate typed claim remains distinct.
    ///
    /// # Errors
    /// Propagates comparison failures, including resource limits and cancellation.
    pub fn view_equal(
        &self,
        other: &Self,
        limits: ComparisonLimits,
        stop: &Cancellation,
    ) -> std::result::Result<bool, isotrip_model::ComparisonError> {
        stop.check()?;
        if self.vocabulary != other.vocabulary
            || self.fields != other.fields
            || self.rows != other.rows
            || !self.meaning().eq(other.meaning())
        {
            stop.check()?;
            return Ok(false);
        }
        datasets_equal(self.dataset.as_ref(), other.dataset.as_ref(), limits, stop)
    }

    fn meaning(&self) -> impl Iterator<Item = (&str, &Json)> {
        self.contributions
            .iter()
            .filter(|c| c.member != "codec")
            .map(|c| (c.member, &c.value))
    }
}

impl Profile {
    /// Verify read capability and the exact source commitment before decoding.
    ///
    /// # Errors
    /// Refuses incompatible directions, digests, budgets and cancellation.
    pub fn open<'a>(&'a self, source: Source<'a>, stop: &'a Cancellation) -> Result<Input<'a>> {
        let mut meter = Meter::new(self.root(), Phase::Capability, self.limits, stop)?;
        self.require(
            Binding {
                codec: source.codec,
                direction: Direction::Read,
            },
            &meter,
        )?;
        meter.phase = Phase::Admission;
        meter.add(Quantity::Input, source.bytes.len())?;
        meter.verify(source.bytes, &source.digest)?;
        meter.poll()?;
        Ok(Input {
            profile: self,
            source,
            meter,
        })
    }

    /// Validate and project staged output rows under the write contract.
    /// Supply the actual decompressed size and compare with the intended view
    /// before committing a newly encoded carrier.
    ///
    /// # Errors
    /// Refuses unavailable writes, invalid tables, unsupported required
    /// conclusions, exhausted budgets and cancellation.
    pub fn validate_output(
        &self,
        rows: Table,
        decoded_bytes: usize,
        require_support: bool,
        stop: &Cancellation,
    ) -> Result<Projection> {
        let mut m = self.writer(stop)?;
        m.phase = Phase::Admission;
        m.add(Quantity::Decoded, decoded_bytes)?;
        self.project(rows, None, TextSource::Cells, require_support, &mut m)
    }

    fn writer<'s>(&self, stop: &'s Cancellation) -> Result<Meter<'s>> {
        let m = Meter::new(self.root(), Phase::Capability, self.limits, stop)?;
        self.require(
            Binding {
                codec: self.codec,
                direction: Direction::Write,
            },
            &m,
        )?;
        Ok(m)
    }

    /// Invert reopened RDF without source rows. Check the recovered cells
    /// and require exact regeneration of the entire dataset.
    ///
    /// # Errors
    /// Refuses unavailable writes, missing, extra or inconsistent evidence,
    /// failed constraints, exceeded limits and cancellation.
    pub fn recover(
        &self,
        dataset: &RdfDataset,
        require_support: bool,
        stop: &Cancellation,
    ) -> Result<Projection> {
        let mut m = self.writer(stop)?;
        m.phase = Phase::Inverse;
        let rows = rdf::recover(self, dataset, &mut m)?;
        let mut projection = self
            .project(
                rows,
                None,
                TextSource::AlreadyDecoded,
                require_support,
                &mut m,
            )
            .map_err(|mut e| {
                if matches!(e.code, Code::Type | Code::Constraint) && e.phase != Phase::Inference {
                    e.code = Code::Evidence;
                    e.phase = Phase::Inverse;
                }
                e
            })?;
        m.phase = Phase::Inverse;
        rdf::verify(dataset, &projection.dataset, &mut m)?;
        m.poll()?;
        projection.charges = m.used;
        Ok(projection)
    }

    fn project(
        &self,
        rows: Table,
        source: Option<Digest>,
        text: TextSource,
        require_support: bool,
        m: &mut Meter<'_>,
    ) -> Result<Projection> {
        m.phase = Phase::Admission;
        self.admit(&rows, text, m)?;
        m.phase = Phase::Validation;
        let index = self.validate(&rows, m)?;
        m.at = Location::default();
        m.phase = Phase::Inference;
        let mut assessments = Vec::new();
        if let Some(rule) = &self.rule {
            m.at.rule = Some(rule.iri.to_string());
            for (target, row) in rows.iter().enumerate() {
                m.poll()?;
                m.add(Quantity::Work, 1)?;
                if rule.target.matches(row) {
                    m.at.row = Some(target);
                    let assessment = rule.assess(target, &rows, &index, m)?;
                    if require_support && assessment.state != State::Supported {
                        return Err(self.at_declaration(
                            m.error(Code::Constraint, "required support unavailable"),
                            "rule",
                            0,
                        ));
                    }
                    m.reserve(1, size_of::<Assessment>())?;
                    assessments.push(assessment);
                }
            }
        }
        m.at = Location::default();
        m.phase = Phase::Projection;
        let facts = self.apply_facts(&rows, m)?;
        let dataset = rdf::project(self, &rows, &facts, &assessments, m)?;
        m.poll()?;
        Ok(Projection {
            closure: Arc::clone(&self.closure),
            contributions: Arc::clone(&self.contributions),
            fields: Arc::clone(&self.fields),
            vocabulary: self.vocabulary,
            rows,
            source,
            facts,
            assessments,
            dataset,
            charges: m.used,
        })
    }

    fn admit(&self, rows: &[Row], text: TextSource, m: &mut Meter<'_>) -> Result<()> {
        m.add(Quantity::Rows, rows.len())?;
        for (r, row) in rows.iter().enumerate() {
            m.poll()?;
            m.at.row = Some(r);
            m.number(r as u64)?;
            if row.len() != self.fields.len() {
                m.at.field = Some(row.len().min(self.fields.len()));
                return Err(m.error(Code::Type, "unexpected row width"));
            }
            for (i, (cell, field)) in row.iter().zip(self.fields.iter()).enumerate() {
                m.at.field = Some(i);
                m.add(Quantity::Cells, 1)?;
                field
                    .check(cell, m, Code::Type)
                    .map_err(|e| self.at_declaration(e, "fields", 0))?;
                match cell {
                    Cell::List(items) => {
                        m.add(Quantity::Cells, items.len())?;
                        m.number(items.len() as u64)?;
                        for s in items {
                            m.poll()?;
                            if text == TextSource::Cells
                                && let Some(s) = s
                            {
                                m.add(Quantity::Text, s.len())?;
                            }
                        }
                    }
                    Cell::Text(s) if text == TextSource::Cells => m.add(Quantity::Text, s.len())?,
                    _ => {}
                }
            }
        }
        m.at = Location::default();
        Ok(())
    }

    fn validate<'a>(&self, rows: &'a [Row], m: &mut Meter<'_>) -> Result<HashMap<&'a str, usize>> {
        m.reserve(rows.len(), size_of::<(&str, usize)>())?;
        let mut index = HashMap::with_capacity(rows.len());
        for (r, row) in rows.iter().enumerate() {
            m.poll()?;
            m.at.row = Some(r);
            m.at.field = Some(self.key);
            let Cell::Text(key) = &row[self.key] else {
                return Err(m.error(Code::Type, "non-text key"));
            };
            if !valid_name(key) || index.insert(key.as_str(), r).is_some() {
                return Err(self.at_declaration(
                    m.error(Code::Constraint, "invalid or repeated key"),
                    "key",
                    0,
                ));
            }
            m.add(Quantity::Work, self.checks.len())?;
            for (ordinal, check) in self.checks.iter().enumerate() {
                let valid = match check {
                    Check::Before(a, b) => {
                        m.at.field = Some(*a);
                        m.add(Quantity::Evaluations, 1)?;
                        matches!((&row[*a],&row[*b]),
                        (Cell::Utc(start),Cell::Utc(end)) if start < end)
                    }
                    Check::Eq(guard, i, cell) => {
                        if guard.as_ref().is_some_and(|g| !g.matches(row)) {
                            continue;
                        }
                        m.at.field = Some(*i);
                        m.add(Quantity::Evaluations, 1)?;
                        row[*i] == *cell
                    }
                };
                if !valid {
                    return Err(self.at_declaration(
                        m.error(Code::Constraint, "row check failed"),
                        "checks",
                        ordinal,
                    ));
                }
            }
        }
        Ok(index)
    }

    fn at_declaration(&self, mut error: super::Error, name: &str, ordinal: usize) -> super::Error {
        if let Some(entry) = self
            .contributions
            .iter()
            .filter(|c| c.member == name)
            .nth(ordinal)
        {
            let origin = &entry.origins[0];
            error.pin = Arc::new(self.closure[origin.declaration].pin.clone());
            error.location.pointer = Some(origin.pointer.clone());
        }
        error
    }

    fn apply_facts(&self, rows: &[Row], m: &mut Meter<'_>) -> Result<Vec<Fact>> {
        let mut facts = Vec::new();
        // Each constant names the first one with its predicate. That entry
        // records the last row which holds the predicate.
        let mut first = HashMap::with_capacity(self.facts.len());
        let mut marks: Vec<(usize, Option<usize>)> = self
            .facts
            .iter()
            .enumerate()
            .map(|(i, c)| (*first.entry(&*c.predicate).or_insert(i), None))
            .collect();
        for (r, row) in rows.iter().enumerate() {
            m.poll()?;
            m.at.row = Some(r);
            m.add(Quantity::Work, self.facts.len())?;
            for (i, c) in self.facts.iter().enumerate() {
                if c.guard.as_ref().is_none_or(|g| g.matches(row)) {
                    m.add(Quantity::Assertions, 1)?;
                    let slot = marks[i].0;
                    if marks[slot].1.replace(r) != Some(r) {
                        m.reserve(1, size_of::<Fact>())?;
                        facts.push(Fact {
                            row: r,
                            predicate: Arc::clone(&c.predicate),
                            object: Arc::clone(&c.object),
                        });
                    }
                }
            }
        }
        m.at = Location::default();
        Ok(facts)
    }
}

impl Input<'_> {
    /// Exact verified bytes for a trusted decoder.
    #[must_use]
    pub const fn bytes(&self) -> &[u8] {
        self.source.bytes
    }

    /// Project the complete table from the verified input. The physical adapter
    /// must check schema, order and encoding and supply the decompressed size.
    ///
    /// # Errors
    /// Refuses invalid cells, constraints, unmet support requirements, limits
    /// and cancellation.
    pub fn project(
        mut self,
        rows: Table,
        decoded_bytes: usize,
        require_support: bool,
    ) -> Result<Projection> {
        self.meter.add(Quantity::Decoded, decoded_bytes)?;
        self.profile.project(
            rows,
            Some(self.source.digest),
            TextSource::Cells,
            require_support,
            &mut self.meter,
        )
    }

    /// Interpret the logical JSON rows used as evidence in §3. This operation
    /// makes no claim that these bytes form a physical carrier.
    ///
    /// # Errors
    /// Refuses malformed logical evidence or any failure of [`Self::project`].
    pub fn project_json(mut self, require_support: bool) -> Result<Projection> {
        let m = &mut self.meter;
        m.add(Quantity::Decoded, self.source.bytes.len())?;
        let mut tree = m.json(self.source.bytes, Code::Type)?;
        let Json::Array(items) = &mut tree else {
            return Err(m.error(Code::Type, "expected row array"));
        };
        if items.len() > m.limits[Quantity::Rows] {
            return Err(m.limit(Quantity::Rows));
        }
        m.reserve(items.len(), size_of::<Row>())?;
        let mut rows = Vec::with_capacity(items.len());
        let mut remaining = m.limits[Quantity::Cells];
        for (r, item) in items.iter_mut().enumerate() {
            m.poll()?;
            m.at.row = Some(r);
            m.at.field = None;
            let cells = match item {
                Json::Array(cells) if cells.len() == self.profile.fields.len() => cells,
                _ => return Err(m.error(Code::Type, "wrong row shape")),
            };
            m.reserve(cells.len(), size_of::<Cell>())?;
            let mut row = Vec::with_capacity(cells.len());
            for (i, (raw, field)) in cells.iter_mut().zip(self.profile.fields.iter()).enumerate() {
                m.at.field = Some(i);
                remaining = remaining
                    .checked_sub(1)
                    .and_then(|n| n.checked_sub(raw.as_array().map_or(0, Vec::len)))
                    .ok_or_else(|| m.limit(Quantity::Cells))?;
                row.push(
                    field
                        .cell(raw, m, Code::Type)
                        .map_err(|e| self.profile.at_declaration(e, "fields", 0))?,
                );
            }
            rows.push(row);
        }
        self.profile.project(
            rows,
            Some(self.source.digest),
            TextSource::AlreadyDecoded,
            require_support,
            m,
        )
    }
}

impl Sum {
    fn assess(
        &self,
        target: usize,
        rows: &[Row],
        index: &HashMap<&str, usize>,
        m: &mut Meter<'_>,
    ) -> Result<Assessment> {
        m.add(Quantity::Lookups, 1)?;
        let row = &rows[target];
        let premise = match &row[self.input] {
            Cell::Text(key) => index
                .get(key.as_str())
                .copied()
                .filter(|&i| self.source.matches(&rows[i])),
            _ => None,
        };
        let mut state = State::Neither;
        if let Some(i) = premise {
            let source = &rows[i];
            m.add(Quantity::Work, self.matched.len())?;
            m.add(Quantity::Work, self.source_requires.len())?;
            m.add(Quantity::Work, self.target_requires.len())?;
            if self
                .matched
                .iter()
                .all(|&j| row[j] != Cell::Null && row[j] == source[j])
                && self.source_requires.iter().all(|(j, v)| source[*j] == *v)
                && self.target_requires.iter().all(|(j, v)| row[*j] == *v)
                && let (Cell::Scaled(value), Cell::Scaled(delta), Cell::Scaled(result)) =
                    (&source[self.value], &row[self.delta], &row[self.result])
            {
                m.add(Quantity::Additions, 1)?;
                let sum = i64::from(*value) + i64::from(*delta);
                m.number(sum.unsigned_abs())?;
                state = if sum == i64::from(*result) {
                    State::Supported
                } else {
                    State::Opposed
                };
            }
        }
        Ok(Assessment {
            rule: Arc::clone(&self.iri),
            target,
            premise,
            state,
        })
    }
}
