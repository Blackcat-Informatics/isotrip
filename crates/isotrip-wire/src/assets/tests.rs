// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Independently assembled binary §9 examples, with SHA-256 from Python hashlib.

use super::*;
use crate::{Envelope, FrameLimits, Mode, Payloads, PriorStore, Record};
use isotrip_model::{ComparisonLimits, Unit, datasets_equal};
use purrdf_core::RdfDatasetBuilder;

const LIMITS: AssetLimits = AssetLimits {
    bodies: Limits {
        items: 12,
        bytes: 4096,
    },
    assets: Limits {
        items: 4,
        bytes: 512,
    },
    parts: 4,
    cells: 10,
    scratch: 2048,
};

// Two rows, three columns. Quoted text, absolute fixed-point with two
// spelling overrides, then deltas starting at the smallest signed integer.
const TABLE: &str = concat!(
    "3d7f1f0cbda4f31508caedfbcac948d8bb8de7c1db936731fbe76f04e732eab2ae02030200",
    "09010005610a22622c00",
    "1300010201f001000200052b30312e3201022d30",
    "1000020001ffffffffffffffffff010200"
);
const CSV: &[u8] = b"\"a\n\"\"b,\",+01.2,-9223372036854775808\r\n,-0,-9223372036854775807";
const CSV_MAP: &str = "0208746578742f637376010fc37342812a1889d777d68a206ea6105f15bfb977da42438fb81439bb486c3c17020209010601";
const FIRST: &str = "09eb5e715f8070cea8b619159574d51c18dade5b6cb832a0883a5bb06b113d1d1f01020206010003610a620400000178";
const LAST: &[u8] = b"\xef\xbb\xbf,y\n";

fn hex(s: &str) -> Vec<u8> {
    thin_rust_hex::decode_canonical(s).expect("hex fixture")
}

fn body(kind: u8, key: u64, bytes: &[u8]) -> Body<'_> {
    Body {
        kind,
        key,
        offset: 17,
        bytes,
    }
}

fn from_file(mode: Mode, bodies: &[Body<'_>]) -> DecodedAssets {
    let stop = Cancellation::default();
    let limits = FrameLimits {
        wire: LIMITS.bodies,
        raw_record: 512,
        raw_total: 2048,
        window: 128,
        directory: 512,
        scratch: 4096,
    };
    let mut records: Vec<_> = bodies
        .iter()
        .map(|b| Record {
            kind: b.kind,
            key: b.key,
            stored: b.bytes,
            codec: 0,
            raw_length: b.bytes.len(),
        })
        .collect();
    let envelope = match mode {
        Mode::Archive => Envelope::Archive(records),
        Mode::Stream => {
            records.push(Record {
                kind: 0x7f,
                key: 0,
                codec: 0,
                raw_length: 0,
                stored: &[],
            });
            Envelope::Stream(records)
        }
        Mode::Compact => panic!("no assets"),
    };
    let bytes = crate::encode(&envelope, limits, &stop).expect("framed");
    let store = PriorStore::new();
    let mut records =
        match crate::unpack(&bytes, mode, None, &store, limits, &stop).expect("reopened") {
            Payloads::Archive(records) | Payloads::Stream(records) => records,
            Payloads::Compact { .. } => panic!("mode changed"),
        };
    if mode == Mode::Stream {
        assert_eq!(records.pop().expect("END").record.kind, 0x7f);
    }
    let decoded: Vec<_> = records
        .iter()
        .map(|r| Body {
            kind: r.record.kind,
            key: r.record.key,
            bytes: &r.bytes,
            offset: r.offset,
        })
        .collect();
    decode(&decoded, 0, LIMITS, &stop).expect("reconstructed")
}

fn attach(assets: Vec<Asset>, stop: &Cancellation) -> Unit {
    let empty = RdfDatasetBuilder::new().freeze().expect("empty graph");
    Unit::attach(
        empty,
        assets,
        isotrip_model::UnitOptions {
            matrix: Some(isotrip_matrix::installed()),
            ..Limits {
                items: 512,
                bytes: 4096,
            }
            .into()
        },
        stop,
    )
    .expect("admitted")
}

fn expected_assets() -> Vec<Asset> {
    vec![
        Asset {
            profile: 0,
            media: "a/b".into(),
            source: vec![255],
        },
        Asset {
            profile: 2,
            media: "text/csv".into(),
            source: CSV.into(),
        },
        Asset {
            profile: 2,
            media: "text/csv".into(),
            source: b"\"a\nb\",x\r\n\xef\xbb\xbf,y\n".into(),
        },
    ]
}

#[test]
fn mixed_layouts_preserve_source_and_every_owned_statement_in_both_modes() {
    let stop = Cancellation::default();
    let table = hex(TABLE);
    let map = hex(CSV_MAP);
    let first = hex(FIRST);
    let bodies = [
        body(0x30, 1, b"\x00\x03a/b\x01\xff"),
        body(0x33, 2, &table),
        body(0x31, 3, &map),
        body(0x34, 3, &first),
        body(0x32, 3, LAST),
    ];
    let expected = attach(expected_assets(), &stop);
    let limits = ComparisonLimits {
        input: Limits {
            items: 4096,
            bytes: 131_072,
        },
        label_bytes: 131_072,
        credit: 1_000_000,
    };
    for mode in [Mode::Archive, Mode::Stream] {
        let result = from_file(mode, &bodies);
        let map = &result.maps[0];
        assert_eq!(map.key, 3);
        assert_eq!(
            map.byte(8),
            Some(Location {
                record: 3,
                local: 8
            })
        );
        assert_eq!(
            map.cell(1, 1),
            Some(Location {
                record: 4,
                local: 0
            })
        );
        assert_eq!(
            (map.row(2), map.cell(0, 2), map.line(0)),
            (None, None, None)
        );
        assert_eq!(map.span(8..10), Some(3..5));
        assert_eq!(map.span(15..15), Some(5..5));
        assert_eq!(map.span(0..16), None);
        assert_eq!(result.assets, expected.assets());
        let actual = attach(result.assets, &stop);
        let encoded: Vec<_> = actual
            .assets()
            .iter()
            .map(|a| {
                encode(
                    a,
                    isotrip_format::AssetRule::installed(),
                    LIMITS.bodies,
                    &stop,
                )
                .expect("plain")
            })
            .collect();
        assert_eq!(encoded[0], bodies[0].bytes);
        let plain: Vec<_> = encoded
            .iter()
            .zip(1..)
            .map(|(s, key)| body(0x30, key, s))
            .collect();
        let reopened = attach(from_file(mode, &plain).assets, &stop);
        assert_eq!(reopened.assets(), expected.assets());
        assert!(
            datasets_equal(actual.expanded(), reopened.expanded(), limits, &stop).expect("views")
        );
    }
}

#[test]
fn raw_maps_admit_every_one_cut_split_of_unicode_quotes_and_crlf() {
    let stop = Cancellation::default();
    for (profile, media, text, digest) in [
        (
            1,
            "application/json",
            "{\"é\":1}",
            "ddcfcf4765da163969972bb20660092ca2787782d9352d1d8a38e93f70acf3bf",
        ),
        (
            2,
            "text/csv",
            "\"é,\nx\",\"\"\"a\"\r\n",
            "b6a22cd62e5fe9d8579f5101b44fdddb9bc56a070eabc4982a894cb32b2c3a63",
        ),
        (
            3,
            "text/plain",
            "é\r\n",
            "64da669b12bbeda0ca8f2840891bd8834e5b8206f24c7703e20ac1d472612b0e",
        ),
    ] {
        let source = text.as_bytes();
        for cut in 1..source.len() {
            let n = |x| u8::try_from(x).expect("small field");
            let mut manifest = vec![profile, n(media.len())];
            manifest.extend_from_slice(media.as_bytes());
            manifest.extend([0, n(source.len())]);
            manifest.extend(hex(digest));
            manifest.extend([0, 2, n(cut), 0, n(source.len() - cut), 0]);
            let records = [
                body(0x31, 1, &manifest),
                body(0x32, 1, &source[..cut]),
                body(0x32, 1, &source[cut..]),
            ];
            let result = decode(&records, 2, LIMITS, &stop).expect("byte split");
            assert_eq!(
                result.maps[0].byte(cut),
                Some(Location {
                    record: 4,
                    local: 0
                })
            );
            assert_eq!(result.assets[0].source, source);
        }
    }
}

#[test]
fn malformed_utf8_reports_the_bad_part_at_its_own_origin() {
    let stop = Cancellation::default();
    let bytes = hex(
        "030a746578742f706c61696e00032a40b10d4bc66af94cac46438fc1c5d9e11fda03dac8f86304ea8604a3eae1fa000201000200",
    );
    let records = [
        body(0x31, 1, &bytes),
        body(0x32, 1, b"a"),
        Body {
            offset: 120,
            ..body(0x32, 1, b"b\xff")
        },
    ];
    let error = decode(&records, 4, LIMITS, &stop).expect_err("malformed text after reassembly");
    assert_eq!(
        (error.code, error.record, error.offset),
        (Code::Profile, Some(6), 121)
    );
}

#[test]
fn aligned_part_reports_bad_utf8_at_the_offending_byte() {
    let stop = Cancellation::default();
    let mut manifest = b"\x02\x08text/csv\x01\x03".to_vec();
    manifest.extend(hex(
        "ba35dc0ae977a525da3dce526ea3488a8c3f537d01bf8db91ab63fa7474eeacb",
    ));
    manifest.extend([1, 1, 3, 1]);
    let records = [
        body(0x31, 1, &manifest),
        Body {
            offset: 120,
            ..body(0x32, 1, b"a\xff\n")
        },
    ];
    let error = decode(&records, 4, LIMITS, &stop).expect_err("malformed aligned text");
    assert_eq!(
        (error.code, error.record, error.offset),
        (Code::Profile, Some(5), 121)
    );
}

#[test]
fn line_indices_use_global_ordinals_and_checked_boundaries() {
    let stop = Cancellation::default();
    let map = hex(
        "030a746578742f706c61696e020438022fd2b8dbc5cb3d2cee74e083edbf59e3d4e13d067ebcb5db633d4cff4d8c000202010202",
    );
    let records = [
        body(0x31, 1, &map),
        body(0x32, 1, b"a\n"),
        body(0x32, 1, b"\nb"),
    ];
    let result = decode(&records, 3, LIMITS, &stop).expect("lines");
    assert_eq!(
        result.maps[0].line(2),
        Some(Location {
            record: 5,
            local: 1
        })
    );
    let damaged = [records[0], body(0x32, 1, b"aa"), records[2]];
    let error = decode(&damaged, 3, LIMITS, &stop).expect_err("unterminated nonfinal line");
    assert_eq!((error.code, error.record), (Code::Map, Some(4)));
}

#[test]
fn a_bad_part_refuses_the_whole_sequence_even_outside_a_requested_span() {
    let stop = Cancellation::default();
    let map = hex(CSV_MAP);
    let mut first = hex(FIRST);
    first[1] ^= 1;
    let a = body(0x31, 1, &map);
    let b = body(0x32, 1, b"\"a\nb\",x\r\n");
    let c = body(0x32, 1, LAST);
    for (records, code) in [
        (vec![a, b], Code::Order),
        (vec![a, b, c, c], Code::Order),
        (vec![a, b, body(0x32, 2, LAST)], Code::Order),
        (vec![a, b, body(0x30, 1, LAST)], Code::Order),
        (vec![a, b, body(0x32, 1, b"abcd,\n")], Code::Hash),
        (vec![a, body(0x34, 1, &first), c], Code::Hash),
        (vec![a, body(0x32, 1, b"\"abcdef,\n"), c], Code::Map),
        (vec![a, b, body(0x32, 1, b"a,b,c\n")], Code::Map),
    ] {
        assert_eq!(
            decode(&records, 0, LIMITS, &stop)
                .expect_err("part discrepancy")
                .code,
            code
        );
    }
    for (pos, value) in [(46, 0), (46, 8), (47, 2), (49, 0)] {
        let mut bad = map.clone();
        bad[pos] = value;
        let error = decode(&[body(0x31, 1, &bad), b, c], 3, LIMITS, &stop)
            .expect_err("manifest discrepancy");
        assert_eq!(error.code, Code::Map);
        let expected = match (pos, value) {
            (46, 8) => (Some(3), 17 + 11),
            (47, 2) => (Some(4), 17),
            _ => (Some(3), 17 + pos),
        };
        assert_eq!((error.record, error.offset), expected);
    }
}

#[test]
fn malformed_columns_never_acquire_source_authority() {
    let stop = Cancellation::default();
    let reject = |bytes: &[u8]| {
        decode(&[body(0x33, 1, bytes)], 5, LIMITS, &stop).expect_err("malformed table")
    };
    for (at, value, code) in [
        (0, 60, Code::Length),
        (1, 0, Code::Hash),
        (35, 0, Code::Table),
        (38, 0, Code::Table),
        (38, 5, Code::Table),
        (39, 3, Code::Table),
        (50, 19, Code::Table),
        (51, 0, Code::Table),
        (62, b'3', Code::Table),
        (63, 0, Code::Table),
        (81, 2, Code::Varint),
        (82, 1, Code::Table),
    ] {
        let mut bytes = hex(TABLE);
        bytes[at] = value;
        let error = reject(&bytes);
        // An inexact override identifies its length-prefixed spelling.
        let field = if at == 62 { 57 } else { at };
        assert_eq!(
            (error.code, error.record, error.offset),
            (code, Some(5), 17 + field),
            "byte {at}"
        );
    }
    let missing =
        hex("00e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b85501010003000000");
    assert_eq!(reject(&missing).code, Code::Profile);
}

#[test]
fn limits_cover_all_assets_and_empty_operations_observe_cancellation() {
    let stop = Cancellation::default();
    let table = hex(TABLE);
    let inputs = [body(0x33, 1, &table), body(0x33, 2, &table)];
    let err = decode(&inputs, 0, LIMITS, &stop).expect_err("aggregate cells");
    assert_eq!((err.record, err.code), (Some(1), Code::Limit));
    let binding = isotrip_matrix::installed();
    let narrow = binding.within(CSV.len() - 1, LIMITS.cells);
    let limited = decode_with(
        &inputs[..1],
        0,
        LIMITS,
        isotrip_format::AssetRule::installed(),
        Some(&narrow),
        &stop,
    )
    .expect_err("the selected matrix input ceiling applies to the restored text");
    assert_eq!(limited.code, Code::Limit);
    let exact = binding.within(CSV.len(), LIMITS.cells);
    let accepted = decode_with(
        &inputs[..1],
        0,
        LIMITS,
        isotrip_format::AssetRule::installed(),
        Some(&exact),
        &stop,
    )
    .expect("exact input");
    assert_eq!(accepted.assets[0].source, CSV);
    let tiny = AssetLimits {
        scratch: 64,
        ..LIMITS
    };
    assert_eq!(
        decode(&inputs[..1], 0, tiny, &stop)
            .expect_err("scratch")
            .code,
        Code::Limit
    );
    stop.cancel();
    assert_eq!(
        decode(&[], 0, LIMITS, &stop).expect_err("stop").code,
        Code::Cancel
    );
}

/// Direct callers can supply rules without registering a file. Those rules
/// cannot reinterpret text as opaque bytes or add a profile to the wire.
#[test]
fn supplied_rules_preserve_profile_meaning_in_both_directions() {
    let stop = Cancellation::default();
    let text = Asset {
        profile: 3,
        media: "text/plain".into(),
        source: b"ok".to_vec(),
    };
    let bytes = encode(&text, AssetRule::installed(), LIMITS.bodies, &stop).expect("lines");
    let mut rule = AssetRule::reading(AssetRule::installed(), AssetContent::Lines)
        .expect("line profile")
        .clone();
    rule.content = AssetContent::Opaque;
    let error = decode_with(&[body(0x30, 1, &bytes)], 2, LIMITS, &[rule], None, &stop)
        .expect_err("reassigned text");
    assert_eq!(
        (error.code, error.record, error.offset),
        (Code::Profile, Some(2), 17)
    );

    let mut rows = AssetRule::reading(AssetRule::installed(), AssetContent::Rows)
        .expect("row profile")
        .clone();
    // A table carries no explicit profile. A duplicate code cannot make
    // the first rule give a table another meaning after row selection.
    let opaque = AssetRule::reading(AssetRule::installed(), AssetContent::Opaque)
        .expect("opaque profile")
        .clone();
    rows.profile = opaque.profile;
    let error = decode_with(
        &[body(0x33, 1, &hex(TABLE))],
        0,
        LIMITS,
        &[opaque, rows.clone()],
        Some(isotrip_matrix::installed()),
        &stop,
    )
    .expect_err("ambiguous table profile");
    assert_eq!(error.code, Code::Profile);

    rows.profile = 7;
    let extra = Asset {
        profile: 7,
        media: "text/csv".into(),
        source: CSV.to_vec(),
    };
    let error = encode(&extra, &[rows], LIMITS.bodies, &stop).expect_err("unassigned code");
    assert_eq!(error.code, Code::Profile);
}
