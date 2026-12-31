// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::{num::NonZeroU64, sync::Arc};

use isotrip_format::{Alias, Amounts, Code, Direction, Feature, Plan, Storage, definition};
use purrdf_core::{RdfDataset, RdfDatasetBuilder, TermId, ir::import::DatasetImporter};

use super::{LIMITS, trig};
use crate::{
    Asset, Cancellation, Interrupt, Limits, Line, LineOperation, LinesError, Unit, UnitError,
    UnitOptions, datasets_equal, intern_unit_blank, units_equal,
};

fn asset(profile: u8, media: &str, source: &[u8]) -> Asset {
    Asset {
        profile,
        media: media.into(),
        source: source.into(),
    }
}

/// The operation of lines of one definition, as a receiver binds it.
#[derive(Debug)]
struct Framing(Plan);

impl Framing {
    /// The shipped definition of lines, without the features of `excluded`.
    fn shipped(excluded: &[Feature]) -> Self {
        let codec = Alias::lookup("lines").expect("shipped carrier");
        let mut spec = definition(&codec).expect("shipped definition");
        let Storage::Lines(binding) = &mut spec.storage else {
            panic!("definition of lines");
        };
        binding.exclusions.extend(excluded.iter().copied());
        let registry = isotrip_octets::registry();
        Self(
            registry
                .compile(Arc::new(spec), Direction::Read)
                .expect("plan"),
        )
    }
}

impl LineOperation for Framing {
    fn split<'t>(&self, text: &'t str) -> Result<Vec<Line<'t>>, LinesError> {
        let stop = Cancellation::default();
        let lines = isotrip_octets::read_lines(&self.0, text.as_bytes(), Amounts::PORTABLE, &stop)
            .map_err(|error| match error.code() {
                Code::Excluded => LinesError::Excluded(error.into()),
                _ => LinesError::Type(error.into()),
            })?;
        Ok(lines
            .into_iter()
            .enumerate()
            .map(|(index, line)| Line {
                index,
                start: line.range.start,
                end: line.range.end,
                value: line.value,
            })
            .collect())
    }
}

fn options(lines: &dyn LineOperation) -> UnitOptions<'_> {
    UnitOptions {
        tree: Some(isotrip_tree::installed()),
        matrix: Some(isotrip_matrix::installed()),
        lines: Some(lines),
        ..LIMITS.input.into()
    }
}

fn attach(overlay: &str, assets: Vec<Asset>) -> Unit {
    let lines = Framing::shipped(&[]);
    Unit::attach(
        trig(overlay),
        assets,
        options(&lines),
        &Cancellation::default(),
    )
    .expect("attach")
}

/// The model divides no text itself: the rows of a source of the lines profile
/// are those of the supplied operation, and its refusal keeps its kind.
#[test]
fn a_lines_source_needs_the_supplied_operation_and_keeps_its_refusal() {
    let stop = Cancellation::default();
    let empty = trig("{}");
    let terminated = [asset(3, "text/plain", b"a\nb\n")];
    assert!(matches!(
        Unit::validate(&empty, &terminated, LIMITS.input, &stop),
        Err(UnitError::Lines {
            key: 1,
            source: LinesError::Capability(_)
        })
    ));
    let strict = Framing::shipped(&[Feature::UnterminatedLine]);
    assert!(matches!(
        Unit::validate(
            &empty,
            &[asset(3, "text/plain", b"a\nb")],
            options(&strict),
            &stop
        ),
        Err(UnitError::Lines {
            key: 1,
            source: LinesError::Excluded(_)
        })
    ));
    let unit = Unit::attach(
        Arc::clone(&empty),
        terminated.to_vec(),
        options(&strict),
        &stop,
    )
    .expect("terminated text");
    let l = "911169ddaaf146aff539f58c26c489af3b892dff0fe283c1c264c65ae5aa59a2";
    let base = "https://isotrip.dev/0.2/a";
    let expected = trig(&format!(
        r#"@prefix v: <https://isotrip.dev/0.2/v#> .
        @prefix l: <{base}/1/{l}/l/> .
        <{base}/1/{l}/view> {{
          <{base}/1/{l}> v:profile 3 ; v:media "text/plain" ; v:bytes 4 ; v:sha256 "{l}" ; v:lines 2 .
          l:0 v:index 0 ; v:start 0 ; v:end 2 ; v:value "a\n" .
          l:1 v:index 1 ; v:start 2 ; v:end 4 ; v:value "b\n" .
        }}"#
    ));
    assert!(datasets_equal(unit.expanded(), &expected, LIMITS, &stop).expect("rows"));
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
        options(&Framing::shipped(&[])),
        &stop,
    )
    .expect("lift");
    assert!(units_equal(&first, &lifted, LIMITS, &stop).expect("round trip"));
}

/// The same facts under another numbering: the terms enter in reverse order.
fn renumbered(data: &RdfDataset) -> Arc<RdfDataset> {
    let mut builder = RdfDatasetBuilder::new();
    let mut import = DatasetImporter::new(&mut builder, data).expect("import");
    for index in (0..data.term_count()).rev() {
        let id = TermId::from_index(u32::try_from(index).expect("few terms")).expect("term");
        import.term(id).expect("term");
    }
    import.append().expect("rows");
    builder.freeze().expect("freeze")
}

/// Each identifier names the same term in both datasets, and every family of
/// rows is the same list.
fn numbered_alike(left: &RdfDataset, right: &RdfDataset) -> bool {
    left.term_count() == right.term_count()
        && (0..left.term_count()).all(|index| {
            let id = TermId::from_index(u32::try_from(index).expect("few terms")).expect("term");
            left.term_value(id) == right.term_value(id)
        })
        && left.quads().eq(right.quads())
        && left.reifier_quads().eq(right.reifier_quads())
        && left.annotation_quads().eq(right.annotation_quads())
        && left.named_graphs().eq(right.named_graphs())
}

/// A lifted unit expands its overlay as `attach` does, whatever the numbering
/// of the supplied expansion, so the unit read from its Archive, which attaches
/// the overlay, expands to the same order of terms.
#[test]
fn a_lifted_unit_expands_its_overlay_as_attach_does() {
    let stop = Cancellation::default();
    let assets = vec![asset(2, "text/csv", b"a,b\r\n1,2\r\n")];
    let overlay = r#"<urn:z> <urn:p> "x" . _:b <urn:p> _:b ~ <urn:r> {| <urn:src> "s" |} ."#;
    let held = attach(overlay, assets.clone());
    let supplied = renumbered(held.expanded());
    assert!(!numbered_alike(&supplied, held.expanded()));
    let mut limits = LIMITS;
    limits.input.bytes = 65_536;
    let options = UnitOptions {
        matrix: Some(isotrip_matrix::installed()),
        ..limits.input.into()
    };
    let lifted = Unit::lift(Arc::clone(&supplied), assets.clone(), options, &stop).expect("lift");
    assert!(datasets_equal(lifted.expanded(), &supplied, limits, &stop).expect("same facts"));
    let again =
        Unit::attach(Arc::clone(lifted.explicit()), assets, options, &stop).expect("attach");
    assert!(numbered_alike(lifted.expanded(), again.expanded()));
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
    let lines = Framing::shipped(&[]);
    let recovered = Unit::lift(expected, assets.clone(), options(&lines), &stop).expect("lift");
    assert_eq!(recovered.assets(), assets);
}

#[test]
fn validation_checks_every_slot_without_requesting_an_expansion() {
    let stop = Cancellation::default();
    let empty = trig("{}");
    let source = asset(1, "application/json", b"null");
    assert!(
        matches!(Unit::attach(trig("{}"),vec![source],LIMITS.input,&stop),
        Err(UnitError::Tree{source,..}) if source.code()==Code::Capability)
    );
    let tree = UnitOptions {
        tree: Some(isotrip_tree::installed()),
        matrix: Some(isotrip_matrix::installed()),
        ..LIMITS.input.into()
    };
    let validate = |a| Unit::validate(&empty, &[asset(0, "x/y", &[255]), a], tree, &stop);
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
                | UnitError::Tree { key: 2, .. }
                | UnitError::Matrix { key: 2, .. })
        ));
    }
    assert!(matches!(
        validate(asset(3, "text/plain", &[255])),
        Err(UnitError::Utf8 { key: 2, .. })
    ));
    assert!(matches!(
        validate(asset(4, "application/json", b"[]")),
        Err(UnitError::Typed(crate::gpd::Error::Schema(_)))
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

#[test]
fn binding_graph_checks_both_pins_and_owns_exactly_five_additional_facts() {
    use crate::gpd::{Engine, Error};
    let stop = Cancellation::default();
    let mut budget = LIMITS.input.start(&stop);
    let mut engine = Engine::new(&mut budget, crate::gpd::Bounds::default());
    let schema = r#"[ "integer" ]"#;
    let binding = engine.write_binding(1, 1, b"-0", schema).expect("binding");
    let j = "ed79f26d03f412bde3db206601a698e0bb451bea9e3cc25289636ac17ea74b0a";
    let b = "e17c0cfe4151744434ced92ca782093147cbfcdceff616d2e8b9263fecdc252f";
    let pin = "26aa35c3a773fe0cea9cf4c848502a46b4959151b7972abb8c3389802708328e";
    let base = "https://isotrip.dev/0.2/a";
    let expected = trig(&format!(
        r#"@prefix v: <https://isotrip.dev/0.2/v#> .
        <{base}/1/{j}/view> {{
          <{base}/1/{j}> v:profile 1 ; v:media "application/json" ; v:bytes 2 ; v:sha256 "{j}" ; v:root <{base}/1/{j}/j/0> .
          <{base}/1/{j}/j/0> v:kind "number" ; v:value "-0" .
        }}
        <{base}/2/{b}/view> {{
          <{base}/2/{b}> v:profile 4 ; v:media "application/json" ; v:bytes 175 ; v:sha256 "{b}" ;
           v:binds <{base}/1/{j}> ; v:mapping <https://isotrip.dev/0.2/gpd-2007-v1> ;
           v:sourceProfile 1 ; v:schemaHash "{pin}" ; v:schema '[ "integer" ]' .
        }}"#
    ));
    let json = |s: &[u8]| asset(1, "application/json", s);
    let bind = |s: &str| asset(4, "application/json", s.as_bytes());
    let assets = vec![json(b"-0"), bind(&binding)];
    let options = crate::UnitOptions {
        expected: &[(1, pin)],
        tree: Some(isotrip_tree::installed()),
        matrix: Some(isotrip_matrix::installed()),
        ..LIMITS.input.into()
    };
    let unit = Unit::lift(expected, assets.clone(), options, &stop).expect("exact graph");
    assert!(unit.typed(2).is_none());
    assert_eq!(unit.typed(1).expect("bound").declaration().text(), schema);
    let empty = trig("{}");
    assert!(matches!(
        Unit::validate(&empty, &[bind(&binding)], LIMITS.input, &stop),
        Err(UnitError::Typed(Error::Schema(_)))
    ));
    for bad in [
        vec![json(b"0"), bind(&binding)],
        vec![json(b"-0"), bind(&binding), bind(&binding)],
        vec![json(b"-0"), bind(&binding.replace(pin, j))],
        vec![asset(2, "text/csv", b"-0"), bind(&binding)],
    ] {
        assert!(matches!(
            Unit::validate(
                &empty,
                &bad,
                UnitOptions {
                    expected: &[],
                    ..options
                },
                &stop
            ),
            Err(UnitError::Typed(Error::Bind(_)))
        ));
    }
    for expected in [&[(1, pin), (1, pin)][..], &[(2, pin)], &[(1, j)]] {
        assert!(matches!(
            Unit::validate(
                &empty,
                &assets,
                crate::UnitOptions {
                    expected,
                    ..options
                },
                &stop
            ),
            Err(UnitError::Typed(Error::Bind(_)))
        ));
    }
}

/// The supplied rules decide the profile, the media type, the reading and the
/// mark of each asset, and a binding reads its source by content.
#[test]
fn supplied_asset_rules_decide_what_a_unit_admits_and_reads() {
    use isotrip_format::{AssetContent, AssetRule};
    let stop = Cancellation::default();
    let empty = trig("{}");
    let lines = Framing::shipped(&[]);
    let installed = options(&lines);
    let mut rules = AssetRule::installed().to_vec();
    for rule in &mut rules {
        match rule.content {
            AssetContent::Lines => rule.mark = false,
            AssetContent::Values => {
                rule.content = AssetContent::Rows;
                rule.media = Some(vec!["text/csv".into()]);
            }
            AssetContent::Rows => rule.content = AssetContent::Opaque,
            _ => {}
        }
        rule.mark |= rule.content == AssetContent::Opaque;
    }
    let supplied = UnitOptions {
        profiles: &rules.into(),
        ..installed
    };
    let refused = |assets: &[Asset], options| Unit::validate(&empty, assets, options, &stop);
    let marked = [asset(3, "text/plain", b"\xef\xbb\xbfa\n")];
    refused(&marked, installed).expect("installed mark");
    assert!(matches!(
        refused(&marked, supplied),
        Err(UnitError::Profile { key: 1, .. })
    ));
    let unread = [asset(2, "text/csv", b"\xff")];
    assert!(matches!(
        refused(&unread, installed),
        Err(UnitError::Utf8 { key: 1, .. })
    ));
    refused(&unread, supplied).expect("opaque source");

    let mut budget = LIMITS.input.start(&stop);
    let mut engine = crate::gpd::Engine::new(&mut budget, crate::gpd::Bounds::default());
    let schema = r#"["sequence",["record",["n","!",["integer"]]]]"#;
    let mut bound = |profile, media, source: &[u8]| {
        let binding = engine.write_binding(1, profile, source, schema);
        let binding = binding.expect("binding");
        [
            asset(profile, media, source),
            asset(4, "application/json", binding.as_bytes()),
        ]
    };
    let rows = bound(1, "text/csv", b"7");
    assert!(matches!(
        refused(&rows, installed),
        Err(UnitError::Profile { key: 1, .. })
    ));
    refused(&rows, supplied).expect("rows under the first profile");
    let opaque = bound(2, "text/csv", b"7");
    refused(&opaque, installed).expect("installed rows");
    assert!(matches!(
        refused(&opaque, supplied),
        Err(UnitError::Typed(crate::gpd::Error::Bind(_)))
    ));
}

/// A tree of values is read by the rule that admits it under any profile octet,
/// so its statements follow the rule and not the number.
#[test]
fn a_values_asset_is_read_by_its_rule_under_any_profile_octet() {
    use isotrip_format::{AssetContent, AssetRule};
    let stop = Cancellation::default();
    let lines = Framing::shipped(&[]);
    let installed = options(&lines);
    let assets = [asset(6, "application/json", b"[1]")];
    let rule = |content| -> Arc<[AssetRule]> {
        vec![AssetRule {
            profile: 6,
            media: Some(vec!["application/json".into()]),
            content,
            mark: true,
        }]
        .into()
    };
    let (values, opaque) = (rule(AssetContent::Values), rule(AssetContent::Opaque));
    let refused = Unit::validate(&trig("{}"), &assets, installed, &stop);
    assert!(matches!(refused, Err(UnitError::Profile { key: 1, .. })));
    let read = |rules| {
        Unit::attach(
            trig("{}"),
            assets.to_vec(),
            UnitOptions {
                profiles: rules,
                ..installed
            },
            &stop,
        )
        .expect("admitted")
    };
    let tree = read(&values);
    let octets = read(&opaque);
    assert_ne!(
        tree.expanded().rdf_row_count(),
        octets.expanded().rdf_row_count()
    );
}

#[test]
fn csv_to_typed_to_json_recovers_the_declared_value() {
    let schema =
        r#"["sequence",["record",["n","!",["scaled","2","-120","120"]],["s","!",["text"]]]]"#;
    let csv = b"\"+01.200\",\n-0,zero";
    let stop = Cancellation::default();
    let mut budget = LIMITS.input.start(&stop);
    let mut engine = crate::gpd::Engine::new(&mut budget, crate::gpd::Bounds::default());
    let binding = engine.write_binding(1, 2, csv, schema).expect("binding");
    let unit = attach(
        "{}",
        vec![
            asset(2, "text/csv", csv),
            asset(4, "application/json", binding.as_bytes()),
        ],
    );
    let view = engine
        .write_view(unit.typed(1).expect("value"))
        .expect("view");
    let inverse = Unit::from_typed(
        view.as_bytes(),
        UnitOptions {
            tree: Some(isotrip_tree::installed()),
            matrix: Some(isotrip_matrix::installed()),
            ..LIMITS.input.into()
        },
        &stop,
    )
    .expect("inverse");
    assert_eq!(inverse.typed(1), unit.typed(1));
    assert_eq!(
        inverse.assets()[0],
        asset(
            1,
            "application/json",
            br#"[{"n":1.20,"s":""},{"n":0.00,"s":"zero"}]"#
        )
    );
    assert_eq!(inverse.assets()[1].profile, 4);
}
