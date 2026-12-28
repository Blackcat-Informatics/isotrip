// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Registered routes and endpoint comparisons.

mod files;
mod matrix;
use matrix::Flow;
mod native;

use super::delimited::Matrix;
use super::{Code, Context, Control, Failure, Method, Observations, Recipe, Result, once};
use isotrip_model::Unit;

use isotrip_wire::Mode;
use purrdf_core::RdfDataset;
use purrdf_lex::json::Value;
use std::borrow::Cow;
use std::sync::Arc;

pub(super) const VALUE_ENDPOINT: &str = "gpd-values";
pub(super) const FILES: [&str; 3] = ["itp-a", "itp-s", "itp-c"];
pub(super) const ASSETS: [&str; 5] = ["asset-00", "asset-01", "asset-02", "asset-03", "asset-04"];

/// A compared document in the reading its route opens, made from its bytes on
/// first use. The primary's reading passes from the forward check to the inverse.
#[derive(Default)]
pub(super) struct Side {
    unit: Option<Unit>,
    data: Option<Arc<RdfDataset>>,
    pub(super) matrix: Option<Matrix>,
}

fn mode(token: &str) -> Result<Mode> {
    match token {
        "itp-a" => Ok(Mode::Archive),
        "itp-s" => Ok(Mode::Stream),
        "itp-c" => Ok(Mode::Compact),
        _ => Err(Code::Route.into()),
    }
}

impl Context<'_> {
    fn syntax(&self, token: &str) -> Result<&isotrip_rdf::Binding> {
        let mut grammars = self.datasets.iter().filter(|g| g.alias().name == token);
        let binding = grammars.next().ok_or(Code::Route)?;
        if grammars.next().is_some() {
            return Err(Code::Bind.into());
        }
        Ok(binding)
    }

    pub(crate) fn native_route(&self, c: &Control) -> Result<bool> {
        let mut native = false;
        for token in [&c.from, &c.to] {
            if FILES.contains(&token.as_str()) {
                continue;
            }
            if !self
                .datasets
                .iter()
                .any(|g| g.alias().name == *token && g.route() == c.route)
            {
                return Ok(false);
            }
            native = true;
        }
        if native {
            for token in [&c.from, &c.to] {
                if !FILES.contains(&token.as_str()) {
                    // The intrinsic inverse writes the source grammar too.
                    self.syntax(token)?.plan(isotrip_format::Direction::Write)?;
                }
            }
        }
        Ok(native)
    }
}

pub(super) fn profile(token: &str) -> Result<u8> {
    ASSETS
        .iter()
        .position(|&s| s == token)
        .and_then(|n| u8::try_from(n).ok())
        .ok_or_else(|| Code::Route.into())
}

impl Control {
    fn media(&self) -> Result<&str> {
        self.parameters
            .get("media")
            .and_then(Value::as_str)
            .ok_or_else(|| Code::Selection.into())
    }

    fn rdf_options(&self) -> Result<()> {
        let import = FILES.contains(&self.to.as_str());
        let export = FILES.contains(&self.from.as_str());
        let scope = if export && self.scope == "expanded" {
            "expanded"
        } else {
            "explicit"
        };
        let params: &[&str] = if import {
            &["capture", "media", "base"]
        } else if export {
            &[]
        } else {
            &["base"]
        };
        self.select(scope, "dataset", "dataset", params)?;
        if self
            .parameters
            .get("base")
            .is_some_and(|v| v.as_str().is_none())
        {
            return Err(Code::Context.into());
        }
        match self.parameters.get("capture") {
            None | Some(Value::Bool(false)) if !self.parameters.contains_key("media") => Ok(()),
            Some(Value::Bool(true)) if self.media().is_ok() => Ok(()),
            _ => Err(Code::Selection.into()),
        }
    }

    pub(super) fn route(&self, context: &Context<'_>) -> Result<()> {
        let (a, b) = (self.from.as_str(), self.to.as_str());
        let (file, target) = (FILES.contains(&a), FILES.contains(&b));
        if self
            .allow_loss
            .iter()
            .any(|k| context.spelling(self).is_none_or(|m| k != &m.spelling))
        {
            return Err(Code::Selection.into());
        }
        if !(file || (a == VALUE_ENDPOINT && self.route == VALUE_ENDPOINT) || self.pins.is_empty())
        {
            return Err(Code::Bind.into());
        }
        if let Some(flow) = context.matrix_route(self)? {
            let recover = if flow == Flow::Project {
                "source"
            } else {
                "view"
            };
            return self.select("document", "view", recover, &[]);
        }
        if context.native_route(self)? {
            return self.rdf_options();
        }
        match self.route.as_str() {
            "itp-repack-1" if file && target => self.select("unit", "unit", "unit", &[]),
            "itp-copy-1" if file && a == b => self.select("file", "wire", "wire", &[]),
            "itp-extract-1" if file && a != "itp-c" && ASSETS.contains(&b) => {
                self.asset()?;
                self.select(&self.scope, "source", "source", &[])
            }
            "itp-lift-1" if target && b != "itp-c" && profile(a)? < 4 => {
                self.media()?;
                self.select("asset/1", "source", "source", &["media"])
            }
            VALUE_ENDPOINT if file && a != "itp-c" && b == VALUE_ENDPOINT => {
                self.asset()?;
                self.select(&self.scope, "typed", "typed", &[])
            }
            VALUE_ENDPOINT if a == VALUE_ENDPOINT && target && b != "itp-c" => {
                self.select("asset/1", "typed", "typed", &[])
            }
            _ => Err(Code::Route.into()),
        }
    }
}

impl Context<'_> {
    pub(super) fn prepare<'a>(
        &self,
        c: &Control,
        source: &'a [u8],
        facts: &mut Observations,
    ) -> Result<Recipe<'a>> {
        c.route(self)?;
        let primary = match self.matrix_route(c)? {
            Some(Flow::Project) => return self.matrix_plan(source, c),
            Some(Flow::Columns) => self
                .columnar_matrix(&self.read_table(&c.from, source)?, &c.from)?
                .into(),
            Some(Flow::Render) => self.render_text(&self.matrix(source)?, None)?.into(),
            None if self.native_route(c)? => self.native_plan(c, source, facts)?.into(),
            _ => self.file_plan(c, source, facts)?,
        };
        self.input(&primary)?;
        let method = self.select(c, |m| m == Method::Intrinsic);
        Ok(Recipe::new(primary, method))
    }

    /// Check `primary` against `source`. What is opened from `primary` stays in
    /// `delivered`; what is opened from `source` is released on return.
    pub(super) fn forward(
        &self,
        c: &Control,
        source: &[u8],
        primary: &[u8],
        delivered: &mut Side,
    ) -> Result<()> {
        match self.matrix_route(c)? {
            Some(Flow::Columns) => {
                let left = self.read_table(&c.from, source)?;
                let right = once(&mut delivered.matrix, || self.read_table(&c.to, primary))?;
                equal(left == *right)
            }
            Some(Flow::Project) => {
                let cells = self.text_cells(source)?;
                let table = once(&mut delivered.matrix, || self.matrix(primary))?;
                equal(cells == *table).map_err(|_mismatch| Code::Loss.into())
            }
            Some(Flow::Render) => {
                let cells = once(&mut delivered.matrix, || self.text_cells(primary))?;
                equal(*cells == self.matrix(source)?).map_err(|_mismatch| Code::Loss)?;
                // The source has these cells, so its canonical text is theirs.
                equal(self.render_text(cells, None)? == primary)
            }
            None if self.native_route(c)? => {
                self.native_compare(c, source, primary, false, delivered)
            }
            _ => self.file_compare(c, source, primary, false, delivered),
        }
    }

    /// Recover the source from the primary and witness. `delivered` holds what
    /// [`Self::forward`] opened from `primary`, if it ran, and is released here.
    pub(super) fn inverse<'a>(
        &self,
        c: &Control,
        primary: &'a [u8],
        method: Method,
        witness: Option<&'a [u8]>,
        mut delivered: Side,
    ) -> Result<Cow<'a, [u8]>> {
        self.input(primary)?;
        if self.matrix_route(c)? == Some(Flow::Project) {
            return self.matrix_inverse(primary, method, witness, &mut delivered);
        }
        if method != Method::Intrinsic || witness.is_some() {
            return Err(Code::Evidence.into());
        }
        let recovered = match self.matrix_route(c)? {
            Some(Flow::Columns) => {
                let table = once(&mut delivered.matrix, || self.read_table(&c.to, primary))?;
                self.columnar_matrix(table, &c.to)?.into()
            }
            Some(Flow::Render) => {
                let cells = once(&mut delivered.matrix, || self.text_cells(primary))?;
                self.cells(cells)?.into()
            }
            None if self.native_route(c)? => {
                self.native_inverse(c, primary, &mut delivered)?.into()
            }
            _ => self.file_inverse(c, primary, &mut delivered)?,
        };
        self.input(&recovered)?;
        Ok(recovered)
    }

    /// Check `recovered` against `source`, opening both from their bytes.
    pub(super) fn returned(&self, c: &Control, source: &[u8], recovered: &[u8]) -> Result<()> {
        let mut back = Side::default();
        let same = match self.matrix_route(c)? {
            Some(Flow::Columns) => {
                self.read_table(&c.from, source)? == self.read_table(&c.from, recovered)?
            }
            Some(Flow::Project) => source == recovered,
            Some(Flow::Render) => self.matrix(source)? == self.matrix(recovered)?,
            None if self.native_route(c)? => {
                return self.native_compare(c, source, recovered, true, &mut back);
            }
            _ => return self.file_compare(c, source, recovered, true, &mut back),
        };
        equal(same)
    }
}

fn equal(same: bool) -> Result<()> {
    if same {
        Ok(())
    } else {
        Err(Code::Evidence.into())
    }
}
