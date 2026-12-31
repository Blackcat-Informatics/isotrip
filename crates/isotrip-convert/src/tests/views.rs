// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exports from borrowed dataset views through the one conversion path.

use super::*;
use isotrip_model::{Interrupt, datasets_equal};
use isotrip_value::{InputLimits, OrderedMap, json::Json};
use purrdf_core::term_fixture::BudgetedView;
use purrdf_core::{
    CanonicalizationControl, CompositeDatasetView, DrainCheckpoint, FallibleDatasetView,
    PackBuilder, PackView, SearchPolicy, ViewLimits, ViewOperationStatus,
};

/// The first source: an empty named graph, a directional literal, a nested
/// triple term with an exact literal spelling, and a reifier with an annotation.
const FIRST: &str = r#"
<urn:empty> {}
_:b <urn:title> "one"@en--rtl ;
    <urn:p> <<( _:b <urn:q> <<( <urn:s> <urn:q> "007"^^<urn:t> )>> )>> .
<urn:g> { _:b <urn:title> "x" ~ <urn:r> {| <urn:src> "s" |} . }
"#;

/// The second source reuses the blank label of the first.
const SECOND: &str = r#"_:b <urn:title> "two" ."#;

/// Both sources in one document, with their blank nodes kept apart.
const UNION: &str = r#"
<urn:empty> {}
_:b1 <urn:title> "one"@en--rtl ;
    <urn:p> <<( _:b1 <urn:q> <<( <urn:s> <urn:q> "007"^^<urn:t> )>> )>> .
<urn:g> { _:b1 <urn:title> "x" ~ <urn:r> {| <urn:src> "s" |} . }
_:b2 <urn:title> "two" .
"#;

fn trig(engine: &Engine<'_>, text: &str) -> Result<Arc<RdfDataset>> {
    Ok(Arc::clone(
        engine
            .read(
                Format::Rdf(isotrip_format::Alias::lookup("trig")?),
                text.as_bytes(),
            )?
            .explicit(),
    ))
}

/// The rows sorted with every blank label erased, and the number of distinct
/// blank labels they name. Projections that number the same blank nodes
/// differently compare equal; projections that merge or split them do not.
fn erased(rows: impl IntoIterator<Item = String>) -> (Vec<String>, usize) {
    let mut labels = std::collections::BTreeSet::new();
    let mut erased: Vec<String> = rows
        .into_iter()
        .map(|row| {
            let mut pieces = row.split("_:b");
            let mut out = pieces.next().unwrap_or_default().to_owned();
            for piece in pieces {
                let rest = piece.trim_start_matches(|c: char| c.is_ascii_digit());
                labels.insert(piece.strip_suffix(rest).unwrap_or_default().to_owned());
                out.push_str("_:b");
                out.push_str(rest);
            }
            out
        })
        .collect();
    erased.sort_unstable();
    (erased, labels.len())
}

/// What one carrier exports to `TriG`, JSON and the declared CSV export, and
/// the dataset that the projections froze.
struct Exported {
    trig: Arc<RdfDataset>,
    frozen: Arc<RdfDataset>,
    json: (Vec<String>, usize),
    csv: (Vec<String>, usize),
    losses: Vec<String>,
}

fn exports<V: FallibleDatasetView>(engine: &Engine<'_>, view: &V) -> Result<Exported> {
    let carrier = Carrier::view(view);
    let trig = engine.export_view(
        &carrier,
        &Format::Rdf(isotrip_format::Alias::lookup("trig")?).into(),
        Preset::Useful,
    )?;
    assert!(carrier.frozen().is_none(), "a native target reads the view");
    let json = engine.export_view(&carrier, &Format::tree().into(), Preset::Useful)?;
    let fields = [field("title", "urn:title")];
    let csv = engine.mapped_view(
        &carrier,
        &Resolution::default(),
        &fields,
        &Format::matrix().into(),
        Preset::Useful,
    )?;
    let records: Vec<OrderedMap<String, String>> = isotrip_value::decode(
        &Json::default(),
        &json.primary,
        InputLimits {
            max_bytes: json.primary.len(),
        },
    )?;
    let mut losses: Vec<String> = [&trig, &json, &csv]
        .into_iter()
        .flat_map(|product| product.ledger.steps())
        .flat_map(|step| {
            step.realized
                .iter()
                .flat_map(|realized| realized.entries())
                .map(|entry| format!("{} {}", step.to, entry.code))
        })
        .collect();
    losses.sort_unstable();
    Ok(Exported {
        trig: trig_of(engine, &trig.primary)?,
        frozen: Arc::clone(
            carrier
                .frozen()
                .ok_or("a projection freezes the view")?
                .explicit(),
        ),
        json: erased(records.iter().map(|record| {
            record
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join(" ")
        })),
        csv: erased(
            std::str::from_utf8(&csv.primary)?
                .lines()
                .map(str::to_owned),
        ),
        losses,
    })
}

fn trig_of(engine: &Engine<'_>, bytes: &[u8]) -> Result<Arc<RdfDataset>> {
    Ok(Arc::clone(
        engine
            .read(Format::Rdf(isotrip_format::Alias::lookup("trig")?), bytes)?
            .explicit(),
    ))
}

/// Frozen, pack-backed and composite views of the same data give the same
/// dataset natively and when frozen, the same JSON and CSV values and the same
/// loss occurrences. The composite keeps the equal blank labels of its two
/// sources apart, and every view keeps the empty named graph.
#[test]
fn frozen_pack_and_composite_views_export_alike() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let frozen = trig(&engine, UNION)?;
    let mut control = CanonicalizationControl::new(SearchPolicy::Finite(10_000), None);
    let packed = PackBuilder::build_bytes(&frozen, &mut control)?;
    let pack = PackView::from_bytes(&packed)?;
    let composite = CompositeDatasetView::new(
        vec![trig(&engine, FIRST)?, trig(&engine, SECOND)?],
        ViewLimits::default(),
    )?;
    let reference = exports(&engine, &frozen)?;
    let limits = portable_limits().2.comparison;
    assert!(datasets_equal(&reference.trig, &frozen, limits, &stop)?);
    assert_eq!(reference.csv.0, ["one", "title", "two", "x"]);
    // Exactly two blank nodes: one for each source.
    assert_eq!(reference.json.1, 2);
    assert!(
        reference
            .losses
            .contains(&format!("json {}", report::code(report::Loss::EmptyGraph)))
    );
    for other in [exports(&engine, &pack)?, exports(&engine, &composite)?] {
        assert!(datasets_equal(&other.trig, &frozen, limits, &stop)?);
        assert!(datasets_equal(&other.frozen, &frozen, limits, &stop)?);
        assert_eq!(other.json, reference.json);
        assert_eq!(other.csv, reference.csv);
        assert_eq!(other.losses, reference.losses);
    }
    Ok(())
}

/// A unit with assets, or a view that declares them, exports either selection
/// natively in one step. The product counts the other selection and the
/// assets, names each asset in its ledger, and its witness returns them.
#[test]
fn asset_bearing_selections_report_exclusions_and_keep_assets() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let records = engine.read(Format::matrix(), b"a,b\r\n1,2\r\n")?;
    let overlay = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("ttl")?),
        br#"<urn:s> <urn:p> "o" ."#,
    )?;
    let unit = Unit::attach(
        Arc::clone(overlay.explicit()),
        records.assets().to_vec(),
        portable_limits().2.unit,
        &stop,
    )?;
    let target = Format::Rdf(isotrip_format::Alias::lookup("trig")?).into();
    let limits = portable_limits().2.comparison;
    for (selection, other, data) in [
        (View::Explicit, View::Expanded, unit.explicit()),
        (View::Expanded, View::Explicit, unit.expanded()),
    ] {
        // The owned graphs are declared under either selection.
        let view = Carrier::view(data)
            .with_selection(selection)
            .with_assets(unit.assets(), unit.owned_graphs());
        for carrier in [Carrier::unit(&unit, selection), view] {
            let product = engine.export_view(&carrier, &target, Preset::Sidecar)?;
            assert_eq!(
                product.exclusions,
                [Exclusion::View(other), Exclusion::Assets(1)]
            );
            let [conversion] = product.ledger.steps() else {
                panic!("expected one step from the unit to TriG");
            };
            assert_eq!(
                (conversion.from.as_str(), conversion.to.as_str()),
                ("unit", "trig12")
            );
            let [asset] = conversion
                .realized
                .as_deref()
                .ok_or("not observed")?
                .entries()
            else {
                panic!("expected one asset occurrence");
            };
            assert_eq!(asset.code, report::code(report::Loss::Asset));
            assert!(matches!(
                &asset.subject,
                loss::LossSubject::Resource { kind, identifier }
                    if kind == "asset" && identifier == "1"
            ));
            assert!(datasets_equal(
                &trig_of(&engine, &product.primary)?,
                data,
                limits,
                &stop
            )?);
            assert_eq!(engine.recover(&product, &target)?.assets(), unit.assets());
        }
    }
    let undeclared = Carrier::view(unit.expanded())
        .with_selection(View::Expanded)
        .with_assets(unit.assets(), &[]);
    let refused = engine
        .export_view(&undeclared, &target, Preset::Useful)
        .expect_err("undeclared asset graphs");
    assert_eq!(
        refused.to_string(),
        "the declared graphs differ from the graphs the assets own"
    );
    Ok(())
}

fn rows_left(view: &BudgetedView) -> usize {
    match view.operation_status() {
        ViewOperationStatus::Ready { evidence } => evidence,
        ViewOperationStatus::Failed { error, .. } => panic!("the view failed: {error}"),
    }
}

/// A native target reads a retained view directly and leaves no frozen copy.
/// JSON freezes the view once. The declared CSV export and a later native
/// target read the frozen unit and no row of the view.
#[test]
fn projections_freeze_a_view_once_and_later_targets_read_the_unit() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let view = BudgetedView::new(trig(&engine, UNION)?, 1_000);
    let carrier = Carrier::view(&view);
    engine.export_view(
        &carrier,
        &Format::Rdf(isotrip_format::Alias::lookup("trig")?).into(),
        Preset::Useful,
    )?;
    assert!(carrier.frozen().is_none());
    let native = rows_left(&view);
    engine.export_view(&carrier, &Format::tree().into(), Preset::Useful)?;
    assert!(carrier.frozen().is_some());
    let frozen = rows_left(&view);
    assert!(frozen < native);
    let fields = [field("title", "urn:title")];
    engine.mapped_view(
        &carrier,
        &Resolution::default(),
        &fields,
        &Format::matrix().into(),
        Preset::Useful,
    )?;
    engine.export_view(
        &carrier,
        &Format::Rdf(isotrip_format::Alias::lookup("trig")?).into(),
        Preset::Useful,
    )?;
    assert_eq!(rows_left(&view), frozen);
    Ok(())
}

/// A view that ends early after admission, a cancelled engine and a
/// cancellation during a declared export each return an error and no product.
/// A failed freeze leaves nothing in the carrier.
#[test]
fn failed_views_and_cancellation_leave_no_product() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let data = trig(&engine, UNION)?;
    let rows = data.quads().count();
    for target in [
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        Format::tree(),
    ] {
        // Admission reads every row; the next pass finds the view exhausted.
        let view = BudgetedView::new(Arc::clone(&data), rows);
        let carrier = Carrier::view(&view);
        let refused = engine
            .export_view(&carrier, &target.into(), Preset::Useful)
            .expect_err("late read failure");
        assert!(matches!(
            refused.downcast_ref::<isotrip_rdf::Error>(),
            Some(isotrip_rdf::Error::Read {
                checkpoint: Some(DrainCheckpoint::After),
                ..
            })
        ));
        assert!(carrier.frozen().is_none());
    }
    let cancelled = Cancellation::default();
    let fake = Fake::new(|stop| {
        stop.cancel();
        Ok(Pairs::new())
    });
    let schema = RdfDatasetBuilder::new().freeze()?;
    let resolution = Resolution {
        bindings: &[],
        inference: Some(semantics(&fake, &schema)),
    };
    let carrier = Carrier::view(&data);
    let refused = Engine::new(&cancelled)
        .mapped_view(
            &carrier,
            &resolution,
            &[field("label", "urn:label")],
            &Format::matrix().into(),
            Preset::Useful,
        )
        .expect_err("cancelled during the export");
    assert_eq!(refused.to_string(), "inference cancelled");
    let refused = Engine::new(&cancelled)
        .export_view(
            &Carrier::view(&data),
            &Format::Rdf(isotrip_format::Alias::lookup("trig")?).into(),
            Preset::Useful,
        )
        .expect_err("cancelled before the export");
    assert!(matches!(
        refused.downcast_ref::<Interrupt>(),
        Some(Interrupt::Cancelled)
    ));
    Ok(())
}

/// The tests whose mappings [`identities`] holds to their identities.
pub(super) const MAPPED: &[fn() -> Result<()>] = &[
    frozen_pack_and_composite_views_export_alike,
    projections_freeze_a_view_once_and_later_targets_read_the_unit,
];
