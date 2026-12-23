// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::*;
use isotrip_rdf::Syntax;
use isotrip_value::Model;

#[test]
fn losses_survive_stack_and_recovery() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let from = Format::Rdf(Syntax::TriG).into();
    let to = "csv.gz.gz".parse()?;
    let bytes = br#"<urn:empty> {} <urn:g> { _:a <urn:p> "one, two"@en . _:a <urn:q> 1 . }"#;
    let mut result = engine.convert(&from, bytes, &to, Preset::Sidecar)?;
    let projection = &result.ledger.steps[1];
    assert!(projection.returned.is_empty());
    for code in [report::LANGUAGE, report::DATATYPE, report::EMPTY] {
        assert!(
            projection
                .realized
                .entries()
                .iter()
                .any(|e| e.code == code.0)
        );
    }
    assert_eq!(result.ledger.steps.len(), 4);
    assert!(result.ledger.json()?.contains("\"intentional\": true"));
    assert!(engine.convert(&from, bytes, &to, Preset::Strict).is_err());
    let restored = engine.recover(&result, &to)?;
    assert_eq!(restored.explicit().named_graphs().count(), 2);
    let json = engine.export(&restored, &Format::Json.into(), Preset::Useful)?;
    assert!(std::str::from_utf8(&json.primary)?.contains("one, two"));
    assert!(json.witness.is_none());
    let original = result.ledger.clone();
    result.ledger.steps[0].primary.clear();
    assert!(engine.recover(&result, &to).is_err());
    result.ledger = original;
    result.primary.push(0);
    assert!(engine.recover(&result, &to).is_err());
    Ok(())
}

#[derive(Model, Debug)]
struct Item {
    title: String,
}

#[test]
fn csv_overlay_preserves_reifier_evidence_and_replays_the_assertion_union() -> Result<()> {
    use purrdf_core::{RdfDatasetBuilder, vocab::rdf};
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let csv = engine.read(Format::Csv, b"a,b\r\n1,2\r\n")?;
    let target = Format::Json.into();
    for duplicate in [false, true] {
        let mut builder = RdfDatasetBuilder::new();
        let subject = builder.intern_iri("urn:row")?;
        let predicate = builder.intern_iri("urn:predicate")?;
        let triple = builder.intern_triple(subject, predicate, subject)?;
        let reifier = builder.intern_iri("urn:reifier")?;
        builder.push_reifier_in_graph(reifier, triple, None)?;
        if duplicate {
            let role = builder.intern_iri(rdf::REIFIES)?;
            builder.push_quad(reifier, role, triple, None)?;
        }
        let unit = Unit::attach(
            builder.freeze()?,
            csv.assets().to_vec(),
            portable_limits().2.unit,
            &stop,
        )?;
        let product = engine.export(&unit, &target, Preset::Sidecar)?;
        assert_eq!(
            product.ledger.steps()[0]
                .realized
                .entries()
                .iter()
                .filter(|e| e.code == report::TRIPLE.0)
                .count(),
            1
        );
        let recovered = engine.recover(&product, &target)?;
        assert_eq!(recovered.explicit().rdf_row_count(), 1);
    }
    Ok(())
}

#[test]
fn documents_reopen_after_wire_transfer() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    for (format, source) in [
        (Format::Json, "{\"x\":2,\"x\":1}"),
        (Format::Toml, "key = 1\n"),
        (Format::Yaml, "x: 2\n"),
        (Format::Markdown, "# Title\n\nSome text.\n"),
        (Format::Org, "* Title\nText\n"),
        (Format::Mime, "Subject: test\r\n\r\nHello\r\n"),
        (Format::Csv, "a,b\r\n1,2\r\n"),
    ] {
        let bytes = engine.archive(&engine.read(format, source.as_bytes())?)?;
        let output = engine.convert(&Format::Itp.into(), &bytes, &format.into(), Preset::Strict)?;
        assert_eq!(output.primary, source.as_bytes());
        assert_eq!(output.ledger.count(), 0);
    }
    for format in [Format::Json, Format::Toml, Format::Yaml] {
        let unit = engine.value(
            format,
            &Item {
                title: "Title".to_owned(),
            },
        )?;
        let output = engine.export(&unit, &format.into(), Preset::Strict)?;
        assert!(std::str::from_utf8(&output.primary)?.contains("Title"));
    }
    Ok(())
}

#[test]
fn mapped_names_follow_transitive_property_declarations() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let syntax = Format::Rdf(Syntax::Turtle);
    let schema = engine.read(
        syntax,
        b"@prefix r: <http://www.w3.org/2000/01/rdf-schema#> .
          <urn:p> r:subPropertyOf <urn:q> .
          <urn:q> r:subPropertyOf <urn:label> .",
    )?;
    let unit = engine.read(syntax, br#"<urn:s> <urn:p> "Title" ."#)?;
    let fields = [Field {
        name: "label".into(),
        property: "urn:label".into(),
    }];
    let result = engine.mapped(
        &unit,
        schema.explicit(),
        &fields,
        &Format::Csv.into(),
        Preset::Sidecar,
    )?;
    engine.recover_mapped(&result, schema.explicit(), &fields, &Format::Csv.into())?;
    assert_eq!(result.primary, b"label\r\nTitle\r\n");
    Ok(())
}

#[test]
fn rust_values_retain_fields_through_json_and_itp() -> Result<()> {
    let stop = Cancellation::default();
    let engine = Engine::new(&stop);
    let unit = engine.value(
        Format::Json,
        &vec![Item {
            title: "a,b".to_owned(),
        }],
    )?;
    let archived = engine.archive(&unit)?;
    let output = engine.convert(
        &Format::Itp.into(),
        &archived,
        &Format::Csv.into(),
        Preset::Useful,
    )?;
    let direct = engine.convert_value(
        &vec![Item {
            title: "a,b".to_owned(),
        }],
        &Format::Csv.into(),
        Preset::Useful,
    )?;
    assert_eq!(direct.primary, output.primary);
    assert_eq!(output.primary, b"title\r\n\"a,b\"\r\n");
    assert!(output.ledger.count() > 0);
    Ok(())
}
