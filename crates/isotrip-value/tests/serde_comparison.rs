// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The JSON text that the model writes for each setting, compared with the
//! text that `serde_json` wrote for the same structure. Each test also reads
//! the recorded text back. `serde_json/README.md` states how the records were
//! made; `serde_json/definitions.rs` holds the `serde` structures that the
//! declarations here mirror. A deliberate difference states both texts.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::error::Error;
use std::fmt::Debug;

use isotrip_value::json::Json;
use isotrip_value::{
    ConversionError, Decode, Encode, InputLimits, Model, ModelError, ModelPath, ValueReader,
    ValueWriter, decode, encode,
};
use {
    isotrip_derive as _, purrdf_hash as _, purrdf_lex as _, purrdf_xsd as _,
    thin_rust_alloc_probe as _,
};

type Outcome<T> = Result<T, Box<dyn Error>>;

const RECORDS: &str = include_str!("serde_json/records.json");

/// The recorded texts by case name, read with the model's own JSON reader.
fn records() -> Outcome<BTreeMap<String, String>> {
    let limits = InputLimits {
        max_bytes: RECORDS.len(),
    };
    Ok(decode(&Json::default(), RECORDS.as_bytes(), limits)?)
}

fn recorded<'a>(records: &'a BTreeMap<String, String>, name: &str) -> Outcome<&'a str> {
    Ok(records
        .get(name)
        .ok_or_else(|| format!("no record {name}"))?)
}

fn write(value: &impl Encode) -> Outcome<String> {
    let mut out = Vec::new();
    encode(&Json::default(), value, &mut out)?;
    Ok(String::from_utf8(out)?)
}

fn read<'de, T: Decode<'de>>(text: &'de str) -> Result<T, ModelError> {
    decode(
        &Json::default(),
        text.as_bytes(),
        InputLimits { max_bytes: 4096 },
    )
}

/// Require the recorded text from the model and the same value from the
/// recorded text.
fn same<T>(records: &BTreeMap<String, String>, name: &str, value: &T) -> Outcome<()>
where
    T: Encode + for<'de> Decode<'de> + PartialEq + Debug,
{
    let text = recorded(records, name)?;
    assert_eq!(write(value)?, text, "{name}");
    assert_eq!(&read::<T>(text)?, value, "{name} reads back");
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
struct Skipping {
    #[model(default, skip_if = Option::is_none)]
    note: Option<String>,
    #[model(default, skip_if = Vec::is_empty)]
    tags: Vec<String>,
    #[model(default = 14, skip_if_default)]
    size: u16,
}

/// `skip_if` and `skip_if_default` match `skip_serializing_if` with a default.
#[test]
fn skip_if_matches_skip_serializing_if() -> Outcome<()> {
    let records = records()?;
    let quiet = Skipping {
        note: None,
        tags: Vec::new(),
        size: 14,
    };
    same(&records, "skip_if_all_default", &quiet)?;
    let full = Skipping {
        note: Some("n".to_owned()),
        tags: vec!["a".to_owned()],
        size: 20,
    };
    same(&records, "skip_if_all_present", &full)
}

macro_rules! renamed {
    ($($module:ident => $rule:tt),+ $(,)?) => {$(
        mod $module {
            use isotrip_value::Model;

            #[derive(Debug, PartialEq, Model)]
            #[model(rename_all = $rule)]
            pub(super) struct Fields {
                pub(super) some_field: u8,
                pub(super) other: u8,
                #[model(rename = "Explicit")]
                pub(super) odd_field: u8,
            }

            #[derive(Debug, PartialEq, Model)]
            #[model(rename_all = $rule)]
            pub(super) enum Variants {
                SomeVariant,
                Other,
            }

            #[derive(Debug, PartialEq, Model)]
            pub(super) enum Payload {
                #[model(rename_all = $rule)]
                Point { x_pos: i32, y_pos: i32 },
            }
        }
    )+};
}

renamed! {
    rename_lowercase => "lowercase",
    rename_uppercase => "UPPERCASE",
    rename_pascal => "PascalCase",
    rename_camel => "camelCase",
    rename_snake => "snake_case",
    rename_screaming_snake => "SCREAMING_SNAKE_CASE",
    rename_kebab => "kebab-case",
    rename_screaming_kebab => "SCREAMING-KEBAB-CASE",
}

/// Each of the eight rules names fields, variants and the fields of a variant
/// as `serde` does, and an explicit `rename` wins.
#[test]
fn rename_all_matches_serde_for_every_rule() -> Outcome<()> {
    let records = records()?;
    macro_rules! compare {
        ($($module:ident),+) => {$(
            same(
                &records,
                concat!(stringify!($module), "_fields"),
                &$module::Fields { some_field: 1, other: 2, odd_field: 3 },
            )?;
            same(&records, concat!(stringify!($module), "_variant_some"), &$module::Variants::SomeVariant)?;
            same(&records, concat!(stringify!($module), "_variant_other"), &$module::Variants::Other)?;
            same(
                &records,
                concat!(stringify!($module), "_payload"),
                &$module::Payload::Point { x_pos: 4, y_pos: 5 },
            )?;
        )+};
    }
    compare!(
        rename_lowercase,
        rename_uppercase,
        rename_pascal,
        rename_camel,
        rename_snake,
        rename_screaming_snake,
        rename_kebab,
        rename_screaming_kebab
    );
    Ok(())
}

/// `serde`'s `deny_unknown_fields` is the derive's default.
#[derive(Debug, PartialEq, Model)]
struct Strict {
    host: String,
    port: u16,
}

#[derive(Debug, PartialEq, Model)]
struct Inner {
    detail: u8,
}

#[derive(Debug, PartialEq, Model)]
struct StrictFlat {
    host: String,
    #[model(flatten)]
    inner: Inner,
}

/// `serde` ignores an unknown field by default; the derive needs the setting
/// to match the record `loose_unknown_field`.
#[derive(Debug, PartialEq, Model)]
#[model(ignore_unknown_fields)]
struct Loose {
    host: String,
}

fn refusal<T: for<'de> Decode<'de> + Debug>(text: &str) -> Outcome<String> {
    match read::<T>(text) {
        Ok(value) => Err(format!("accepted {text} as {value:?}").into()),
        Err(error) => Ok(error.to_string()),
    }
}

/// A derived record refuses the input that `serde_json` refuses under
/// `deny_unknown_fields` and names the same field; the messages differ in
/// their words. Under `ignore_unknown_fields` it accepts what `serde_json`
/// accepts without the attribute.
#[test]
fn unknown_fields_are_refused_where_serde_denies_them() -> Outcome<()> {
    let records = records()?;
    same(
        &records,
        "strict",
        &Strict {
            host: "h".to_owned(),
            port: 80,
        },
    )?;
    let serde_words = recorded(&records, "error_unknown_field")?;
    let words = refusal::<Strict>(r#"{"host":"h","port":80,"extra":1}"#)?;
    assert!(
        serde_words.contains("unknown field `extra`"),
        "{serde_words}"
    );
    assert!(
        words.contains(r#"unknown field "extra", expected one of "host", "port""#),
        "{words}"
    );
    let serde_words = recorded(&records, "error_unknown_field_nested_text")?;
    let words = refusal::<Strict>(r#"{"host":"h","port":80,"extra":{"a":1}}"#)?;
    assert!(
        serde_words.contains("unknown field `extra`"),
        "{serde_words}"
    );
    assert!(words.contains(r#"unknown field "extra""#), "{words}");

    same(
        &records,
        "strict_flat",
        &StrictFlat {
            host: "h".to_owned(),
            inner: Inner { detail: 7 },
        },
    )?;
    let serde_words = recorded(&records, "strict_flat_unknown")?;
    let words = refusal::<StrictFlat>(r#"{"host":"h","detail":7,"extra":1}"#)?;
    assert!(
        serde_words.contains("unknown field `extra`"),
        "{serde_words}"
    );
    assert!(
        words.contains(r#"unknown field "extra", expected one of "host", "detail""#),
        "{words}"
    );

    same(
        &records,
        "loose",
        &Loose {
            host: "h".to_owned(),
        },
    )?;
    assert_eq!(recorded(&records, "loose_unknown_field")?, "accepted");
    let loose = read::<Loose>(r#"{"host":"h","extra":1}"#)?;
    assert_eq!(loose.host, "h");
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
#[model(try_from = u32, into = u32)]
struct Port(u16);

impl TryFrom<u32> for Port {
    type Error = String;

    fn try_from(value: u32) -> Result<Self, String> {
        u16::try_from(value)
            .ok()
            .map(Self)
            .ok_or_else(|| format!("port {value} is out of range"))
    }
}

impl From<&Port> for u32 {
    fn from(port: &Port) -> Self {
        Self::from(port.0)
    }
}

/// `serde` converts an owned clone through `Into`; the model converts a
/// borrowed value through `From<&Label>`, here into a view of its own text.
#[derive(Debug, PartialEq, Model)]
#[model(from = String, into = &'_ str)]
struct Label(String);

impl From<String> for Label {
    fn from(text: String) -> Self {
        Self(text.to_lowercase())
    }
}

impl<'a> From<&'a Label> for &'a str {
    fn from(label: &'a Label) -> Self {
        let Label(text) = label;
        text
    }
}

/// `try_from`, `from` and `into` write the recorded text, read it back
/// through the conversion, and keep the conversion's own refusal.
#[test]
fn conversions_match_serde_from_try_from_and_into() -> Outcome<()> {
    let records = records()?;
    same(&records, "port", &Port(8080))?;
    let serde_words = recorded(&records, "error_port_range")?;
    let Err(error) = read::<Port>("70000") else {
        panic!("an out-of-range port was accepted");
    };
    let cause = error
        .source()
        .and_then(|source| source.downcast_ref::<ConversionError<String>>())
        .ok_or("the refusal keeps no conversion cause")?;
    assert!(
        serde_words.starts_with(cause.cause.as_str()),
        "{serde_words}"
    );

    let label = Label("Abc".to_owned());
    let text = recorded(&records, "label")?;
    assert_eq!(write(&label)?, text);
    assert_eq!(read::<Label>(text)?, Label("abc".to_owned()));
    assert_eq!(read::<Label>(r#""MiXed""#)?, Label("mixed".to_owned()));
    Ok(())
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "encode_with passes the field by reference"
)]
fn kilometers(
    meters: &u32,
    path: &ModelPath<'_>,
    writer: &mut dyn ValueWriter,
) -> Result<(), ModelError> {
    (meters / 1000).encode(path, writer)
}

fn meters(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'_>) -> Result<u32, ModelError> {
    Ok(u32::decode(path, reader)? * 1000)
}

#[derive(Debug, PartialEq, Model)]
struct Distance {
    #[model(encode_with = kilometers, decode_with = meters)]
    length: u32,
}

#[derive(Debug, PartialEq, Model)]
struct WriteOnly {
    #[model(encode_with = kilometers)]
    length: u32,
}

#[derive(Debug, PartialEq, Model)]
struct ReadOnly {
    #[model(decode_with = meters)]
    length: u32,
}

/// `encode_with` and `decode_with` match `serialize_with` and
/// `deserialize_with`, alone and together.
#[test]
fn one_direction_of_with_matches_serialize_with_and_deserialize_with() -> Outcome<()> {
    let records = records()?;
    same(&records, "distance", &Distance { length: 5000 })?;
    let text = recorded(&records, "write_only")?;
    assert_eq!(write(&WriteOnly { length: 5000 })?, text);
    assert_eq!(read::<WriteOnly>(text)?, WriteOnly { length: 5 });
    let text = recorded(&records, "read_only")?;
    assert_eq!(write(&ReadOnly { length: 5000 })?, text);
    assert_eq!(
        read::<ReadOnly>(text)?,
        ReadOnly {
            length: 5000 * 1000
        }
    );
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
#[model(transparent)]
struct Identifier {
    value: String,
}

#[derive(Debug, PartialEq, Model)]
#[model(transparent)]
struct Counter(u32);

/// `transparent` matches `serde` for a named and a positional field.
#[test]
fn transparent_matches_serde() -> Outcome<()> {
    let records = records()?;
    same(
        &records,
        "transparent_named",
        &Identifier {
            value: "abc".to_owned(),
        },
    )?;
    same(&records, "transparent_tuple", &Counter(3))
}

#[derive(Debug, PartialEq, Model)]
struct StringMaps {
    ordered: BTreeMap<String, u32>,
    hashed: HashMap<String, u32>,
    set: BTreeSet<String>,
}

#[derive(Debug, PartialEq, Model)]
struct IntegerKeys {
    by_number: BTreeMap<u32, String>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Model)]
enum Color {
    Red,
    Green,
}

#[derive(Debug, PartialEq, Model)]
struct EnumKeys {
    by_color: BTreeMap<Color, u8>,
}

/// Maps with text and enum keys and sets match `serde_json`. An integer key
/// differs on purpose: `serde_json` writes it as text and the model's JSON
/// writer refuses it.
#[test]
fn standard_maps_match_serde_json_except_integer_keys() -> Outcome<()> {
    let records = records()?;
    same(
        &records,
        "maps_text",
        &StringMaps {
            ordered: BTreeMap::from([("a".to_owned(), 1), ("b".to_owned(), 2)]),
            hashed: HashMap::from([("only".to_owned(), 1)]),
            set: BTreeSet::from(["x".to_owned(), "y".to_owned()]),
        },
    )?;
    same(
        &records,
        "maps_enum_keys",
        &EnumKeys {
            by_color: BTreeMap::from([(Color::Red, 1), (Color::Green, 2)]),
        },
    )?;

    let value = IntegerKeys {
        by_number: BTreeMap::from([(1, "a".to_owned()), (20, "b".to_owned())]),
    };
    let text = recorded(&records, "maps_integer_keys")?;
    assert_eq!(text, r#"{"by_number":{"1":"a","20":"b"}}"#);
    let Err(error) = write(&value) else {
        panic!("the JSON writer accepted an integer key");
    };
    assert_eq!(
        error.to_string(),
        "at .by_number[0]: value is not a text JSON map key"
    );
    assert!(read::<IntegerKeys>(text).is_err());
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
struct Noted {
    host: String,
    note: Option<String>,
}

#[derive(Debug, PartialEq, Model)]
struct NotedDefault {
    host: String,
    #[model(default)]
    note: Option<String>,
}

#[derive(Debug, PartialEq, Model)]
struct Counts {
    counts: BTreeMap<String, u32>,
}

/// Two differences on reading. `serde_json` reads an absent `Option` field as
/// `None`; the model refuses it unless the field has `default`, and then
/// writes the recorded text. `serde_json` keeps the last value of a repeated
/// map key; the model refuses the key.
#[test]
fn absent_options_and_repeated_keys_differ_from_serde() -> Outcome<()> {
    let records = records()?;
    let absent = r#"{"host":"h"}"#;
    let words = refusal::<Noted>(absent)?;
    assert_eq!(words, "at .note: value is not a required model field");
    let read_back = read::<NotedDefault>(absent)?;
    assert_eq!(
        read_back,
        NotedDefault {
            host: "h".to_owned(),
            note: None,
        }
    );
    same(&records, "read_option_absent", &read_back)?;

    let text = recorded(&records, "read_map_repeated_key")?;
    assert_eq!(text, r#"{"counts":{"a":2}}"#);
    let words = refusal::<Counts>(r#"{"counts":{"a":1,"a":2}}"#)?;
    assert!(words.contains("unique JSON object member"), "{words}");
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
struct Flat {
    first: u8,
    #[model(flatten)]
    inner: Inner,
}

#[derive(Debug, PartialEq, Model)]
struct Aliased {
    #[model(rename = "name", alias = "label")]
    title: String,
}

#[derive(Debug, PartialEq, Model)]
struct Skipped {
    kept: u8,
    #[model(skip)]
    cache: u8,
}

#[derive(Debug, PartialEq, Model)]
#[model(tag = "kind")]
enum Internal {
    Circle { radius: u8 },
    Empty,
}

#[derive(Debug, PartialEq, Model)]
#[model(tag = "kind", content = "value")]
enum Adjacent {
    Circle { radius: u8 },
    Wrapped(u8),
    Empty,
}

#[derive(Debug, PartialEq, Model)]
#[model(untagged)]
enum Plain {
    Number(u8),
    Text(String),
}

#[derive(Debug, PartialEq, Model)]
enum External {
    Circle { radius: u8 },
    Wrapped(u8),
    Pair(u8, u8),
    Empty,
}

#[derive(Debug, PartialEq, Model)]
struct Borrowing<'a> {
    name: Cow<'a, str>,
}

/// Require the recorded text from `serde_json` and a refusal from the model in
/// both directions: the JSON writer and reader carry only the external enum
/// form.
fn refused_tag_form<T>(
    records: &BTreeMap<String, String>,
    name: &str,
    serde_text: &str,
    value: &T,
) -> Outcome<()>
where
    T: Encode + for<'de> Decode<'de> + Debug,
{
    let text = recorded(records, name)?;
    assert_eq!(text, serde_text, "{name}");
    let written = write(value).err().map(|error| error.to_string());
    assert_eq!(
        written.as_deref(),
        Some("at <root>: value is not a external enum representation"),
        "{name}"
    );
    assert!(read::<T>(text).is_err(), "{name} reads back");
    Ok(())
}

/// The settings that existed before these, compared on the same terms:
/// `flatten`, `alias`, `skip`, the enum forms and borrowing. The internal,
/// adjacent and untagged forms differ on purpose: the derive describes them,
/// and the JSON writer and reader refuse them where `serde_json` writes the
/// recorded text.
#[test]
fn earlier_settings_match_serde_except_tag_forms() -> Outcome<()> {
    let records = records()?;
    same(
        &records,
        "flatten",
        &Flat {
            first: 1,
            inner: Inner { detail: 2 },
        },
    )?;
    same(
        &records,
        "alias",
        &Aliased {
            title: "t".to_owned(),
        },
    )?;
    assert_eq!(read::<Aliased>(r#"{"label":"old"}"#)?.title, "old");
    let text = recorded(&records, "skip")?;
    assert_eq!(write(&Skipped { kept: 1, cache: 2 })?, text);
    assert_eq!(read::<Skipped>(text)?, Skipped { kept: 1, cache: 0 });
    refused_tag_form(
        &records,
        "tag_internal_record",
        r#"{"kind":"Circle","radius":3}"#,
        &Internal::Circle { radius: 3 },
    )?;
    refused_tag_form(
        &records,
        "tag_internal_unit",
        r#"{"kind":"Empty"}"#,
        &Internal::Empty,
    )?;
    refused_tag_form(
        &records,
        "tag_adjacent_record",
        r#"{"kind":"Circle","value":{"radius":3}}"#,
        &Adjacent::Circle { radius: 3 },
    )?;
    refused_tag_form(
        &records,
        "tag_adjacent_newtype",
        r#"{"kind":"Wrapped","value":4}"#,
        &Adjacent::Wrapped(4),
    )?;
    refused_tag_form(
        &records,
        "tag_adjacent_unit",
        r#"{"kind":"Empty"}"#,
        &Adjacent::Empty,
    )?;
    refused_tag_form(&records, "untagged_number", "5", &Plain::Number(5))?;
    refused_tag_form(
        &records,
        "untagged_text",
        r#""t""#,
        &Plain::Text("t".to_owned()),
    )?;
    same(&records, "external_record", &External::Circle { radius: 3 })?;
    same(&records, "external_newtype", &External::Wrapped(4))?;
    same(&records, "external_tuple", &External::Pair(1, 2))?;
    same(&records, "external_unit", &External::Empty)?;

    let text = recorded(&records, "borrow")?;
    let value = Borrowing {
        name: Cow::Borrowed("n"),
    };
    assert_eq!(write(&value)?, text);
    let read = read::<Borrowing<'_>>(text)?;
    assert!(matches!(read.name, Cow::Borrowed("n")), "{read:?}");
    Ok(())
}
