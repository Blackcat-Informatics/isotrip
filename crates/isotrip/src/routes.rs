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
pub(super) const ASSETS: [&str; 5] = ["asset-00", "asset-01", "asset-02", "asset-03", "asset-04"];

/// A compared document in the reading its route opens, made from its bytes on
/// first use. The primary's reading passes from the forward check to the inverse.
#[derive(Default)]
pub(super) struct Side {
    unit: Option<Unit>,
    data: Option<Arc<RdfDataset>>,
    pub(super) matrix: Option<Matrix>,
}

impl Context<'_> {
    pub(super) fn check_file_endpoints(&self) -> Result<()> {
        for (name, _) in self.unit_file.endpoints() {
            if self
                .mapping()
                .is_some_and(|m| m.text == name || m.sequences == name || m.batches == name)
                || self
                    .datasets
                    .iter()
                    .any(|syntax| syntax.alias().recognizes(name))
                || isotrip_format::catalog()
                    .carriers()
                    .any(|(alias, _)| alias.recognizes(name))
                || crate::host::reserved_endpoint(name)
            {
                return Err(isotrip_format::Code::Conflict.into());
            }
        }
        Ok(())
    }

    pub(super) fn mode(&self, token: &str) -> Option<Mode> {
        self.unit_file
            .endpoints()
            .into_iter()
            .find_map(|(name, mode)| (name == token).then_some(mode))
    }

    fn require_file(&self, mode: Mode, direction: isotrip_format::Direction) -> Result<()> {
        if let Err(code) = self.unit_file.require_mode(mode, direction) {
            let mut failure = Failure::from(code);
            if code == isotrip_format::Code::Excluded {
                let plan = self.unit_file.plan(isotrip_format::Direction::Read)?;
                failure.record = Some(plan.pin().id.clone());
            }
            return Err(failure);
        }
        Ok(())
    }

    pub(super) fn unit_commitment(&self, control: &Control) -> Result<Option<String>> {
        if self.mode(&control.from).is_none() && self.mode(&control.to).is_none() {
            return Ok(None);
        }
        let pin = self.unit_file.plan(isotrip_format::Direction::Read)?.pin();
        Ok((pin != &isotrip_wire::UnitFile::installed().alias().pin)
            .then(|| crate::commitment(&thin_rust_hex::encode(&pin.digest))))
    }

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
            if self.mode(token).is_some() {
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
                if self.mode(token).is_none() {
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

    fn rdf_options(&self, import: bool, export: bool) -> Result<()> {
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
        use isotrip_format::Direction::{Read, Write};
        let (a, b) = (self.from.as_str(), self.to.as_str());
        context.check_file_endpoints()?;
        let (source_mode, target_mode) = (context.mode(a), context.mode(b));
        let (file, target) = (source_mode.is_some(), target_mode.is_some());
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
            if let Some(mode) = source_mode {
                context.require_file(mode, Read)?;
            }
            if let Some(mode) = target_mode {
                context.require_file(mode, Write)?;
            }
            return self.rdf_options(target, file);
        }
        match (self.route.as_str(), source_mode, target_mode) {
            ("itp-repack-1", Some(source), Some(destination)) => {
                context.require_file(source, Write)?;
                context.require_file(destination, Write)?;
                self.select("unit", "unit", "unit", &[])
            }
            ("itp-copy-1", Some(mode), _) if a == b => {
                context.require_file(mode, Read)?;
                self.select("file", "wire", "wire", &[])
            }
            ("itp-extract-1", Some(mode), _) if mode.carries_assets() && ASSETS.contains(&b) => {
                context.require_file(mode, Read)?;
                self.asset()?;
                self.select(&self.scope, "source", "source", &[])
            }
            ("itp-lift-1", _, Some(mode)) if mode.carries_assets() && profile(a)? < 4 => {
                context.require_file(mode, Write)?;
                self.media()?;
                self.select("asset/1", "source", "source", &["media"])
            }
            (VALUE_ENDPOINT, Some(mode), _) if mode.carries_assets() && b == VALUE_ENDPOINT => {
                context.require_file(mode, Write)?;
                self.asset()?;
                self.select(&self.scope, "typed", "typed", &[])
            }
            (VALUE_ENDPOINT, _, Some(mode)) if a == VALUE_ENDPOINT && mode.carries_assets() => {
                context.require_file(mode, Write)?;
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
