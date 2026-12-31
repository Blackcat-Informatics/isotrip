// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::io::{self, Read};

use super::*;

const LIMITS: FrameLimits = FrameLimits {
    wire: Limits {
        items: 16,
        bytes: 1024,
    },
    raw_record: 128,
    raw_total: 256,
    scratch: 1024,
    directory: 256,
    window: 128,
};

#[test]
fn shortest_fields_preserve_unsigned_extremes_and_utf8_spelling() {
    let stop = Cancellation::default();
    let numbers = [0, 127, 128, 300, u64::MAX];
    let limits = Limits {
        items: 32,
        bytes: 64,
    };
    let mut out = Encoder::new(limits, &stop);
    for number in numbers {
        out.u(number).expect("write U");
    }
    out.l64(0x0807_0605_0403_0201).expect("write L64");
    out.t("\u{feff}é").expect("write T");
    let data = out.finish().expect("publish");
    assert_eq!(
        Hex(&data).to_string(),
        "007f8001ac02ffffffffffffffffff01010203040506070805efbbbfc3a9"
    );
    let mut input = Decoder::new(&data, 42, limits, &stop).expect("range");
    for number in numbers {
        assert_eq!(input.u().expect("U"), number);
    }
    assert_eq!(input.l64().expect("L64"), 0x0807_0605_0403_0201);
    assert_eq!(input.t(5).expect("T"), "\u{feff}é");
    input.finish().expect("exact");
}

#[test]
fn field_errors_keep_absolute_offsets_and_invalidate_staged_output() {
    let stop = Cancellation::default();
    let limits = LIMITS.wire;
    let base = 42;
    for (bytes, code, offset) in [
        (&[128, 0][..], Code::Varint, 43),
        (&[255; 10], Code::Varint, 51),
        (
            &[128, 128, 128, 128, 128, 128, 128, 128, 128, 2],
            Code::Varint,
            51,
        ),
        (&[128], Code::Eof, 43),
    ] {
        let e = Decoder::new(bytes, base, limits, &stop)
            .expect("input")
            .u()
            .expect_err("invalid");
        assert_eq!((e.code, e.offset), (code, offset));
    }
    let mut input = Decoder::new(&[3, b'a', 0xc0, 0x80], base, limits, &stop).expect("range");
    let err = input.t(3).expect_err("overlong UTF-8");
    assert_eq!((err.code, err.offset), (Code::Utf8, 44));
    assert_eq!(
        Decoder::new(&[1], usize::MAX, limits, &stop)
            .expect_err("overflow")
            .code,
        Code::Length
    );
    let mut out = Encoder::new(Limits { items: 2, bytes: 2 }, &stop);
    assert_eq!(
        out.b(&[1, 2]).expect_err("body exceeds budget").code,
        Code::Limit
    );
    assert_eq!(
        out.finish().expect_err("no length prefix").code,
        Code::Limit
    );
}

#[test]
fn portable_frames_match_bytes_and_diagnostic_positions() {
    let stop = Cancellation::default();
    for line in include_str!("../../../vectors/wire/1.0.0.tsv").lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        let [name, mode, expected, at, index, data] = fields.as_slice() else {
            panic!("invalid case")
        };
        let mode = match *mode {
            "A" => Mode::Archive,
            "S" => Mode::Stream,
            "C" => Mode::Compact,
            _ => panic!("unknown mode"),
        };
        let bytes = thin_rust_hex::decode_canonical(data).expect("wire hex");
        let selected = UnitFile::installed().admit(&bytes).expect(name);
        assert_eq!(selected, mode, "{name}");
        let result = decode(&bytes, selected, None, LIMITS, &stop);
        if *expected == "ok" {
            let envelope = result.expect(name);
            assert_eq!(
                encode(&envelope, LIMITS, &stop).expect(name),
                bytes,
                "{name}"
            );
            let pin = decode(&bytes, mode, Some([0; 32]), LIMITS, &stop).expect_err(name);
            assert_eq!(pin.code, Code::Hash);
            if let Envelope::Stream(records) = envelope {
                assert_eq!(pin.record, Some(records.len() - 1));
            }
            for end in 0..bytes.len() {
                assert!(
                    decode(&bytes[..end], mode, None, LIMITS, &stop).is_err(),
                    "{name} prefix {end}"
                );
            }
            if mode == Mode::Stream {
                for cut in 0..=bytes.len() {
                    let split = bytes[..cut].chain(&bytes[cut..]);
                    assert_eq!(read(split, mode, None, LIMITS, &stop).expect(name), bytes);
                }
            }
        } else {
            let error = result.expect_err(name);
            let transport = read(&bytes[..], mode, None, LIMITS, &stop).expect_err(name);
            assert_eq!(
                (transport.code, transport.offset, transport.record),
                (error.code, error.offset, error.record),
                "{name}"
            );
            assert_eq!(error.code.to_string(), *expected, "{name}");
            assert_eq!(error.offset.to_string(), *at, "{name}");
            assert_eq!(
                error.record.map_or_else(|| "-".into(), |n| n.to_string()),
                *index,
                "{name}"
            );
        }
    }
}

#[test]
fn header_mismatches_cannot_select_another_revision_or_mode() {
    let stop = Cancellation::default();
    for (at, code) in [
        (0, Code::Magic),
        (5, Code::Version),
        (6, Code::Mode),
        (7, Code::Flags),
    ] {
        let mut bytes = *b"ISOT\x00\x02\x00\x00";
        bytes[at] ^= 1;
        let e = decode(&bytes, Mode::Archive, None, LIMITS, &stop).expect_err("header");
        assert_eq!((e.code, e.offset), (code, at));
    }
}

#[test]
fn compressed_payload_requires_one_size_bound_frame() {
    let stop = Cancellation::default();
    // Selector 02 and one single-segment Zstandard frame holding a raw block.
    let data = [2, 3, 0x28, 0xb5, 0x2f, 0xfd, 0x20, 3, 25, 0, 0, 0, 0, 0];
    let small = FrameLimits {
        wire: Limits {
            items: 1,
            bytes: 13,
        },
        ..LIMITS
    };
    let over_budget = Record {
        kind: 0x10,
        key: 0,
        codec: 1,
        raw_length: 3,
        stored: &[0; 10],
    };
    assert_eq!(
        encode(&Envelope::Archive(vec![over_budget]), small, &stop)
            .expect_err("limit before codec")
            .code,
        Code::Limit
    );
    let encode_body = |data: &[u8]| encode(&Envelope::Compact(data), LIMITS, &stop);
    let bytes = encode_body(&data).expect("bounded");
    let small = FrameLimits {
        window: 2,
        ..LIMITS
    };
    assert_eq!(
        decode(&bytes, Mode::Compact, None, small, &stop)
            .expect_err("window")
            .code,
        Code::Limit
    );
    for (index, value, code) in [
        (1, 4, Code::Length),
        (6, 0x30, Code::Codec),
        (6, 0x21, Code::Codec),
    ] {
        let mut bad = data;
        bad[index] = value;
        assert_eq!(encode_body(&bad).expect_err("invalid frame").code, code);
    }
    assert_eq!(
        encode_body(&[&data[..], &data[2..]].concat())
            .expect_err("two frames")
            .code,
        Code::Codec
    );
    assert_eq!(
        encode_body(&[2, 0x81, 0x80, 4])
            .expect_err("raw ceiling")
            .code,
        Code::Limit
    );
}

#[test]
fn reset_retains_expansion_cost_and_record_storage_is_bounded() {
    let stop = Cancellation::default();
    let reset = Record {
        kind: 0x20,
        key: 1,
        codec: 0,
        raw_length: 0,
        stored: &[],
    };
    let batch = Record {
        kind: 0x21,
        key: 0,
        codec: 0,
        raw_length: 7,
        stored: &[0; 7],
    };
    let end = Record {
        kind: 0x7f,
        key: 0,
        ..reset
    };
    let stream = Envelope::Stream(vec![reset, batch, Record { key: 2, ..reset }, batch, end]);
    let bytes = encode(&stream, LIMITS, &stop).expect("stream");
    let small = FrameLimits {
        raw_total: 13,
        ..LIMITS
    };
    for e in [
        encode(&stream, small, &stop).expect_err("write"),
        decode(&bytes, Mode::Stream, None, small, &stop).expect_err("read"),
    ] {
        assert_eq!((e.code, e.record), (Code::Limit, Some(3)));
    }
    let small = FrameLimits {
        scratch: bytes.len(),
        ..LIMITS
    };
    assert_eq!(
        read(&bytes[..], Mode::Stream, None, small, &stop)
            .expect_err("no descriptors")
            .code,
        Code::Limit
    );
}

#[test]
fn transport_failure_and_cancellation_discard_prefixes() {
    struct Failure;
    impl Read for Failure {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("input failure"))
        }
    }
    let stop = Cancellation::default();
    let err = read(
        b"ISOT".as_slice().chain(Failure),
        Mode::Compact,
        None,
        LIMITS,
        &stop,
    )
    .expect_err("transport");
    assert_eq!((err.code, err.offset), (Code::Io, 4));
    stop.cancel();
    assert_eq!(
        decode(&[], Mode::Compact, None, LIMITS, &stop)
            .expect_err("cancelled")
            .code,
        Code::Cancel
    );
    assert_eq!(
        encode(&Envelope::Archive(vec![]), LIMITS, &stop)
            .expect_err("cancelled")
            .code,
        Code::Cancel
    );
}

// Independent frames from libzstd 1.6.0 ZSTD_compress2, checksum enabled.
// These test decompressed bytes before applying the RDF body grammar.
const EXPAND: FrameLimits = FrameLimits {
    scratch: 4 << 20,
    ..LIMITS
};
const HISTORY: &[u8] = b"delta observation 145.F was measured to be 289.125";
const PLAIN: &[u8] = b"observation 145.F was measured to be 289.300";
const PIN: &str = "ef31155674384ca9959ab9506341a5de84a82e7dcb9ade119abb07352e37c78d";

fn dependency(data: &[u8]) -> Record<'_> {
    Record {
        kind: 0x0f,
        key: 0,
        codec: 0,
        raw_length: data.len(),
        stored: data,
    }
}

#[test]
fn both_package_forms_resolve_exact_bytes_and_expose_the_prelude() {
    let stop = Cancellation::default();
    let package = [&[50][..], HISTORY, &[1, 7, 1, b'a']].concat();
    let pin = thin_rust_hex::decode_32_canonical(PIN).expect("package pin");
    let store = PriorStore::from([(pin, package.clone())]);
    let frame = thin_rust_hex::decode_canonical("28b52ffd242c4d00001833303001001ea4800c0e9c7b")
        .expect("compressed bytes");
    for (external, body) in [
        (true, [&[1][..], &pin].concat()),
        (false, [&[0][..], &package].concat()),
    ] {
        let data = Record {
            kind: 0x10,
            key: 0,
            codec: 2,
            raw_length: PLAIN.len(),
            stored: &frame,
        };
        let bytes = encode(
            &Envelope::Archive(vec![dependency(&body), data]),
            EXPAND,
            &stop,
        )
        .expect("frame");
        let Payloads::Archive(records) =
            unpack(&bytes, Mode::Archive, None, &store, EXPAND, &stop).expect("expand")
        else {
            panic!("mode")
        };
        let prior = records[0].prior.as_ref().expect("package");
        assert_eq!((prior.external, prior.id), (external, pin));
        assert_eq!(prior.terms, &[1, 7, 1, b'a']);
        assert_eq!(records[1].bytes.as_ref(), PLAIN);
        if external {
            for wrong in [PriorStore::new(), PriorStore::from([(pin, vec![0, 0])])] {
                let err =
                    unpack(&bytes, Mode::Archive, None, &wrong, EXPAND, &stop).expect_err("pin");
                assert_eq!((err.code, err.record), (Code::Prior, Some(0)));
            }
            let small = FrameLimits {
                raw_total: body.len() + PLAIN.len() + package.len() - 1,
                ..EXPAND
            };
            assert_eq!(
                unpack(&bytes, Mode::Archive, None, &store, small, &stop)
                    .expect_err("total")
                    .code,
                Code::Limit
            );
        }
    }
}

#[test]
fn prior_cannot_leak_across_reset_even_for_independent_content() {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let batch = Record {
        kind: 0x21,
        key: 0,
        codec: 2,
        raw_length: 3,
        stored: &[
            40, 181, 47, 253, 36, 3, 25, 0, 0, 97, 98, 99, 153, 9, 119, 173,
        ],
    };
    let reset = |key| Record {
        kind: 0x20,
        key,
        codec: 0,
        raw_length: 0,
        stored: &[],
    };
    let end = Record {
        kind: 0x7f,
        ..reset(0)
    };
    let prior = dependency(b"\0\x08abcdefgh\0");
    for (records, code, index) in [
        (
            vec![reset(1), prior, batch, reset(2), batch, end],
            Code::Prior,
            4,
        ),
        (vec![reset(1), prior, prior, batch, end], Code::Order, 2),
        (
            vec![reset(1), dependency(&[0, 0, 0]), batch, end],
            Code::Prior,
            2,
        ),
        (
            vec![reset(1), dependency(b"\0\x07abcdefg\0"), batch, end],
            Code::Prior,
            1,
        ),
        (
            vec![
                reset(1),
                dependency(b"\0\x08\x37\xa4\x30\xecabcd\0"),
                batch,
                end,
            ],
            Code::Prior,
            1,
        ),
    ] {
        let bytes = encode(&Envelope::Stream(records), EXPAND, &stop).expect("wire");
        let error = unpack(&bytes, Mode::Stream, None, &store, EXPAND, &stop).expect_err("refuse");
        assert_eq!((error.code, error.record), (code, Some(index)));
    }
}

/// One multi-segment Zstandard frame of `count` run-length blocks, each
/// regenerating `block` octets.
fn runs(window: u8, block: usize, count: usize) -> Vec<u8> {
    let total = u32::try_from(block * count).expect("content size");
    let size = u32::try_from(block).expect("block size");
    let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0x80, window];
    frame.extend(total.to_le_bytes());
    for index in 0..count {
        let last = u32::from(index + 1 == count);
        frame.extend(&((size << 3) | 2 | last).to_le_bytes()[..3]);
        frame.push(b'r');
    }
    frame
}

#[test]
fn buffers_kept_from_a_wide_window_cannot_refuse_a_later_record() {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    // Window descriptors 0x59 and 0x28 declare these two sizes.
    let wide = (2 << 20) + (256 << 10);
    let narrow = 32 << 10;
    // The first record fills its window, so the decoder holds at least that
    // much afterwards. The scratch allows it three windows and 2 MiB, plus
    // 4 KiB for the record slots. The second record's length leaves exactly
    // three narrow windows, 2 MiB and what the slots did not use, which is
    // less than one wide window.
    let length = 3 * (wide - narrow);
    let limits = FrameLimits {
        wire: Limits {
            items: 16,
            bytes: 4096,
        },
        raw_record: length,
        raw_total: wide + length,
        scratch: wide + 3 * wide + (2 << 20) + 4096,
        window: wide,
        ..LIMITS
    };
    let frames = [
        runs(0x59, 128 << 10, wide / (128 << 10)),
        runs(0x28, narrow, length / narrow),
    ];
    let record = |raw_length, stored| Record {
        kind: 0x10,
        key: 0,
        codec: 1,
        raw_length,
        stored,
    };
    let records = vec![record(wide, &frames[0]), record(length, &frames[1])];
    let bytes = encode(&Envelope::Archive(records), limits, &stop).expect("frame");
    let Payloads::Archive(records) =
        unpack(&bytes, Mode::Archive, None, &store, limits, &stop).expect("expand")
    else {
        panic!("mode")
    };
    for (payload, expected) in records.iter().zip([wide, length]) {
        assert_eq!(payload.bytes.len(), expected);
        assert!(payload.bytes.iter().all(|&octet| octet == b'r'));
    }
}

#[test]
fn compact_checks_content_even_with_a_recomputed_commitment() {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    for selector in [2, 3] {
        let mut frame = [
            selector, 3, 40, 181, 47, 253, 36, 3, 25, 0, 0, 97, 98, 99, 153, 9, 119, 173,
        ];
        let encode_body =
            |data: &[u8]| encode(&Envelope::Compact(data), EXPAND, &stop).expect("physical");
        let bytes = encode_body(&frame);
        let Payloads::Compact {
            bytes: content,
            selector: tag,
            ..
        } = unpack(&bytes, Mode::Compact, None, &store, EXPAND, &stop).expect("body")
        else {
            panic!("mode")
        };
        assert_eq!(tag, Some(selector));
        assert_eq!(content.as_ref(), b"abc");
        assert_eq!(
            unpack(&bytes, Mode::Compact, None, &store, LIMITS, &stop)
                .expect_err("scratch")
                .code,
            Code::Limit
        );
        frame[17] ^= 1;
        assert_eq!(
            unpack(
                &encode_body(&frame),
                Mode::Compact,
                None,
                &store,
                EXPAND,
                &stop
            )
            .expect_err("checksum")
            .code,
            Code::Codec
        );
    }
    let short = [2, 4, 40, 181, 47, 253, 32, 4, 25, 0, 0, 97, 98, 99];
    let bytes = encode(&Envelope::Compact(&short), EXPAND, &stop).expect("framed");
    assert_eq!(
        unpack(&bytes, Mode::Compact, None, &store, EXPAND, &stop)
            .expect_err("length")
            .code,
        Code::Length
    );
}

#[test]
fn malformed_inline_package_reports_the_wire_field() {
    let stop = Cancellation::default();
    for (body, code, at) in [
        (&[0, 128, 0, 0][..], Code::Varint, 15),
        (&[0, 8, 0][..], Code::Eof, 16),
    ] {
        let bytes =
            encode(&Envelope::Archive(vec![dependency(body)]), EXPAND, &stop).expect("physical");
        let err = unpack(
            &bytes,
            Mode::Archive,
            None,
            &PriorStore::new(),
            EXPAND,
            &stop,
        )
        .expect_err("package");
        assert_eq!((err.code, err.offset, err.record), (code, at, Some(0)));
    }
}
