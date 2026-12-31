// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Native datasets retain their selected view and document-wide blank scope.
use super::{Code, Context, Control, FILES, Failure, Observations, Result, Side, equal, once};
use isotrip_model::{Unit, datasets_equal};
use isotrip_rdf::{Error, Exclusion, Source, View};
use purrdf_core::RdfDataset;
use purrdf_lex::json::Value;
use std::sync::Arc;

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::Registration(code) => return code.into(),
            Error::Excluded(pin, _) => {
                let mut failure = Failure::from(isotrip_format::Code::Excluded);
                failure.record = Some(pin.id);
                return failure;
            }
            Error::Interrupted(i) => return i.into(),
            Error::Utf8(_) => Code::Utf8,
            Error::Base(_) => Code::Context,
            Error::Syntax(_) => Code::Profile,
            Error::Term(_) | Error::Import(_) => Code::Term,
            Error::Graphs { .. } => Code::Loss,
            Error::Mismatch => Code::Evidence,
            Error::Read { .. } => Code::Io,
            Error::Storage(_) | Error::Allocation(_) | Error::Comparison(_) => Code::Limit,
            Error::Unit(e) => return e.into(),
        }
        .into()
    }
}

impl Control {
    fn source<'a>(&'a self, context: &'a Context<'_>, bytes: &'a [u8]) -> Result<Source<'a>> {
        Ok(Source {
            syntax: context.syntax(&self.from)?,
            bytes,
            base: self.parameters.get("base").and_then(Value::as_str),
        })
    }

    fn view(&self) -> View {
        if self.scope == "expanded" {
            View::Expanded
        } else {
            View::Explicit
        }
    }

    fn selected(&self, unit: &Unit) -> Arc<RdfDataset> {
        match self.view() {
            View::Explicit => unit.explicit().clone(),
            View::Expanded => unit.expanded().clone(),
        }
    }

    fn capture(&self) -> Option<&str> {
        self.parameters.get("media").and_then(Value::as_str)
    }
}

impl Context<'_> {
    /// Bind both endpoint pins in source then target order when either
    /// grammar differs from the installed distribution.
    pub(crate) fn dataset_context(&self, c: &Control) -> Result<Option<Vec<[String; 3]>>> {
        if self.matrix_route(c)?.is_some() || !self.native_route(c)? {
            return Ok(None);
        }
        let mut pins = Vec::new();
        let mut custom = false;
        for token in [&c.from, &c.to] {
            if FILES.contains(&token.as_str()) {
                continue;
            }
            let syntax = self.syntax(token)?;
            let pin = syntax.plan(isotrip_format::Direction::Read)?.pin();
            custom |= !isotrip_rdf::installed()
                .iter()
                .any(|b| b.alias().name == *token && b.alias().pin == *pin);
            pins.push(pin);
        }
        Ok(custom.then(|| {
            pins.into_iter()
                .map(|pin| {
                    [
                        pin.id.clone(),
                        pin.revision.clone(),
                        thin_rust_hex::encode(&pin.digest),
                    ]
                })
                .collect()
        }))
    }

    pub(super) fn native_plan(
        &self,
        c: &Control,
        source: &[u8],
        facts: &mut Observations,
    ) -> Result<Vec<u8>> {
        let adapter = self.rdf.adapter(self.stop);
        let (output, excluded) = if FILES.contains(&c.to.as_str()) {
            let product = adapter.import(c.source(self, source)?, c.capture())?;
            (self.encode(&product.value, &c.to)?, product.exclusions)
        } else {
            let target = self.syntax(&c.to)?;
            let product = if FILES.contains(&c.from.as_str()) {
                let unit = self.open(c, &c.from, source, facts)?;
                adapter.export(&unit, c.view(), target)
            } else {
                adapter.transcode(c.source(self, source)?, target)
            };
            let product = product.inspect_err(|err| {
                if let Error::Graphs { feature, count } = err {
                    facts
                        .losses
                        .push(crate::control::Feature::new(feature, Some(*count)));
                }
            })?;
            (product.value, product.exclusions)
        };
        for e in excluded {
            match e {
                Exclusion::Assets(n) => facts.exclude("asset", n),
                Exclusion::SourceBytes(n) => facts.exclude("source-bytes", n),
                Exclusion::View(View::Expanded) => facts.exclude("expanded", 1),
                Exclusion::View(View::Explicit) => facts.exclude("explicit", 1),
            }
        }
        Ok(output)
    }

    /// The dataset of `primary` in the target format, opened once for `side`.
    fn same_import(&self, c: &Control, required: &Unit, actual: &Unit) -> Result<()> {
        let mut limits = self.syntax(&c.from)?.restrict(self.rdf)?.comparison;
        let file = self.file.comparison;
        limits.credit = limits.credit.min(file.credit);
        limits.label_bytes = limits.label_bytes.min(file.label_bytes);
        limits.input.items = limits.input.items.min(file.input.items);
        limits.input.bytes = limits.input.bytes.min(file.input.bytes);
        self.compare_units(required, actual, limits)
    }

    fn target(&self, c: &Control, primary: &[u8], side: &mut Side) -> Result<Arc<RdfDataset>> {
        if FILES.contains(&c.to.as_str()) {
            let unit = once(&mut side.unit, || self.generated(c, &c.to, primary))?;
            if let Some(media) = c.capture() {
                let captured = unit.asset(1).ok_or(Code::Selection)?;
                let required = self
                    .rdf
                    .adapter(self.stop)
                    .import(c.source(self, &captured.source)?, Some(media))?;
                self.same_import(c, &required.value, unit)?;
            } else if !unit.assets().is_empty() {
                return Err(Code::Evidence.into());
            }
            Ok(unit.explicit().clone())
        } else {
            let data = once(&mut side.data, || {
                Ok(self
                    .rdf
                    .adapter(self.stop)
                    .reopen(self.syntax(&c.to)?, primary)?)
            })?;
            Ok(Arc::clone(data))
        }
    }

    pub(super) fn native_inverse(
        &self,
        c: &Control,
        primary: &[u8],
        delivered: &mut Side,
    ) -> Result<Vec<u8>> {
        let data = self.target(c, primary, delivered)?;
        // Only the selected dataset is held while it is written.
        *delivered = Side::default();
        if FILES.contains(&c.from.as_str()) {
            // The return value is the selected dataset, including generated graphs.
            // Serialize it in the same native grammar for a fresh read.
            Ok(self
                .rdf
                .adapter(self.stop)
                .write(&data, self.syntax(&c.to)?)?)
        } else {
            Ok(self
                .rdf
                .adapter(self.stop)
                .write(&data, self.syntax(&c.from)?)?)
        }
    }

    /// Compare the datasets of `source` and `other`, the primary or the
    /// `returned` source. `compared` keeps what is opened from `other`.
    pub(super) fn native_compare(
        &self,
        c: &Control,
        source: &[u8],
        other: &[u8],
        returned: bool,
        compared: &mut Side,
    ) -> Result<()> {
        let from_file = FILES.contains(&c.from.as_str());
        let adapter = self.rdf.adapter(self.stop);
        if !returned && FILES.contains(&c.to.as_str()) {
            let target = once(&mut compared.unit, || self.generated(c, &c.to, other))?;
            let required = adapter.import(c.source(self, source)?, c.capture())?;
            return self.same_import(c, &required.value, target);
        }
        let expected = if from_file {
            c.selected(&self.reopen(c, &c.from, source)?)
        } else {
            adapter.read(c.source(self, source)?)?
        };
        let actual = if returned && !from_file {
            adapter.reopen(self.syntax(&c.from)?, other)?
        } else {
            self.target(c, other, compared)?
        };
        let mut limits = self.rdf;
        for token in [&c.from, &c.to] {
            if !FILES.contains(&token.as_str()) {
                limits = self.syntax(token)?.restrict(limits)?;
            }
        }
        let same = datasets_equal(&expected, &actual, limits.comparison, self.stop);
        self.check()?;
        equal(same.map_err(|_inconclusive| Code::Limit)?)
    }
}
