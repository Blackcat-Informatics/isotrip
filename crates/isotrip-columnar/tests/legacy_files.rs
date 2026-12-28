// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Stored Arrow IPC streams and Parquet files that every implementation of
//! the crate reads with equal values, and damaged forms of them that it
//! refuses.
//!
//! The files under `tests/files/` are the output of the implementation at
//! revision `9dfb13e`, which encodes `FlatBuffers` with `polars-arrow-format`
//! and Compact Thrift with `parquet-format-safe`. A file is named
//! `<case>.<carrier>`: the case names the rows and the schema below, and the
//! carrier is `arrow` or `parquet`. The `matrix` cases exist only as `arrow`,
//! the one carrier of the matrix route.
//!
//! `nulls` holds nine rows of nullable columns of every type, with empty text,
//! an empty list and null list elements. `required` holds three rows without
//! nullable columns. `bounds` holds the widest coefficients, the first and the
//! last instant and text outside ASCII. `empty` has the schema of `nulls` and
//! no rows. `matrix` holds three rows of two strings, and `matrix-empty` none.
//!
//! The damaged inputs are byte edits of the stored files, so their offsets
//! hold for those files alone.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a helper outside a test function fails its test"
)]

use isotrip_columnar::{BINDINGS, Error, Matrices, PageUnion, describe, read, write};
use isotrip_core::Cancellation;
use isotrip_profile::{Alias, Amounts, Cell, Code, Pin, Profile, Quantity, Source, Store, Table};
use purrdf_xsd as _;
use thin_rust_sha2::Sha256;

/// The first and the last instant that the profile admits.
const FIRST: i64 = -62_135_596_800_000;
const LAST: i64 = 253_402_300_799_000;
/// The widest coefficient that the profile admits.
const WIDEST: i32 = 99_999_999;
/// A depth of nesting that no reader may follow by recursion.
const DEEP: usize = 1 << 17;
/// The explicit end of an IPC stream.
const END: [u8; 8] = [255, 255, 255, 255, 0, 0, 0, 0];

const NULLABLE: &str = r#"
    ["id",["text"],"urn:test:id","Semantic"],
    ["label",["nullable",["text"]],"urn:test:label","Semantic"],
    ["amount",["nullable",["scaled","2","-99999999","99999999"]],"urn:test:amount","Datatype"],
    ["when",["nullable",["utc"]],"urn:test:when","Contextual"],
    ["tags",["nullable",["sequence",["nullable",["text"]]]],"urn:test:tags","Structural"]"#;

const REQUIRED: &str = r#"
    ["id",["text"],"urn:test:id","Semantic"],
    ["amount",["scaled","0","-99999999","99999999"],"urn:test:amount","Datatype"],
    ["when",["utc"],"urn:test:when","Contextual"],
    ["tags",["sequence",["nullable",["text"]]],"urn:test:tags","Structural"]"#;

const BOUNDS: &str = r#"
    ["id",["text"],"urn:test:id","Semantic"],
    ["fine",["nullable",["scaled","8","-99999999","99999999"]],"urn:test:fine","Datatype"],
    ["whole",["nullable",["scaled","0","-99999999","99999999"]],"urn:test:whole","Datatype"],
    ["when",["nullable",["utc"]],"urn:test:when","Contextual"],
    ["label",["nullable",["text"]],"urn:test:label","Semantic"]"#;

fn profile(fields: &str, codec: &Alias, limits: Amounts) -> Profile {
    let token = &codec.token;
    let bytes = format!(
        r#"{{"language":"isotrip-profile-1","id":"urn:test:legacy","revision":"1",
        "imports":[],"base":"https://example.org/legacy/","key":"id","codec":"{token}",
        "fields":[{fields}]}}"#
    )
    .into_bytes();
    let pin = Pin {
        id: "urn:test:legacy".into(),
        revision: "1".into(),
        digest: Sha256::digest(&bytes),
    };
    let store = Store::from([(pin.clone(), bytes)]);
    Profile::compile(
        &pin,
        &store,
        &BINDINGS,
        None,
        limits,
        &Cancellation::default(),
    )
    .expect("test profile")
}

fn text(value: &str) -> Cell {
    Cell::Text(value.to_owned())
}

fn list(values: &[Option<&str>]) -> Cell {
    Cell::List(values.iter().map(|v| v.map(str::to_owned)).collect())
}

/// Nine rows, so each validity bitmap has a second octet.
fn nullable_rows() -> Table {
    let row = |id: &str, label, amount, when, tags| vec![text(id), label, amount, when, tags];
    let null = || Cell::Null;
    vec![
        row("r0", null(), null(), null(), null()),
        row("r1", text(""), Cell::Scaled(0), Cell::Utc(0), list(&[])),
        row(
            "r2",
            text("Zürich"),
            Cell::Scaled(-1),
            Cell::Utc(-1000),
            list(&[None]),
        ),
        row("r3", null(), Cell::Scaled(250), null(), list(&[Some("")])),
        row("r4", text("b"), null(), Cell::Utc(1000), null()),
        row(
            "r5",
            text("c"),
            Cell::Scaled(7),
            Cell::Utc(2000),
            list(&[Some("x"), None, Some("x")]),
        ),
        row("r6", null(), null(), null(), list(&[])),
        row(
            "r7",
            text("d"),
            Cell::Scaled(8),
            Cell::Utc(3000),
            list(&[Some("yz")]),
        ),
        row(
            "r8",
            text("e"),
            null(),
            Cell::Utc(4000),
            list(&[None, None]),
        ),
    ]
}

fn required_rows() -> Table {
    let row =
        |id: &str, amount, when, tags| vec![text(id), Cell::Scaled(amount), Cell::Utc(when), tags];
    vec![
        row("a", 1, 1000, list(&[Some("one")])),
        row("b", -2, 2000, list(&[])),
        row("c", 3, 3000, list(&[None, Some("")])),
    ]
}

fn bounds_rows() -> Table {
    let row = |id: &str, n: i32, when, label: &str| {
        vec![
            text(id),
            Cell::Scaled(n),
            Cell::Scaled(-n),
            Cell::Utc(when),
            text(label),
        ]
    };
    vec![
        row("first", -WIDEST, FIRST, "é e\u{301} 서울"),
        row("last", WIDEST, LAST, "\u{1F980} \u{10FFFF}\0\r\n"),
    ]
}

fn matrix() -> Vec<Vec<String>> {
    [["a", ""], ["é 서울 \u{1F980}", "b\r\n"], ["003", "c,\"d\""]]
        .iter()
        .map(|row| row.iter().map(|s| (*s).to_owned()).collect())
        .collect()
}

macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!("files/", $name)).as_slice()
    };
}

struct Case {
    name: &'static str,
    fields: &'static str,
    rows: fn() -> Table,
    arrow: &'static [u8],
    parquet: &'static [u8],
}

fn cases() -> [Case; 4] {
    [
        Case {
            name: "nulls",
            fields: NULLABLE,
            rows: nullable_rows,
            arrow: file!("nulls.arrow"),
            parquet: file!("nulls.parquet"),
        },
        Case {
            name: "required",
            fields: REQUIRED,
            rows: required_rows,
            arrow: file!("required.arrow"),
            parquet: file!("required.parquet"),
        },
        Case {
            name: "bounds",
            fields: BOUNDS,
            rows: bounds_rows,
            arrow: file!("bounds.arrow"),
            parquet: file!("bounds.parquet"),
        },
        Case {
            name: "empty",
            fields: NULLABLE,
            rows: Vec::new,
            arrow: file!("empty.arrow"),
            parquet: file!("empty.parquet"),
        },
    ]
}

/// The framing that the profile fixes for each carrier: an IPC stream of
/// eight-octet units that opens with a continuation marker and closes with
/// the explicit end, and a Parquet file between its two magic words.
fn assert_framed(codec: &Alias, bytes: &[u8]) {
    match codec.name.as_str() {
        "arrow" => {
            assert!(bytes.starts_with(&[255; 4]));
            assert!(bytes.ends_with(&END));
            assert!(bytes.len().is_multiple_of(8));
        }
        "parquet" => {
            assert!(bytes.starts_with(b"PAR1"));
            assert!(bytes.ends_with(b"PAR1"));
        }
        _ => panic!("no framing fixture for {codec:?}"),
    }
}

#[test]
fn stored_and_newly_written_files_hold_the_same_rows() {
    let stop = Cancellation::default();
    for case in cases() {
        for (codec, stored) in [
            (
                Alias::lookup("arrow").expect("installed carrier"),
                case.arrow,
            ),
            (
                Alias::lookup("parquet").expect("installed carrier"),
                case.parquet,
            ),
        ] {
            let profile = profile(case.fields, &codec, Amounts::default());
            let rows = (case.rows)();
            let written = write(&profile, &rows, false, &stop).expect(case.name);
            assert_framed(&codec, &written);
            for bytes in [stored, written.as_slice()] {
                let opened = read(
                    &profile,
                    Source::from_bytes(codec.clone(), bytes),
                    false,
                    &stop,
                )
                .expect(case.name);
                assert_eq!(opened.rows(), rows, "{} {codec:?}", case.name);
                if codec == Alias::lookup("parquet").expect("installed carrier") {
                    let (fields, inferred) = describe(
                        isotrip_columnar::shipped(
                            &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
                            isotrip_format::Direction::Read,
                        )
                        .expect("shipped reader"),
                        bytes,
                        Amounts::default(),
                        &stop,
                    )
                    .expect(case.name);
                    assert_eq!(inferred, rows, "{}", case.name);
                    assert_eq!(
                        fields,
                        isotrip_format::Interpretation::binding(&profile).columns,
                        "{}",
                        case.name
                    );
                }
            }
        }
    }
}

#[test]
fn stored_and_newly_written_matrix_streams_hold_the_same_strings() {
    let stop = Cancellation::default();
    let limits = Amounts::default();
    for (stored, strings) in [
        (file!("matrix.arrow"), matrix()),
        (file!("matrix-empty.arrow"), Vec::new()),
    ] {
        let written = Matrices::installed()
            .write(&strings, limits, &stop)
            .expect("matrix");
        assert_framed(
            &Alias::lookup("arrow").expect("installed carrier"),
            &written,
        );
        for bytes in [stored, written.as_slice()] {
            assert_eq!(
                Matrices::installed()
                    .read(bytes, limits, &stop)
                    .expect("matrix"),
                strings
            );
        }
    }
}

/// A byte edit of a stored file.
enum Edit {
    /// Keep the first octets only.
    Keep(usize),
    /// Drop the first octets.
    Skip(usize),
    /// Keep the first octets and append the whole file.
    Restart(usize),
    /// Write over the octets at an offset.
    Set(usize, &'static [u8]),
    /// Append octets.
    Add(&'static [u8]),
    /// Replace a span of the given size at an offset.
    Splice(usize, usize, Vec<u8>),
    /// Replace a span of a Parquet footer and restate the footer length.
    Footer(usize, usize, Vec<u8>),
}

impl Edit {
    fn apply(&self, file: &[u8]) -> Vec<u8> {
        let mut bytes = file.to_vec();
        match self {
            Self::Keep(n) => bytes.truncate(*n),
            Self::Skip(n) => drop(bytes.drain(..*n)),
            Self::Restart(n) => {
                bytes.truncate(*n);
                bytes.extend_from_slice(file);
            }
            Self::Set(at, new) => bytes[*at..*at + new.len()].copy_from_slice(new),
            Self::Add(new) => bytes.extend_from_slice(new),
            Self::Splice(at, size, new) => drop(bytes.splice(*at..*at + *size, new.clone())),
            Self::Footer(at, size, new) => {
                let end = file.len() - 8;
                let old = u32::from_le_bytes(file[end..end + 4].try_into().expect("length"));
                bytes.truncate(end);
                bytes.splice(*at..*at + *size, new.clone());
                let length = old as usize + new.len() - size;
                bytes.extend(u32::try_from(length).expect("length").to_le_bytes());
                bytes.extend(b"PAR1");
            }
        }
        bytes
    }
}

/// The variant of [`Error`] that a refusal carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Invalid,
    Excluded,
    Unsupported,
    Annotation,
    Limit,
    Ipc,
    Parquet,
    Utf8,
}

fn variant(error: &Error) -> Variant {
    match error {
        Error::Invalid(_) => Variant::Invalid,
        Error::Unsupported(_) => Variant::Unsupported,
        Error::Excluded(..) => Variant::Excluded,
        Error::Annotation(_) => Variant::Annotation,
        Error::Limit(_) => Variant::Limit,
        Error::Ipc(_) => Variant::Ipc,
        Error::Parquet(_) => Variant::Parquet,
        Error::Utf8(_) => Variant::Utf8,
        Error::Contract(_) | Error::Cancelled(_) | Error::Profile(_) => {
            panic!("not a physical refusal: {error}")
        }
    }
}

struct Refusal {
    name: &'static str,
    edit: Edit,
    code: Code,
    variant: Variant,
    /// The exhausted quantity of a [`Code::Limit`] refusal.
    limit: Option<Quantity>,
}

fn refusal(name: &'static str, edit: Edit, code: Code, variant: Variant) -> Refusal {
    Refusal {
        name,
        edit,
        code,
        variant,
        limit: None,
    }
}

/// Damaged structure or value: [`Code::Type`].
fn invalid(name: &'static str, edit: Edit) -> Refusal {
    refusal(name, edit, Code::Type, Variant::Invalid)
}

/// A known feature with no implementation on this receiver.
fn unsupported(name: &'static str, edit: Edit) -> Refusal {
    refusal(name, edit, Code::Capability, Variant::Unsupported)
}

/// A variant the shipped definition excludes.
fn excluded(name: &'static str, edit: Edit) -> Refusal {
    refusal(name, edit, Code::Excluded, Variant::Excluded)
}

/// A member of a union that the reader does not know: [`Code::Capability`].
fn annotation(name: &'static str, edit: Edit) -> Refusal {
    refusal(name, edit, Code::Capability, Variant::Annotation)
}

/// A `FlatBuffers` structure that does not decode.
fn ipc(name: &'static str, edit: Edit) -> Refusal {
    refusal(name, edit, Code::Type, Variant::Ipc)
}

/// A Compact Thrift structure that does not decode.
fn thrift(name: &'static str, edit: Edit) -> Refusal {
    refusal(name, edit, Code::Type, Variant::Parquet)
}

/// A declared size beyond the quantity that admits it.
fn beyond(name: &'static str, edit: Edit, variant: Variant, limit: Quantity) -> Refusal {
    Refusal {
        limit: Some(limit),
        ..refusal(name, edit, Code::Limit, variant)
    }
}

/// Run one edited file of the `required` case through the profile and compare
/// the refusal.
fn assert_refused(profile: &Profile, codec: Alias, bytes: &[u8], case: &Refusal) {
    let stop = Cancellation::default();
    let name = case.name;
    let Err(Error::Profile(refused)) =
        read(profile, Source::from_bytes(codec, bytes), false, &stop)
    else {
        panic!("{name}: no profile refusal");
    };
    assert_eq!(refused.code, case.code, "{name}");
    assert_eq!(refused.location.limit, case.limit, "{name}");
    let carried = std::error::Error::source(refused.as_ref())
        .and_then(|source| source.downcast_ref::<Error>())
        .expect(name);
    assert_eq!(variant(carried), case.variant, "{name}");
}

/// Offsets are those of `required.arrow`: the schema frame at 0, the record
/// batch frame at 344, its body at 704 and the end marker at 848.
fn damaged_streams() -> Vec<Refusal> {
    let mut cases = damaged_frames();
    cases.extend(damaged_schemas());
    cases.extend(damaged_batches());
    cases
}

fn damaged_frames() -> Vec<Refusal> {
    use Edit::{Add, Keep, Restart, Set, Skip};
    vec![
        invalid("no octets", Keep(0)),
        invalid("cut in the first prefix", Keep(7)),
        invalid("cut in the schema", Keep(200)),
        excluded("cut after the schema", Keep(344)),
        invalid("cut in the batch metadata", Keep(500)),
        invalid("cut before the body", Keep(704)),
        invalid("cut in the body", Keep(800)),
        excluded("missing end marker", Keep(848)),
        invalid("cut in the end marker", Keep(855)),
        invalid("trailing octet", Add(&[0])),
        invalid("second schema", Restart(848)),
        invalid("batch before any schema", Skip(344)),
        invalid("no continuation marker", Set(0, &[0])),
        invalid(
            "metadata length not a multiple of 8",
            Set(4, &[0x51, 1, 0, 0]),
        ),
        invalid("metadata length past the end", Set(4, &[0, 0x10, 0, 0])),
        invalid(
            "metadata length of 2 GiB",
            Set(4, &[0xf8, 0xff, 0xff, 0x7f]),
        ),
        invalid(
            "negative metadata length",
            Set(4, &[0xf8, 0xff, 0xff, 0xff]),
        ),
    ]
}

fn damaged_schemas() -> Vec<Refusal> {
    use Edit::Set;
    vec![
        ipc("root offset out of range", Set(8, &[0, 0, 1, 0])),
        ipc(
            "vtable offset out of range",
            Set(12, &[0xff, 0xff, 0xff, 0x7f]),
        ),
        ipc("vtable longer than the buffer", Set(26, &[0xff, 0xff])),
        ipc("header offset out of range", Set(16, &[0, 0, 1, 0])),
        excluded("metadata version V4", Set(20, &[3])),
        ipc("unknown metadata version", Set(20, &[99])),
        invalid("dictionary batch in place of the schema", Set(22, &[2])),
        ipc("unknown message header tag", Set(22, &[9])),
        ipc(
            "fields vector longer than the buffer",
            Set(52, &[0xff, 0xff, 0xff, 0x3f]),
        ),
        invalid("one field more than the profile", Set(52, &[5])),
        ipc("name longer than the buffer", Set(336, &[0xff; 4])),
        ipc("name that is not UTF-8", Set(340, &[0xff])),
        unsupported("integer type for text", Set(304, &[2])),
        ipc("unknown type tag", Set(304, &[99])),
        excluded("decimal precision 9", Set(264, &[9])),
        ipc(
            "children vector longer than the buffer",
            Set(92, &[0xff, 0xff, 0xff, 0x3f]),
        ),
        invalid("nested list without a child", Set(117, &[12])),
    ]
}

fn damaged_batches() -> Vec<Refusal> {
    use Edit::Set;
    vec![
        invalid("body length past the end", Set(360, &[0, 4])),
        invalid("body length not a multiple of 8", Set(360, &[145])),
        invalid(
            "negative body length",
            Set(360, &[0xf8, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]),
        ),
        beyond(
            "row count of 2 GiB",
            Set(392, &[0xff, 0xff, 0xff, 0x7f]),
            Variant::Limit,
            Quantity::Rows,
        ),
        beyond(
            "row count of 1 TiB",
            Set(392, &[0, 0, 0, 0, 0, 1]),
            Variant::Limit,
            Quantity::Scratch,
        ),
        invalid("one row more than the nodes", Set(392, &[4])),
        ipc(
            "buffers vector longer than the buffer",
            Set(420, &[0xff; 4]),
        ),
        ipc(
            "nodes vector longer than the buffer",
            Set(620, &[0xff, 0xff, 0xff, 0x0f]),
        ),
        invalid("buffer offset out of order", Set(440, &[8])),
        invalid("buffer length past the body", Set(608, &[0, 0x10])),
        invalid("negative buffer length", Set(448, &[0xff; 8])),
        invalid("null in a required column", Set(632, &[1])),
        invalid("string offset past the data", Set(716, &[0xe8, 3, 0, 0])),
        invalid("descending string offsets", Set(708, &[3])),
        excluded("first string offset not zero", Set(704, &[1])),
        refusal(
            "value that is not UTF-8",
            Set(720, &[0xff]),
            Code::Type,
            Variant::Utf8,
        ),
        invalid("coefficient beyond 32 bits", Set(732, &[1])),
        beyond(
            "list end of 2 GiB",
            Set(812, &[0xff, 0xff, 0xff, 0x7f]),
            Variant::Limit,
            Quantity::Cells,
        ),
        invalid(
            "list end past the child node",
            Set(812, &[0x20, 0xa1, 7, 0]),
        ),
    ]
}

/// `depth` structs nested in one unknown field of the footer.
fn nested_structs(depth: usize) -> Vec<u8> {
    let mut bytes = vec![0x1c; depth + 1];
    bytes[0] = 0xfc;
    bytes.resize(2 * depth + 2, 0);
    bytes
}

/// An unknown footer field that opens `depth` one-element lists.
fn nested_lists(depth: usize) -> Vec<u8> {
    let mut bytes = vec![0x19; depth + 1];
    bytes[0] = 0xf9;
    bytes.extend([0x15, 0]);
    bytes
}

/// An unknown footer field that opens `depth` one-entry maps.
fn nested_maps(depth: usize) -> Vec<u8> {
    let mut bytes = vec![0xfb];
    bytes.extend([1, 0x5b, 0].repeat(depth));
    bytes.push(0);
    bytes
}

/// Offsets are those of `required.parquet`: four data pages from 4, the
/// footer from 158 and its length at 432.
fn damaged_files() -> Vec<Refusal> {
    let mut cases = damaged_envelopes();
    cases.extend(damaged_footers());
    cases.extend(damaged_pages());
    cases
}

fn damaged_envelopes() -> Vec<Refusal> {
    use Edit::{Add, Footer, Keep, Set};
    vec![
        invalid("no octets", Keep(0)),
        invalid("magic only", Keep(4)),
        invalid("cut at the footer", Keep(158)),
        invalid("cut in the trailer", Keep(436)),
        invalid("trailing octet", Add(&[0])),
        invalid("first magic damaged", Set(0, b"X")),
        invalid("last magic damaged", Set(439, b"X")),
        thrift("footer one octet short", Footer(431, 1, Vec::new())),
        thrift("footer ten octets short", Footer(422, 10, Vec::new())),
        thrift("footer half", Footer(295, 137, Vec::new())),
        thrift("empty footer", Footer(158, 274, Vec::new())),
        thrift("footer length of a tail", Set(432, &[100, 0, 0, 0])),
        invalid("footer length past the file", Set(432, &[0x10, 0x27, 0, 0])),
        invalid("footer length of 4 GiB", Set(432, &[0xff; 4])),
        invalid("octet after the footer", Footer(432, 0, vec![0])),
        excluded("footer version 3", Set(159, &[6])),
    ]
}

fn damaged_footers() -> Vec<Refusal> {
    use Edit::{Footer, Set};
    // A list header or a string length that declares 2 GiB.
    let huge = |head: &[u8]| [head, &[0xff, 0xff, 0xff, 0xff, 0x07]].concat();
    let allowance = |name, edit| beyond(name, edit, Variant::Parquet, Quantity::Scratch);
    let deep = |name, edit| beyond(name, edit, Variant::Parquet, Quantity::Depth);
    vec![
        allowance("schema list of 2 GiB", Footer(161, 1, huge(&[0xfc]))),
        allowance("row group list of 2 GiB", Footer(290, 1, huge(&[0xfc]))),
        allowance("column list of 2 GiB", Footer(292, 1, huge(&[0xfc]))),
        allowance("encoding list of 2 GiB", Footer(299, 1, huge(&[0xf5]))),
        allowance("path list of 2 GiB", Footer(303, 1, huge(&[0xf8]))),
        allowance("name of 2 GiB", Footer(165, 1, huge(&[]))),
        thrift("unterminated varint", Footer(159, 1, vec![0x80; 11])),
        annotation("unknown logical type", Set(186, &[0x9c])),
        thrift("empty logical type", Footer(186, 2, Vec::new())),
        thrift("two logical types", Footer(188, 0, vec![0x1c, 0])),
        thrift(
            "logical type beside an unknown one",
            Footer(188, 0, vec![0x0c, 0xf6, 0x27, 0]),
        ),
        thrift("empty time unit", Footer(233, 2, Vec::new())),
        thrift("two time units", Footer(235, 0, vec![0x1c, 0])),
        deep("structs nested 64 deep", Footer(431, 0, nested_structs(64))),
        deep(
            "structs nested 2^17 deep",
            Footer(431, 0, nested_structs(DEEP)),
        ),
        deep("lists nested 2^17 deep", Footer(431, 0, nested_lists(DEEP))),
        deep("maps nested 2^17 deep", Footer(431, 0, nested_maps(DEEP))),
        invalid("unknown physical type", Set(176, &[0x7e])),
        invalid("unknown repetition", Set(178, &[0x7e])),
        invalid("conflicting converted type", Set(184, &[0x26])),
        excluded("compressed chunk", Set(308, &[2])),
        excluded("unknown compression codec", Set(308, &[0x7e])),
        excluded("unknown chunk encoding", Set(301, &[0x10])),
        invalid("no chunk encodings", Footer(299, 3, vec![0x05])),
        excluded(
            "chunk in another file",
            Footer(293, 1, b"\x18\x01x\x16".to_vec()),
        ),
        invalid("chunk offset out of range", Set(316, &[0x64])),
        beyond(
            "row group of 2 GiB rows",
            Footer(424, 1, vec![0xfe, 0xff, 0xff, 0xff, 0x0f]),
            Variant::Limit,
            Quantity::Rows,
        ),
        beyond(
            "row group of 1 TiB rows",
            Footer(424, 1, vec![0x80, 0x80, 0x80, 0x80, 0x80, 0x40]),
            Variant::Limit,
            Quantity::Scratch,
        ),
        invalid("one row more than the pages", Footer(424, 1, vec![8])),
        invalid("file row count", Footer(288, 1, vec![8])),
        excluded(
            "extension metadata",
            Footer(
                431,
                0,
                b"\x19\x1c\x18\x14ARROW:extension:name\x18\x01x\0".to_vec(),
            ),
        ),
        invalid(
            "embedded schema that is not Base64",
            Footer(
                431,
                0,
                b"\x19\x1c\x18\x0cARROW:schema\x18\x04!!!!\0".to_vec(),
            ),
        ),
    ]
}

/// The first page header starts at 4, its body at 21. The body of the list
/// column starts at 123.
fn damaged_pages() -> Vec<Refusal> {
    use Edit::{Set, Splice};
    vec![
        invalid("unknown page type with a data header", Set(5, &[0x7e])),
        invalid("page sizes differ", Set(9, &[0x1c])),
        invalid("negative page size", Set(7, &[1, 0x15, 1])),
        invalid("page size past the chunk", Set(7, &[0x7e, 0x15, 0x7e])),
        invalid("more values than rows", Set(12, &[0x7e])),
        invalid("negative value count", Set(12, &[1])),
        excluded("dictionary encoding", Set(14, &[0x10])),
        excluded("bit-packed level encoding", Set(16, &[8])),
        invalid(
            "checksum pushes the body past the chunk",
            Splice(10, 1, vec![0x15, 2, 0x1c]),
        ),
        invalid("negative string length", Set(21, &[0xff; 4])),
        invalid("string length past the page", Set(21, &[100])),
        refusal(
            "value that is not UTF-8",
            Set(25, &[0xff]),
            Code::Type,
            Variant::Utf8,
        ),
        invalid("level length past the page", Set(123, &[0xe8, 3])),
        invalid("negative level length", Set(123, &[0xff; 4])),
        invalid("level stream one octet short", Set(123, &[7])),
        invalid("empty level run", Set(127, &[0])),
        invalid("level run longer than the page", Set(127, &[0x7e])),
        invalid(
            "level run header overflow",
            Set(127, &[0xff, 0xff, 0xff, 0xff, 0x7f]),
        ),
        invalid("packed run extends past the stream", Set(127, &[0x11])),
        invalid("level above the maximum", Set(128, &[7])),
        invalid("element before any list", Set(128, &[1])),
        invalid("packed level above the maximum", Set(139, &[3, 0xff, 0xff])),
    ]
}

#[test]
fn damaged_streams_are_refused() {
    let profile = profile(
        REQUIRED,
        &Alias::lookup("arrow").expect("installed carrier"),
        Amounts::default(),
    );
    let file = file!("required.arrow");
    for case in damaged_streams() {
        assert_refused(
            &profile,
            Alias::lookup("arrow").expect("installed carrier"),
            &case.edit.apply(file),
            &case,
        );
    }
}

/// Both readers of Parquet, with and without a profile, give the same refusal.
#[test]
fn damaged_files_are_refused_by_both_readers() {
    let stop = Cancellation::default();
    let profile = profile(
        REQUIRED,
        &Alias::lookup("parquet").expect("installed carrier"),
        Amounts::default(),
    );
    let file = file!("required.parquet");
    for case in damaged_files() {
        let bytes = case.edit.apply(file);
        assert_refused(
            &profile,
            Alias::lookup("parquet").expect("installed carrier"),
            &bytes,
            &case,
        );
        let physical = describe(
            isotrip_columnar::shipped(
                &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
                isotrip_format::Direction::Read,
            )
            .expect("shipped reader"),
            &bytes,
            Amounts::default(),
            &stop,
        )
        .expect_err(case.name);
        assert_eq!(variant(&physical), case.variant, "{}", case.name);
    }
}

/// A member of `LogicalType`, or a time unit, that the reader does not know
/// is an unsupported feature of the file, and both readers name the union,
/// the field and the column that holds it. The inferred read does not take
/// the physical type in its place.
#[test]
fn an_unknown_annotation_names_its_member_and_column() {
    use Edit::{Footer, Set};
    use PageUnion::{LogicalType, TimeUnit};
    let stop = Cancellation::default();
    let profile = profile(
        REQUIRED,
        &Alias::lookup("parquet").expect("installed carrier"),
        Amounts::default(),
    );
    let file = file!("required.parquet");
    // Field 2555 as an empty struct, the member of the public test file
    // `unknown-logical-type.parquet`.
    let later = || vec![0x0c, 0xf6, 0x27];
    for (edit, union, field, column) in [
        (Footer(186, 1, later()), LogicalType, 2555, Some((0, "id"))),
        (Set(233, &[0x4c]), TimeUnit, 4, Some((2, "when"))),
        // The same unit under `TIME`.
        (
            Set(230, &[0x7c, 0x11, 0x1c, 0x4c]),
            TimeUnit,
            4,
            Some((2, "when")),
        ),
        // The leaf of a list belongs to the column of the list.
        (
            Footer(283, 1, later()),
            LogicalType,
            2555,
            Some((3, "tags")),
        ),
        // The root of the schema belongs to no column.
        (
            Footer(174, 0, vec![0x5c, 0x0c, 0xf6, 0x27, 0, 0]),
            LogicalType,
            2555,
            None,
        ),
    ] {
        let bytes = edit.apply(file);
        let source =
            Source::from_bytes(Alias::lookup("parquet").expect("installed carrier"), &bytes);
        let Err(Error::Profile(refused)) = read(&profile, source, false, &stop) else {
            panic!("{column:?}: no profile refusal");
        };
        assert_eq!(refused.code, Code::Capability, "{column:?}");
        assert_eq!(refused.location.field, column.map(|c| c.0), "{column:?}");
        let carried = std::error::Error::source(refused.as_ref())
            .and_then(|source| source.downcast_ref::<Error>())
            .expect("physical cause");
        let inferred = describe(
            isotrip_columnar::shipped(
                &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
                isotrip_format::Direction::Read,
            )
            .expect("shipped reader"),
            &bytes,
            Amounts::default(),
            &stop,
        )
        .expect_err("inferred");
        for error in [carried, &inferred] {
            let Error::Annotation(met) = error else {
                panic!("{column:?}: {error}");
            };
            assert_eq!(
                (met.union, met.field, met.column.as_deref()),
                (union, field, column.map(|c| c.1))
            );
        }
    }
}

/// A known annotation outside the operation set has the same refusal with
/// declared fields and with an inferred schema.
#[test]
fn a_known_annotation_outside_the_profile_is_not_an_unknown_one() {
    let stop = Cancellation::default();
    let profile = profile(
        REQUIRED,
        &Alias::lookup("parquet").expect("installed carrier"),
        Amounts::default(),
    );
    for (name, edit) in [
        ("UUID", Edit::Set(186, &[0xec])),
        ("TIME in milliseconds", Edit::Set(230, &[0x7c])),
    ] {
        let case = unsupported(name, edit);
        let bytes = case.edit.apply(file!("required.parquet"));
        assert_refused(
            &profile,
            Alias::lookup("parquet").expect("installed carrier"),
            &bytes,
            &case,
        );
        let inferred = describe(
            isotrip_columnar::shipped(
                &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
                isotrip_format::Direction::Read,
            )
            .expect("shipped reader"),
            &bytes,
            Amounts::default(),
            &stop,
        )
        .expect_err(name);
        assert_eq!(variant(&inferred), Variant::Unsupported, "{name}");
    }
}

#[test]
fn damaged_matrix_streams_are_refused() {
    let stop = Cancellation::default();
    let file = file!("matrix.arrow");
    for (name, edit, expected) in [
        ("missing end marker", Edit::Keep(440), Variant::Excluded),
        ("trailing octet", Edit::Add(&[0]), Variant::Invalid),
        ("second schema", Edit::Restart(440), Variant::Invalid),
    ] {
        let refused = Matrices::installed()
            .read(&edit.apply(file), Amounts::default(), &stop)
            .expect_err(name);
        assert_eq!(variant(&refused), expected, "{name}");
    }
}

/// The cell ceiling applies to a stored file: it holds twelve cells and three
/// list elements.
#[test]
fn a_cell_ceiling_below_the_file_is_refused() {
    let mut limits = Amounts::default();
    limits.set(Quantity::Cells, 14);
    for (codec, file) in [
        (
            Alias::lookup("arrow").expect("installed carrier"),
            file!("required.arrow"),
        ),
        (
            Alias::lookup("parquet").expect("installed carrier"),
            file!("required.parquet"),
        ),
    ] {
        let case = beyond(
            "cell ceiling",
            Edit::Keep(file.len()),
            Variant::Limit,
            Quantity::Cells,
        );
        assert_refused(&profile(REQUIRED, &codec, limits), codec, file, &case);
    }
}
