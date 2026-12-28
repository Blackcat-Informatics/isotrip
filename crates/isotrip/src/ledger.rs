// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ledger language 1 occurrence accounting for edition 0.3 operations.

use super::{Code, Context, Field, Method, Plan, Recipe, Request, Result, Sink, Written};
use purrdf_lex::json::{Object, Value};

const LANGUAGE: &str = "isotrip-ledger-1";

/// A cell column or the line ending of a row.
#[derive(Debug, Clone, Copy)]
pub(super) enum Column {
    Cell(usize),
    Ending,
}

/// What of a gap's primary positions remains lost after delivery.
#[derive(Debug, Clone, Copy)]
enum Remaining {
    Unknown,
    Nothing,
    All,
}

#[derive(Debug)]
pub(super) struct Gap {
    key: String,
    primary: Option<Vec<(usize, Column)>>,
    remaining: Remaining,
}

impl Gap {
    pub(super) fn new(key: &str, primary: Vec<(usize, Column)>, method: Option<Method>) -> Self {
        let remaining = match method {
            None => Remaining::Unknown,
            Some(Method::Irreversible) => Remaining::All,
            Some(_) => Remaining::Nothing,
        };
        Self {
            key: key.to_owned(),
            primary: Some(primary),
            remaining,
        }
    }

    pub(super) fn intact(key: &str) -> Self {
        Self::new(key, Vec::new(), Some(Method::Intrinsic))
    }

    pub(super) fn unknown(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            primary: None,
            remaining: Remaining::Unknown,
        }
    }

    pub(super) fn omits(&self) -> bool {
        self.primary.as_ref().is_some_and(|gaps| !gaps.is_empty())
    }
}

/// Digests one operation computes, each from the document or product it names.
/// The realization links `contract`. The report computes the product digests of
/// a delivery, and the realization of the same delivery reads them.
#[derive(Debug)]
pub(super) struct Digests {
    pub(super) control: String,
    pub(super) contract: String,
    pub(super) primary: Option<String>,
    pub(super) witness: Option<String>,
}

impl Sink<'_, '_> {
    /// Each gap as `[key, "0", certainty, primary, remaining]`.
    fn entries(&mut self, gaps: &[Gap], verified: bool) -> Written {
        self.list(gaps, |sink, gap| {
            let certainty = if verified {
                "verified"
            } else if gap.primary.is_some() {
                "observed"
            } else {
                "unknown"
            };
            let remaining = match gap.remaining {
                Remaining::Unknown => None,
                Remaining::Nothing => Some(&[][..]),
                Remaining::All => gap.primary.as_deref(),
            };
            sink.piece("[")?;
            sink.text(&gap.key)?;
            sink.piece(",\"0\",")?;
            sink.text(certainty)?;
            sink.piece(",")?;
            sink.positions(gap.primary.as_deref())?;
            sink.piece(",")?;
            sink.positions(remaining)?;
            sink.piece("]")
        })
    }

    /// `null`, or each position as `["row", "column"]`.
    fn positions(&mut self, positions: Option<&[(usize, Column)]>) -> Written {
        let Some(positions) = positions else {
            return self.piece("null");
        };
        self.list(positions, |sink, &(row, column)| {
            sink.piece("[")?;
            sink.ordinal(row)?;
            sink.piece(",")?;
            match column {
                Column::Cell(j) => sink.ordinal(j),
                Column::Ending => sink.piece("\"ending\""),
            }?;
            sink.piece("]")
        })
    }
}

impl Context<'_> {
    /// The contract and projection of `recipe`, with the digests they link.
    pub(super) fn forecast(
        &self,
        request: &Request<'_>,
        recipe: &Recipe<'_>,
    ) -> Result<(Plan, Digests)> {
        let c = &request.control;
        let forward = self
            .spelling(c)
            .map_or(c.requested.as_str(), |m| m.cells.as_str());
        let exclusions = recipe
            .facts
            .exclusions
            .iter()
            .map(super::control::Feature::key)
            .collect::<Vec<_>>();
        let control = self.hash(request.bytes)?;
        let context = if recipe.failure.is_none() {
            self.dataset_context(c)?
        } else {
            None
        };
        let contract = Object::new()
            .with("language", LANGUAGE)
            .with("stage", "stageContract")
            .with("mapping", c.route.as_str())
            .with(
                "context",
                context.unwrap_or_else(|| Value::Array(Vec::new())),
            )
            .with("input", request.input.strip_prefix("file-sha256:"))
            .with("scope", c.scope.as_str())
            .with("forward", Value::array([forward]))
            .with("recover", c.recover.as_str())
            .with("methods", Value::array(c.methods.iter().map(|m| m.name())))
            .with("allowLoss", Value::array(c.allow_loss.iter()))
            .with("control", control.as_str())
            .with("exclusions", exclusions);
        let contract = self.json(contract.into())?;
        let digests = Digests {
            control,
            contract: self.hash(&contract)?,
            primary: None,
            witness: None,
        };
        let projection = self.projection(recipe, &digests.contract)?;
        let plan = Plan {
            contract,
            projection,
            method: recipe.method,
            error: recipe.failure.clone(),
        };
        Ok((plan, digests))
    }

    /// The projected ledger of `recipe` for the contract with digest `request`.
    pub(super) fn projection(&self, recipe: &Recipe<'_>, request: &str) -> Result<Vec<u8>> {
        self.serialize(false, |sink| {
            sink.object(&[
                ("coverage", Field::Text(recipe.coverage())),
                (
                    "entries",
                    Field::With(&|sink| sink.entries(&recipe.gaps, false)),
                ),
                ("language", Field::Text(LANGUAGE)),
                ("method", recipe.method.map(Method::name).into()),
                ("request", Field::Text(request)),
                ("stage", Field::Text("stageProjected")),
                (
                    "witness",
                    recipe.witness.as_ref().map(|w| w.format.as_str()).into(),
                ),
            ])
        })
    }

    /// The realized ledger linking the forecast contract, `projection` and `report`.
    /// A composed path also links the digest of its step triples.
    pub(super) fn realize(
        &self,
        recipe: &Recipe<'_>,
        projection: &[u8],
        report: &[u8],
        digests: &Digests,
        steps: Option<&str>,
    ) -> Result<Vec<u8>> {
        let committed = recipe.failure.is_none();
        let witness = match &recipe.witness {
            Some(w) => Some((
                w.format.as_str(),
                digests.witness.as_deref().ok_or(Code::Evidence)?,
            )),
            None => None,
        };
        let projection = self.hash(projection)?;
        let primary = if committed {
            Some(digests.primary.as_deref().ok_or(Code::Evidence)?)
        } else {
            None
        };
        let report = self.hash(report)?;
        let entries = |sink: &mut Sink<'_, '_>| sink.entries(&recipe.gaps, committed);
        let pair = |sink: &mut Sink<'_, '_>| match witness {
            Some((format, hex)) => sink.list([format, hex], Sink::text),
            None => sink.piece("null"),
        };
        let mut members = vec![
            ("coverage", Field::Text(recipe.coverage())),
            ("entries", Field::With(&entries)),
            (
                "error",
                recipe.failure.as_ref().map(|f| f.code.as_str()).into(),
            ),
            ("language", Field::Text(LANGUAGE)),
            ("method", recipe.method.map(Method::name).into()),
            ("primary", primary.into()),
            ("projection", Field::Text(&projection)),
            ("report", Field::Text(&report)),
            ("request", Field::Text(&digests.contract)),
            ("stage", Field::Text("stageRealized")),
            (
                "status",
                Field::Text(if committed { "committed" } else { "refused" }),
            ),
        ];
        if let Some(steps) = steps {
            members.push(("steps", Field::Text(steps)));
        }
        members.push(("witness", Field::With(&pair)));
        self.serialize(false, |sink| sink.object(&members))
    }
}

impl Recipe<'_> {
    fn coverage(&self) -> &'static str {
        if self.gaps.iter().any(|g| g.primary.is_none()) {
            "shape"
        } else {
            "instance"
        }
    }
}
