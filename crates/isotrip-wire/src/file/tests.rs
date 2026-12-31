// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::*;
use crate::{Envelope, Limits, Record, encode, write_unit};
use isotrip_format::{Alias, Amounts, Direction, definition};
use isotrip_model::{Asset, ComparisonLimits, Line, LineOperation, LinesError, units_equal};
use std::io::Read;

const WORK: Limits = Limits {
    items: 8_000_000,
    bytes: 128 << 20,
};
const FRAME: FrameLimits = FrameLimits {
    wire: Limits {
        items: 512,
        bytes: 32 << 20,
    },
    raw_record: 16 << 20,
    raw_total: 64 << 20,
    scratch: 128 << 20,
    directory: 8 << 20,
    window: 16 << 20,
};
const COMPARE: ComparisonLimits = ComparisonLimits {
    input: WORK,
    label_bytes: 128 << 20,
    credit: 100_000_000,
};

/// The operation of lines of the shipped definition, as a receiver binds it.
#[derive(Debug)]
struct Framing;

impl LineOperation for Framing {
    fn split<'t>(&self, text: &'t str) -> std::result::Result<Vec<Line<'t>>, LinesError> {
        let failed = |error: Box<dyn std::error::Error + Send + Sync>| LinesError::Type(error);
        let codec = Alias::lookup("lines").map_err(|code| failed(code.to_string().into()))?;
        let spec = definition(&codec).ok_or_else(|| failed("no definition".into()))?;
        let plan = isotrip_octets::registry()
            .compile(std::sync::Arc::new(spec), Direction::Read)
            .map_err(|code| failed(code.to_string().into()))?;
        let stop = Cancellation::default();
        let lines = isotrip_octets::read_lines(&plan, text.as_bytes(), Amounts::PORTABLE, &stop)
            .map_err(|error| failed(error.into()))?;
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

fn reader(mode: Mode, store: &PriorStore) -> Reader<'_> {
    Reader {
        mode,
        expected: None,
        store,
        predicate: false,
        limits: FileLimits {
            workspace: 6 << 30,
            frame: FRAME,
            comparison: COMPARE,
            rdf: BodyLimits {
                fields: WORK,
                expanded: WORK,
                terms: 300_000,
                depth: 64,
                vector: 200_000,
                rows: 200_000,
                graphs: 50_000,
                memory: 256 << 20,
            },
            assets: AssetLimits {
                bodies: WORK,
                assets: WORK,
                parts: 100_000,
                cells: 4096,
                scratch: 64 << 20,
            },
            unit: UnitOptions {
                lines: Some(&Framing),
                tree: Some(isotrip_tree::installed()),
                matrix: Some(isotrip_matrix::installed()),
                ..WORK.into()
            },
        },
    }
}

fn fixture(file: &str) -> Vec<u8> {
    std::fs::read(format!("../../reference/isotrip-0.3/wire-00-02/{file}")).expect(file)
}

fn mode(bytes: &[u8]) -> Mode {
    match bytes[6] {
        1 => Mode::Stream,
        2 => Mode::Compact,
        _ => Mode::Archive,
    }
}

fn open(bytes: &[u8]) -> Opened {
    reader(mode(bytes), &PriorStore::new())
        .open(bytes, &Cancellation::default())
        .expect("file")
}

#[test]
fn self_contained_writers_and_cross_mode_recovery() {
    let store = PriorStore::new();
    let stop = Cancellation::default();
    for file in [
        "vectors/a-empty.itp",
        "vectors/a-one.itp",
        "vectors/a-lexical.itp",
        "vectors/s-assets.itp",
        "vectors/a-overlay.itp",
        "vectors/s-rdf12.itp",
    ] {
        let original = fixture(file);
        let first = open(&original);
        let mut current = open(&original);
        let via = if mode(&original) == Mode::Archive {
            Mode::Stream
        } else {
            Mode::Archive
        };
        for target in [via, mode(&original), Mode::Compact] {
            let options = reader(target, &store);
            let bytes = write_unit(&current.unit, target, options.limits, &stop);
            if target == Mode::Compact && !first.unit.assets().is_empty() {
                assert_eq!(bytes.expect_err("asset exclusion").code, Code::Selection);
                continue;
            }
            let bytes = bytes.expect(file);
            current = options.open(&bytes, &stop).expect("reopened");
            assert!(units_equal(&current.unit, &first.unit, COMPARE, &stop).expect("unit"));
        }
    }
}

#[test]
fn every_small_stream_split_and_all_standalone_prefixes() {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    for file in [
        "vectors/a-one.itp",
        "vectors/s-one.itp",
        "vectors/s-carry.itp",
        "compact/one.itp",
    ] {
        let bytes = fixture(file);
        let options = reader(mode(&bytes), &store);
        let complete = options.open(&bytes, &stop).expect(file);
        for cut in 0..bytes.len() {
            assert!(options.open(&bytes[..cut], &stop).is_err(), "{file} {cut}");
            if options.mode == Mode::Stream {
                let transport = bytes[..cut].chain(&bytes[cut..]);
                let result = options.receive(transport, &stop).expect("fragmented");
                assert_eq!(result.commitment, complete.commitment);
            }
        }
    }
}

#[test]
fn authorized_prelude_is_required_for_complete_recovery() {
    let stop = Cancellation::default();
    let package = fixture("priors/sample.pkg");
    let pin = crate::hash(&[b"ISOT-P1", &package], &stop).expect("pin");
    let bytes = fixture("priors/external.itp");
    let store = PriorStore::from([(pin, package)]);
    let authorized = reader(mode(&bytes), &store)
        .open(&bytes, &stop)
        .expect("verified prior");
    let inline = open(&fixture("priors/inline.itp"));
    assert_eq!(authorized.dependencies, [pin]);
    assert_eq!(inline.dependencies, [] as [[u8; 32]; 0]);
    assert!(units_equal(&authorized.unit, &inline.unit, COMPARE, &stop).expect("unit"));
    assert_eq!(
        reader(mode(&bytes), &PriorStore::new())
            .open(&bytes, &stop)
            .expect_err("missing")
            .code,
        Code::Prior
    );
}

/// An operation of lines of a receiver that has none to run.
#[derive(Debug)]
struct Unavailable;

impl LineOperation for Unavailable {
    fn split<'t>(&self, _text: &'t str) -> std::result::Result<Vec<Line<'t>>, LinesError> {
        Err(LinesError::Capability("no operation".into()))
    }
}

#[test]
fn a_refusal_of_the_lines_operation_is_a_grammar_error_that_keeps_its_kind() {
    let stop = Cancellation::default();
    let asset = Asset {
        profile: 3,
        media: "text/plain".into(),
        source: b"x\n".to_vec(),
    };
    let body =
        assets::encode(&asset, isotrip_format::AssetRule::installed(), WORK, &stop).expect("asset");
    let records = vec![raw(0x30, 1, &body)];
    let bytes = encode(&Envelope::Archive(records), FRAME, &stop).expect("file");
    let store = PriorStore::new();
    let mut options = reader(Mode::Archive, &store);
    options.limits.unit.lines = Some(&Unavailable);
    let error = options.open(&bytes, &stop).expect_err("refused");
    assert_eq!(error.code, Code::Profile);
    assert!(matches!(
        error.unit(),
        Some(UnitError::Lines {
            key: 1,
            source: LinesError::Capability(_)
        })
    ));
}

fn raw(kind: u8, key: u64, stored: &[u8]) -> Record<'_> {
    Record {
        kind,
        key,
        stored,
        raw_length: stored.len(),
        codec: 0,
    }
}

fn archive(records: Vec<Record<'_>>, numeric: bool) -> Result<Opened, Error> {
    let stop = Cancellation::default();
    let bytes = encode(&Envelope::Archive(records), FRAME, &stop)?;
    Reader {
        predicate: numeric,
        ..reader(Mode::Archive, &PriorStore::new())
    }
    .open(&bytes, &stop)
}

#[test]
fn layout_requires_unique_terms_pairs_and_correct_dictionary_partition() {
    let iris = raw(0x10, 0, b"\x01\x00\x05urn:p");
    let empty = raw(0x10, 0, &[0]);
    let group = raw(0x12, 1, &[0, 1, 1, 0, 1, 0, 1]);
    let column = raw(0x13, 1, &[0, 0, 1]);
    let graph = raw(0x11, 0, &[1, 1]);
    for records in [
        vec![empty, iris],
        vec![raw(0x10, 0, b"\x02\x00\x05urn:p\x05\x05\x00"), empty],
        vec![
            iris,
            empty,
            group,
            column,
            Record { key: 2, ..group },
            column,
        ],
        vec![
            raw(
                0x10,
                0,
                b"\x01\x00\x27http://www.w3.org/2001/XMLSchema#string",
            ),
            raw(0x10, 0, &[2, 7, 0, 2, 1, 0]),
        ],
    ] {
        archive(records.clone(), false).expect("valid ordinary layout");
        assert_eq!(
            archive(records, true).expect_err("predicate-1").code,
            Code::Layout
        );
    }
    let result = archive(vec![iris, empty, graph, group, column], true).expect("catalogue");
    let index = result.index.expect("index");
    let view = index.at_root(result.commitment).expect("root");
    assert_eq!(view.named_graphs().collect::<Vec<_>>(), [1]);
    assert_eq!(view.relation(0, 1).expect("default").pairs, [(1, 1)]);
    assert!(view.relation(1, 1).is_none());
    assert_eq!(
        index.at_root([0; 32]).expect_err("wrong root").code,
        Code::Layout
    );
}

#[test]
fn typed_and_partitioned_sources_survive_ordinary_repacking() {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    for path in [
        "gpd/station.itp",
        "gpd/mixed.itp",
        "gpd/spelling.itp",
        "chunks/split-1.itp",
        "columns/quoted-stream.itp",
        "columns/irregular-fixed.itp",
    ] {
        let bytes = fixture(path);
        let start = reader(mode(&bytes), &store)
            .open(&bytes, &stop)
            .expect(path);
        let mut current = open(&bytes);
        if path.starts_with("gpd/") {
            assert!(start.unit.typed(1).is_some());
        }
        if path.starts_with("chunks/") {
            assert!(!start.maps.is_empty());
        }
        let via = if mode(&bytes) == Mode::Archive {
            Mode::Stream
        } else {
            Mode::Archive
        };
        for target in [via, mode(&bytes)] {
            let options = reader(target, &store);
            let wire = write_unit(&current.unit, target, options.limits, &stop).expect(path);
            current = options.open(&wire, &stop).expect("reopened");
            assert!(
                units_equal(&start.unit, &current.unit, COMPARE, &stop).expect("unit"),
                "{path}"
            );
        }
    }
}

#[test]
fn page_placement_blank_scope_and_global_empty_graphs() {
    let stop = Cancellation::default();
    let store = PriorStore::new();
    let options = reader(Mode::Archive, &store);
    {
        let path = "neighbourhood/sparse.itp";
        let page = options.open(&fixture(path), &stop).expect(path);
        let global = write_unit(&page.unit, Mode::Archive, options.limits, &stop).expect("groups");
        let result = options.open(&global, &stop).expect("reread");
        assert!(units_equal(&page.unit, &result.unit, COMPARE, &stop).expect("dataset"));
    }
    let invalid = fixture("neighbourhood/misplaced.itp");
    assert_eq!(
        options
            .open(&invalid, &stop)
            .expect_err("wrong bucket")
            .code,
        Code::Page
    );
    let empty = raw(0x14, 1, &[0, 0, 0, 0, 0, 0, 0]);
    let late = raw(0x14, 2, &[1, 1, 5, 1, 1, 0, 0, 0, 0, 0]);
    assert_eq!(
        archive(vec![empty, late], false)
            .expect_err("empty graph")
            .code,
        Code::Page
    );
    assert_eq!(
        archive(vec![empty, empty], false)
            .expect_err("duplicate bucket")
            .code,
        Code::Order
    );
    let blank = raw(
        0x14,
        1,
        b"\x02\x01\x03\x00\x05urn:p\x00\x01\x00\x00\x00\x01\x00\x02\x00\x01",
    );
    assert_eq!(
        archive(vec![blank], false).expect_err("blank subject").code,
        Code::Page
    );
}

#[test]
fn late_profile_failure_swapped_epoch_and_interrupted_transport() {
    struct Cut<'a>(&'a Cancellation, &'a [u8]);
    impl Read for Cut<'_> {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            self.0.cancel();
            self.1.read(&mut out[..1])
        }
    }
    let store = PriorStore::new();
    let stop = Cancellation::default();
    let bad = raw(0x30, 1, b"\x01\x10application/json\x01[");
    let failure = archive(vec![bad], false).expect_err("truncated JSON");
    assert_eq!((failure.code, failure.record), (Code::Profile, Some(0)));
    assert!(failure.offset < 32);
    let batch = raw(0x21, 0, &[0, 0, 0, 0, 0, 0, 0]);
    let reset = raw(0x20, 1, &[]);
    let end = raw(0x7f, 0, &[]);
    let options = reader(Mode::Stream, &store);
    for records in [
        vec![batch, reset, end],
        vec![reset, end],
        vec![reset, batch, bad, batch, end],
    ] {
        let bytes = encode(&Envelope::Stream(records), FRAME, &stop).expect("framed");
        assert_eq!(
            options.open(&bytes, &stop).expect_err("order").code,
            Code::Order
        );
    }
    let mut valid = open(&fixture("gpd/spelling.itp"));
    let mut limited = options.limits;
    limited.assets.cells = 0;
    assert_eq!(
        write_unit(&valid.unit, Mode::Stream, limited, &stop)
            .expect_err("reopen")
            .code,
        Code::Limit
    );
    valid = open(&fixture("vectors/s-one.itp"));
    let bytes = write_unit(&valid.unit, Mode::Stream, options.limits, &stop).expect("stream");
    assert_eq!(
        options
            .receive(Cut(&stop, &bytes), &stop)
            .expect_err("abort")
            .code,
        Code::Cancel
    );
}

#[test]
fn page_tables_share_one_unit_blank_even_with_distinct_wire_ids() {
    let a = raw(
        0x14,
        1,
        b"\x02\x00\x05urn:a\x01\x01\x00\x01\x00\x00\x00\x01\x00\x01\x00\x02",
    );
    let b = raw(
        0x14,
        2,
        b"\x02\x01\x01\x00\x05urn:b\x00\x01\x00\x00\x00\x02\x00\x02\x00\x01",
    );
    let opened = archive(vec![a, b], false).expect("two pages");
    let ids = opened
        .unit
        .explicit()
        .quads()
        .map(|q| q.o)
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0], ids[1]);
}
