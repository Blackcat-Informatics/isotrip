// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Acceptance boundaries shared by the independent native carriers.

use super::*;
use crate::operation::{number, short};
use isotrip_profile::{Pin, Profile, Store};
use thin_rust_sha2::Sha256;

/// The fields of the event profile.
const EVENTS: &str = r#"
    ["id",["text"],"urn:test:id","Semantic"],
    ["value",["scaled","2","-999","999"],"urn:test:value","Datatype"],
    ["when",["utc"],"urn:test:when","Contextual"],
    ["names",["nullable",["sequence",["nullable",["text"]]]],"urn:test:names","Structural"]
"#;

fn profile(codec: &Alias, limits: Amounts) -> Profile {
    compiled(codec, limits, EVENTS)
}

/// Text fields `id`, `c1`, `c2` and onward, `width` in all.
fn text_fields(width: usize) -> String {
    (0..width)
        .map(|i| match i {
            0 => r#"["id",["text"],"urn:test:id","Semantic"]"#.to_owned(),
            _ => format!(r#"["c{i}",["text"],"urn:test:c{i}","Semantic"]"#),
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// A profile of the given fields whose key is the field `id`.
fn compiled(codec: &Alias, limits: Amounts, fields: &str) -> Profile {
    let token = &codec.token;
    let bytes = format!(
        r#"{{
        "language":"isotrip-profile-1","id":"urn:test:events","revision":"1",
        "imports":[],"base":"https://example.org/events/","key":"id","codec":"{token}",
        "fields":[{fields}]
    }}"#
    )
    .into_bytes();
    let pin = Pin {
        id: "urn:test:events".into(),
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
    .expect("event profile")
}

fn cases() -> Table {
    let names = vec![
        None,
        Some(String::new()),
        Some("é".to_owned()),
        Some("é".to_owned()),
    ];
    [
        ("A", Cell::Null),
        ("B", Cell::List(vec![])),
        ("C", Cell::List(names)),
    ]
    .into_iter()
    .map(|(id, list)| {
        vec![
            Cell::Text(id.to_owned()),
            Cell::Scaled(-201),
            Cell::Utc(-1000),
            list,
        ]
    })
    .collect()
}

#[test]
fn complete_files_preserve_order_and_nested_nulls_and_reject_trailing_data() {
    let stop = Cancellation::default();
    for codec in [
        Alias::lookup("arrow").expect("installed carrier"),
        Alias::lookup("parquet").expect("installed carrier"),
    ] {
        let p = profile(&codec, Amounts::PORTABLE);
        for rows in [Vec::new(), cases()] {
            let mut bytes = write(&p, &rows, false, &stop).expect("complete file");
            let opened = read(&p, Source::from_bytes(codec.clone(), &bytes), false, &stop)
                .expect("reopened");
            assert_eq!(opened.rows(), rows);
            if codec == Alias::lookup("parquet").expect("installed carrier") {
                let (fields, inferred) = describe(
                    shipped(
                        &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
                        isotrip_format::Direction::Read,
                    )
                    .expect("shipped reader"),
                    &bytes,
                    Amounts::PORTABLE,
                    &stop,
                )
                .expect("physical schema");
                assert_eq!(inferred, rows);
                assert_eq!(fields[0].name, "id");
            }
            bytes.push(0);
            assert!(read(&p, Source::from_bytes(codec.clone(), &bytes), false, &stop).is_err());
        }
    }
}

#[test]
fn a_null_list_hides_its_children_but_the_reader_checks_and_charges_them() {
    let mut bytes = *include_bytes!("../tests/files/nulls.arrow");
    // Exchange the validity of rows 0 and 7. The null count stays the same
    // and the offsets of the null list still span the child "yz".
    assert_eq!(bytes[1176], 0xee);
    bytes[1176] = 0x6f;
    let stop = Cancellation::default();
    let codec = Alias::lookup("arrow").expect("installed carrier");
    let plan = shipped(&codec, Direction::Read).expect("array reader");
    let mut limits = Amounts::PORTABLE;
    // Column names take 21 bytes, id and label take 29 and the children take 4.
    limits.set(Quantity::Text, 54);
    let (_, rows) = describe(plan, &bytes, limits, &stop).expect("valid hidden child");
    assert_eq!(rows[0][4], Cell::List(Vec::new()));
    assert_eq!(rows[7][4], Cell::Null);
    bytes[1274] = 0xff;
    assert!(matches!(
        describe(plan, &bytes, limits, &stop),
        Err(Error::Utf8(_))
    ));
    limits.set(Quantity::Text, 53);
    assert!(matches!(
        describe(plan, &bytes, limits, &stop),
        Err(Error::Limit(Quantity::Text))
    ));
}

#[test]
fn a_profile_alias_requires_the_declared_position_of_both_markers() {
    let stop = Cancellation::default();
    let limits = Amounts::PORTABLE;
    let codec = Alias::lookup("parquet").expect("installed carrier");
    let profile = profile(&codec, limits);
    // An empty table has no absolute chunk offsets to move with the trailer.
    let mut bytes = write(&profile, &[], false, &stop).expect("empty table");
    bytes.rotate_right(4);
    let mut spec = isotrip_format::definition(&codec).expect("shipped definition");
    let isotrip_format::Storage::Rows(binding) = &mut spec.storage else {
        panic!("rows definition");
    };
    binding.read[1] = Algorithm::Prefix;
    let plan = registry()
        .compile(spec, Direction::Read)
        .expect("valid double prefix");
    assert!(describe(&plan, &bytes, limits, &stop).is_ok());
    let source = Source::from_bytes(codec, &bytes);
    assert!(matches!(
        read_with(&plan, &profile, source, limits, false, &stop),
        Err(Error::Contract(Code::Bind))
    ));
}

#[test]
fn caller_supplied_enum_labels_constrain_both_table_directions() {
    let stop = Cancellation::default();
    let limits = Amounts::PORTABLE;
    let mut fields = [Field {
        name: "state".into(),
        kind: Kind::Text,
        nullable: false,
    }];
    let rows = [vec![Cell::Text("pending".into())]];
    for name in ["arrow", "parquet"] {
        let codec = Alias::lookup(name).expect("installed carrier");
        let writer = shipped(&codec, Direction::Write).expect("writer");
        let reader = shipped(&codec, Direction::Read).expect("reader");
        fields[0].kind = Kind::Enum(vec!["pending".into()]);
        let bytes =
            write_table(writer, reader, &fields, &rows, limits, &stop).expect("known label");
        fields[0].kind = Kind::Enum(vec!["complete".into()]);
        assert!(matches!(
            write_table(writer, reader, &fields, &rows, limits, &stop),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            read_table(reader, &fields, &bytes, limits, &stop),
            Err(Error::Invalid(_))
        ));
    }
}

#[test]
fn a_declared_decimal_range_constrains_both_table_directions() {
    let stop = Cancellation::default();
    let limits = Amounts::PORTABLE;
    let fields = |high| {
        [Field {
            name: "amount".into(),
            kind: Kind::Scaled {
                scale: 2,
                low: -high,
                high,
            },
            nullable: false,
        }]
    };
    let rows = [vec![Cell::Scaled(999)], vec![Cell::Scaled(1000)]];
    for name in ["arrow", "parquet"] {
        let codec = Alias::lookup(name).expect("installed carrier");
        let writer = shipped(&codec, Direction::Write).expect("writer");
        let reader = shipped(&codec, Direction::Read).expect("reader");
        let bytes =
            write_table(writer, reader, &fields(1000), &rows, limits, &stop).expect("in range");
        let refused = Error::Invalid("decimal coefficient outside declaration").to_string();
        for error in [
            write_table(writer, reader, &fields(999), &rows, limits, &stop).map(|_| ()),
            read_table(reader, &fields(999), &bytes, limits, &stop).map(|_| ()),
        ] {
            assert_eq!(error.expect_err("out of range").to_string(), refused);
        }
    }
}

#[test]
fn a_supplied_precision_decides_which_scaled_values_a_profile_holds() {
    let stop = Cancellation::default();
    let limits = Amounts::PORTABLE;
    let fields = r#"
        ["id",["text"],"urn:test:id","Semantic"],
        ["fine",["scaled","9","-2147483648","2147483647"],"urn:test:fine","Datatype"]
    "#;
    let row = |id: &str, n| vec![Cell::Text(id.to_owned()), Cell::Scaled(n)];
    let rows = [row("A", 999_999_999), row("B", -999_999_999)];
    for name in ["arrow", "parquet"] {
        let codec = Alias::lookup(name).expect("installed carrier");
        let profile = compiled(&codec, limits, fields);
        // The shipped definition declares eight digits.
        let error = write(&profile, &rows, false, &stop).expect_err("scale above precision");
        assert_eq!(error.code(), Code::Excluded);
        let mut spec = isotrip_format::definition(&codec).expect("shipped definition");
        let isotrip_format::Storage::Rows(binding) = &mut spec.storage else {
            panic!("rows definition");
        };
        binding.precision = 9;
        let plan = |direction| {
            registry()
                .compile(spec.clone(), direction)
                .expect("nine digits")
        };
        let (writer, reader) = (plan(Direction::Write), plan(Direction::Read));
        let emit =
            |rows: &[Row]| write_with(&writer, &reader, &profile, rows, limits, false, &stop);
        let bytes = emit(&rows).expect("nine digits");
        let source = Source::from_bytes(codec, &bytes);
        let opened = read_with(&reader, &profile, source, limits, false, &stop).expect("reopened");
        assert_eq!(opened.rows(), rows);
        let inverse = profile
            .recover(opened.dataset(), false, &stop)
            .expect("inverse of nine fractional digits");
        assert_eq!(inverse.rows(), rows);
        let spelled = profile.fields()[1].display_cell(&rows[1][1], 64, &Cancellation::default());
        assert_eq!(spelled.as_deref(), Ok("-0.999999999"));
        let error = emit(&[row("C", 1_000_000_000)]).expect_err("ten digits");
        assert_eq!(error.code(), Code::Type);
    }
}

#[test]
fn a_type_that_the_definition_omits_is_excluded() {
    let stop = Cancellation::default();
    let limits = Amounts::PORTABLE;
    let codec = Alias::lookup("arrow").expect("installed carrier");
    let bytes = include_bytes!("../tests/files/bounds.arrow");
    let reader = shipped(&codec, Direction::Read).expect("reader");
    let (fields, _) = describe(reader, bytes, limits, &stop).expect("every type is declared");
    for scalar in [
        isotrip_format::Scalar::Text,
        isotrip_format::Scalar::Decimal,
        isotrip_format::Scalar::Milliseconds,
    ] {
        let mut spec = isotrip_format::definition(&codec).expect("shipped definition");
        let isotrip_format::Storage::Rows(binding) = &mut spec.storage else {
            panic!("rows definition");
        };
        assert!(binding.types.remove(&scalar));
        let plan = registry()
            .compile(spec, Direction::Read)
            .expect("narrower definition");
        // The stream alone selects the type, and then the declared columns do.
        assert!(matches!(
            describe(&plan, bytes, limits, &stop),
            Err(Error::Excluded(..))
        ));
        assert!(matches!(
            read_table(&plan, &fields, bytes, limits, &stop),
            Err(Error::Excluded(..))
        ));
    }
}

#[test]
fn records_keep_the_source_offset_and_require_the_declared_scale() {
    use isotrip_format::{DecimalSpelling, Dialect, records};

    let spec = records(
        "urn:test:measurements".into(),
        Dialect {
            delimiter: b'|',
            quote: b'\'',
            crlf: false,
            null: Some(b'~'),
            allow_plus: true,
            decimal: DecimalSpelling::Fixed,
            utc_seconds: false,
        },
    );
    let plan = registry().compile(spec, Direction::Read).expect("reader");
    let fields = [
        Field {
            name: "label".into(),
            nullable: true,
            kind: Kind::Text,
        },
        Field {
            name: "amount".into(),
            nullable: false,
            kind: Kind::Scaled {
                scale: 2,
                low: -999,
                high: 999,
            },
        },
    ];
    let stop = Cancellation::default();
    let read = |input: &[u8]| read_table(&plan, &fields, input, Amounts::PORTABLE, &stop);
    assert!(matches!(
        read(b"~|0.00\n'it''s\xff'|2.04\n"),
        Err(Error::Utf8(source)) if source.valid_up_to() == 13
    ));
    assert_eq!(
        read(b"'~'|+0.04\n'it''s'|-2.01\n").expect("typed records"),
        [
            vec![Cell::Text("~".into()), Cell::Scaled(4)],
            vec![Cell::Text("it's".into()), Cell::Scaled(-201)],
        ]
    );
    for bad in ["-0.00", "00.00", "0.0", "0.000", "0.1.2", "+-0.12"] {
        assert_eq!(
            read(format!("~|{bad}\n").as_bytes()).expect_err(bad).code(),
            Code::Type
        );
    }
}

#[test]
fn semantic_validation_and_limits_precede_publication() {
    let stop = Cancellation::default();
    for codec in [
        Alias::lookup("arrow").expect("installed carrier"),
        Alias::lookup("parquet").expect("installed carrier"),
    ] {
        let p = profile(&codec, Amounts::PORTABLE);
        let mut rows = cases();
        let bytes = write(&p, &rows, false, &stop).expect("valid");
        let mut limits = Amounts::PORTABLE;
        limits.set(Quantity::Cells, 15);
        let small = profile(&codec, limits);
        assert!(matches!(
            read(&small, Source::from_bytes(codec.clone(), &bytes), false, &stop),
            Err(Error::Profile(e)) if e.code == Code::Limit && e.location.limit == Some(Quantity::Cells)
        ));
        for (key, ceiling) in [
            (Quantity::Product, bytes.len() - 1),
            (Quantity::Rows, rows.len()),
        ] {
            let mut limits = Amounts::PORTABLE;
            limits.set(key, ceiling);
            assert!(matches!(write(&profile(&codec,limits), &rows,false,&stop),
                Err(Error::Profile(e)) if e.code == Code::Limit && e.location.limit == Some(key)));
        }
        let mut exact = Amounts::PORTABLE;
        exact.set(Quantity::Product, bytes.len());
        assert_eq!(
            write(&profile(&codec, exact), &rows, false, &stop).expect("inclusive ceiling"),
            bytes
        );
        rows[2][2] = Cell::Utc(-1001);
        assert!(matches!(
            write(&p, &rows, false, &stop),
            Err(Error::Profile(_))
        ));
        rows[2][2] = Cell::Utc(0);
        rows[2][1] = Cell::Scaled(-1000);
        assert!(matches!(
            write(&p, &rows, false, &stop),
            Err(Error::Profile(_))
        ));
    }
}

/// A physical file keeps the milliseconds of an instant, and the type of whole
/// seconds refuses the same cell.
#[test]
fn files_keep_the_milliseconds_of_an_instant() {
    let stop = Cancellation::default();
    let field = |ty: &str| {
        format!(
            r#"["id",["text"],"urn:test:id","Semantic"],["at",["{ty}"],"urn:test:at","Contextual"]"#
        )
    };
    let rows: Table = [("a", -1), ("b", 0), ("c", 1250)]
        .map(|(id, ms)| vec![Cell::Text(id.into()), Cell::Utc(ms)])
        .into();
    for name in ["parquet", "arrow"] {
        let codec = Alias::lookup(name).expect("installed carrier");
        let instants = compiled(&codec, Amounts::PORTABLE, &field("instant"));
        let seconds = compiled(&codec, Amounts::PORTABLE, &field("utc"));
        let bytes = write(&instants, &rows, false, &stop).expect("complete file");
        let source = || Source::from_bytes(codec.clone(), &bytes);
        let opened = read(&instants, source(), false, &stop).expect("reopened");
        assert_eq!(opened.rows(), rows);
        for refused in [
            write(&seconds, &rows, false, &stop).err(),
            read(&seconds, source(), false, &stop).err(),
        ] {
            assert!(matches!(refused, Some(Error::Profile(e)) if e.code == Code::Type));
        }
    }
}

#[test]
fn matrix_requires_one_schema_and_explicit_end_even_with_zero_rows() {
    let limits = Amounts::PORTABLE;
    let stop = Cancellation::default();
    for matrix in [
        Vec::new(),
        vec![
            vec!["a".into(), String::new()],
            vec!["003".into(), "b\r\n".into()],
        ],
    ] {
        let data = Matrices::installed()
            .write(&matrix, limits, &stop)
            .expect("matrix");
        assert_eq!(
            Matrices::installed()
                .read(&data, limits, &stop)
                .expect("complete"),
            matrix
        );
        assert!(
            Matrices::installed()
                .read(&data[..data.len() - 8], limits, &stop)
                .is_err()
        );
        let mut second = data[..data.len() - 8].to_vec();
        second.extend(data);
        assert!(Matrices::installed().read(&second, limits, &stop).is_err());
    }
    assert!(
        Matrices::installed()
            .write(&[vec!["x".into()], vec![]], limits, &stop)
            .is_err()
    );
    let mut zero = limits;
    zero.set(Quantity::Product, 0);
    assert!(matches!(
        Matrices::installed().write(&[], zero, &stop),
        Err(Error::Limit(Quantity::Product))
    ));
    stop.cancel();
    assert!(matches!(
        Matrices::installed().write(&[], limits, &stop),
        Err(Error::Cancelled(_))
    ));
}

#[test]
fn matrix_readback_accepts_only_the_exact_cells() {
    let limits = Amounts::PORTABLE;
    let stop = Cancellation::default();
    let alias = isotrip_format::matrix_binding();
    let mut spec = isotrip_format::definition(&alias).expect("matrix definition");
    let isotrip_format::Storage::Rows(binding) = &mut spec.storage else {
        panic!("rows definition");
    };
    // One row for each batch, so that the comparison crosses batches.
    binding.group_rows = Some(1);
    let batched = Matrices(
        isotrip_format::Directions::compile(&registry(), spec).expect("matrix directions"),
    );
    let table = |rows: &[&[&str]]| -> Vec<Vec<String>> {
        rows.iter()
            .map(|row| row.iter().map(|&s| s.to_owned()).collect())
            .collect()
    };
    let expected = table(&[&["a", "b"], &["c", "d"]]);
    for (stored, same) in [
        (expected.clone(), true),
        (table(&[&["a", "b"], &["c", "D"]]), false),
        (table(&[&["a", "b"]]), false),
        (table(&[&["a", "b"], &["c", "d"], &["e", "f"]]), false),
        (table(&[&["a"], &["c"]]), false),
        (table(&[&["a", "b", ""], &["c", "d", ""]]), false),
        (Vec::new(), false),
    ] {
        for pair in [Matrices::installed(), &batched] {
            let data = pair.write(&stored, limits, &stop).expect("matrix");
            let mut meter = Meter::new(limits, &stop, pair.0.reader()).expect("reader");
            assert_eq!(
                meter.matches_text(&data, &expected).expect("readable"),
                same,
                "{stored:?}"
            );
        }
    }
}

#[test]
fn damaged_ipc_metadata_is_refused_with_its_fault_and_offset() {
    let limits = Amounts::PORTABLE;
    let stop = Cancellation::default();
    let mut data = Matrices::installed()
        .write(&[vec!["a".into()]], limits, &stop)
        .expect("matrix");
    // The root offset follows the continuation marker and the metadata length.
    data[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    let error = Matrices::installed()
        .read(&data, limits, &stop)
        .expect_err("damaged root");
    assert!(matches!(error, Error::Ipc(refusal) if refusal.at == 0));
    assert_eq!(
        error.to_string(),
        "E_TABLE: FlatBuffers offset or length outside the buffer at byte 0"
    );
}

#[test]
fn parquet_refuses_external_chunks_and_conflicting_legacy_annotations() {
    use crate::parquet::format::{ConvertedType, FileMetaData, Standalone};
    let p = profile(
        &Alias::lookup("parquet").expect("installed carrier"),
        Amounts::PORTABLE,
    );
    let stop = Cancellation::default();
    let bytes = write(&p, &cases(), false, &stop).expect("valid file");
    let end = bytes.len() - 8;
    let len = number(&mut &bytes[end..]).expect("footer length");
    let start = end - len;
    let (footer, _) = FileMetaData::read(&bytes[start..end], 1 << 20).expect("footer");
    for (kind, code) in [
        (0, Code::Type),
        (1, Code::Excluded),
        (2, Code::Type),
        (3, Code::Type),
    ] {
        let mut changed = footer.clone();
        if kind == 1 {
            changed.row_groups[0].columns[0].file_path = Some("other-file");
        } else if kind == 2 {
            changed.row_groups[0].columns[0]
                .meta_data
                .as_mut()
                .expect("chunk")
                .encodings
                .clear();
        } else if kind == 3 {
            changed.schema[1].repetition_type = None;
        } else {
            // A conflicting legacy annotation: JSON, which is 19.
            changed.schema[1].converted_type = Some(ConvertedType(19));
        }
        let mut data = bytes[..start].to_vec();
        changed.write(&mut data).expect("footer");
        data.extend(short(data.len() - start).expect("length").to_le_bytes());
        data.extend(b"PAR1");
        assert!(matches!(
            read(&p, Source::from_bytes(Alias::lookup("parquet").expect("installed carrier"), &data), false, &stop),
            Err(Error::Profile(e)) if e.code==code && e.location.field==Some(0)
        ));
    }
}

/// The stored file of three rows without nullable columns. Its first page
/// header starts at 4 and its footer spans 158 to 432.
const REQUIRED: &[u8] = include_bytes!("../tests/files/required.parquet");

/// Replace the octet `stored` at `at` in [`REQUIRED`] by `damaged`. The
/// stored file reads; the changed file is refused by the Thrift decoder,
/// which a profile reports as [`Code::Type`]. Returns the kind of the
/// refusal.
fn damaged_thrift(at: usize, stored: u8, damaged: u8) -> PageFault {
    let stop = Cancellation::default();
    let limits = Amounts::PORTABLE;
    assert_eq!(REQUIRED[at], stored);
    describe(
        shipped(
            &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
            isotrip_format::Direction::Read,
        )
        .expect("shipped reader"),
        REQUIRED,
        limits,
        &stop,
    )
    .expect("stored file");
    let mut bytes = REQUIRED.to_vec();
    bytes[at] = damaged;
    let error = describe(
        shipped(
            &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
            isotrip_format::Direction::Read,
        )
        .expect("shipped reader"),
        &bytes,
        limits,
        &stop,
    )
    .expect_err("damaged file");
    let Error::Parquet(refusal) = error else {
        panic!("not a Thrift refusal: {error}");
    };
    let reported = contextual(
        profile(
            &Alias::lookup("parquet").expect("installed carrier"),
            limits,
        )
        .binding()
        .root,
        Location::default(),
        error,
    );
    assert!(matches!(reported, Error::Profile(e) if e.code == Code::Type));
    refusal.kind
}

/// `PageHeader.type` is an `i32` in the definition. The first page header
/// of the file declares the field `I64` in its field header.
#[test]
fn a_page_header_field_of_another_wire_type_is_refused() {
    assert_eq!(damaged_thrift(4, 0x15, 0x16), PageFault::FieldType(1));
}

/// `FileMetaData.version` is an `i32` in the definition. The footer
/// declares the field `I64` in its field header.
#[test]
fn a_footer_field_of_another_wire_type_is_refused() {
    assert_eq!(damaged_thrift(158, 0x15, 0x16), PageFault::FieldType(1));
}

/// `FileMetaData.schema` is a list of structs. Its list header declares
/// seven `I32` elements.
#[test]
fn a_list_of_structs_that_declares_integer_elements_is_refused() {
    assert_eq!(damaged_thrift(161, 0x7c, 0x75), PageFault::ElementType);
}

/// `ColumnMetaData.encodings` is a list of `i32`. Its list header declares
/// two binary elements.
#[test]
fn a_list_of_integers_that_declares_binary_elements_is_refused() {
    assert_eq!(damaged_thrift(299, 0x25, 0x28), PageFault::ElementType);
}

/// A struct ends with a stop field, one octet of zero. The last octet of
/// the footer is `0x80`, a field header of the type `0`, which the
/// protocol does not define.
#[test]
fn a_final_stop_octet_that_is_not_zero_is_refused() {
    assert_eq!(damaged_thrift(431, 0x00, 0x80), PageFault::UnknownType);
}

/// A table as wide as the default ceiling of `Fields`, 4,096 text columns
/// in one row group, is written through a profile and read back through it
/// and by the structural reader under the same limits.
#[test]
fn a_parquet_table_as_wide_as_the_field_ceiling_reads_back_under_the_default_limits() {
    let limits = Amounts::PORTABLE;
    let width = limits[Quantity::Fields];
    let p = compiled(
        &Alias::lookup("parquet").expect("installed carrier"),
        limits,
        &text_fields(width),
    );
    let rows: Table = vec![(0..width).map(|i| Cell::Text(format!("v{i}"))).collect()];
    let stop = Cancellation::default();
    let bytes = write(&p, &rows, false, &stop).expect("written through the profile");
    let opened = read(
        &p,
        Source::from_bytes(Alias::lookup("parquet").expect("installed carrier"), &bytes),
        false,
        &stop,
    )
    .expect("read through the profile");
    assert_eq!(opened.rows(), rows);
    let (fields, inferred) = describe(
        shipped(
            &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
            isotrip_format::Direction::Read,
        )
        .expect("shipped reader"),
        &bytes,
        limits,
        &stop,
    )
    .expect("read without a profile");
    assert_eq!((fields.len(), inferred), (width, rows));
}

/// A footer that the allowance of the reader holds under the default
/// limits: 5,530 row groups of four columns, which one 16th of scratch does
/// not hold.
#[test]
fn footers_of_many_row_groups_decode_under_the_default_allowance() {
    use crate::parquet::format::{FileMetaData, Standalone};
    let limits = Amounts::PORTABLE;
    let allowance = limits[Quantity::Scratch] / parquet::FOOTER_SHARE;
    let (groups, width) = (5530, 4);
    let p = compiled(
        &Alias::lookup("parquet").expect("installed carrier"),
        limits,
        &text_fields(width),
    );
    let row = (0..width).map(|i| Cell::Text(format!("v{i}"))).collect();
    let bytes = write(&p, &[row], false, &Cancellation::default()).expect("one row group");
    let end = bytes.len() - 8;
    let len = number(&mut &bytes[end..]).expect("footer length");
    let (mut footer, _) = FileMetaData::read(&bytes[end - len..end], 1 << 20).expect("footer");
    footer.row_groups = vec![footer.row_groups[0].clone(); groups];
    let mut many = Vec::new();
    footer.write(&mut many).expect("footer of many row groups");
    let (decoded, used) = FileMetaData::read(&many, allowance).expect("under the allowance");
    assert_eq!((decoded.row_groups.len(), used), (groups, many.len()));
}

/// The stops in [`REQUIRED`] of the first page header, of the metadata of
/// its first column and of its footer.
const PAGE_STOP: usize = 20;
const COLUMN_STOP: usize = 317;
const FOOTER_STOP: usize = 431;

/// [`REQUIRED`] with a field inserted before the stop at `at`, in the long
/// form of a field header: the Thrift type `wire`, the identifier `id` and
/// the encoded `value`. A field in the first page header moves the pages
/// after it, so the footer is written again with the sizes and offsets
/// that follow.
fn with_field(at: usize, wire: u8, id: u8, value: &[u8]) -> Vec<u8> {
    use crate::parquet::format::{FileMetaData, Standalone};
    let zigzag = u16::from(id) * 2;
    let low = u8::try_from(zigzag & 0x7f).expect("seven bits");
    let high = u8::try_from(zigzag >> 7).expect("seven bits");
    let header = if high == 0 {
        vec![wire, low]
    } else {
        vec![wire, low | 0x80, high]
    };
    let field = [header.as_slice(), value].concat();
    let end = REQUIRED.len() - 8;
    let mut start = end - number(&mut &REQUIRED[end..]).expect("footer length");
    let mut bytes = [&REQUIRED[..at], &field, &REQUIRED[at..end]].concat();
    if at < start {
        let shift = i64::try_from(field.len()).expect("shift");
        let (mut meta, _) = FileMetaData::read(&REQUIRED[start..end], 1 << 20).expect("footer");
        let group = &mut meta.row_groups[0];
        group.total_byte_size += shift;
        group.total_compressed_size = group.total_compressed_size.map(|n| n + shift);
        for (i, chunk) in group.columns.iter_mut().enumerate() {
            let column = chunk.meta_data.as_mut().expect("column metadata");
            if i == 0 {
                column.total_compressed_size += shift;
                column.total_uncompressed_size += shift;
            } else {
                column.data_page_offset += shift;
            }
        }
        start += field.len();
        bytes.truncate(start);
        meta.write(&mut bytes).expect("footer");
    }
    bytes.extend(short(bytes.len() - start).expect("length").to_le_bytes());
    bytes.extend(b"PAR1");
    bytes
}

/// The installed binding excludes these metadata fields. A second header
/// on a data page contradicts the tag. The reader skips each insertion
/// under field identifier 100, which release 2.10.0 leaves unnamed.
#[test]
fn excluded_metadata_and_contradictory_page_headers_have_distinct_errors() {
    let stop = Cancellation::default();
    let limits = Amounts::PORTABLE;
    let p = profile(
        &Alias::lookup("parquet").expect("installed carrier"),
        limits,
    );
    for (name, at, wire, id, value) in [
        ("offset of the index page", COLUMN_STOP, 0x06, 10, &[0][..]),
        ("offset of the dictionary page", COLUMN_STOP, 0x06, 11, &[0]),
        ("offset of the Bloom filter", COLUMN_STOP, 0x06, 14, &[0]),
        (
            "key-value metadata of a column",
            COLUMN_STOP,
            0x09,
            8,
            &[0x1c, 0x18, 1, b'k', 0],
        ),
        ("encryption algorithm", FOOTER_STOP, 0x0c, 8, &[0]),
        ("signing key", FOOTER_STOP, 0x08, 9, &[1, b'k']),
        ("header of an index page", PAGE_STOP, 0x0c, 6, &[0]),
        ("header of a dictionary page", PAGE_STOP, 0x0c, 7, &[0]),
    ] {
        let neighbor = with_field(at, wire, 100, value);
        describe(
            shipped(
                &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
                isotrip_format::Direction::Read,
            )
            .expect("shipped reader"),
            &neighbor,
            limits,
            &stop,
        )
        .expect(name);
        let error = describe(
            shipped(
                &isotrip_format::Alias::lookup("parquet").expect("installed carrier"),
                isotrip_format::Direction::Read,
            )
            .expect("shipped reader"),
            &with_field(at, wire, id, value),
            limits,
            &stop,
        )
        .expect_err(name);
        let (expected, identity) = if at == PAGE_STOP {
            assert!(matches!(error, Error::Invalid(_)), "{name}: {error}");
            (Code::Type, p.binding().root.id.as_str())
        } else {
            assert!(matches!(error, Error::Excluded(..)), "{name}: {error}");
            (Code::Excluded, "/parquet-1")
        };
        let reported = contextual(p.binding().root, Location::default(), error);
        assert!(
            matches!(&reported, Error::Profile(e) if e.code == expected && e.pin.id.ends_with(identity)),
            "{name}: {reported}"
        );
    }
}

/// A plan of a model other than the rows model is a missing capability at every
/// entry that takes a plan, and no entry reaches the binding that it lacks.
#[test]
fn a_plan_of_another_model_is_a_missing_capability() {
    use isotrip_format::Tables as _;
    let stop = Cancellation::default();
    let limits = Amounts::PORTABLE;
    let host = Registry::new([Algorithm::WholeExtent]);
    let spec = isotrip_format::definition(&Alias::lookup("bytes").expect("installed carrier"))
        .expect("shipped definition");
    let pair = isotrip_format::Directions::compile(&host, spec).expect("a reopenable definition");
    let (reader, writer) = (pair.reader(), pair.writer());
    let code = |result: std::result::Result<(), Code>| result.expect_err("another model");
    assert_eq!(
        code(
            describe(reader, b"x", limits, &stop)
                .map(drop)
                .map_err(|e| e.code())
        ),
        Code::Capability
    );
    assert_eq!(
        code(
            read_table(reader, &[], b"x", limits, &stop)
                .map(drop)
                .map_err(|e| e.code())
        ),
        Code::Capability
    );
    assert_eq!(
        code(
            write_table(writer, reader, &[], &[], limits, &stop)
                .map(drop)
                .map_err(|e| e.code())
        ),
        Code::Capability
    );
    assert_eq!(
        code(Operations.read(reader, &[], b"x", limits, &stop).map(drop)),
        Code::Capability
    );
    assert_eq!(
        code(Operations.write(&pair, &[], &[], limits, &stop).map(drop)),
        Code::Capability
    );
}

/// INVARIANT: the structural check counts each value inside a tree as a cell, up
/// to the ceiling itself, and charges every visit of the validator to `Work`.
#[test]
fn a_structural_check_charges_the_values_inside_a_tree() {
    let stop = Cancellation::default();
    let codec = Alias::lookup("arrow").expect("installed carrier");
    let fields = r#"["id",["text"],"urn:test:id","Semantic"],
        ["flags",["sequence",["boolean"]],"urn:test:flags","Semantic"]"#;
    let profile = compiled(&codec, Amounts::PORTABLE, fields);
    let plan = shipped(&codec, Direction::Read).expect("installed plan");
    let columns: Vec<_> = profile
        .fields()
        .iter()
        .map(|field| Field {
            name: field.name.clone(),
            nullable: field.nullable,
            kind: field.kind.clone(),
        })
        .collect();
    let text = "[true,false,true]";
    let rows = [vec![Cell::Text("A".into()), Cell::Text(text.into())]];
    let check = |cells| {
        let mut limits = Amounts::PORTABLE;
        limits.set(Quantity::Cells, cells);
        let mut meter = Meter::new(limits, &stop, plan)?;
        validate(Columns::Profile(&columns), &rows, &mut meter)
    };
    // Two cells, and the three values of the sequence.
    assert!(check(5).is_ok());
    assert!(matches!(check(4), Err(Error::Limit(Quantity::Cells))));
    let Kind::Tree(expression) = &profile.fields()[1].kind else {
        panic!("a tree kind")
    };
    let mut meter = Meter::new(Amounts::PORTABLE, &stop, plan).expect("rows plan");
    let before = meter.left;
    meter.tree(text, expression).expect("a canonical tree");
    let spent = |key| before[key] - meter.left[key];
    assert_eq!(spent(Quantity::Cells), 3);
    // Parsing, reading and rendering each visit the sequence and its three values.
    assert_eq!(spent(Quantity::Work), text.len() + 3 * 4);
    assert_eq!(spent(Quantity::Scratch), 0);
}

/// REGRESSION: a definition that lists trees and no text writes and reads a
/// declared tree column, and it excludes stored text that no column declares.
#[test]
fn a_definition_of_trees_alone_reads_what_it_writes() {
    let stop = Cancellation::default();
    let domain = isotrip_format::Domain::Sequence(Box::new(isotrip_format::Domain::Boolean));
    let (kind, nullable) = Kind::of(domain);
    let columns = [Field {
        name: "flags".into(),
        nullable,
        kind,
    }];
    let rows = [vec![Cell::Text("[true,false]".into())]];
    for name in ["arrow", "parquet"] {
        let codec = Alias::lookup(name).expect("installed carrier");
        let mut spec = isotrip_format::definition(&codec).expect("shipped definition");
        let isotrip_format::Storage::Rows(binding) = &mut spec.storage else {
            panic!("a rows model")
        };
        binding.types = [isotrip_format::Scalar::Tree].into();
        let spec = std::sync::Arc::new(spec);
        let plan = |direction| registry().compile(spec.clone(), direction).expect(name);
        let (write, read) = (plan(Direction::Write), plan(Direction::Read));
        let mut meter = Meter::new(Amounts::PORTABLE, &stop, &write).expect(name);
        let bytes = emit(&columns, &rows, &mut meter).expect(name);
        let open = |declared| {
            let mut meter = Meter::new(Amounts::PORTABLE, &stop, &read).expect(name);
            decode(declared, &bytes, &mut meter)
        };
        assert_eq!(open(Some(&columns[..])).expect(name).1, rows, "{name}");
        assert!(matches!(open(None), Err(Error::Excluded(..))), "{name}");
    }
}
