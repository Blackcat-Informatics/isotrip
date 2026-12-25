// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Prints the JSON that `serde_json` writes for each structure of
//! `definitions.rs` and for floating-point numbers, unusual characters and
//! `null`, and the message it gives for each refusal, as one JSON object that
//! maps a case name to its text. The object is printed in ASCII: a character
//! outside U+0020 to U+007E in a text is a `\u` escape of the object.

mod definitions;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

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

/// Records the text that `serde_json` writes for the value it reads from
/// `text`.
fn reads<T: serde::Serialize + serde::de::DeserializeOwned>(
    records: &mut BTreeMap<String, String>,
    name: &str,
    text: &str,
) {
    write(records, name, &accept::<T>(text));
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

    floats(records);
    texts(records);
    nulls(records);

    let pretty = serde_json::to_string_pretty(&r).expect("records");
    let mut ascii = String::new();
    for character in pretty.chars() {
        if matches!(character, '\n' | ' '..='~') {
            ascii.push(character);
        } else {
            for unit in character.encode_utf16(&mut [0; 2]) {
                write!(ascii, "\\u{unit:04x}").expect("a string takes text");
            }
        }
    }
    println!("{ascii}");
}

fn floats(records: &mut BTreeMap<String, String>) {
    for (name, value) in [
        ("f64_zero", 0.0_f64),
        ("f64_negative_zero", -0.0),
        ("f64_one", 1.0),
        ("f64_hundred", 100.0),
        ("f64_ten_to_15", 1e15),
        ("f64_ten_to_16", 1e16),
        ("f64_ten_to_21", 1e21),
        ("f64_ten_to_22", 1e22),
        ("f64_tenth", 0.1),
        ("f64_three_tenths", 0.1 + 0.2),
        ("f64_ten_to_minus_5", 1e-5),
        ("f64_ten_to_minus_6", 1e-6),
        ("f64_ten_to_minus_7", 1e-7),
        ("f64_least_subnormal", f64::from_bits(1)),
        ("f64_least_normal", f64::MIN_POSITIVE),
        ("f64_greatest", f64::MAX),
        ("f64_seventeen_digits", 123_456_789.123_456_78),
        ("f64_negative_one", -1.0),
        ("f64_negative_ten_to_21", -1e21),
        ("f64_negative_tenth", -0.1),
        ("f64_negative_ten_to_minus_7", -1e-7),
        ("f64_negative_least_subnormal", -f64::from_bits(1)),
        ("f64_negative_greatest", f64::MIN),
        ("f64_negative_seventeen_digits", -123_456_789.123_456_78),
        // The `f32` values below, as `f64`.
        ("f32_tenth_widened", f64::from(0.1_f32)),
        ("f32_third_widened", f64::from(1.0_f32 / 3.0)),
        // `serde_json` writes `null` for a value that is not finite.
        ("f64_nan", f64::NAN),
        ("f64_infinity", f64::INFINITY),
        ("f64_negative_infinity", f64::NEG_INFINITY),
    ] {
        write(records, name, &value);
    }
    for (name, value) in [
        ("f32_negative_zero", -0.0_f32),
        ("f32_tenth", 0.1),
        ("f32_three_tenths", 0.1 + 0.2),
        ("f32_third", 1.0 / 3.0),
        ("f32_ten_to_12", 1e12),
        ("f32_ten_to_13", 1e13),
        ("f32_ten_to_minus_6", 1e-6),
        ("f32_ten_to_minus_7", 1e-7),
        ("f32_least_subnormal", f32::from_bits(1)),
        ("f32_least_normal", f32::MIN_POSITIVE),
        ("f32_greatest", f32::MAX),
        ("f32_nine_digits", 114.024_994),
        ("f32_negative_tenth", -0.1),
        ("f32_negative_greatest", f32::MIN),
        ("f32_nan", f32::NAN),
        ("f32_infinity", f32::INFINITY),
        ("f32_negative_infinity", f32::NEG_INFINITY),
    ] {
        write(records, name, &value);
    }

    reads::<f64>(records, "read_f64_exponent_upper", "1E5");
    reads::<f64>(records, "read_f64_exponent_plus", "1e+5");
    reads::<f64>(records, "read_f64_exponent_minus_zero", "1e-0");
    reads::<f64>(records, "read_f64_integer", "1");
    reads::<f64>(records, "read_f64_negative_zero", "-0");
    // The exact decimal value of the `f64` nearest 0.1.
    reads::<f64>(
        records,
        "read_f64_long_fraction",
        "0.1000000000000000055511151231257827021181583404541015625",
    );
    // The decimal halfway between 1.0 and the next `f64`.
    reads::<f64>(
        records,
        "read_f64_tie",
        "1.00000000000000011102230246251565404236316680908203125",
    );
    // The exact decimal value of the `f32` nearest 0.1.
    reads::<f32>(records, "read_f32_long_fraction", "0.100000001490116119384765625");
    // A decimal above the value halfway between 1.0 and the next `f32`, by
    // less than an `f64` resolves.
    reads::<f32>(records, "read_f32_above_tie", "1.0000000596046447753906250000001");
    reads::<f32>(records, "read_f32_beyond_range", "1e39");
    refuse::<f64>(records, "error_f64_beyond_range", "1e400");
    refuse::<u8>(records, "error_fraction_into_integer", "1.0");
    refuse::<i32>(records, "error_negative_zero_into_integer", "-0");
    refuse::<f64>(records, "error_null_into_f64", "null");
}

fn texts(records: &mut BTreeMap<String, String>) {
    for character in UNUSUAL.chars() {
        let name = format!("text_u{:04x}", u32::from(character));
        write(records, &name, &character.to_string());
    }
    write(records, "text_member_name", &UnusualName { value: 1 });
    write(records, "text_map_key", &BTreeMap::from([(UNUSUAL.to_owned(), 1_u8)]));

    reads::<String>(records, "read_escape_solidus", r#""\/""#);
    reads::<String>(records, "read_escape_hex_lower", r#""\u004a\u006b""#);
    reads::<String>(records, "read_escape_hex_upper", r#""\u004A\u006B""#);
    reads::<String>(records, "read_escape_surrogate_pair", r#""\ud83d\ude00""#);
    refuse::<String>(records, "error_escape_lone_high", r#""\ud83d""#);
    refuse::<String>(records, "error_escape_lone_low", r#""\ude00""#);
    refuse::<String>(records, "error_escape_unknown", r#""\q""#);
    refuse::<String>(records, "error_raw_control", "\"a\u{1}b\"");
}

fn nulls(records: &mut BTreeMap<String, String>) {
    write(records, "null_field", &Noted { host: "h".into(), note: None });
    write(records, "null_top_level", &None::<u8>);
    write(records, "null_in_sequence", &vec![Some(1_u8), None, Some(3)]);
    write(
        records,
        "null_map_value",
        &BTreeMap::from([("a".to_owned(), None), ("b".to_owned(), Some(1_u8))]),
    );
    write(records, "null_unit", &());
    write(records, "null_some_none", &Some(None::<u8>));
    write(records, "null_some_unit", &Some(()));

    // `null` reads as the outer `None`, so neither `Some` above reads back.
    assert_eq!(accept::<Option<u8>>("null"), None);
    assert_eq!(accept::<Option<Option<u8>>>("null"), None);
    assert_eq!(accept::<Option<()>>("null"), None);
    let noted: Noted = accept(r#"{"host":"h","note":null}"#);
    assert!(noted.note.is_none());
    refuse::<Strict>(records, "error_null_into_field", r#"{"host":"h","port":null}"#);
    refuse::<Skipping>(records, "error_null_into_default_field", r#"{"size":null}"#);
}
