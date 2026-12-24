// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Native datasets retain their selected view and document-wide blank scope.
use super::{
    Code, Context, Control, FILES, Failure, Observations, Result, Side, equal, once, syntax,
};
use isotrip_model::{Unit, datasets_equal};
use isotrip_rdf::{Adapter, Error, Exclusion, Source, View};
use purrdf_core::RdfDataset;
use purrdf_lex::json::Value;
use std::sync::Arc;

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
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
    fn source<'a>(&'a self, bytes: &'a [u8]) -> Result<Source<'a>> {
        Ok(Source {
            syntax: syntax(&self.from)?,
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
    fn adapter(&self) -> Adapter<'_> {
        Adapter {
            limits: self.rdf,
            stop: self.stop,
        }
    }

    pub(super) fn native_plan(
        &self,
        c: &Control,
        source: &[u8],
        facts: &mut Observations,
    ) -> Result<Vec<u8>> {
        let adapter = self.adapter();
        let (output, excluded) = if FILES.contains(&c.to.as_str()) {
            let product = adapter.import(c.source(source)?, c.capture())?;
            (self.encode(&product.value, &c.to)?, product.exclusions)
        } else {
            let target = syntax(&c.to)?;
            let product = if FILES.contains(&c.from.as_str()) {
                let unit = self.open(c, &c.from, source, facts)?;
                adapter.export(&unit, c.view(), target)
            } else {
                adapter.transcode(c.source(source)?, target)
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
    fn target(&self, c: &Control, primary: &[u8], side: &mut Side) -> Result<Arc<RdfDataset>> {
        if FILES.contains(&c.to.as_str()) {
            let unit = once(&mut side.unit, || self.generated(c, &c.to, primary))?;
            if let Some(media) = c.capture() {
                let captured = unit.asset(1).ok_or(Code::Selection)?;
                let required = self
                    .adapter()
                    .import(c.source(&captured.source)?, Some(media))?;
                self.same_units(&required.value, unit)?;
            } else if !unit.assets().is_empty() {
                return Err(Code::Evidence.into());
            }
            Ok(unit.explicit().clone())
        } else {
            let data = once(&mut side.data, || {
                Ok(self.adapter().read(Source {
                    syntax: syntax(&c.to)?,
                    bytes: primary,
                    base: None,
                })?)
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
            Ok(self.adapter().write(&data, syntax(&c.to)?)?)
        } else {
            Ok(self.adapter().write(&data, syntax(&c.from)?)?)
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
        let adapter = self.adapter();
        if !returned && FILES.contains(&c.to.as_str()) {
            let target = once(&mut compared.unit, || self.generated(c, &c.to, other))?;
            let required = adapter.import(c.source(source)?, c.capture())?;
            return self.same_units(&required.value, target);
        }
        let expected = if from_file {
            c.selected(&self.reopen(c, &c.from, source)?)
        } else {
            adapter.read(c.source(source)?)?
        };
        let actual = if returned && !from_file {
            adapter.read(Source {
                bytes: other,
                syntax: syntax(&c.from)?,
                base: None,
            })?
        } else {
            self.target(c, other, compared)?
        };
        let same = datasets_equal(&expected, &actual, self.rdf.comparison, self.stop);
        self.check()?;
        equal(same.map_err(|_inconclusive| Code::Limit)?)
    }
}
