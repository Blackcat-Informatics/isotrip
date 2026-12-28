// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::*;
use crate::{Envelope, FrameLimits, Mode, decode};
use isotrip_model::{ComparisonLimits, datasets_equal};

const ALLOWANCE: Limits = Limits {
    items: 16_384,
    bytes: 131_072,
};
const LIMITS: BodyLimits = BodyLimits {
    fields: ALLOWANCE,
    expanded: ALLOWANCE,
    terms: 100,
    depth: 8,
    vector: 64,
    rows: 64,
    graphs: 16,
    memory: 1_048_576,
};

fn same(data: &RdfDataset, trig: &str) {
    let expected =
        purrdf_rdf::parse_dataset(trig.as_bytes(), "application/trig", None).expect("TriG");
    let bounds = ComparisonLimits {
        input: ALLOWANCE,
        label_bytes: 131_072,
        credit: 1_000_000,
    };
    assert!(
        datasets_equal(data, expected.as_ref(), bounds, &Cancellation::default())
            .expect("comparison")
    );
}

fn read_body(
    layout: RowLayout,
    body: &[u8],
    stop: &Cancellation,
) -> Result<Arc<RdfDataset>, Error> {
    match layout {
        RowLayout::Rows => decode_rows(body, 0, LIMITS, stop),
        RowLayout::Batch => RdfReader::new(LIMITS, stop)
            .append(RdfBody::Batch, body, 0)?
            .finish(),
    }
}

fn fixture(bytes: &[u8], stop: &Cancellation) -> (RowLayout, Vec<u8>) {
    let limits = FrameLimits {
        wire: ALLOWANCE,
        raw_record: 1024,
        raw_total: 1024,
        window: 1024,
        directory: 0,
        scratch: 1024,
    };
    let Envelope::Compact(payload) =
        decode(bytes, Mode::Compact, None, limits, stop).expect("wire")
    else {
        panic!("Compact")
    };
    let (&selector, body) = payload.split_first().expect("nonempty payload");
    assert!(selector <= 1);
    (
        if selector == 0 {
            RowLayout::Rows
        } else {
            RowLayout::Batch
        },
        body.to_vec(),
    )
}

#[test]
fn exact_one_quad_bodies_match_the_independent_kit() {
    let stop = Cancellation::default();
    for bytes in [
        &include_bytes!("../../../../reference/isotrip-0.3/wire-00-02/compact/one.itp")[..],
        include_bytes!("../../../../reference/isotrip-0.3/wire-00-02/compact/one-tag-1.itp"),
    ] {
        let (layout, body) = fixture(bytes, &stop);
        let data = read_body(layout, &body, &stop).expect("valid kit body");
        same(&data, r#"<urn:s> <urn:p> "cat" ."#);
        assert_eq!(
            encode_rows(&data, layout, LIMITS, &stop).expect("writer"),
            body
        );
    }
}

#[test]
fn language_tag_case_is_folded_before_encoding() {
    let stop = Cancellation::default();
    let body = |tag: &str| {
        let mut builder = RdfDatasetBuilder::new();
        let s = builder.intern_iri("urn:s").expect("subject");
        let p = builder.intern_iri("urn:p").expect("predicate");
        let o = builder
            .intern_literal(purrdf_core::RdfLiteral {
                lexical_form: "Tea".into(),
                datatype: None,
                language: Some(tag.into()),
                direction: None,
            })
            .expect("language literal");
        builder.push_quad(s, p, o, None).expect("one assertion");
        let data = builder.freeze().expect("valid dataset");
        assert!(matches!(
            data.resolve(o),
            TermRef::Literal {
                lexical: "Tea",
                language: Some("en-gb"),
                ..
            }
        ));
        encode_rows(&data, RowLayout::Rows, LIMITS, &stop).expect("language literal")
    };
    assert_eq!(body("en-GB"), body("en-gb"));
}

#[test]
fn both_layouts_preserve_nested_terms_empty_blank_graph_and_reifiers() {
    let stop = Cancellation::default();
    let expected = r#"@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
        @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
        _:b {} _:b <urn:p> "01"^^xsd:integer, 1 .
        <urn:g> {
            _:b <urn:p> "قطة"@ar--rtl .
            <urn:r> rdf:reifies <<( <urn:g> <urn:p> <<( _:b <urn:p> "قطة"@ar--rtl )>> )>> .
            <urn:r2> rdf:reifies <<( <urn:g> <urn:p> <<( _:b <urn:p> "قطة"@ar--rtl )>> )>> .
        }"#;
    let parsed =
        purrdf_rdf::parse_dataset(expected.as_bytes(), "application/trig", None).expect("fixture");
    for bytes in [
        &include_bytes!("../../../../reference/isotrip-0.3/wire-00-02/compact/rdf12-tag-0.itp")[..],
        include_bytes!("../../../../reference/isotrip-0.3/wire-00-02/compact/rdf12-tag-1.itp"),
    ] {
        let (layout, body) = fixture(bytes, &stop);
        let data = read_body(layout, &body, &stop).expect("kit body");
        same(&data, expected);
        let written = encode_rows(&parsed, layout, LIMITS, &stop).expect("write TriG");
        same(
            &read_body(layout, &written, &stop).expect("reopen"),
            expected,
        );
        let shallow = BodyLimits { depth: 1, ..LIMITS };
        assert_eq!(
            encode_rows(&parsed, layout, shallow, &stop)
                .expect_err("depth")
                .code,
            Code::Limit
        );
    }
}

#[test]
fn ordered_ids_survive_repetition_and_blank_scope_outlives_an_epoch() {
    let stop = Cancellation::default();
    let reader = RdfReader::new(LIMITS, &stop)
        .append(RdfBody::Prelude, b"\x02\x00\x05urn:p\x05\x05\x00", 0)
        .expect("same term, two IDs")
        .append(RdfBody::Dictionary, b"\x01\x01\x07", 15)
        .expect("blank")
        .append(RdfBody::Graphs, &[1, 3], 20)
        .expect("graph")
        .append(
            RdfBody::Batch,
            &[0, 0, 2, 1, 0, 0, 2, 3, 0, 0, 1, 2, 1, 3, 0],
            24,
        )
        .expect("duplicate rows")
        .reset();
    let data = reader
        .append(
            RdfBody::Batch,
            b"\x03\x01\x07\x00\x05urn:q\x07\x01x\x00\x01\x00\x01\x00\x01\x00\x02\x00\x03",
            45,
        )
        .expect("new IDs")
        .finish()
        .expect("complete");
    same(&data, r#"_:b <urn:p> _:b . _:b { _:b <urn:q> "x" . }"#);
    let stale = RdfReader::new(LIMITS, &stop)
        .append(RdfBody::Dictionary, &[1, 1, 7], 0)
        .expect("initial epoch")
        .reset()
        .append(RdfBody::Graphs, &[1, 1], 17)
        .expect_err("discarded ID");
    assert_eq!((stale.code, stale.offset), (Code::Reference, 18));
}

#[test]
fn prefix_cut_inside_utf8_and_signed_extremes_preserve_exact_spelling() {
    let stop = Cancellation::default();
    let mut body = b"\x05\x00\x06urn:\xc3\xa9\x05\x05\x01\xa8\x06".to_vec();
    body.extend([255; 9]);
    body.extend([1, 6, 254]);
    body.extend([255; 8]);
    body.extend([1, 2, 2, 1, b'?', 0, 3, 0, 1, 2, 3, 0, 1, 2, 4, 0, 1, 2, 5]);
    let data = decode_rows(&body, 0, LIMITS, &stop).expect("prefix and ZigZag");
    let expected = r#"<urn:é> <urn:è> -9223372036854775808, 9223372036854775807, "?"^^<urn:è> ."#;
    same(&data, expected);
    let written = encode_rows(&data, RowLayout::Rows, LIMITS, &stop).expect("encode");
    assert_eq!(written, body);
}

#[test]
fn even_unused_terms_and_empty_vectors_require_validation() {
    let stop = Cancellation::default();
    for (body, code) in [
        (&[1, 8][..], Code::Term),
        (b"\x01\x00\x01x", Code::Term),
        (b"\x01\x00\x01\xff", Code::Utf8),
        (&[1, 1, 0], Code::Term),
        (b"\x02\x00\x06urn:\xc3\xa9\x05\x05\x01z", Code::Utf8),
        (&[1, 2, 1, 0], Code::Reference),
        (&[1, 4, 2, 2, 2], Code::Reference),
        (&[1, 5, 1, 0], Code::Term),
        (b"\x01\x03\x02EN\x00\x00", Code::Term),
        (b"\x01\x03\x05en--x\x00\x00", Code::Term),
        (b"\x01\x03\x02en\x03\x00", Code::Term),
        (&[2, 1, 1, 4, 1, 1, 1], Code::Term),
        (&[0, 1], Code::Trailing),
    ] {
        let err = RdfReader::new(LIMITS, &stop)
            .append(RdfBody::Dictionary, body, 70)
            .expect_err("invalid dictionary");
        assert_eq!(err.code, code, "{body:?}");
    }
    let initial = || {
        RdfReader::new(LIMITS, &stop)
            .append(RdfBody::Dictionary, b"\x01\x00\x05urn:s", 0)
            .expect("IRI")
    };
    assert_eq!(
        initial()
            .append(RdfBody::Dictionary, &[1, 5, 5, 0], 0)
            .expect_err("prefix reset")
            .code,
        Code::Term
    );
    for (vector, code) in [
        (&[0, 3][..], Code::Vector),
        (&[0, 1, 0, 65], Code::Vector),
        (&[0, 1, 0, 0], Code::Eof),
        (&[1, 1, 0, 1, 2], Code::Vector),
        (
            &[1, 1, 1, 64, 255, 255, 255, 255, 255, 255, 255, 255],
            Code::Vector,
        ),
        (
            &[2, 2, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1, 1],
            Code::Vector,
        ),
    ] {
        let body = [&[0, 0][..], vector].concat();
        assert_eq!(
            initial()
                .append(RdfBody::Batch, &body, 0)
                .expect_err("bad vector")
                .code,
            code
        );
    }
    let body = [0, 0, 1, 1, 0, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 1];
    let data = initial()
        .append(RdfBody::Batch, &body, 0)
        .expect("64 bits")
        .finish()
        .expect("valid");
    same(&data, "<urn:s> <urn:s> <urn:s> .");
}

#[test]
fn expansion_memory_and_cancellation_bound_every_body() {
    let stop = Cancellation::default();
    let small = BodyLimits {
        expanded: Limits {
            items: 3,
            bytes: 10,
        },
        ..LIMITS
    };
    let first = RdfReader::new(small, &stop)
        .append(RdfBody::Dictionary, b"\x02\x00\x05urn:p\x05\x05\x00", 0)
        .expect("exact byte ceiling");
    assert_eq!(
        first
            .reset()
            .append(RdfBody::Dictionary, b"\x01\x00\x05urn:p", 0)
            .expect_err("epoch")
            .code,
        Code::Limit
    );
    let constant = [0, 0, 3, 1, 0, 0, 1, 1, 0, 1, 1, 0, 1, 1, 0];
    let constrained = BodyLimits {
        vector: 2,
        ..LIMITS
    };
    assert_eq!(
        RdfReader::new(constrained, &stop)
            .append(RdfBody::Batch, &constant, 0)
            .expect_err("width zero")
            .code,
        Code::Limit
    );
    let low = BodyLimits {
        memory: 1,
        ..LIMITS
    };
    assert_eq!(
        decode_rows(&[1, 1, 1, 0, 0], 0, low, &stop)
            .expect_err("memory")
            .code,
        Code::Limit
    );
    let empty = decode_rows(&[0, 0, 0], 0, LIMITS, &stop).expect("empty");
    stop.cancel();
    assert_eq!(
        encode_rows(&empty, RowLayout::Rows, LIMITS, &stop)
            .expect_err("cancel")
            .code,
        Code::Cancel
    );
    assert_eq!(
        RdfReader::new(LIMITS, &stop)
            .finish()
            .expect_err("cancel")
            .code,
        Code::Cancel
    );
}

#[test]
fn prior_dictionary_is_first_and_restricted_even_when_unused() {
    let stop = Cancellation::default();
    let start = || RdfReader::new(LIMITS, &stop);
    assert_eq!(
        start()
            .append(RdfBody::Prelude, &[1, 1, 1], 0)
            .expect_err("blank prelude")
            .code,
        Code::Prior
    );
    for first in [RdfBody::Prelude, RdfBody::Dictionary] {
        let reader = start().append(first, &[0], 0).expect("empty dictionary");
        assert_eq!(
            reader
                .append(RdfBody::Prelude, &[0], 1)
                .expect_err("late prelude")
                .code,
            Code::Order
        );
    }
    start()
        .append(RdfBody::Dictionary, &[0], 0)
        .expect("empty dictionary")
        .reset()
        .append(RdfBody::Prelude, &[1, 7, 0], 1)
        .expect("new epoch")
        .finish()
        .expect("preload");
}

#[test]
fn unsigned_vectors_match_independent_non_aligned_and_delta_encodings() {
    let stop = Cancellation::default();
    let cases = [
        (
            &[13, 14, 19, 12, 13, 14][..],
            &[1, 12, 3, 0xd1, 0x11, 1][..],
        ),
        (&[128, 129], &[2, 128, 1, 1]),
        (&[1, 1, 1], &[1, 1, 0]),
    ];
    for (values, bytes) in cases {
        let mut out = crate::Encoder::new(ALLOWANCE, &stop);
        vector::write(&mut out, values).expect("encode");
        assert_eq!(out.finish().expect("bytes"), bytes);
        let mut input = Decoder::new(bytes, 0, ALLOWANCE, &stop).expect("vector");
        let mut ceiling = Ceiling(2048);
        let actual =
            vector::read(&mut input, values.len(), &mut Memory::new(&mut ceiling)).expect("decode");
        assert!(actual.iter().map(|item| item.id).eq(values.iter().copied()));
        input.finish().expect("exact");
    }
}
