// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and typed selections. Only the request's authorized priors are visible.

use super::{Code, Context, Control, Failure, Observations, Result, equal, mode, profile};
use crate::control::{Feature, key};
use isotrip_model::{Asset, Interrupt, Unit, UnitError, gpd, units_equal};
use isotrip_wire::{Hex, PriorStore, Reader, write_unit};
use purrdf_core::RdfDatasetBuilder;
use serde_json::json;

impl From<Interrupt> for Failure {
    fn from(e: Interrupt) -> Self {
        match e {
            Interrupt::Cancelled => Code::Cancel,
            _ => Code::Limit,
        }
        .into()
    }
}

impl From<gpd::Error> for Failure {
    fn from(e: gpd::Error) -> Self {
        use gpd::Error as E;
        match e {
            E::Interrupted(i) => return i.into(),
            E::Schema(_) => Code::Schema,
            E::Bind(_) => Code::Bind,
            E::Type(_) => Code::Type,
            E::Profile(_) => Code::Profile,
            E::Utf8(_) => Code::Utf8,
            E::Limit(_) => Code::Limit,
        }
        .into()
    }
}

impl From<UnitError> for Failure {
    fn from(e: UnitError) -> Self {
        match e {
            UnitError::Interrupted(i) => return i.into(),
            UnitError::Typed(t) => return t.into(),
            UnitError::Allocation(_) | UnitError::Storage(_) => Code::Limit,
            UnitError::Ownership => Code::Ownership,
            UnitError::Utf8 { .. } => Code::Utf8,
            UnitError::Invalid(_) | UnitError::Import(_) => Code::Term,
            _ => Code::Profile,
        }
        .into()
    }
}

impl Observations {
    pub(crate) fn required_types(&mut self, c: &Control, error: &Failure) {
        let mut keys = c
            .pins
            .keys()
            .filter_map(|s| key(s).ok())
            .collect::<Vec<_>>();
        if c.route == "gpd-values"
            && let Ok(k) = c.asset()
        {
            keys.push(k);
        }
        keys.sort_unstable();
        keys.dedup();
        for k in keys {
            if self
                .types
                .iter()
                .any(|t| t["asset"].as_str().and_then(|s| key(s).ok()) == Some(k))
            {
                continue;
            }
            let failed = matches!(error.code.as_str(), "E_BIND" | "E_TYPE" | "E_SCHEMA");
            self.types.push(json!({"asset":k.to_string(),"mapping":gpd::MAPPING,"schemaHash":null,
                "sourceHash":null,"pin":if c.pins.contains_key(&k.to_string()) {"external"}else{"embedded"},
                "check":if failed && c.pins.len()<=1 {"failed"}else{"pending"},"coverage":"instance"}));
        }
        self.types
            .sort_by_key(|t| t["asset"].as_str().and_then(|s| key(s).ok()));
    }

    pub(super) fn exclude(&mut self, feature: &str, n: usize) {
        if n != 0 {
            self.exclusions.push(Feature::new(feature, Some(n)));
        }
    }

    fn select_asset(&mut self, key: usize, asset: &Asset) {
        self.asset = Some(
            json!({"key":key.to_string(),"profile":asset.profile.to_string(),"media":asset.media}),
        );
    }
}

fn selected<'a>(unit: &'a Unit, c: &Control) -> Result<&'a Asset> {
    let item = unit.asset(c.asset()? as u64).ok_or(Code::Selection)?;
    equal(item.profile == profile(&c.to)?).map_err(|_mismatch| Code::Selection)?;
    Ok(item)
}

impl Context<'_> {
    fn pins(&self, c: &Control, unit: &Unit, facts: &mut Observations) -> Result<()> {
        for (name, pin) in &c.pins {
            if unit
                .typed(key(name)?)
                .is_none_or(|typed| typed.declaration().pin() != *pin)
            {
                return Err(Code::Bind.into());
            }
        }
        for (i, asset) in unit.assets().iter().enumerate() {
            let k = i + 1;
            if let Some(value) = unit.typed(k) {
                let external = c.pins.contains_key(&k.to_string())
                    || self
                        .file
                        .unit
                        .expected
                        .iter()
                        .any(|(target, _)| *target == k);
                facts.types.push(json!({
                    "asset":k.to_string(),"mapping":gpd::MAPPING,"schemaHash":value.declaration().pin(),
                    "sourceHash":self.hash(&asset.source)?,"pin":if external {"external"}else{"embedded"},
                    "check":"validated","coverage":"instance",
                }));
            }
        }
        Ok(())
    }

    pub(crate) fn open(
        &self,
        c: &Control,
        format: &str,
        bytes: &[u8],
        facts: &mut Observations,
    ) -> Result<Unit> {
        self.input(bytes)?;
        let mut store = PriorStore::new();
        let mut budget = self.limits.start(self.stop);
        for id in &c.dependencies {
            if let Some(pin) = id.strip_prefix("prior:") {
                let digest = purrdf_hash::hex::decode_32_canonical(pin).ok_or(Code::Prior)?;
                if let Some(package) = self.store.get(&digest) {
                    budget.charge(1, package.len())?;
                    store.insert(digest, package.clone());
                }
            }
        }
        let opened = Reader {
            mode: mode(format)?,
            store: &store,
            expected: None,
            predicate: false,
            limits: self.file,
        }
        .open(bytes, self.stop)?;
        facts.dependencies = opened
            .dependencies
            .iter()
            .map(|id| format!("prior:{}", Hex(id)))
            .collect();
        self.pins(c, &opened.unit, facts)?;
        Ok(opened.unit)
    }

    pub(super) fn generated(&self, c: &Control, format: &str, bytes: &[u8]) -> Result<Unit> {
        let mut facts = Observations::default();
        let unit = self.open(c, format, bytes, &mut facts)?;
        if !facts.dependencies.is_empty() {
            return Err(Code::Evidence.into());
        }
        Ok(unit)
    }

    pub(super) fn encode(&self, unit: &Unit, target: &str) -> Result<Vec<u8>> {
        Ok(write_unit(unit, mode(target)?, self.file, self.stop)?)
    }

    fn lift(&self, c: &Control, bytes: &[u8]) -> Result<Unit> {
        let asset = Asset {
            profile: profile(&c.from)?,
            media: c.media()?.to_owned(),
            source: bytes.to_vec(),
        };
        let data = RdfDatasetBuilder::new()
            .freeze()
            .map_err(|_storage| Code::Limit)?;
        Ok(Unit::attach(data, vec![asset], self.file.unit, self.stop)?)
    }

    fn typed_document(&self, c: &Control, unit: &Unit) -> Result<Vec<u8>> {
        let value = unit.typed(c.asset()?).ok_or(Code::Bind)?;
        let mut budget = self.file.unit.input.start(self.stop);
        Ok(gpd::Engine::new(&mut budget, self.file.unit.bounds)
            .write_view(value)?
            .into_bytes())
    }

    pub(super) fn file_plan(
        &self,
        c: &Control,
        source: &[u8],
        facts: &mut Observations,
    ) -> Result<Vec<u8>> {
        if c.route == "itp-lift-1" {
            let unit = self.lift(c, source)?;
            facts.select_asset(1, &unit.assets()[0]);
            return self.encode(&unit, &c.to);
        }
        if c.from == "gpd-values" {
            let unit = Unit::from_typed(source, self.file.unit, self.stop)?;
            self.pins(c, &unit, facts)?;
            return self.encode(&unit, &c.to);
        }
        let unit = self.open(c, &c.from, source, facts)?;
        match c.route.as_str() {
            "itp-repack-1" => return self.encode(&unit, &c.to),
            "itp-copy-1" => return Ok(source.to_vec()),
            _ => {}
        }
        let k = c.asset()?;
        let asset = unit.asset(k as u64).ok_or(Code::Selection)?;
        let data = unit.explicit();
        facts.exclude(
            "overlay",
            data.rdf_row_count() + data.named_graphs().count(),
        );
        if c.to == "gpd-values" {
            facts.exclude("asset", unit.assets().len().saturating_sub(2));
            facts.exclude("source-bytes", asset.source.len());
            return self.typed_document(c, &unit);
        }
        facts.exclude("asset", unit.assets().len() - 1);
        facts.exclude("declared-type", facts.types.len());
        facts.select_asset(k, selected(&unit, c)?);
        Ok(asset.source.clone())
    }

    pub(super) fn file_inverse(&self, c: &Control, primary: &[u8]) -> Result<Vec<u8>> {
        let mut facts = Observations::default();
        if c.route == "itp-extract-1" {
            return Ok(primary.to_vec());
        }
        if c.to == "gpd-values" {
            let mut options = self.file;
            let pin = self.typed_pin(c)?;
            let pins = pin.map(|text| (1, text));
            options.unit.expected = pins.as_slice();
            let unit = Unit::from_typed(primary, options.unit, self.stop)?;
            return Ok(write_unit(&unit, mode(&c.from)?, options, self.stop)?);
        }
        if c.route == "itp-copy-1" {
            self.open(c, &c.to, primary, &mut facts)?;
            return Ok(primary.to_vec());
        }
        let unit = self.generated(c, &c.to, primary)?;
        match c.route.as_str() {
            "itp-repack-1" => self.encode(&unit, &c.from),
            "itp-lift-1" => {
                let asset = unit.asset(1).ok_or(Code::Selection)?;
                self.same_units(&self.lift(c, &asset.source)?, &unit)?;
                Ok(asset.source.clone())
            }
            "gpd-values" => {
                let view = self.typed_document(c, &unit)?;
                let required = Unit::from_typed(&view, self.file.unit, self.stop)?;
                self.same_units(&required, &unit)?;
                Ok(view)
            }
            _ => Err(Code::Route.into()),
        }
    }

    fn typed_pin<'a>(&'a self, c: &'a Control) -> Result<Option<&'a str>> {
        let k = c.asset()?;
        let mut pin = c.pins.get(&k.to_string()).map(String::as_str);
        for &(target, expected) in self.file.unit.expected {
            if k == target {
                if pin.is_some_and(|p| p != expected) {
                    return Err(Code::Bind.into());
                }
                pin = Some(expected);
            }
        }
        Ok(pin)
    }

    fn typed_compare(
        &self,
        c: &Control,
        source: &[u8],
        other: &[u8],
        returned: bool,
    ) -> Result<()> {
        let mut budget = self.file.unit.input.start(self.stop);
        let mut engine = gpd::Engine::new(&mut budget, self.file.unit.bounds);
        let pin = self.typed_pin(c)?;
        let mut facts = Observations::default();
        if c.from == "gpd-values" {
            let value = engine.read_view(source, pin)?;
            if returned {
                return equal(value == engine.read_view(other, pin)?);
            }
            let unit = self.generated(c, &c.to, other)?;
            let required = Unit::from_typed(source, self.file.unit, self.stop)?;
            return self.same_units(&required, &unit);
        }
        let original = self.open(c, &c.from, source, &mut facts)?;
        let value = original.typed(c.asset()?).ok_or(Code::Bind)?;
        if !returned {
            return equal(*value == engine.read_view(other, pin)?);
        }
        let mut limits = self.file;
        let pins = pin.map(|text| (1, text));
        limits.unit.expected = pins.as_slice();
        let inverse = Reader {
            mode: mode(&c.from)?,
            store: &PriorStore::new(),
            expected: None,
            predicate: false,
            limits,
        }
        .open(other, self.stop)?;
        equal(inverse.unit.typed(1) == Some(value))
    }

    pub(super) fn same_units(&self, left: &Unit, right: &Unit) -> Result<()> {
        let same = units_equal(left, right, self.file.comparison, self.stop);
        self.check()?;
        equal(same.map_err(|_inconclusive| Code::Limit)?)
    }

    pub(super) fn file_compare(
        &self,
        c: &Control,
        source: &[u8],
        other: &[u8],
        returned: bool,
    ) -> Result<()> {
        let mut facts = Observations::default();
        match c.route.as_str() {
            "itp-copy-1" => equal(source == other),
            "itp-lift-1" if returned => equal(source == other),
            "itp-lift-1" => {
                self.same_units(&self.lift(c, source)?, &self.generated(c, &c.to, other)?)
            }
            "itp-extract-1" => {
                equal(selected(&self.open(c, &c.from, source, &mut facts)?, c)?.source == other)
            }
            "gpd-values" => self.typed_compare(c, source, other, returned),
            "itp-repack-1" => {
                let format = if returned { &c.from } else { &c.to };
                let left = self.open(c, &c.from, source, &mut facts)?;
                let right = self.generated(c, format, other)?;
                self.same_units(&left, &right)
            }
            _ => Err(Code::Route.into()),
        }
    }
}
