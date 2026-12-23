// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Closed route catalogue and endpoint comparisons.

mod files;
mod matrix;
mod native;

use super::{Code, Context, Control, Failure, Method, Observations, Recipe, Result};
use isotrip_rdf::Syntax;
use isotrip_wire::Mode;
use serde_json::Value;

pub(super) const FILES: [&str; 3] = ["itp-a", "itp-s", "itp-c"];
pub(super) const NATIVE: [Syntax; 4] = [
    Syntax::TriG,
    Syntax::Turtle,
    Syntax::NQuads,
    Syntax::NTriples,
];
pub(super) const ASSETS: [&str; 5] = ["asset-00", "asset-01", "asset-02", "asset-03", "asset-04"];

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
        if self.parameters.get("base").is_some_and(|v| !v.is_string()) {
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
    pub(super) fn prepare(
        &self,
        c: &Control,
        source: &[u8],
        facts: &mut Observations,
    ) -> Result<Recipe> {
        c.route()?;
        if c.route == "csv-matrix-1" {
            return self.csv_plan(source, c);
        }
        let primary = match c.route.as_str() {
            "matrix-arrow" => self.columnar_matrix(source, &c.from)?,
            "matrix-csv-1" => self.matrix_csv(source)?,
            "rdf-dataset-1" => self.native_plan(c, source, facts)?,
            _ => self.file_plan(c, source, facts)?,
        };
        self.input(&primary)?;
        let method = self.select(c, |m| m == Method::Intrinsic);
        Ok(Recipe::new(primary, method))
    }

    pub(super) fn forward(&self, c: &Control, source: &[u8], primary: &[u8]) -> Result<()> {
        match c.route.as_str() {
            "matrix-arrow" => self.matrix_equal(c, source, primary, &c.to),
            "csv-matrix-1" => self.check_csv(source, primary),
            "matrix-csv-1" => {
                self.check_csv(primary, source)?;
                equal(self.matrix_csv(source)? == primary)
            }
            "rdf-dataset-1" => self.native_compare(c, source, primary, false),
            _ => self.file_compare(c, source, primary, false),
        }
    }

    pub(super) fn inverse(
        &self,
        c: &Control,
        primary: &[u8],
        method: Method,
        witness: Option<&[u8]>,
    ) -> Result<Vec<u8>> {
        self.input(primary)?;
        if c.route == "csv-matrix-1" {
            return self.csv_inverse(primary, method, witness);
        }
        if method != Method::Intrinsic || witness.is_some() {
            return Err(Code::Evidence.into());
        }
        let recovered = match c.route.as_str() {
            "matrix-arrow" => self.columnar_matrix(primary, &c.to)?,
            "matrix-csv-1" => self.csv_matrix(primary)?,
            "rdf-dataset-1" => self.native_inverse(c, primary)?,
            _ => self.file_inverse(c, primary)?,
        };
        self.input(&recovered)?;
        Ok(recovered)
    }

    pub(super) fn returned(&self, c: &Control, source: &[u8], recovered: &[u8]) -> Result<()> {
        let same = match c.route.as_str() {
            "matrix-arrow" => return self.matrix_equal(c, source, recovered, &c.from),
            "csv-matrix-1" => source == recovered,
            "matrix-csv-1" => self.matrix(source)? == self.matrix(recovered)?,
            "rdf-dataset-1" => return self.native_compare(c, source, recovered, true),
            _ => return self.file_compare(c, source, recovered, true),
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
