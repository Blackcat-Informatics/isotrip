// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A borrowed dataset view and the material that travels with it through one export.

use super::{Engine, Result};
use isotrip_model::{Asset, Unit};
use isotrip_rdf::View;
use purrdf_core::{FallibleDatasetView, RdfDataset};
use std::sync::{Arc, OnceLock};

/// An immutable dataset view with its graph selection, the graphs its assets
/// own, its ordered assets and its dependencies, each held apart for the
/// lifetime of an export.
///
/// A carrier copies nothing. A native RDF target reads the view directly while
/// the carrier holds no unit. An export that needs a resident dataset (a JSON
/// or CSV projection, a typed file, a mapped export to any target, an archive
/// or a recovery witness) freezes the view once
/// through [`Engine::freeze`], under the engine's model limits, and so does the
/// validation of declared assets. From then on every target of the same
/// carrier, a native RDF target included, reads that [`Unit`] and no row of
/// the view.
///
/// The view stands for the selected dataset of a logical unit. Under
/// [`View::Explicit`] it holds no graph that an asset owns. Under
/// [`View::Expanded`] it holds the overlay and exactly the graphs that the
/// assets generate. A carrier without assets has one dataset, and its
/// selection changes only the exclusion that a native target reports.
#[derive(Debug)]
pub struct Carrier<'a, V> {
    pub(super) view: &'a V,
    pub(super) selection: View,
    owned: &'a [String],
    pub(super) assets: &'a [Asset],
    pub(super) dependencies: &'a [[u8; 32]],
    given: Option<&'a Unit>,
    frozen: OnceLock<Unit>,
}

impl<'a, V> Carrier<'a, V> {
    /// Carry a view that has no assets, selecting the explicit view.
    #[must_use]
    pub const fn view(view: &'a V) -> Self {
        Self {
            view,
            selection: View::Explicit,
            owned: &[],
            assets: &[],
            dependencies: &[],
            given: None,
            frozen: OnceLock::new(),
        }
    }

    /// Declare which dataset of the logical unit the view is.
    #[must_use]
    pub const fn with_selection(mut self, selection: View) -> Self {
        self.selection = selection;
        self
    }

    /// Declare the ordered assets of the logical unit and the name of the graph
    /// that each asset owns in the expanded view, in slot order. An export that
    /// needs the assets verifies the declaration and refuses a mismatch.
    #[must_use]
    pub const fn with_assets(mut self, assets: &'a [Asset], owned: &'a [String]) -> Self {
        self.assets = assets;
        self.owned = owned;
        self
    }

    /// Declare the identifiers of the external packages that the source of the
    /// view requires. A product retains them and embeds none of them.
    #[must_use]
    pub const fn with_dependencies(mut self, dependencies: &'a [[u8; 32]]) -> Self {
        self.dependencies = dependencies;
        self
    }

    /// The resident unit, once the export has needed one. A view that only
    /// reached native writers has none.
    #[must_use]
    pub fn frozen(&self) -> Option<&Unit> {
        self.given.or_else(|| self.frozen.get())
    }
}

impl<'a> Carrier<'a, Arc<RdfDataset>> {
    /// Carry the selected dataset of a complete unit. The unit is already
    /// resident, so no operation freezes anything.
    #[must_use]
    pub fn unit(unit: &'a Unit, selection: View) -> Self {
        Self {
            view: match selection {
                View::Explicit => unit.explicit(),
                View::Expanded => unit.expanded(),
            },
            selection,
            owned: unit.owned_graphs(),
            assets: unit.assets(),
            dependencies: &[],
            given: Some(unit),
            frozen: OnceLock::new(),
        }
    }
}

/// The dataset of `unit` that `selection` names.
pub(super) fn selected(unit: &Unit, selection: View) -> &Arc<RdfDataset> {
    match selection {
        View::Explicit => unit.explicit(),
        View::Expanded => unit.expanded(),
    }
}

impl Engine<'_> {
    /// Freeze the view of a carrier into one resident unit and keep it in the
    /// carrier. Every later call, and every later target of the carrier, reads
    /// the unit instead of the view. A carrier made from a unit already holds it.
    ///
    /// The view is admitted and copied under the host model limits, and its
    /// status is sampled before the first read and after the last. The assets
    /// are validated, and an expanded selection is verified against them and
    /// expanded again from its explicit dataset, as [`Unit::lift`] states, so
    /// the unit numbers its terms as the unit read from its witness does.
    /// # Errors
    /// Refuse a failed view, an exhausted limit, cancellation, an invalid
    /// dataset or asset, and a declaration of owned graphs that differs from the
    /// graphs the assets own. A refusal leaves no unit in the carrier.
    pub fn freeze<'c, V: FallibleDatasetView>(
        &self,
        carrier: &'c Carrier<'_, V>,
    ) -> Result<&'c Unit> {
        if let Some(unit) = carrier.frozen() {
            return Ok(unit);
        }
        self.stop.check()?;
        let data = self.rdf.adapter(self.stop).freeze(carrier.view)?;
        let mut limits = self.file.wire().unit;
        let lines = self.line_reader(limits.input);
        limits.profiles = self.asset_rules();
        limits.lines = Some(&lines);
        limits.tree = self.tree_media(&isotrip_format::tree_definition().0.media);
        limits.matrix = self.asset_matrix();
        let assets = carrier.assets.to_vec();
        let unit = if assets.is_empty() || carrier.selection == View::Explicit {
            Unit::attach(data, assets, limits, self.stop)?
        } else {
            Unit::lift(data, assets, limits, self.stop)?
        };
        if unit.owned_graphs() != carrier.owned {
            return Err("the declared graphs differ from the graphs the assets own".into());
        }
        Ok(carrier.frozen.get_or_init(|| unit))
    }

    /// Check what a carrier declares before any target is produced. A unit is
    /// validated on every call. A view with assets is frozen, because the assets
    /// are verified against it, and a view without assets needs no copy.
    pub(super) fn admit<V: FallibleDatasetView>(&self, carrier: &Carrier<'_, V>) -> Result<()> {
        if let Some(unit) = carrier.given {
            let mut unit_limits = self.file.wire().unit;
            let lines = self.line_reader(unit_limits.input);
            unit_limits.profiles = unit.profiles();
            unit_limits.lines = Some(&lines);
            unit_limits.tree = self.tree_media(&isotrip_format::tree_definition().0.media);
            unit_limits.matrix = self.asset_matrix();
            Unit::validate(unit.explicit(), unit.assets(), unit_limits, self.stop)?;
        } else if !carrier.assets.is_empty() {
            self.freeze(carrier)?;
        } else if !carrier.owned.is_empty() {
            return Err("graphs owned by assets are declared without assets".into());
        }
        Ok(())
    }
}
