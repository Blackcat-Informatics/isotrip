// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::*;

const LIMITS: Limits = Limits {
    items: 10_000,
    bytes: 100_000,
};

#[test]
fn portable_mappings_and_checked_inverses() -> Result<()> {
    let stop = Cancellation::default();
    for line in include_str!("../../../vectors/gpd/1.0.0.tsv").lines() {
        let [case, term, schema, native, tree, inverse]: [&str; 6] = line
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_fields| Error::Schema("expected six columns"))?;
        let mut budget = LIMITS.start(&stop);
        let mut engine = Engine::new(&mut budget, Bounds::default());
        let result = engine.from_json(schema, native.as_bytes());
        if tree == "E_SCHEMA" {
            assert!(
                matches!(result, Err(Error::Schema(_))),
                "{case}: {result:?}"
            );
            continue;
        }
        let domain = engine.declare(schema)?;
        let mapping = domain
            .root
            .mapping()
            .ok_or(Error::Schema("missing math term"))?;
        let stem = term
            .strip_suffix("Domain")
            .or_else(|| term.strip_suffix("Constructor"))
            .ok_or(Error::Schema("missing math term"))?;
        let base = "https://blackcatinformatics.ca/math/";
        assert_eq!(mapping.domain, format!("{base}{term}"));
        assert_eq!(mapping.inward, format!("{base}{stem}InwardMap"));
        assert_eq!(mapping.outward, format!("{base}{stem}OutwardMap"));
        if tree == "E_TYPE" {
            assert!(matches!(result, Err(Error::Type(_))), "{case}: {result:?}");
            continue;
        }
        let typed = result?;
        let view = engine.write_view(&typed)?;
        assert!(view.ends_with(&format!(",{tree}]")), "{case}: {view}");
        assert_eq!(
            typed,
            engine.read_view(view.as_bytes(), Some(&domain.pin()))?
        );
        assert_eq!(typed, engine.inward(schema, typed.outward())?);
        assert_eq!(engine.representative(&typed)?, inverse, "{case}");
    }
    Ok(())
}

/// The registered mapping has no type of milliseconds, so a schema text never
/// declares one, and an embedded type expression does.
#[test]
fn only_an_embedded_expression_declares_an_instant() -> Result<()> {
    let stop = Cancellation::default();
    let mut budget = LIMITS.start(&stop);
    let mut engine = Engine::new(&mut budget, Bounds::default());
    let expression = Json::Array(vec![Json::from("instant")]);
    assert_eq!(engine.domain_from_json(&expression)?, Domain::Instant);
    for schema in [
        r#"["instant"]"#,
        r#"["sequence",["record",["at","!",["nullable",["instant"]]]]]"#,
    ] {
        assert!(matches!(engine.declare(schema), Err(Error::Schema(_))));
    }
    Ok(())
}

#[test]
fn pins_canonical_trees_and_exact_rescaling() -> Result<()> {
    let stop = Cancellation::default();
    let mut budget = LIMITS.start(&stop);
    let mut engine = Engine::new(&mut budget, Bounds::default());
    let fraction = engine.from_json(r#"["rational"]"#, br#""1/2""#)?;
    let view = engine.write_view(&fraction)?;
    assert!(matches!(
        engine.read_view(view.as_bytes(), Some("wrong")),
        Err(Error::Bind(_))
    ));
    assert!(matches!(
        engine.read_view(view.replace("1/2", "2/4").as_bytes(), None),
        Err(Error::Type(_))
    ));
    let half = engine.inward(r#"["scaled","1","0","5"]"#, fraction.outward())?;
    assert_ne!(half, fraction);
    assert_eq!(half.outward(), fraction.outward());
    let other = engine.inward(r#"[ "rational" ]"#, fraction.outward())?;
    assert_ne!(fraction, other);
    assert!(matches!(
        engine.inward(r#"["integer"]"#, fraction.outward()),
        Err(Error::Type(_))
    ));
    let Value::Number(q) = fraction.outward() else {
        return Err(Error::Type("expected fraction"));
    };
    let sum = q + q;
    assert!(q < &sum);
    assert!(matches!(
        engine.inward(half.declaration().text(), &Value::Number(sum)),
        Err(Error::Type(_))
    ));
    Ok(())
}

#[test]
fn cardinality_includes_absence_null_and_discriminants() -> Result<()> {
    let stop = Cancellation::default();
    let mut budget = LIMITS.start(&stop);
    let mut engine = Engine::new(&mut budget, Bounds::default());
    let schema = engine.declare(r#"["record",["x","?",["nullable",["boolean"]]],["y","!",["choice",["a",["enum","X"]],["b",["range","-1","1"]]]]]"#)?;
    for (path, count) in [(&[][..], 16), (&[0][..], 3), (&[1, 1][..], 3)] {
        assert_eq!(
            engine.cardinality(&schema, path)?,
            Cardinality::Finite(Integer::from(count))
        );
    }
    assert!(schema.at(&[1, 2]).is_none());
    let utc = engine.declare(r#"["utc"]"#)?;
    assert_eq!(
        engine.cardinality(&utc, &[])?,
        Cardinality::Finite(Integer::from(315_537_897_600_u64))
    );
    let sequence = engine.declare(r#"["sequence",["boolean"]]"#)?;
    assert_eq!(engine.cardinality(&sequence, &[])?, Cardinality::Countable);
    Ok(())
}

#[test]
fn limits_apply_before_reduction_and_after_padding() -> Result<()> {
    let stop = Cancellation::default();
    let mut budget = LIMITS.start(&stop);
    let mut engine = Engine::new(
        &mut budget,
        Bounds {
            digits: 2,
            depth: 2,
        },
    );
    for (schema, native) in [
        (r#"["rational"]"#, r#""100/10""#),
        (r#"["rational"]"#, r#""0/001""#),
        (r#"["range","0","100"]"#, "0"),
        (r#"["scaled","2","0","99"]"#, "1"),
        (r#"["scaled","0","0","99"]"#, "0.00"),
        (r#"["sequence",["nullable",["text"]]]"#, "[]"),
    ] {
        assert!(
            matches!(
                engine.from_json(schema, native.as_bytes()),
                Err(Error::Limit(_))
            ),
            "{schema}"
        );
    }
    let mut separate = LIMITS.start(&stop);
    let wide =
        Engine::new(&mut separate, Bounds::default()).declare(r#"["range","1000","1000"]"#)?;
    assert!(matches!(
        engine.cardinality(&wide, &[]),
        Err(Error::Limit(_))
    ));
    let mixed = engine.declare(r#"["record",["x","!",["utc"]],["y","!",["text"]]]"#)?;
    assert_eq!(engine.cardinality(&mixed, &[])?, Cardinality::Countable);
    let mut small = Limits {
        items: 100,
        bytes: 11,
    }
    .start(&stop);
    assert!(matches!(
        Engine::new(&mut small, Bounds::default()).inward(
            r#"["integer"]"#,
            &Value::Number(Rational::from_integer(Integer::ONE))
        ),
        Err(Error::Interrupted(Interrupt::Bytes))
    ));
    let zero = engine.from_json(r#"["scaled","2","0","0"]"#, b"0")?;
    assert!(matches!(engine.representative(&zero), Err(Error::Limit(_))));
    let schema = engine.declare(r#"["range","0","99"]"#)?;
    assert!(matches!(
        engine.cardinality(&schema, &[]),
        Err(Error::Limit(_))
    ));
    stop.cancel();
    assert!(matches!(
        engine.declare("[]"),
        Err(Error::Interrupted(Interrupt::Cancelled))
    ));
    Ok(())
}

#[test]
fn empty_csv_still_requires_a_full_atomic_schema() -> Result<()> {
    let stop = Cancellation::default();
    let mut budget = LIMITS.start(&stop);
    let mut engine = Engine::new(&mut budget, Bounds::default());
    let table = r#"["sequence",["record",["n","!",["integer"]],["s","!",["text"]]]]"#;
    for schema in [
        table.replace('!', "?"),
        table.replace(r#"["integer"]"#, r#"["nullable",["integer"]]"#),
    ] {
        assert!(matches!(
            engine.from_cells(&schema, &[]),
            Err(Error::Schema(_))
        ));
    }
    assert_eq!(
        engine.from_cells(table, &[])?.outward(),
        &Value::Sequence(vec![])
    );
    for row in [
        vec!["1".into()],
        vec!["n".into(), "s".into()],
        vec![String::new(), String::new()],
    ] {
        assert!(matches!(
            engine.from_cells(table, &[row]),
            Err(Error::Type(_))
        ));
    }
    Ok(())
}

#[test]
fn octets_admit_one_spelling_of_each_byte_string() -> Result<()> {
    let stop = Cancellation::default();
    let mut budget = LIMITS.start(&stop);
    let mut engine = Engine::new(&mut budget, Bounds::default());
    let schema = r#"["octets"]"#;
    for text in ["", "/w==", "//8=", "////", "AAECAwQF"] {
        let native = format!("\"{text}\"");
        let typed = engine.from_json(schema, native.as_bytes())?;
        assert_eq!(engine.representative(&typed)?, native);
    }
    for (text, reason) in [
        ("/w= =", "noncanonical Base64"),
        (" ////", "noncanonical Base64"),
        ("/x==", "invalid Base64"),
        ("/w", "invalid Base64"),
        ("/w==////", "invalid Base64"),
        ("/w!=", "invalid Base64"),
        ("/w !", "invalid Base64"),
    ] {
        let refused = engine.from_json(schema, format!("\"{text}\"").as_bytes());
        assert!(
            matches!(&refused, Err(Error::Type(found)) if *found == reason),
            "{text}: {refused:?}"
        );
    }
    Ok(())
}

/// INVARIANT: an engine that charges its heap admits the storage of a type
/// before it builds the type, and the width of a type is that of its text.
#[test]
fn the_storage_of_a_type_is_admitted_before_it_is_built() -> Result<()> {
    let stop = Cancellation::default();
    let members: Vec<String> = (0..50)
        .map(|n| format!(r#"["m{n}\u0001","?",["sequence",["range","-7","{n}"]]]"#))
        .collect();
    let text = format!(r#"["record",{}]"#, members.join(","));
    let mut budget = LIMITS.start(&stop);
    let raw = Engine::new(&mut budget, Bounds::default()).parse(text.as_bytes(), None)?;
    let read = |bytes| {
        let mut budget = Limits { bytes, ..LIMITS }.start(&stop);
        let domain = Engine::new(&mut budget, Bounds::default())
            .holding()
            .domain_from_json(&raw)?;
        Ok((domain, bytes - budget.remaining().bytes))
    };
    let (domain, held) = read(LIMITS.bytes)?;
    assert!(held >= 50 * (size_of::<Field>() + size_of::<Domain>()));
    assert!(read(held).is_ok());
    assert!(matches!(
        read(held - 1),
        Err(Error::Interrupted(Interrupt::Bytes))
    ));
    assert_eq!(domain.width(), domain.expression().len());
    // A label has the spelling that the compact writer gives its text.
    let label: String = ('\0'..='\u{a0}')
        .chain("\u{2028}\u{1f600}".chars())
        .collect();
    let expected = json::write_compact(&Json::from(&*label));
    let domain = Domain::Enum(vec![label]);
    assert_eq!(domain.expression(), format!(r#"["enum",{expected}]"#));
    assert_eq!(domain.width(), domain.expression().len());
    Ok(())
}
