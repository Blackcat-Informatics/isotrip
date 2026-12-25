// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Prints the JSON that `serde_json` writes for each structure of
//! `definitions.rs`, and the message it gives for each refusal, as one JSON
//! object that maps a case name to its text.

mod definitions;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use definitions::*;

fn put(records: &mut BTreeMap<String, String>, name: &str, text: String) {
    assert!(records.insert(name.to_owned(), text).is_none(), "{name} repeated");
}

fn write<T: serde::Serialize>(records: &mut BTreeMap<String, String>, name: &str, value: &T) {
    put(records, name, serde_json::to_string(value).expect("serialize"));
}

fn refuse<T: serde::de::DeserializeOwned>(
    records: &mut BTreeMap<String, String>,
    name: &str,
    text: &str,
) {
    match serde_json::from_str::<T>(text) {
        Ok(_) => panic!("{name} was accepted"),
        Err(error) => put(records, name, error.to_string()),
    }
}

fn accept<T: serde::de::DeserializeOwned>(text: &str) -> T {
    serde_json::from_str(text).expect("recorded text reads back")
}

macro_rules! rename {
    ($records:expr, $($module:ident),+) => {$(
        write($records, concat!(stringify!($module), "_fields"),
            &$module::Fields { some_field: 1, other: 2, odd_field: 3 });
        write($records, concat!(stringify!($module), "_variant_some"), &$module::Variants::SomeVariant);
        write($records, concat!(stringify!($module), "_variant_other"), &$module::Variants::Other);
        write($records, concat!(stringify!($module), "_payload"),
            &$module::Payload::Point { x_pos: 4, y_pos: 5 });
    )+};
}

fn main() {
    let mut r = BTreeMap::new();
    let records = &mut r;

    write(records, "skip_if_all_default", &Skipping { note: None, tags: Vec::new(), size: 14 });
    write(
        records,
        "skip_if_all_present",
        &Skipping { note: Some("n".into()), tags: vec!["a".into()], size: 20 },
    );
    let skipped: Skipping = accept("{}");
    assert!(skipped.note.is_none() && skipped.tags.is_empty() && skipped.size == 14);

    rename!(
        records,
        rename_lowercase,
        rename_uppercase,
        rename_pascal,
        rename_camel,
        rename_snake,
        rename_screaming_snake,
        rename_kebab,
        rename_screaming_kebab
    );

    write(records, "strict", &Strict { host: "h".into(), port: 80 });
    refuse::<Strict>(records, "error_unknown_field", r#"{"host":"h","port":80,"extra":1}"#);
    refuse::<Strict>(records, "error_unknown_field_nested_text", r#"{"host":"h","port":80,"extra":{"a":1}}"#);
    write(records, "strict_flat", &StrictFlat { host: "h".into(), inner: Inner { detail: 7 } });
    // The record states what `deny_unknown_fields` does beside `flatten`.
    match serde_json::from_str::<StrictFlat>(r#"{"host":"h","detail":7,"extra":1}"#) {
        Ok(_) => put(records, "strict_flat_unknown", "accepted".to_owned()),
        Err(error) => put(records, "strict_flat_unknown", error.to_string()),
    }
    write(records, "loose", &Loose { host: "h".into() });
    let loose: Loose = accept(r#"{"host":"h","extra":1}"#);
    assert_eq!(loose.host, "h");
    put(records, "loose_unknown_field", "accepted".to_owned());

    write(records, "port", &Port(8080));
    refuse::<Port>(records, "error_port_range", "70000");
    write(records, "label", &Label("Abc".into()));
    let label: Label = accept("\"MiXed\"");
    assert_eq!(label.0, "mixed");

    write(records, "distance", &Distance { length: 5000 });
    write(records, "write_only", &WriteOnly { length: 5000 });
    write(records, "read_only", &ReadOnly { length: 5000 });
    let read: ReadOnly = accept(r#"{"length":5}"#);
    assert_eq!(read.length, 5000);

    write(records, "transparent_named", &Identifier { value: "abc".into() });
    write(records, "transparent_tuple", &Counter(3));

    let mut hashed = HashMap::new();
    hashed.insert("only".to_owned(), 1_u32);
    write(
        records,
        "maps_text",
        &StringMaps {
            ordered: BTreeMap::from([("a".to_owned(), 1), ("b".to_owned(), 2)]),
            hashed,
            set: BTreeSet::from(["x".to_owned(), "y".to_owned()]),
        },
    );
    write(
        records,
        "maps_integer_keys",
        &IntegerKeys { by_number: BTreeMap::from([(1, "a".to_owned()), (20, "b".to_owned())]) },
    );
    write(
        records,
        "maps_enum_keys",
        &EnumKeys { by_color: BTreeMap::from([(Color::Red, 1), (Color::Green, 2)]) },
    );

    write(records, "flatten", &Flat { first: 1, inner: Inner { detail: 2 } });
    write(records, "alias", &Aliased { title: "t".into() });
    let aliased: Aliased = accept(r#"{"label":"old"}"#);
    assert_eq!(aliased.title, "old");
    write(records, "skip", &Skipped { kept: 1, cache: 2 });
    let skipped: Skipped = accept(r#"{"kept":1,"cache":2}"#);
    assert_eq!((skipped.kept, skipped.cache), (1, 0));
    write(records, "tag_internal_record", &Internal::Circle { radius: 3 });
    write(records, "tag_internal_unit", &Internal::Empty);
    write(records, "tag_adjacent_record", &Adjacent::Circle { radius: 3 });
    write(records, "tag_adjacent_newtype", &Adjacent::Wrapped(4));
    write(records, "tag_adjacent_unit", &Adjacent::Empty);
    write(records, "untagged_number", &Plain::Number(5));
    write(records, "untagged_text", &Plain::Text("t".into()));
    write(records, "external_record", &External::Circle { radius: 3 });
    write(records, "external_newtype", &External::Wrapped(4));
    write(records, "external_tuple", &External::Pair(1, 2));
    write(records, "external_unit", &External::Empty);
    write(records, "borrow", &Borrowing { name: "n".into() });

    // What `serde_json` reads, recorded as the text it writes for the value.
    let noted: Noted = accept(r#"{"host":"h"}"#);
    write(records, "read_option_absent", &noted);
    let counts: Counts = accept(r#"{"counts":{"a":1,"a":2}}"#);
    write(records, "read_map_repeated_key", &counts);

    println!("{}", serde_json::to_string_pretty(&r).expect("records"));
}
