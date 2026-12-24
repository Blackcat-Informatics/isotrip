// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Closed route catalogue and endpoint comparisons.

mod files;
mod matrix;
mod native;

use super::csv::Matrix;
use super::{Code, Context, Control, Failure, Method, Observations, Recipe, Result, once};
use isotrip_model::Unit;
use isotrip_rdf::Syntax;
use isotrip_wire::Mode;
use purrdf_core::RdfDataset;
use purrdf_lex::json::Value;
use std::borrow::Cow;
use std::sync::Arc;

pub(super) const FILES: [&str; 3] = ["itp-a", "itp-s", "itp-c"];
pub(super) const NATIVE: [Syntax; 4] = [
    Syntax::TriG,
    Syntax::Turtle,
    Syntax::NQuads,
    Syntax::NTriples,
];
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

fn syntax(token: &str) -> Result<Syntax> {
    NATIVE
        .into_iter()
        .find(|s| s.token() == token)
        .ok_or_else(|| Code::Route.into())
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

    pub(super) fn route(&self) -> Result<()> {
        let (a, b) = (self.from.as_str(), self.to.as_str());
        let (file, target) = (FILES.contains(&a), FILES.contains(&b));
        if self
            .allow_loss
            .iter()
            .any(|k| self.route != "csv-matrix-1" || k != "csv-syntax")
        {
            return Err(Code::Selection.into());
        }
        if !(file || (a == "gpd-values" && self.route == "gpd-values") || self.pins.is_empty()) {
            return Err(Code::Bind.into());
        }
        match self.route.as_str() {
            "matrix-arrow"
                if matches!(
                    (a, b),
                    ("json-matrix", "arrow-matrix-1") | ("arrow-matrix-1", "json-matrix")
                ) =>
            {
                self.select("document", "view", "view", &[])
            }
            "csv-matrix-1" if (a, b) == ("csv-rect", "json-matrix") => {
                self.select("document", "view", "source", &[])
            }
            "matrix-csv-1" if (a, b) == ("json-matrix", "csv-rect") => {
                self.select("document", "view", "view", &[])
            }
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
            "gpd-values" if file && a != "itp-c" && b == "gpd-values" => {
                self.asset()?;
                self.select(&self.scope, "typed", "typed", &[])
            }
            "gpd-values" if a == "gpd-values" && target && b != "itp-c" => {
                self.select("asset/1", "typed", "typed", &[])
            }
            "rdf-dataset-1"
                if (file && syntax(b).is_ok())
                    || (syntax(a).is_ok() && (target || syntax(b).is_ok())) =>
            {
                self.rdf_options()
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
        c.route()?;
        if c.route == "csv-matrix-1" {
            return self.csv_plan(source, c);
        }
        let primary = match c.route.as_str() {
            "matrix-arrow" => self
                .columnar_matrix(&self.read_table(&c.from, source)?, &c.from)?
                .into(),
            "matrix-csv-1" => self.render_csv(&self.matrix(source)?, None)?.into(),
            "rdf-dataset-1" => self.native_plan(c, source, facts)?.into(),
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
        match c.route.as_str() {
            "matrix-arrow" => {
                let left = self.read_table(&c.from, source)?;
                let right = once(&mut delivered.matrix, || self.read_table(&c.to, primary))?;
                equal(left == *right)
            }
            "csv-matrix-1" => {
                let cells = self.csv_cells(source)?;
                let table = once(&mut delivered.matrix, || self.matrix(primary))?;
                equal(cells == *table).map_err(|_mismatch| Code::Loss.into())
            }
            "matrix-csv-1" => {
                let cells = once(&mut delivered.matrix, || self.csv_cells(primary))?;
                equal(*cells == self.matrix(source)?).map_err(|_mismatch| Code::Loss)?;
                // The source has these cells, so its canonical text is theirs.
                equal(self.render_csv(cells, None)? == primary)
            }
            "rdf-dataset-1" => self.native_compare(c, source, primary, false, delivered),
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
        if c.route == "csv-matrix-1" {
            return self.csv_inverse(primary, method, witness, &mut delivered);
        }
        if method != Method::Intrinsic || witness.is_some() {
            return Err(Code::Evidence.into());
        }
        let recovered = match c.route.as_str() {
            "matrix-arrow" => {
                let table = once(&mut delivered.matrix, || self.read_table(&c.to, primary))?;
                self.columnar_matrix(table, &c.to)?.into()
            }
            "matrix-csv-1" => {
                let cells = once(&mut delivered.matrix, || self.csv_cells(primary))?;
                self.cells(cells)?.into()
            }
            "rdf-dataset-1" => self.native_inverse(c, primary, &mut delivered)?.into(),
            _ => self.file_inverse(c, primary, &mut delivered)?,
        };
        self.input(&recovered)?;
        Ok(recovered)
    }

    /// Check `recovered` against `source`, opening both from their bytes.
    pub(super) fn returned(&self, c: &Control, source: &[u8], recovered: &[u8]) -> Result<()> {
        let mut back = Side::default();
        let same = match c.route.as_str() {
            "matrix-arrow" => {
                self.read_table(&c.from, source)? == self.read_table(&c.from, recovered)?
            }
            "csv-matrix-1" => source == recovered,
            "matrix-csv-1" => self.matrix(source)? == self.matrix(recovered)?,
            "rdf-dataset-1" => {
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
