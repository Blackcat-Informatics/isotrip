// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Acceptance boundaries shared by the independent native carriers.

use super::*;
use isotrip_profile::{Pin, Store};
use purrdf_hash::sha2::Sha256;

fn profile(codec: Codec, limits: Amounts) -> Profile {
    let token = match codec {
        Codec::Parquet => "parquet-1",
        Codec::ArrowIpc => "arrow-ipc-1",
    };
    let bytes = r#"{
        "language":"isotrip-profile-1","id":"urn:test:events","revision":"1",
        "imports":[],"base":"https://example.org/events/","key":"id","codec":"CODEC",
        "fields":[
            ["id",["text"],"urn:test:id","Semantic"],
            ["value",["scaled","2","-999","999"],"urn:test:value","Datatype"],
            ["when",["utc"],"urn:test:when","Contextual"],
            ["names",["nullable",["sequence",["nullable",["text"]]]],"urn:test:names","Structural"]
        ]
    }"#
    .replace("CODEC", token)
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
    for codec in [Codec::ArrowIpc, Codec::Parquet] {
        let p = profile(codec, Amounts::default());
        for rows in [Vec::new(), cases()] {
            let mut bytes = write(&p, &rows, false, &stop).expect("complete file");
            let opened =
                read(&p, Source::from_bytes(codec, &bytes), false, &stop).expect("reopened");
            assert_eq!(opened.rows(), rows);
            if codec == Codec::Parquet {
                let (fields, inferred) =
                    read_parquet(&bytes, Amounts::default(), &stop).expect("physical schema");
                assert_eq!(inferred, rows);
                assert_eq!(fields[0].name, "id");
            }
            bytes.push(0);
            assert!(read(&p, Source::from_bytes(codec, &bytes), false, &stop).is_err());
        }
    }
}

#[test]
fn semantic_validation_and_limits_precede_publication() {
    let stop = Cancellation::default();
    for codec in [Codec::ArrowIpc, Codec::Parquet] {
        let p = profile(codec, Amounts::default());
        let mut rows = cases();
        let bytes = write(&p, &rows, false, &stop).expect("valid");
        let mut limits = Amounts::default();
        limits[Quantity::Cells] = 15;
        let small = profile(codec, limits);
        assert!(matches!(
            read(&small, Source::from_bytes(codec, &bytes), false, &stop),
            Err(Error::Profile(e)) if e.code == Code::Limit && e.location.limit == Some(Quantity::Cells)
        ));
        for (key, ceiling) in [
            (Quantity::Product, bytes.len() - 1),
            (Quantity::Rows, rows.len()),
        ] {
            let mut limits = Amounts::default();
            limits[key] = ceiling;
            assert!(matches!(write(&profile(codec,limits), &rows,false,&stop),
                Err(Error::Profile(e)) if e.code == Code::Limit && e.location.limit == Some(key)));
        }
        let mut exact = Amounts::default();
        exact[Quantity::Product] = bytes.len();
        assert_eq!(
            write(&profile(codec, exact), &rows, false, &stop).expect("inclusive ceiling"),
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

#[test]
fn matrix_requires_one_schema_and_explicit_end_even_with_zero_rows() {
    let limits = Amounts::default();
    let stop = Cancellation::default();
    for matrix in [
        Vec::new(),
        vec![
            vec!["a".into(), String::new()],
            vec!["003".into(), "b\r\n".into()],
        ],
    ] {
        let data = write_matrix(&matrix, limits, &stop).expect("matrix");
        assert_eq!(read_matrix(&data, limits, &stop).expect("complete"), matrix);
        assert!(read_matrix(&data[..data.len() - 8], limits, &stop).is_err());
        let mut second = data[..data.len() - 8].to_vec();
        second.extend(data);
        assert!(read_matrix(&second, limits, &stop).is_err());
    }
    assert!(write_matrix(&[vec!["x".into()], vec![]], limits, &stop).is_err());
    let mut zero = limits;
    zero[Quantity::Product] = 0;
    assert!(matches!(
        write_matrix(&[], zero, &stop),
        Err(Error::Limit(Quantity::Product))
    ));
    stop.cancel();
    assert!(matches!(
        write_matrix(&[], limits, &stop),
        Err(Error::Cancelled(_))
    ));
}

#[test]
fn damaged_ipc_metadata_is_refused_with_its_fault_and_offset() {
    let limits = Amounts::default();
    let stop = Cancellation::default();
    let mut data = write_matrix(&[vec!["a".into()]], limits, &stop).expect("matrix");
    // The root offset follows the continuation marker and the metadata length.
    data[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    let error = read_matrix(&data, limits, &stop).expect_err("damaged root");
    assert!(matches!(error, Error::Ipc(refusal) if refusal.at == 0));
    assert_eq!(
        error.to_string(),
        "E_TABLE: FlatBuffers offset or length outside the buffer at byte 0"
    );
}

#[test]
fn parquet_refuses_external_chunks_and_conflicting_legacy_annotations() {
    use parquet_format_safe::{
        ConvertedType, FileMetaData,
        thrift::protocol::{TCompactInputProtocol, TCompactOutputProtocol},
    };
    let p = profile(Codec::Parquet, Amounts::default());
    let stop = Cancellation::default();
    let bytes = write(&p, &cases(), false, &stop).expect("valid file");
    let end = bytes.len() - 8;
    let len = number(&mut &bytes[end..]).expect("footer length");
    let start = end - len;
    let footer = FileMetaData::read_from_in_protocol(&mut TCompactInputProtocol::new(
        &bytes[start..end],
        1 << 20,
    ))
    .expect("footer");
    for (kind, code) in [(0, Code::Type), (1, Code::Capability), (2, Code::Type)] {
        let mut changed = footer.clone();
        if kind == 1 {
            changed.row_groups[0].columns[0].file_path = Some("other-file".into());
        } else if kind == 2 {
            changed.row_groups[0].columns[0]
                .meta_data
                .as_mut()
                .expect("chunk")
                .encodings
                .clear();
        } else {
            changed.schema[1].converted_type = Some(ConvertedType::JSON);
        }
        let mut data = bytes[..start].to_vec();
        changed
            .write_to_out_protocol(&mut TCompactOutputProtocol::new(&mut data))
            .expect("footer");
        data.extend(short(data.len() - start).expect("length").to_le_bytes());
        data.extend(b"PAR1");
        assert!(matches!(
            read(&p, Source::from_bytes(Codec::Parquet, &data), false, &stop),
            Err(Error::Profile(e)) if e.code==code && e.location.field==Some(0)
        ));
    }
}
