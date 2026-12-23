// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::{num::NonZeroU64, sync::Arc};

use purrdf_core::RdfDatasetBuilder;

use super::{LIMITS, trig};
use crate::{
    Asset, Cancellation, Interrupt, Limits, Unit, UnitError, datasets_equal, intern_unit_blank,
    units_equal,
};

fn asset(profile: u8, media: &str, source: &[u8]) -> Asset {
    Asset {
        profile,
        media: media.into(),
        source: source.into(),
    }
}

fn attach(overlay: &str, assets: Vec<Asset>) -> Unit {
    Unit::attach(
        trig(overlay),
        assets,
        LIMITS.input,
        &Cancellation::default(),
    )
    .expect("attach")
}

#[test]
fn equality_separates_order_metadata_source_and_overlay() {
    let stop = Cancellation::default();
    let empty = attach("{}", vec![]);
    assert!(empty.asset(0).is_none() && empty.asset(1).is_none());
    assert!(datasets_equal(empty.expanded(), empty.explicit(), LIMITS, &stop).expect("empty"));
    let opaque = asset(0, "text/plain", b"abc");
    let lines = asset(3, "text/plain", b"abc");
    let first = attach("{}", vec![opaque.clone(), lines.clone()]);
    let second = attach("{}", vec![lines, opaque]);
    assert_eq!(
        first.asset(1).expect("first").source,
        second.asset(1).expect("second").source
    );
    assert!(datasets_equal(first.explicit(), second.explicit(), LIMITS, &stop).expect("dataset"));
    assert!(!units_equal(&first, &second, LIMITS, &stop).expect("order"));
    assert!(matches!(
        first.merge_expanded(&second, LIMITS.input, &stop),
        Err(UnitError::Ownership)
    ));
    let other = attach("<urn:empty> {}", first.assets().to_vec());
    assert!(!units_equal(&first, &other, LIMITS, &stop).expect("overlay"));
    let lifted = Unit::lift(
        Arc::clone(first.expanded()),
        first.assets().to_vec(),
        LIMITS.input,
        &stop,
    )
    .expect("lift");
    assert!(units_equal(&first, &lifted, LIMITS, &stop).expect("round trip"));
}

#[test]
fn lift_requires_the_exact_owned_set_and_preserves_overlay_references() {
    let stop = Cancellation::default();
    let assets = vec![asset(0, "x/a.b+_-1", b"abc")];
    let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let a = format!("https://isotrip.dev/0.2/a/1/{digest}");
    let overlay = format!(
        r"@prefix v: <https://isotrip.dev/0.2/v#> .
        <{a}/view/other> {{}} _:b {{ _:b <urn:p> <<( <{a}> v:bytes 3 )>> . }}
        <{a}/view> <urn:ref> _:b ."
    );
    let graph = format!("<{a}/view> {{}}");
    assert!(matches!(
        Unit::attach(trig(&graph), assets.clone(), LIMITS.input, &stop),
        Err(UnitError::Ownership)
    ));
    let common = format!(r#"<{a}> v:profile 0 ; v:media "x/a.b+_-1" ; v:sha256 "{digest}" ."#);
    let lift = |extra: &str| {
        Unit::lift(
            trig(&format!("{overlay} <{a}/view> {{ {common} {extra} }}")),
            assets.clone(),
            LIMITS.input,
            &stop,
        )
    };
    let exact = format!("<{a}> v:bytes 3 .");
    let unit = lift(&exact).expect("complete witness");
    assert!(datasets_equal(unit.explicit(), &trig(&overlay), LIMITS, &stop).expect("overlay"));
    assert!(matches!(
        Unit::lift(trig(&overlay), assets.clone(), LIMITS.input, &stop),
        Err(UnitError::Ownership)
    ));
    for change in [
        String::new(),
        format!("<{a}> v:bytes 4 ."),
        format!("{exact} <urn:x> v:bytes 0 ."),
    ] {
        assert!(matches!(lift(&change), Err(UnitError::Ownership)));
    }
}

#[test]
fn profile_graphs_preserve_occurrences_cells_and_byte_locations() {
    let stop = Cancellation::default();
    let assets = vec![
        asset(
            1,
            "application/json",
            br#"{"x":1,"\u0078":[1.0,true,null,"\u0061"]}"#,
        ),
        asset(2, "text/csv", b"\"a\r\"\"b\",\r\nx,y\n"),
        asset(3, "text/markdown", "\u{feff}é\r\nx".as_bytes()),
    ];
    let unit = attach("{}", assets.clone());
    let j = "a0a4025de635fbabd90df2a1e32611fd1c298f41a06baeb17a051ca2c0a927b1";
    let c = "f0882262f88a838fe281bf1aa533cd8d6e1afae03e4dccb25520b541a87383e5";
    let l = "c586f86edf8f36ada9be1ca416c2c065834afdb185693a1447cab65e90cb6ea1";
    let base = "https://isotrip.dev/0.2/a";
    let expected = trig(&format!(
        r#"@prefix v: <https://isotrip.dev/0.2/v#> .
        @prefix j: <{base}/1/{j}/j/> .
        <{base}/1/{j}/view> {{
          <{base}/1/{j}> v:profile 1 ; v:media "application/json" ; v:bytes 41 ; v:sha256 "{j}" ; v:root j:0 .
          j:0 v:kind "object" .
          j:1 v:kind "number" ; v:parent j:0 ; v:index 0 ; v:key "x" ; v:value "1" .
          j:2 v:kind "array" ; v:parent j:0 ; v:index 1 ; v:key "x" .
          j:3 v:kind "number" ; v:parent j:2 ; v:index 0 ; v:value "1.0" .
          j:4 v:kind "boolean" ; v:parent j:2 ; v:index 1 ; v:value "true" .
          j:5 v:kind "null" ; v:parent j:2 ; v:index 2 .
          j:6 v:kind "string" ; v:parent j:2 ; v:index 3 ; v:value "a" .
        }}
        @prefix r: <{base}/2/{c}/r/> .
        <{base}/2/{c}/view> {{
          <{base}/2/{c}> v:profile 2 ; v:media "text/csv" ; v:bytes 14 ; v:sha256 "{c}" ; v:rows 2 ; v:columns 2 .
          r:0 v:index 0 . r:1 v:index 1 .
          <{base}/2/{c}/r/0/c/0> v:parent r:0 ; v:index 0 ; v:value "a\r\"b" .
          <{base}/2/{c}/r/0/c/1> v:parent r:0 ; v:index 1 ; v:value "" .
          <{base}/2/{c}/r/1/c/0> v:parent r:1 ; v:index 0 ; v:value "x" .
          <{base}/2/{c}/r/1/c/1> v:parent r:1 ; v:index 1 ; v:value "y" .
        }}
        @prefix l: <{base}/3/{l}/l/> .
        <{base}/3/{l}/view> {{
          <{base}/3/{l}> v:profile 3 ; v:media "text/markdown" ; v:bytes 8 ; v:sha256 "{l}" ; v:lines 2 .
          l:0 v:index 0 ; v:start 0 ; v:end 7 ; v:value "\uFEFFé\r\n" .
          l:1 v:index 1 ; v:start 7 ; v:end 8 ; v:value "x" .
        }}"#
    ));
    let mut limits = LIMITS;
    limits.input.bytes = 65_536;
    assert!(datasets_equal(unit.expanded(), &expected, limits, &stop).expect("graphs"));
    let recovered = Unit::lift(expected, assets.clone(), LIMITS.input, &stop).expect("lift");
    assert_eq!(recovered.assets(), assets);
}

#[test]
fn validation_checks_every_slot_without_requesting_an_expansion() {
    let stop = Cancellation::default();
    let empty = trig("{}");
    let validate = |a| Unit::validate(&empty, &[asset(0, "x/y", &[255]), a], LIMITS.input, &stop);
    for invalid in [
        asset(5, "x/y", b""),
        asset(0, "X/y", b""),
        asset(0, "x/y;z", b""),
        asset(1, "text/plain", b"1"),
        asset(1, "application/json", br#""\ud800""#),
        asset(1, "application/json", b"0 1"),
        asset(1, "application/json", b"\xef\xbb\xbf0"),
        asset(2, "text/csv", b"\xef\xbb\xbf"),
        asset(2, "text/csv", b"x\ry"),
        asset(2, "text/csv", b"a\"\"b"),
        asset(2, "text/csv", b"\"x\" ,y"),
        asset(2, "text/csv", b"a,b\nc"),
    ] {
        assert!(matches!(
            validate(invalid),
            Err(UnitError::Profile { key: 2, .. }
                | UnitError::Json { key: 2, .. }
                | UnitError::Csv { key: 2, .. })
        ));
    }
    assert!(matches!(
        validate(asset(3, "text/plain", &[255])),
        Err(UnitError::Utf8 { key: 2, .. })
    ));
    assert!(matches!(
        validate(asset(4, "application/json", b"[]")),
        Err(UnitError::UnsupportedBinding(2))
    ));
    validate(asset(2, "text/csv", b"\n\r\n")).expect("two blank records");
    validate(asset(1, "application/json", b"1e999999")).expect("lexical number");
}

#[test]
fn unit_limits_cover_generated_work_and_comparison_inputs() {
    let stop = Cancellation::default();
    let item = asset(0, "x/y", b"");
    let empty = trig("{}");
    let limits = Limits {
        items: 4,
        bytes: LIMITS.input.bytes,
    };
    assert!(matches!(
        Unit::validate(&empty, std::slice::from_ref(&item), limits, &stop),
        Err(UnitError::Interrupted(Interrupt::Items))
    ));
    let unit = attach("{}", vec![item]);
    let mut small = LIMITS;
    small.input.bytes = 5;
    assert!(matches!(
        units_equal(&unit, &unit, small, &stop),
        Err(crate::ComparisonError::Interrupted(Interrupt::Bytes))
    ));
    stop.cancel();
    assert!(matches!(
        Unit::lift(empty, vec![], LIMITS.input, &stop),
        Err(UnitError::Interrupted(Interrupt::Cancelled))
    ));
}

#[test]
fn repeated_keys_survive_dictionary_resets_but_imports_stay_apart() {
    let stop = Cancellation::default();
    let mut builder = RdfDatasetBuilder::new();
    let graph = intern_unit_blank(&mut builder, NonZeroU64::MAX).expect("graph");
    let predicate = builder.intern_iri("urn:p").expect("predicate");
    let subject = intern_unit_blank(&mut builder, NonZeroU64::MIN).expect("subject");
    let repeated = intern_unit_blank(&mut builder, NonZeroU64::MAX).expect("repeat after reset");
    let nested = builder
        .intern_triple(subject, predicate, repeated)
        .expect("nested");
    builder
        .push_quad(subject, predicate, nested, Some(graph))
        .expect("quad");
    let unit = Unit::attach(
        builder.freeze().expect("overlay"),
        vec![],
        LIMITS.input,
        &stop,
    )
    .expect("unit");
    let merged = unit
        .merge_expanded(&unit, LIMITS.input, &stop)
        .expect("merge");
    let separate = trig(
        "_:a { _:x <urn:p> <<( _:x <urn:p> _:a )>> . } _:b { _:y <urn:p> <<( _:y <urn:p> _:b )>> . }",
    );
    assert!(datasets_equal(&merged, &separate, LIMITS, &stop).expect("scopes"));
}
