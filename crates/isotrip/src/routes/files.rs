// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and typed selections. Only the request's authorized priors are visible.

use super::{Code, Context, Control, Failure, Observations, Result, Side, equal, once, profile};
use crate::control::{Feature, key};
use crate::convert::LineReader;
use crate::evidence::{Selected, TypeBinding};
use isotrip_model::{Asset, Interrupt, LinesError, Unit, UnitError, gpd, units_equal};
use isotrip_wire::{FileLimits, Hex, Opened, PriorStore, write_unit};
use purrdf_core::RdfDatasetBuilder;
use std::borrow::Cow;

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
            UnitError::Lines { source, .. } => return Self::from(&source),
            UnitError::Matrix { source, .. } if source != isotrip_format::Code::Type => {
                return source.into();
            }
            UnitError::Tree { source, .. } if source.code() != isotrip_format::Code::Type => {
                return Self::from(&source);
            }
            UnitError::Invalid(_) | UnitError::Import(_) => Code::Term,
            _ => Code::Profile,
        }
        .into()
    }
}

impl From<&LinesError> for Failure {
    fn from(e: &LinesError) -> Self {
        use isotrip_format::Code as Refusal;
        match e {
            LinesError::Interrupted(i) => (*i).into(),
            LinesError::Type(_) => Refusal::Type.into(),
            LinesError::Excluded(cause) => Self {
                code: Refusal::Excluded.to_string(),
                record: match cause.downcast_ref() {
                    Some(isotrip_octets::Error::Excluded { definition, .. }) => {
                        Some(definition.id.clone())
                    }
                    _ => None,
                },
                offset: None,
            },
            LinesError::Capability(_) => Refusal::Capability.into(),
            LinesError::Conflict(_) => Refusal::Conflict.into(),
        }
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
            if self.types.iter().any(|t| key(&t.asset).ok() == Some(k)) {
                continue;
            }
            let failed = matches!(error.code.as_str(), "E_BIND" | "E_TYPE" | "E_SCHEMA");
            let pin = if c.pins.contains_key(&k.to_string()) {
                "external"
            } else {
                "embedded"
            };
            let check = if failed && c.pins.len() <= 1 {
                "failed"
            } else {
                "pending"
            };
            self.types.push(declared(k, check, pin, None, None));
        }
        self.types.sort_by_key(|t| key(&t.asset).ok());
    }

    pub(super) fn exclude(&mut self, feature: &str, n: usize) {
        if n != 0 {
            self.exclusions.push(Feature::new(feature, Some(n)));
        }
    }

    fn select_asset(&mut self, key: usize, asset: &Asset) {
        self.asset = Some(Selected {
            key: key.to_string().into(),
            media: asset.media.clone().into(),
            profile: asset.profile.to_string().into(),
        });
    }
}

/// The limits with the operation of lines of a unit. An operation that the
/// caller of the context supplied stays.
fn with_lines<'a>(mut limits: FileLimits<'a>, lines: &'a LineReader<'a>) -> FileLimits<'a> {
    limits.unit.lines = limits.unit.lines.or(Some(lines));
    limits
}

/// One declared type, members in name order.
fn declared(
    key: usize,
    check: &str,
    pin: &str,
    schema: Option<String>,
    source: Option<String>,
) -> TypeBinding {
    TypeBinding {
        asset: key.to_string(),
        check: check.to_owned(),
        coverage: "instance".to_owned(),
        mapping: gpd::MAPPING.to_owned(),
        pin: pin.to_owned(),
        schema_hash: schema,
        source_hash: source,
    }
}

fn selected<'a>(unit: &'a Unit, c: &Control) -> Result<&'a Asset> {
    let item = unit.asset(c.asset()? as u64).ok_or(Code::Selection)?;
    equal(item.profile == profile(&c.to)?).map_err(|_mismatch| Code::Selection)?;
    Ok(item)
}

impl Context<'_> {
    fn unit_limits(&self) -> FileLimits<'_> {
        let mut limits = self.file;
        limits.unit.profiles = self.unit_file.asset_rules();
        limits
    }

    /// Check every pin of `c` and the document limit of each typed asset. With
    /// `facts`, also hash those assets and record the declared types.
    fn pins(&self, c: &Control, unit: &Unit, mut facts: Option<&mut Observations>) -> Result<()> {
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
                let Some(facts) = facts.as_deref_mut() else {
                    self.input(&asset.source)?;
                    continue;
                };
                let external = c.pins.contains_key(&k.to_string())
                    || self
                        .file
                        .unit
                        .expected
                        .iter()
                        .any(|(target, _)| *target == k);
                let schema = value.declaration().pin();
                let source = self.hash(&asset.source)?;
                let pin = if external { "external" } else { "embedded" };
                facts
                    .types
                    .push(declared(k, "validated", pin, Some(schema), Some(source)));
            }
        }
        Ok(())
    }

    /// Read a complete file with only the priors `c` declares.
    fn admit(&self, c: &Control, format: &str, bytes: &[u8]) -> Result<Opened> {
        self.input(bytes)?;
        let mut declared = Vec::new();
        let mut budget = self.limits.start(self.stop);
        for id in &c.dependencies {
            if let Some(pin) = id.strip_prefix("prior:") {
                let digest = thin_rust_hex::decode_32_canonical(pin).ok_or(Code::Prior)?;
                if let Some(package) = self.store.get(&digest) {
                    budget.charge(1, package.len())?;
                    declared.push((digest, package));
                }
            }
        }
        // Declared priors are distinct, so equal counts mean the same store.
        let store = if declared.len() == self.store.len() {
            Cow::Borrowed(self.store)
        } else {
            let owned = declared.into_iter().map(|(id, p)| (id, p.clone()));
            Cow::Owned(owned.collect::<PriorStore>())
        };
        let lines = self.line_reader();
        let mode = self.mode(format).ok_or(Code::Route)?;
        Ok(self.unit_file.select_mode(mode, bytes)?.open_with_store(
            with_lines(self.file, &lines),
            &store,
            self.stop,
        )?)
    }

    /// Open a file and record its dependencies and declared types in `facts`.
    pub(crate) fn open(
        &self,
        c: &Control,
        format: &str,
        bytes: &[u8],
        facts: &mut Observations,
    ) -> Result<Unit> {
        let opened = self.admit(c, format, bytes)?;
        facts.dependencies = opened
            .dependencies
            .iter()
            .map(|id| format!("prior:{}", Hex(id)))
            .collect();
        self.pins(c, &opened.unit, Some(facts))?;
        Ok(opened.unit)
    }

    /// Open a file under the checks of [`Self::open`], keeping only the unit.
    pub(super) fn reopen(&self, c: &Control, format: &str, bytes: &[u8]) -> Result<Unit> {
        let opened = self.admit(c, format, bytes)?;
        self.pins(c, &opened.unit, None)?;
        Ok(opened.unit)
    }

    pub(super) fn generated(&self, c: &Control, format: &str, bytes: &[u8]) -> Result<Unit> {
        let opened = self.admit(c, format, bytes)?;
        self.pins(c, &opened.unit, None)?;
        if !opened.dependencies.is_empty() {
            return Err(Code::Evidence.into());
        }
        Ok(opened.unit)
    }

    pub(super) fn encode(&self, unit: &Unit, target: &str) -> Result<Vec<u8>> {
        self.encode_with(unit, target, &self.unit_limits())
    }

    fn encode_with(&self, unit: &Unit, target: &str, limits: &FileLimits<'_>) -> Result<Vec<u8>> {
        let mode = self.mode(target).ok_or(Code::Route)?;
        self.require_file(mode, isotrip_format::Direction::Write)?;
        let lines = self.line_reader();
        let limits = with_lines(*limits, &lines);
        Ok(write_unit(unit, mode, limits, self.stop)?)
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
        let lines = self.line_reader();
        let limits = with_lines(self.unit_limits(), &lines);
        Ok(Unit::attach(data, vec![asset], limits.unit, self.stop)?)
    }

    /// The operation of lines of the installed definition, under the bounds of
    /// a unit of this context and its stop request.
    fn line_reader(&self) -> LineReader<'_> {
        LineReader::new(
            crate::host::installed_lines(),
            self.file.unit.input,
            self.stop,
        )
    }

    fn typed_document(&self, c: &Control, unit: &Unit) -> Result<Vec<u8>> {
        let value = unit.typed(c.asset()?).ok_or(Code::Bind)?;
        let mut budget = self.file.unit.input.start(self.stop);
        Ok(gpd::Engine::new(&mut budget, self.file.unit.bounds)
            .write_view(value)?
            .into_bytes())
    }

    pub(super) fn file_plan<'a>(
        &self,
        c: &Control,
        source: &'a [u8],
        facts: &mut Observations,
    ) -> Result<Cow<'a, [u8]>> {
        if c.route == "itp-lift-1" {
            let unit = self.lift(c, source)?;
            facts.select_asset(1, &unit.assets()[0]);
            return self.encode(&unit, &c.to).map(Cow::Owned);
        }
        if c.from == "gpd-values" {
            let unit = Unit::from_typed(source, self.unit_limits().unit, self.stop)?;
            self.pins(c, &unit, Some(facts))?;
            return self.encode(&unit, &c.to).map(Cow::Owned);
        }
        let unit = self.open(c, &c.from, source, facts)?;
        match c.route.as_str() {
            "itp-repack-1" => return self.encode(&unit, &c.to).map(Cow::Owned),
            "itp-copy-1" => return Ok(source.into()),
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
            return self.typed_document(c, &unit).map(Cow::Owned);
        }
        facts.exclude("asset", unit.assets().len() - 1);
        facts.exclude("declared-type", facts.types.len());
        facts.select_asset(k, selected(&unit, c)?);
        Ok(asset.source.clone().into())
    }

    pub(super) fn file_inverse<'a>(
        &self,
        c: &Control,
        primary: &'a [u8],
        delivered: &mut Side,
    ) -> Result<Cow<'a, [u8]>> {
        if c.route == "itp-extract-1" {
            return Ok(primary.into());
        }
        if c.to == "gpd-values" {
            let mut options = self.unit_limits();
            let pin = self.typed_pin(c)?;
            let pins = pin.map(|text| (1, text));
            options.unit.expected = pins.as_slice();
            let unit = Unit::from_typed(primary, options.unit, self.stop)?;
            return self.encode_with(&unit, &c.from, &options).map(Cow::Owned);
        }
        if c.route == "itp-copy-1" {
            self.reopen(c, &c.to, primary)?;
            return Ok(primary.into());
        }
        let unit = once(&mut delivered.unit, || self.generated(c, &c.to, primary))?;
        match c.route.as_str() {
            "itp-repack-1" => self.encode(unit, &c.from).map(Cow::Owned),
            "itp-lift-1" => {
                let asset = unit.asset(1).ok_or(Code::Selection)?;
                self.same_units(&self.lift(c, &asset.source)?, unit)?;
                Ok(asset.source.clone().into())
            }
            "gpd-values" => {
                let view = self.typed_document(c, unit)?;
                let required = Unit::from_typed(&view, self.unit_limits().unit, self.stop)?;
                self.same_units(&required, unit)?;
                Ok(view.into())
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
        compared: &mut Side,
    ) -> Result<()> {
        let mut budget = self.file.unit.input.start(self.stop);
        let mut engine = gpd::Engine::new(&mut budget, self.file.unit.bounds);
        let pin = self.typed_pin(c)?;
        if c.from == "gpd-values" {
            // One budget covers both views of a return.
            let value = engine.read_view(source, pin)?;
            if returned {
                return equal(value == engine.read_view(other, pin)?);
            }
            let unit = once(&mut compared.unit, || self.generated(c, &c.to, other))?;
            let required = Unit::from_typed(source, self.unit_limits().unit, self.stop)?;
            return self.same_units(&required, unit);
        }
        let unit = self.reopen(c, &c.from, source)?;
        let value = unit.typed(c.asset()?).ok_or(Code::Bind)?;
        if !returned {
            return equal(*value == engine.read_view(other, pin)?);
        }
        let mut limits = self.file;
        let pins = pin.map(|text| (1, text));
        limits.unit.expected = pins.as_slice();
        let lines = self.line_reader();
        let mode = self.mode(&c.from).ok_or(Code::Route)?;
        let inverse = self
            .unit_file
            .select_mode(mode, other)?
            .open(with_lines(limits, &lines), self.stop)?;
        equal(inverse.unit.typed(1) == Some(value))
    }

    fn same_units(&self, left: &Unit, right: &Unit) -> Result<()> {
        self.compare_units(left, right, self.file.comparison)
    }

    pub(super) fn compare_units(
        &self,
        left: &Unit,
        right: &Unit,
        limits: isotrip_model::ComparisonLimits,
    ) -> Result<()> {
        let same = units_equal(left, right, limits, self.stop);
        self.check()?;
        equal(same.map_err(|_inconclusive| Code::Limit)?)
    }

    /// Compare `source` with `other`, the primary or the `returned` source.
    /// `compared` keeps what is opened from `other`.
    pub(super) fn file_compare(
        &self,
        c: &Control,
        source: &[u8],
        other: &[u8],
        returned: bool,
        compared: &mut Side,
    ) -> Result<()> {
        match c.route.as_str() {
            "itp-copy-1" => equal(source == other),
            "itp-lift-1" if returned => equal(source == other),
            "itp-lift-1" => {
                let lifted = self.lift(c, source)?;
                let unit = once(&mut compared.unit, || self.generated(c, &c.to, other))?;
                self.same_units(&lifted, unit)
            }
            "itp-extract-1" => {
                let unit = self.reopen(c, &c.from, source)?;
                equal(selected(&unit, c)?.source == other)
            }
            "gpd-values" => self.typed_compare(c, source, other, returned, compared),
            "itp-repack-1" => {
                let format = if returned { &c.from } else { &c.to };
                let left = self.reopen(c, &c.from, source)?;
                let right = once(&mut compared.unit, || self.generated(c, format, other))?;
                self.same_units(&left, right)
            }
            _ => Err(Code::Route.into()),
        }
    }
}
