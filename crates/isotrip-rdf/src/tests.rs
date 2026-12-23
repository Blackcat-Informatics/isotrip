// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Native adapter boundary and independently reproducible §N.3 witnesses.

use isotrip_model::datasets_equal;

use super::*;

const MODEL: Limits = Limits {
    items: 512,
    bytes: 16_384,
};
const LIMITS: RdfLimits = RdfLimits {
    input: 8192,
    output: 8192,
    parser_memory: 2_097_152,
    parser_work: 1_000_000,
    model: MODEL,
    comparison: ComparisonLimits {
        input: MODEL,
        label_bytes: 65_536,
        credit: 1_000_000,
    },
};

fn source(syntax: Syntax, text: &str) -> Source<'_> {
    Source {
        syntax,
        bytes: text.as_bytes(),
        base: None,
    }
}

macro_rules! witness {
    ($syntax:ident,$suffix:literal) => {
        (
            Syntax::$syntax,
            include_str!(concat!("../../../vectors/rdf/1.0.0/source.", $suffix)),
            include_str!(concat!("../../../vectors/rdf/1.0.0/target.", $suffix)),
        )
    };
}

#[test]
fn independent_native_documents_preserve_direction_and_quoted_graph_scope() {
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    for (syntax, input, output) in [
        witness!(Turtle, "ttl"),
        witness!(TriG, "trig"),
        witness!(NTriples, "nt"),
        witness!(NQuads, "nq"),
    ] {
        let data = adapter
            .read(source(syntax, input))
            .expect("independent input");
        let emitted = adapter.write(&data, syntax).expect("staged output");
        // Pin only the actual artifacts exercised by the separate native reader.
        assert_eq!(str::from_utf8(&emitted).expect("text"), output);
        let invalid = input.replace("--rtl", "--down");
        assert!(adapter.read(source(syntax, &invalid)).is_err());
        let changed = output.replace("--rtl", "--ltr");
        let different = adapter.read(source(syntax, &changed)).expect("valid edit");
        assert!(!datasets_equal(&data, &different, LIMITS.comparison, &stop).expect("verdict"));
        let short = Adapter {
            limits: RdfLimits {
                output: emitted.len() - 1,
                ..LIMITS
            },
            stop: &stop,
        };
        assert!(matches!(
            short.write(&data, syntax),
            Err(Error::Interrupted(Interrupt::Bytes))
        ));
    }
}

#[test]
fn named_graph_and_empty_graph_require_different_target_capabilities() {
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    let input = source(
        Syntax::TriG,
        "_:a {} _:b { _:a <urn:p> <<( _:b <urn:q> _:a )>> . }",
    );
    let data = adapter.read(input).expect("two named graphs");
    assert_eq!(data.named_graphs().count(), 2);
    adapter
        .write(&data, Syntax::TriG)
        .expect("empty declaration retained");
    for target in [Syntax::Turtle, Syntax::NTriples] {
        assert!(matches!(
            adapter.write(&data, target),
            Err(Error::Graphs {
                feature: "named-graph",
                count: 2
            })
        ));
    }
    assert!(matches!(
        adapter.write(&data, Syntax::NQuads),
        Err(Error::Graphs {
            feature: "empty-named-graph",
            count: 1
        })
    ));
    let occupied = source(
        Syntax::TriG,
        r#"
        _:a { _:a <urn:p> <<( _:b <urn:q> <<( _:a <urn:p> "007"^^<urn:type> )>> )>> . }
        _:b { _:a <urn:p> "7"^^<urn:type> . }
    "#,
    );
    let result = adapter
        .transcode(occupied, Syntax::NQuads)
        .expect("shared blanks across graphs");
    assert_eq!(
        result.exclusions,
        [Exclusion::SourceBytes(occupied.bytes.len())]
    );
    let restored = adapter
        .transcode(
            Source {
                syntax: Syntax::NQuads,
                bytes: &result.value,
                base: None,
            },
            Syntax::TriG,
        )
        .expect("reopen returned document");
    let original = adapter.read(occupied).expect("original");
    let final_data = adapter
        .read(Source {
            syntax: Syntax::TriG,
            bytes: &restored.value,
            base: None,
        })
        .expect("final");
    assert!(datasets_equal(&original, &final_data, LIMITS.comparison, &stop).expect("verdict"));
}

#[test]
fn opaque_capture_preserves_exact_source_and_view_exclusions() {
    let stop = Cancellation::default();
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    let mut doc = source(Syntax::Turtle, "# spelling\r\n<s> <urn:p> \"dog\"@EN .\r\n");
    assert!(adapter.read(doc).is_err());
    doc.base = Some("relative");
    assert!(matches!(adapter.read(doc), Err(Error::Base(_))));
    doc.base = Some("https://example.org/");
    assert!(matches!(
        adapter.import(doc, Some("text/turtle; charset=utf8")),
        Err(Error::Unit(UnitError::Profile { .. }))
    ));
    let plain = adapter.import(doc, None).expect("import");
    assert_eq!(plain.exclusions, [Exclusion::SourceBytes(doc.bytes.len())]);
    assert_eq!(plain.value.assets(), []);
    let captured = adapter.import(doc, Some("text/turtle")).expect("capture");
    assert_eq!(captured.exclusions, [] as [Exclusion; 0]);
    let asset = captured.value.asset(1).expect("one source");
    assert_eq!(
        (asset.profile, asset.media.as_str(), asset.source.as_slice()),
        (0, "text/turtle", doc.bytes)
    );
    let explicit = adapter
        .export(&captured.value, View::Explicit, Syntax::NTriples)
        .expect("overlay");
    assert_eq!(
        explicit.exclusions,
        [Exclusion::View(View::Expanded), Exclusion::Assets(1)]
    );
    assert_eq!(
        explicit.value,
        b"<https://example.org/s> <urn:p> \"dog\"@en .\n"
    );
    let expanded = adapter
        .export(&captured.value, View::Expanded, Syntax::NQuads)
        .expect("generated graph");
    assert_eq!(
        expanded.exclusions,
        [Exclusion::View(View::Explicit), Exclusion::Assets(1)]
    );
    assert!(matches!(
        adapter.export(&captured.value, View::Expanded, Syntax::Turtle),
        Err(Error::Graphs { .. })
    ));
    for syntax in [Syntax::NTriples, Syntax::NQuads] {
        let line = Source {
            syntax,
            base: doc.base,
            bytes: b"<s> <urn:p> <urn:o> .",
        };
        assert!(matches!(adapter.read(line), Err(Error::Syntax(_))));
        adapter
            .read(Source {
                bytes: b"<urn:s> <urn:p> <urn:o> .",
                ..line
            })
            .expect("absolute despite caller base");
    }
}

#[test]
fn stop_limits_and_bad_terms_refuse_the_whole_document() {
    let stop = Cancellation::default();
    let input = source(Syntax::TriG, r#"<urn:s> <urn:p> "cat"@fr ."#);
    let parse = |limits| {
        Adapter {
            limits,
            stop: &stop,
        }
        .read(input)
    };
    assert!(matches!(
        parse(RdfLimits { input: 3, ..LIMITS }),
        Err(Error::Interrupted(Interrupt::Bytes))
    ));
    assert!(matches!(
        parse(RdfLimits {
            parser_memory: 1,
            ..LIMITS
        }),
        Err(Error::Storage(_))
    ));
    assert!(matches!(
        parse(RdfLimits {
            parser_work: 0,
            ..LIMITS
        }),
        Err(Error::Interrupted(Interrupt::Items))
    ));
    assert!(matches!(
        parse(RdfLimits {
            model: Limits { items: 1, ..MODEL },
            ..LIMITS
        }),
        Err(Error::Interrupted(Interrupt::Items))
    ));
    let adapter = Adapter {
        limits: LIMITS,
        stop: &stop,
    };
    assert!(matches!(
        adapter.read(Source {
            bytes: &[0xff],
            ..input
        }),
        Err(Error::Utf8(_))
    ));
    assert!(
        adapter
            .read(source(Syntax::TriG, r#"<urn:s> <urn:p> "cat"@fr-a ."#))
            .is_err()
    );
    let data = parse(LIMITS).expect("within budget");
    stop.cancel();
    assert!(matches!(
        parse(LIMITS),
        Err(Error::Interrupted(Interrupt::Cancelled))
    ));
    assert!(matches!(
        adapter.write(&data, Syntax::Turtle),
        Err(Error::Interrupted(Interrupt::Cancelled))
    ));
}
