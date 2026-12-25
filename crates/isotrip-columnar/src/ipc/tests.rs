// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Refusals of the profile that only a constructed message reaches.

use super::flatbuffers::{At, Builder, ROOT, Value};
use super::{CONTINUE, format};
use crate::{Error, read_matrix};
use isotrip_core::Cancellation;
use isotrip_profile::Amounts;

/// What a stream holds beyond the one-cell matrix that the profile reads.
#[derive(Clone, Copy, PartialEq)]
enum Extra {
    Nothing,
    BigEndian,
    Features,
    Dictionary,
    /// Metadata with this key on the message, the schema or the field.
    Metadata(Place, &'static str),
    Compression,
    VariadicCounts,
    DictionaryBatch,
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Message,
    Schema,
    Field,
}

fn offset(present: bool) -> Value {
    if present {
        Value::Offset
    } else {
        Value::Absent
    }
}

fn metadata(builder: &mut Builder, from: At, key: &str) {
    for item in builder.tables(from, 1) {
        let [name, value] = builder.table(item, [Value::Offset; 2]);
        builder.string(name, key);
        builder.string(value, "x");
    }
}

fn frame(stream: &mut Vec<u8>, message: &[u8], body: &[u8]) {
    stream.extend(CONTINUE);
    stream.extend(u32::try_from(message.len()).expect("length").to_le_bytes());
    stream.extend(message);
    stream.extend(body);
}

fn schema(extra: Extra) -> Vec<u8> {
    let at = |place| matches!(extra, Extra::Metadata(p, _) if p == place);
    let key = match extra {
        Extra::Metadata(_, key) => key,
        _ => "",
    };
    let mut builder = Builder::new(0);
    let [_, _, header, _, on_message] = builder.table(
        ROOT,
        [
            Value::I16(format::V5),
            Value::U8(1),
            Value::Offset,
            Value::Absent,
            offset(at(Place::Message)),
        ],
    );
    if at(Place::Message) {
        metadata(&mut builder, on_message, key);
    }
    let endianness = if extra == Extra::BigEndian {
        Value::I16(1)
    } else {
        Value::Absent
    };
    let [_, fields, on_schema, features] = builder.table(
        header,
        [
            endianness,
            Value::Offset,
            offset(at(Place::Schema)),
            offset(extra == Extra::Features),
        ],
    );
    if at(Place::Schema) {
        metadata(&mut builder, on_schema, key);
    }
    if extra == Extra::Features {
        builder.structs(features, 8, [2_i64.to_le_bytes()].into_iter());
    }
    for field in builder.tables(fields, 1) {
        let [name, _, _, physical, dictionary, _, on_field] = builder.table(
            field,
            [
                Value::Offset,
                Value::Absent,
                Value::U8(5),
                Value::Offset,
                offset(extra == Extra::Dictionary),
                Value::Absent,
                offset(at(Place::Field)),
            ],
        );
        builder.string(name, "c0");
        builder.table(physical, []);
        if extra == Extra::Dictionary {
            builder.table(dictionary, []);
        }
        if at(Place::Field) {
            metadata(&mut builder, on_field, key);
        }
    }
    builder.finish()
}

fn batch(extra: Extra) -> Vec<u8> {
    let tag = if extra == Extra::DictionaryBatch {
        2
    } else {
        3
    };
    let mut builder = Builder::new(0);
    let [_, _, header, _] = builder.table(
        ROOT,
        [
            Value::I16(format::V5),
            Value::U8(tag),
            Value::Offset,
            Value::I64(16),
        ],
    );
    let [_, nodes, buffers, compression, counts] = builder.table(
        header,
        [
            Value::I64(1),
            Value::Offset,
            Value::Offset,
            offset(extra == Extra::Compression),
            offset(extra == Extra::VariadicCounts),
        ],
    );
    let pair = |first: u8, second: u8| {
        let mut octets = [0; 16];
        octets[0] = first;
        octets[8] = second;
        octets
    };
    builder.structs(nodes, 8, [pair(1, 0)].into_iter());
    builder.structs(buffers, 8, [pair(0, 0), pair(0, 8), pair(8, 1)].into_iter());
    if extra == Extra::Compression {
        builder.table(compression, []);
    }
    if extra == Extra::VariadicCounts {
        builder.structs(counts, 8, [1_i64.to_le_bytes()].into_iter());
    }
    builder.finish()
}

fn read(extra: Extra) -> Result<Vec<Vec<String>>, Error> {
    let mut stream = Vec::new();
    frame(&mut stream, &schema(extra), &[]);
    let body = [0, 0, 0, 0, 1, 0, 0, 0, b'a', 0, 0, 0, 0, 0, 0, 0];
    frame(&mut stream, &batch(extra), &body);
    stream.extend(CONTINUE);
    stream.extend([0; 4]);
    read_matrix(&stream, Amounts::default(), &Cancellation::default())
}

#[test]
fn a_constructed_message_is_refused_for_what_the_profile_leaves_out() {
    for extra in [
        Extra::Nothing,
        Extra::Metadata(Place::Message, "note"),
        Extra::Metadata(Place::Schema, "note"),
        Extra::Metadata(Place::Field, "note"),
    ] {
        assert_eq!(read(extra).expect("admitted"), [["a"]]);
    }
    for place in [Place::Message, Place::Schema, Place::Field] {
        let refused = read(Extra::Metadata(place, "ARROW:extension:name"));
        assert!(matches!(refused, Err(Error::Unsupported("extension type"))));
    }
    for (extra, reason) in [
        (Extra::Features, "IPC schema features"),
        (Extra::Dictionary, "IPC dictionary"),
        (Extra::Compression, "IPC compression or variadic buffers"),
        (Extra::VariadicCounts, "IPC compression or variadic buffers"),
    ] {
        assert!(matches!(read(extra), Err(Error::Unsupported(r)) if r == reason));
    }
    for (extra, reason) in [
        (Extra::BigEndian, "IPC byte order"),
        (Extra::DictionaryBatch, "expected record batch"),
    ] {
        assert!(matches!(read(extra), Err(Error::Invalid(r)) if r == reason));
    }
}
