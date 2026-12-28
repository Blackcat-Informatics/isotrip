// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A source cover must preserve the bytes and agree with the document structure.

use isotrip::convert::{Error, Preset, Refusal, Unit, portable_limits};
use isotrip::{
    Cancellation, engine,
    format::{Amounts, Code, Quantity},
};
use purrdf_core::TermRef;
use std::sync::Arc;
use thin_rust_sha2::Sha256;
use {
    isotrip_columnar as _, isotrip_convert as _, isotrip_exchange as _, isotrip_format as _,
    isotrip_model as _, isotrip_octets as _, isotrip_profile as _, isotrip_rdf as _,
    isotrip_wire as _, purrdf_lex as _, thin_rust_alloc_probe as _,
};

/// Return the subject and lexical form of each matching statement.
fn literals<'a>(unit: &'a Unit, predicate: &str) -> Vec<(&'a str, &'a str)> {
    let data = unit.explicit();
    data.quads()
        .filter(|q| data.resolve(q.p) == TermRef::Iri(predicate))
        .filter_map(|q| match (data.resolve(q.s), data.resolve(q.o)) {
            (TermRef::Iri(subject), TermRef::Literal { lexical, .. }) => Some((subject, lexical)),
            _ => None,
        })
        .collect()
}

fn linked(unit: &Unit, subject: &str, predicate: &str, object: &str) -> bool {
    let data = unit.explicit();
    data.quads().any(|q| {
        data.resolve(q.s) == TermRef::Iri(subject)
            && data.resolve(q.p) == TermRef::Iri(predicate)
            && data.resolve(q.o) == TermRef::Iri(object)
    })
}

#[test]
fn mime_recovers_opaque_bytes_and_identifies_only_the_decoded_part() -> Result<(), Error> {
    // The binary bytes also break the enclosing part's default 7bit encoding.
    let source = include_bytes!("parts.eml");
    let stop = Cancellation::default();
    let engine = engine(&stop, Amounts::PORTABLE);
    let message = engine.endpoint("eml")?;
    let trig = engine.endpoint("trig")?;
    let error = engine
        .convert(&message, source, &trig, Preset::Strict)
        .expect_err("TriG drops the original message");
    let refusal = error.downcast::<Refusal>()?;
    assert_eq!(refusal.code, "E_LOSS");
    assert_eq!(refusal.loss, "source-cover-omitted");
    assert_eq!(refusal.occurrence, "asset 1");

    let product = engine.convert(&message, source, &trig, Preset::Sidecar)?;
    let mut smaller = Amounts::PORTABLE;
    smaller.set(Quantity::Values, 2);
    let constrained = isotrip::engine(&stop, smaller);
    let refused = constrained
        .recover(&product, &trig)
        .expect_err("three parts");
    assert_eq!(refused.downcast_ref::<Code>(), Some(&Code::Limit));
    let installed = isotrip_parts::installed();
    let mut spec = isotrip_format::definition(installed.alias()).ok_or("part definition")?;
    spec.id = "urn:alternative:parts".into();
    let isotrip_format::Storage::Parts(controls) = &mut spec.storage else {
        return Err("expected part controls".into());
    };
    controls.write.clear();
    let other = isotrip_parts::Binding::compile(
        &isotrip_parts::registry(),
        installed.alias().clone(),
        Arc::new(spec),
        Amounts::PORTABLE,
    )?;
    let changed = isotrip::convert::Engine::new(&stop)
        .with_physical(isotrip::convert::Physical::new(Amounts::PORTABLE).parts(vec![other]));
    let checked = changed.read(message.format.clone(), source)?;
    let write = changed
        .export(&checked, &message, Preset::Strict)
        .expect_err("read only");
    assert_eq!(write.downcast_ref::<Code>(), Some(&Code::Capability));
    let refused = changed
        .recover(&product, &trig)
        .expect_err("another definition");
    assert_eq!(refused.downcast_ref::<Code>(), Some(&Code::Bind));
    let unit = engine.recover(&product, &trig)?;
    let absent = isotrip::convert::Engine::new(&stop)
        .with_physical(isotrip::convert::Physical::new(Amounts::PORTABLE));
    let direct = engine.read(message.format.clone(), source)?;
    for exported in [
        engine.export(&direct, &trig, Preset::Sidecar)?,
        engine.export(&unit, &trig, Preset::Archive)?,
    ] {
        let refused = changed.recover(&exported, &trig).expect_err("changed pin");
        assert_eq!(refused.downcast_ref::<Code>(), Some(&Code::Bind));
        let refused = absent.recover(&exported, &trig).expect_err("no reader");
        assert_eq!(refused.downcast_ref::<Code>(), Some(&Code::Capability));
        engine.recover(&exported, &trig)?;
    }
    let encodings = literals(&unit, "https://w3id.org/purrdf/mime#transferEncoding");
    let digests = literals(&unit, "https://w3id.org/purrdf/mime#decodedDigest");
    let [(part, digest)] = digests.as_slice() else {
        return Err("expected a digest for the base64 part alone".into());
    };
    assert_eq!(*digest, thin_rust_hex::encode(&Sha256::digest(b"a")));
    assert!(encodings.contains(&(*part, "base64")));
    let (unknown, _) = encodings
        .iter()
        .find(|&&(_, value)| value == "unknown")
        .ok_or("missing opaque part")?;
    assert_ne!(part, unknown);
    let kinds = literals(&unit, "https://w3id.org/purrdf/mime#kind");
    assert!(kinds.iter().any(|&(id, kind)| {
        kind == "invalidTransferEncoding"
            && linked(&unit, id, "https://w3id.org/purrdf/mime#part", unknown)
    }));
    let recovered = engine.export(&unit, &engine.endpoint("mime")?, Preset::Strict)?;
    assert_eq!(recovered.primary, source);
    Ok(())
}

#[test]
fn markdown_and_org_need_distinct_covers_for_identical_bytes() -> Result<(), Error> {
    let source = b"# Heading\r\n\r\n* TODO Take note\n* LATER Read more\r\n";
    let stop = Cancellation::default();
    let engine = engine(&stop, Amounts::PORTABLE);
    let markdown = engine.read(engine.endpoint("md")?.format, source)?;
    let org = engine.read(engine.endpoint("org")?.format, source)?;
    let titles = literals(&markdown, "https://w3id.org/purrdf/markdown#title");
    assert!(matches!(titles.as_slice(), [(_, "Heading")]));
    let values = literals(&org, "urn:isotrip:org#value");
    for (class, value) in [
        ("urn:isotrip:org#Todo", "TODO"),
        ("urn:isotrip:org#Title", "Take note"),
        ("urn:isotrip:org#Title", "LATER Read more"),
    ] {
        assert!(
            values.iter().any(|&(id, text)| {
                text == value
                    && linked(
                        &org,
                        id,
                        "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
                        class,
                    )
            }),
            "missing {class} for {value}"
        );
    }

    for (name, matching, other) in [("markdown", &markdown, &org), ("org", &org, &markdown)] {
        let target = engine.endpoint(name)?;
        assert_eq!(
            engine.export(matching, &target, Preset::Strict)?.primary,
            source
        );
        // Keep the right media type and bytes but exchange the explicit datasets.
        let mixed = Unit::attach(
            Arc::clone(other.explicit()),
            matching.assets().to_vec(),
            portable_limits().2.unit,
            &stop,
        )?;
        let error = engine
            .export(&mixed, &target, Preset::Strict)
            .expect_err("the source describes a different document");
        assert!(error.to_string().contains("source cover"), "{error}");
    }
    Ok(())
}

#[test]
fn recovery_binds_documents_to_their_declaration_but_not_receiver_ceilings() -> Result<(), Error> {
    use isotrip_tree::documents::{Binding, portable};

    let stop = Cancellation::default();
    let full = engine(&stop, Amounts::PORTABLE);
    let trig = full.endpoint("trig")?;
    for (name, bytes) in [
        ("toml", &include_bytes!("assignments.toml")[..]),
        ("yml", &include_bytes!("stream.yaml")[..]),
    ] {
        let endpoint = full.endpoint(name)?;
        let product = full.convert(&endpoint, bytes, &trig, Preset::Sidecar)?;
        let mut limits = Amounts::PORTABLE;
        limits.set(Quantity::Input, bytes.len());
        let limited = engine(&stop, limits);
        let under_limit = limited.read(endpoint.format.clone(), bytes)?;
        assert_eq!(
            full.export(&under_limit, &endpoint, Preset::Strict)?
                .primary,
            bytes
        );

        let installed = portable()
            .iter()
            .find(|b| b.alias().recognizes(name))
            .ok_or("missing reader")?;
        let mut spec =
            isotrip_format::definition(installed.alias()).ok_or("missing declaration")?;
        spec.id = "urn:alternative:declaration".into();
        let other = Binding::compile(
            &isotrip_tree::registry(),
            installed.alias().clone(),
            Arc::new(spec),
            Amounts::PORTABLE,
        )?;
        let changed = isotrip::convert::Engine::new(&stop).with_physical(
            isotrip::convert::Physical::new(Amounts::PORTABLE).document_trees(vec![other]),
        );
        let err = changed.recover(&product, &trig).expect_err("changed pin");
        assert_eq!(err.downcast_ref::<Code>(), Some(&Code::Bind));
        let recovered = full.recover(&product, &trig)?;
        let restored = full.export(&recovered, &endpoint, Preset::Strict)?;
        assert_eq!(restored.primary, bytes);
    }
    Ok(())
}
