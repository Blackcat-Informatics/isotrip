// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! RDF text written from sources that label their blank nodes.
//!
//! A blank node is written under the key that an Archive gives it, so a unit
//! read from its source and the unit read from its Archive write the same
//! bytes, and recovery can compare the primary with a replay.

use super::octets_engine;
use super::*;
use isotrip_model::datasets_equal;
use isotrip_wire::Hex;
use purrdf_core::{
    CanonicalizationControl, CompositeDatasetView, DatasetView, FallibleDatasetView, PackBuilder,
    PackView, SearchPolicy, TermRef, ViewLimits,
};
use std::collections::BTreeSet;
use thin_rust_sha2::Sha256;

/// A source name, its text and whether it holds a named graph, which only
/// `TriG` and N-Quads can carry.
type Case = (&'static str, &'static str, bool);

/// Sources whose labels sort against the numbers of their nodes, share nodes
/// across positions and put nodes in graph names, triple terms and reifiers,
/// and sources whose reifier rows sort between their ordinary rows or whose
/// reifier has a reified row of its own.
const CASES: [Case; 10] = [
    (
        "one node in several positions",
        r#"_:b <urn:p> _:b . _:b <urn:q> "x" . _:c <urn:p> _:b ."#,
        false,
    ),
    (
        "labels that sort against their numbers",
        "_:z <urn:p> _:a . _:a <urn:p> _:10 . _:10 <urn:p> _:2 . _:2 <urn:p> _:z .",
        false,
    ),
    ("numeric labels", "_:2 <urn:p> _:1 .", false),
    (
        "blank graph name",
        r#"_:g { <urn:s> <urn:p> _:g . _:h <urn:p> "o" . }"#,
        true,
    ),
    (
        "blank node in a triple term",
        "_:b <urn:p> <<( _:c <urn:q> _:b )>> .",
        false,
    ),
    (
        "blank node that only a reifier uses",
        "<urn:s> <urn:p> <urn:o> ~ _:r .",
        false,
    ),
    (
        "annotated reifier",
        r#"<urn:s> <urn:p> <urn:o> ~ _:r {| <urn:src> _:a |} . _:a <urn:p> "x" ."#,
        false,
    ),
    (
        "blank reifier between ordinary rows",
        r#"_:r <urn:p> "x" . <urn:s2> <urn:p> "y" . <urn:s> <urn:q> <urn:o> ~ _:r ."#,
        false,
    ),
    (
        "IRI reifier between ordinary rows",
        r#"<urn:r> <urn:p> "x" . <urn:s2> <urn:p> "y" . <urn:s> <urn:q> <urn:o> ~ <urn:r> ."#,
        false,
    ),
    (
        "reifier whose own row is reified",
        r#"_:b <urn:p> "y" ~ <urn:n> .
        _:b <http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies> <<( <urn:s> <urn:q> <urn:o> )>> ."#,
        false,
    ),
];

const TARGETS: [&str; 5] = ["trig", "ttl", "nq", "nt", "trig.gz"];

/// The targets that can carry the whole of a case.
fn targets(case: &Case) -> impl Iterator<Item = &'static str> {
    TARGETS
        .into_iter()
        .filter(|name| !case.2 || matches!(*name, "trig" | "nq" | "trig.gz"))
}

/// The dataset of RDF text, inside the layer of its endpoint.
fn parsed(engine: &Engine<'_>, target: &Endpoint, bytes: &[u8]) -> Result<Arc<RdfDataset>> {
    let text = match target.layers.first() {
        Some(layer) => isotrip_octets::read_octets(
            engine.octets_plan(layer, Direction::Read)?,
            bytes,
            isotrip_format::Amounts::PORTABLE,
            engine.stop,
        )?
        .into_owned(),
        None => bytes.to_vec(),
    };
    let Format::Rdf(ref syntax) = target.format else {
        return Err("an RDF target".into());
    };
    Ok(Arc::clone(
        engine.read(Format::Rdf(syntax.clone()), &text)?.explicit(),
    ))
}

/// The primary is the source up to one bijection of blank nodes, so the
/// naming merged no node and split none.
fn same_nodes(
    engine: &Engine<'_>,
    target: &Endpoint,
    product: &Product,
    original: &Arc<RdfDataset>,
) -> Result<()> {
    let written = parsed(engine, target, &product.primary)?;
    let limits = portable_limits().2.comparison;
    assert!(datasets_equal(&written, original, limits, engine.stop)?);
    Ok(())
}

/// A product recovers its unit, and the unit read from its witness writes the
/// product again under the same selection: the same primary, witness and
/// ledger.
fn recovers(engine: &Engine<'_>, target: &Endpoint, product: &Product) -> Result<()> {
    let unit = engine.recover(product, target)?;
    let carrier = Carrier::unit(&unit, product.selection);
    let again = engine.export_view(&carrier, target, product.policy)?;
    assert_eq!(again.primary, product.primary);
    assert_eq!(again.witness, product.witness);
    assert_eq!(
        product.ledger.steps().get(product.admission.len()..),
        Some(again.ledger.steps())
    );
    Ok(())
}

/// Every text target and its compressed form recovers a source with labelled
/// blank nodes, through `convert` and through `export`, and each primary holds
/// the source's nodes.
#[test]
fn labelled_blank_nodes_recover_through_convert_and_export() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    for case in &CASES {
        let from: Endpoint = Format::Rdf(isotrip_format::Alias::lookup("trig")?).into();
        let unit = engine.read(from.format.clone(), case.1.as_bytes())?;
        for name in targets(case) {
            let target = engine.endpoint(name)?;
            let converted = engine.convert(&from, case.1.as_bytes(), &target, Preset::Archive)?;
            let exported = engine.export(&unit, &target, Preset::Archive)?;
            assert_eq!(converted.primary, exported.primary, "{} {target:?}", case.0);
            for product in [&converted, &exported] {
                same_nodes(&engine, &target, product, unit.explicit())?;
                recovers(&engine, &target, product)
                    .map_err(|error| format!("{} to {target:?}: {error}", case.0))?;
            }
        }
    }
    Ok(())
}

/// An Archive of each source recovers: the unit read from the Archive, which
/// holds reifier rows as ordinary rows, writes the same Archive.
#[test]
fn each_source_recovers_through_an_archive() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let from: Endpoint = Format::Rdf(isotrip_format::Alias::lookup("trig")?).into();
    let target: Endpoint = engine.endpoint("itp")?;
    for case in &CASES {
        let product = engine.convert(&from, case.1.as_bytes(), &target, Preset::Archive)?;
        recovers(&engine, &target, &product)
            .map_err(|error| format!("{} to an Archive: {error}", case.0))?;
    }
    Ok(())
}

/// A sidecar writes a witness when its product is lossy, and that product
/// recovers too: here the unit holds a CSV asset beside blank nodes.
#[test]
fn a_lossy_sidecar_recovers_blank_nodes() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let records = engine.read(Format::matrix(), b"a,b\r\n1,2\r\n")?;
    let overlay = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        CASES[1].1.as_bytes(),
    )?;
    let unit = Unit::attach(
        Arc::clone(overlay.explicit()),
        records.assets().to_vec(),
        portable_limits().2.unit,
        &stop,
    )?;
    for (selection, to) in [(View::Explicit, "trig"), (View::Expanded, "trig.gz")] {
        let target = engine.endpoint(to)?;
        let carrier = Carrier::unit(&unit, selection);
        let product = engine.export_view(&carrier, &target, Preset::Sidecar)?;
        assert!(product.witness.is_some());
        same_nodes(
            &engine,
            &target,
            &product,
            crate::carrier::selected(&unit, selection),
        )?;
        recovers(&engine, &target, &product)?;
    }
    Ok(())
}

/// A frozen dataset, a pack and a composite whose sources share a blank label
/// each recover a product that carries a witness, and so does a pack that
/// declares assets under a sidecar. The view is frozen before its text is
/// written, so the text and the witness number the nodes of one unit.
#[test]
fn views_with_blank_nodes_recover_their_witnessed_products() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let target: Endpoint = engine.endpoint("trig")?;
    let first = parsed(&engine, &target, CASES[4].1.as_bytes())?;
    let mut control = CanonicalizationControl::new(SearchPolicy::Finite(10_000), None);
    let packed = PackBuilder::build_bytes(&first, &mut control)?;
    let pack = PackView::from_bytes(&packed)?;
    let composite = CompositeDatasetView::new(
        vec![
            Arc::clone(&first),
            parsed(&engine, &target, CASES[0].1.as_bytes())?,
        ],
        ViewLimits::default(),
    )?;
    for product in [
        engine.export_view(&Carrier::view(&first), &target, Preset::Archive)?,
        engine.export_view(&Carrier::view(&pack), &target, Preset::Archive)?,
        engine.export_view(&Carrier::view(&composite), &target, Preset::Archive)?,
    ] {
        recovers(&engine, &target, &product)?;
    }
    let records = engine.read(Format::matrix(), b"a,b\r\n1,2\r\n")?;
    let unit = Unit::attach(
        first,
        records.assets().to_vec(),
        portable_limits().2.unit,
        &stop,
    )?;
    let packed = PackBuilder::build_bytes(unit.explicit(), &mut control)?;
    let pack = PackView::from_bytes(&packed)?;
    let carrier = Carrier::view(&pack)
        .with_selection(View::Explicit)
        .with_assets(unit.assets(), unit.owned_graphs());
    let product = engine.export_view(&carrier, &target, Preset::Sidecar)?;
    assert!(product.witness.is_some());
    recovers(&engine, &target, &product)?;
    Ok(())
}

/// Export the carrier to each of `targets` under a sidecar and an Archive
/// preset, and recover each product. A CSV or JSON target also writes a mapped
/// table of the predicate `urn:p`, which recovers through its own replay.
fn recover_each<V: FallibleDatasetView>(
    engine: &Engine<'_>,
    carrier: &Carrier<'_, V>,
    name: &str,
    targets: &[&str],
) -> Result<()> {
    let fields = [field("f", "urn:p")];
    let resolution = Resolution::default();
    for to in targets {
        let target: Endpoint = engine.endpoint(to)?;
        for preset in [Preset::Sidecar, Preset::Archive] {
            let at = format!("{name} to {to} under {preset:?}");
            let product = engine.export_view(carrier, &target, preset)?;
            assert!(product.witness.is_some(), "{at}");
            recovers(engine, &target, &product).map_err(|error| format!("{at}: {error}"))?;
            if matches!(*to, "csv" | "json") {
                let mapped = engine.mapped_view(carrier, &resolution, &fields, &target, preset)?;
                assert!(mapped.witness.is_some(), "mapped {at}");
                engine
                    .recover_mapped(&mapped, &resolution, &fields, &target)
                    .map_err(|error| format!("mapped {at}: {error}"))?;
            }
        }
    }
    Ok(())
}

/// The expansion of a source recovers each witnessed product, as RDF text, as
/// an assertion table and as a mapped table, through a pack view, a dataset
/// view and a lifted unit with a CSV asset, and through a lifted unit without
/// an asset. The sources are one without reifiers and the cases with reifiers
/// and annotations, which an Archive holds as ordinary rows. The witness
/// archives the explicit dataset, and the unit read from it numbers its terms,
/// its rows and its losses as each carrier does.
#[test]
fn an_expansion_recovers_through_each_carrier() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let records = engine.read(Format::matrix(), b"a,b\r\n1,2\r\n")?;
    let limits = portable_limits().2.unit;
    let assets = records.assets();
    let mut control = CanonicalizationControl::new(SearchPolicy::Finite(10_000), None);
    let plain = std::iter::once("<urn:s> <urn:p> _:z .");
    for text in plain.chain(CASES[5..].iter().map(|case| case.1)) {
        let source = engine.read(
            Format::Rdf(isotrip_format::Alias::lookup("trig")?),
            text.as_bytes(),
        )?;
        let held = Unit::attach(
            Arc::clone(source.explicit()),
            assets.to_vec(),
            limits,
            &stop,
        )?;
        let lifted = Unit::lift(Arc::clone(held.expanded()), assets.to_vec(), limits, &stop)?;
        let bare = Unit::lift(Arc::clone(source.explicit()), vec![], limits, &stop)?;
        let packed = PackBuilder::build_bytes(held.expanded(), &mut control)?;
        let pack = PackView::from_bytes(&packed)?;
        let pack_view = Carrier::view(&pack)
            .with_selection(View::Expanded)
            .with_assets(held.assets(), held.owned_graphs());
        let dataset_view = Carrier::view(held.expanded())
            .with_selection(View::Expanded)
            .with_assets(held.assets(), held.owned_graphs());
        let every = ["trig", "nq", "csv", "json"];
        let at = |carrier: &str| format!("{carrier} of {text}");
        recover_each(&engine, &pack_view, &at("pack view"), &every)?;
        recover_each(&engine, &dataset_view, &at("dataset view"), &every)?;
        let unit = Carrier::unit(&lifted, View::Expanded);
        recover_each(&engine, &unit, &at("lifted unit"), &every)?;
        // Without an asset a text product is lossless and holds no witness.
        let bare = Carrier::unit(&bare, View::Expanded);
        recover_each(
            &engine,
            &bare,
            &at("lifted unit without an asset"),
            &["csv", "json"],
        )?;
    }
    Ok(())
}

/// A unit with a CSV asset, read from its Archive, writes the labels that it
/// holds, `_:1` and `_:3`, which are the keys of its blank nodes in the Archive
/// of its explicit dataset. The SHA-256 digest of each text pins its bytes, and
/// each product recovers.
#[test]
fn a_unit_with_an_asset_read_from_an_archive_keeps_its_text() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let records = engine.read(Format::matrix(), b"a,b\r\n1,2\r\n")?;
    let source = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        b"_:1 <urn:p> _:3 .",
    )?;
    let unit = Unit::attach(
        Arc::clone(source.explicit()),
        records.assets().to_vec(),
        portable_limits().2.unit,
        &stop,
    )?;
    let unit = engine.read(Format::unit(), &engine.archive(&unit)?)?;
    for (to, pinned) in [
        (
            "nq",
            "15d32d27f65e9e1968af23c864c5c6f4fdd8e6e4a56099a5d0649cf024fa8bca",
        ),
        (
            "trig",
            "ee2dbd1fa5ad2423eeebc51e75fbd475689bc2381b92a6b49282dab086607602",
        ),
    ] {
        let target: Endpoint = engine.endpoint(to)?;
        let product = engine.export(&unit, &target, Preset::Archive)?;
        let mut hash = Sha256::new();
        hash.update(&product.primary);
        assert_eq!(Hex(&hash.finalize()).to_string(), pinned, "{to}");
        recovers(&engine, &target, &product)?;
    }
    Ok(())
}

/// A mapped export recovers when its subjects are labelled blank nodes, whose
/// labels would otherwise decide the order of the rows.
#[test]
fn labelled_blank_subjects_recover_a_mapped_export() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let unit = engine.read(
        Format::Rdf(isotrip_format::Alias::lookup("trig")?),
        br#"_:z <urn:title> "first" . _:a <urn:title> "second" . _:10 <urn:title> "third" ."#,
    )?;
    let fields = [field("title", "urn:title")];
    for to in ["csv", "json"] {
        let target = engine.endpoint(to)?;
        let product = engine.mapped(
            &unit,
            &Resolution::default(),
            &fields,
            &target,
            Preset::Archive,
        )?;
        engine.recover_mapped(&product, &Resolution::default(), &fields, &target)?;
    }
    Ok(())
}

/// A mapped export and an assertion export to CSV and JSON recover each source
/// with a reifier or an annotation, including reifier rows that sort between
/// ordinary rows, under an Archive and a lossy sidecar, alone and as the
/// expansion of a unit with a CSV asset: each reads the rows, and the
/// expansion orders the terms, as the unit read from its witness does.
#[test]
fn reifier_rows_recover_mapped_and_assertion_exports() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let fields = [field("f", "urn:p")];
    let resolution = Resolution::default();
    let records = engine.read(Format::matrix(), b"a,b\r\n1,2\r\n")?;
    for case in &CASES[5..] {
        let source = engine.read(
            Format::Rdf(isotrip_format::Alias::lookup("trig")?),
            case.1.as_bytes(),
        )?;
        let held = Unit::attach(
            Arc::clone(source.explicit()),
            records.assets().to_vec(),
            portable_limits().2.unit,
            &stop,
        )?;
        for (unit, to) in [
            (&source, "csv"),
            (&source, "json"),
            (&held, "csv"),
            (&held, "json"),
        ] {
            let target: Endpoint = engine.endpoint(to)?;
            for preset in [Preset::Archive, Preset::Sidecar] {
                let assets = unit.assets().len();
                let at = format!("{} with {assets} assets to {to} under {preset:?}", case.0);
                let mapped = engine.mapped(unit, &resolution, &fields, &target, preset)?;
                assert!(mapped.witness.is_some(), "{at}");
                engine
                    .recover_mapped(&mapped, &resolution, &fields, &target)
                    .map_err(|error| format!("mapped {at}: {error}"))?;
                let exported = engine.export(unit, &target, preset)?;
                assert!(exported.witness.is_some(), "{at}");
                engine
                    .recover(&exported, &target)
                    .map_err(|error| format!("exported {at}: {error}"))?;
            }
        }
    }
    Ok(())
}

/// A unit read from an Archive of this writer holds the key of each blank node
/// as its label, so its text writes the labels that it holds.
#[test]
fn a_unit_read_from_an_archive_writes_its_own_labels() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let target: Endpoint = engine.endpoint("nq")?;
    let from: Endpoint = Format::Rdf(isotrip_format::Alias::lookup("trig")?).into();
    let product = engine.convert(&from, CASES[1].1.as_bytes(), &target, Preset::Archive)?;
    let unit = engine.recover(&product, &target)?;
    let data = unit.explicit().as_ref();
    let mut held = BTreeSet::new();
    for row in DatasetView::quads(data) {
        for id in [row.s, row.o] {
            if let TermRef::Blank { label, .. } = DatasetView::resolve(data, id)? {
                held.insert(label.to_owned());
            }
        }
    }
    let written: BTreeSet<String> = std::str::from_utf8(&product.primary)?
        .split("_:")
        .skip(1)
        .filter_map(|rest| rest.split_whitespace().next())
        .map(str::to_owned)
        .collect();
    assert_eq!(held, written);
    Ok(())
}

/// A unit read from an Archive that numbers its blank node 7, as a vector of
/// the reference kit does, writes the rank of the node, `_:1`, and recovers.
#[test]
fn an_archive_with_other_numbers_writes_ranks() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let unit = engine.read(
        Format::unit(),
        include_bytes!("../../../../reference/isotrip-0.3/wire-00-02/vectors/a-rdf12.itp"),
    )?;
    let target: Endpoint = engine.endpoint("trig")?;
    let product = engine.export(&unit, &target, Preset::Archive)?;
    let text = std::str::from_utf8(&product.primary)?;
    assert!(text.contains("_:1 ") && !text.contains("_:7"), "{text}");
    engine.recover(&product, &target)?;
    Ok(())
}

/// A primary that differs from the replay in one blank label is refused,
/// whether the new label names a new node or another node of the unit.
#[test]
fn a_changed_blank_label_is_refused() -> Result<()> {
    let stop = Cancellation::default();
    let engine = octets_engine(&stop)?;
    let target: Endpoint = engine.endpoint("nq")?;
    let from: Endpoint = Format::Rdf(isotrip_format::Alias::lookup("trig")?).into();
    let product = engine.convert(&from, CASES[2].1.as_bytes(), &target, Preset::Archive)?;
    assert!(engine.recover(&product, &target).is_ok());
    let text = std::str::from_utf8(&product.primary)?;
    let label = text
        .split("_:")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .ok_or("a blank node in the primary")?;
    let other = text
        .rsplit("_:")
        .next()
        .and_then(|rest| rest.split_whitespace().next())
        .ok_or("a second blank node in the primary")?;
    assert_ne!(label, other);
    for replacement in ["fresh", other] {
        let mut changed = product.primary.clone();
        let at = text.find(&format!("_:{label} ")).ok_or("the first label")?;
        changed.splice(at + 2..at + 2 + label.len(), replacement.bytes());
        let forged = Product {
            primary: changed,
            witness: product.witness.clone(),
            ledger: product.ledger.clone(),
            exclusions: product.exclusions.clone(),
            dependencies: product.dependencies.clone(),
            admission: product.admission.clone(),
            document_source: product.document_source.clone(),
            policy: product.policy,
            selection: product.selection,
        };
        assert!(engine.recover(&forged, &target).is_err(), "{replacement}");
    }
    Ok(())
}

/// The tests whose mappings [`identities`] holds to their identities.
pub(super) const MAPPED: &[fn() -> Result<()>] = &[
    an_expansion_recovers_through_each_carrier,
    labelled_blank_subjects_recover_a_mapped_export,
    reifier_rows_recover_mapped_and_assertion_exports,
];
