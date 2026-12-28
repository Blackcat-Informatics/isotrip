// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Field defaults of the `Model` derive, read through the JSON, TOML and YAML
//! readers.

use std::borrow::Cow;
use std::error::Error;

use isotrip_tree::assignment::Assignment as Toml;
use isotrip_tree::stream::Stream as Yaml;
use isotrip_value::json::Json;
use isotrip_value::{Decode, InputLimits, Model, decode};
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use {
    isotrip_core as _, isotrip_events as _, isotrip_format as _, purrdf_hash as _, purrdf_lex as _,
    purrdf_xsd as _,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

type Read<T> = Result<T, Box<dyn Error>>;

const LIMITS: InputLimits = InputLimits { max_bytes: 1024 };

fn json<'de, T: Decode<'de>>(text: &'de str) -> Read<T> {
    Ok(decode(&Json::default(), text.as_bytes(), LIMITS)?)
}

fn toml<'de, T: Decode<'de>>(text: &'de str) -> Read<T> {
    Ok(decode(&Toml::default(), text.as_bytes(), LIMITS)?)
}

fn yaml<'de, T: Decode<'de>>(text: &'de str) -> Read<T> {
    Ok(Yaml::default().decode(text)?)
}

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct FontFeatures {
    #[model(default = "calt")]
    ligatures: String,
}

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct FontSettings {
    #[model(default = "Berkeley Mono")]
    family: String,
    #[model(default = 14)]
    size: u16,
    #[model(default)]
    features: FontFeatures,
}

/// An empty document, a document without `features` and a document with an
/// empty `features` table read as the generated `Default` in every format.
#[test]
fn absent_and_empty_nested_tables_read_as_the_generated_default() -> Read<()> {
    let expected = FontSettings {
        family: "Berkeley Mono".to_owned(),
        size: 14,
        features: FontFeatures {
            ligatures: "calt".to_owned(),
        },
    };
    assert_eq!(FontSettings::default(), expected);
    for text in ["{}", r#"{"size":14}"#, r#"{"features":{}}"#] {
        assert_eq!(json::<FontSettings>(text)?, expected, "JSON {text}");
    }
    for text in ["", "size = 14\n", "[features]\n"] {
        assert_eq!(toml::<FontSettings>(text)?, expected, "TOML {text}");
    }
    for text in ["{}", "size: 14\n", "features: {}\n"] {
        assert_eq!(yaml::<FontSettings>(text)?, expected, "YAML {text}");
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Model)]
enum Weight {
    Regular,
    Bold,
}

const COLUMNS: u8 = 80;

fn fallback_fonts() -> Vec<String> {
    vec!["monospace".to_owned()]
}

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct Kinds<'a> {
    #[model(default = "serif")]
    text: Cow<'a, str>,
    #[model(skip, default = "unsaved")]
    note: Box<str>,
    #[model(default = 14)]
    integer: u16,
    #[model(default = -2)]
    negative: i8,
    #[model(default = 1.5)]
    float: f32,
    #[model(default = true)]
    flag: bool,
    #[model(default = Weight::Bold)]
    variant: Weight,
    #[model(default = Some(3))]
    option: Option<u8>,
    #[model(default = vec![1, 2])]
    list: Vec<u8>,
    #[model(default = COLUMNS)]
    constant: u8,
    #[model(default = fallback_fonts())]
    call: Vec<String>,
}

/// Each kind of default expression supplies its value for an absent field,
/// and a field that the document supplies keeps the document's value.
#[test]
fn every_kind_of_default_expression_fills_an_absent_field() -> Read<()> {
    let absent = Kinds {
        text: Cow::Borrowed("serif"),
        note: "unsaved".into(),
        integer: 14,
        negative: -2,
        float: 1.5,
        flag: true,
        variant: Weight::Bold,
        option: Some(3),
        list: vec![1, 2],
        constant: 80,
        call: vec!["monospace".to_owned()],
    };
    assert_eq!(json::<Kinds<'_>>("{}")?, absent);
    assert_eq!(Kinds::default(), absent);

    let supplied = json::<Kinds<'_>>(
        r#"{"text":"sans","integer":9,"negative":-7,"float":2.5,"flag":false,
            "variant":"Regular","option":null,"list":[],"constant":1,"call":[]}"#,
    )?;
    let expected = Kinds {
        text: Cow::Borrowed("sans"),
        note: "unsaved".into(),
        integer: 9,
        negative: -7,
        float: 2.5,
        flag: false,
        variant: Weight::Regular,
        option: None,
        list: Vec::new(),
        constant: 1,
        call: Vec::new(),
    };
    assert_eq!(supplied, expected);
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct Cursor {
    #[model(default = "block")]
    shape: String,
    #[model(default = 500)]
    blink_ms: u32,
}

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct Pane {
    #[model(default)]
    cursor: Cursor,
    #[model(default = 2)]
    padding: u8,
}

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct Window {
    #[model(default)]
    pane: Pane,
    #[model(default = "dark")]
    theme: String,
}

/// Structures nested three deep take their defaults from the field
/// declarations at every level at which the document stops.
#[test]
fn three_nested_structures_default_at_every_depth() -> Read<()> {
    let expected = Window::default();
    assert_eq!(expected.pane.cursor.blink_ms, 500);
    for text in ["{}", r#"{"pane":{}}"#, r#"{"pane":{"cursor":{}}}"#] {
        assert_eq!(json::<Window>(text)?, expected, "JSON {text}");
    }
    assert_eq!(toml::<Window>("[pane.cursor]\n")?, expected);
    assert_eq!(yaml::<Window>("pane: {cursor: {}}\n")?, expected);

    let partial = json::<Window>(r#"{"pane":{"cursor":{"shape":"bar"}}}"#)?;
    assert_eq!(partial.pane.cursor.shape, "bar");
    assert_eq!(partial.pane.cursor.blink_ms, 500);
    assert_eq!((partial.pane.padding, partial.theme.as_str()), (2, "dark"));
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
enum Render {
    Plain,
    #[model(default)]
    Shaped {
        #[model(default = "calt")]
        features: String,
        #[model(default = 2)]
        passes: u8,
    },
}

#[derive(Debug, PartialEq, Model)]
#[model(default)]
struct Margin(#[model(default = 1)] u8, #[model(default = 2)] u8);

/// The default variant of an enum with named fields equals the same variant
/// read with an empty payload, and another variant still reads as itself. A
/// tuple structure equals its empty sequence.
#[test]
fn a_generated_default_equals_its_empty_payload() -> Read<()> {
    let expected = Render::Shaped {
        features: "calt".to_owned(),
        passes: 2,
    };
    assert_eq!(Render::default(), expected);
    assert_eq!(json::<Render>(r#"{"Shaped":{}}"#)?, expected);
    assert_eq!(toml::<Render>("[Shaped]\n")?, expected);
    assert_eq!(yaml::<Render>("Shaped: {}\n")?, expected);
    assert_eq!(json::<Render>(r#""Plain""#)?, Render::Plain);
    assert_eq!(json::<Margin>("[]")?, Margin::default());
    assert_eq!(Margin::default(), Margin(1, 2));
    Ok(())
}

mod doubled {
    //! A field mapping that stores twice the number on the wire.

    use isotrip_value::{
        Decode, Describe, Description, Encode, ModelError, ModelPath, ValueReader, ValueWriter,
    };

    pub(super) fn describe() -> Description {
        u128::describe()
    }

    pub(super) fn encode(
        value: &u128,
        path: &ModelPath<'_>,
        writer: &mut dyn ValueWriter,
    ) -> Result<(), ModelError> {
        (value / 2).encode(path, writer)
    }

    pub(super) fn decode(
        path: &ModelPath<'_>,
        reader: &mut dyn ValueReader<'_>,
    ) -> Result<u128, ModelError> {
        Ok(u128::decode(path, reader)? * 2)
    }
}

#[derive(Debug, PartialEq, Model)]
struct Mixed<T> {
    #[model(default = Vec::new())]
    items: Vec<T>,
    #[model(default)]
    inner: T,
    #[model(skip, default = 7)]
    local: u8,
    #[model(alias = "colour", default = "red")]
    color: String,
    #[model(with = doubled, default = 4)]
    scaled: u128,
}

#[derive(Debug, PartialEq, Model)]
struct Pair(u8, #[model(default = 9)] u8);

/// A default expression leaves generics, `skip`, `alias`, `with` and tuple
/// fields as they are: each still reads a supplied value its own way.
#[test]
fn a_default_expression_keeps_the_other_field_settings() -> Read<()> {
    let absent = Mixed::<u8> {
        items: Vec::new(),
        inner: 0,
        local: 7,
        color: "red".to_owned(),
        scaled: 4,
    };
    assert_eq!(json::<Mixed<u8>>("{}")?, absent);

    let supplied = Mixed::<u8> {
        items: vec![1],
        inner: 5,
        local: 7,
        color: "blue".to_owned(),
        scaled: 6,
    };
    let text = r#"{"items":[1],"inner":5,"colour":"blue","scaled":3}"#;
    assert_eq!(json::<Mixed<u8>>(text)?, supplied);
    assert!(json::<Mixed<u8>>(r#"{"local":1}"#).is_err());

    assert_eq!(json::<Pair>("[1]")?, Pair(1, 9));
    assert_eq!(json::<Pair>("[1,2]")?, Pair(1, 2));
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
struct Required<'a> {
    family: Cow<'a, str>,
    size: u16,
    fallback: Vec<String>,
}

#[derive(Debug, PartialEq, Model)]
struct Defaulted<'a> {
    #[model(default = "Berkeley Mono")]
    family: Cow<'a, str>,
    #[model(default = 14)]
    size: u16,
    #[model(default = fallback_fonts())]
    fallback: Vec<String>,
}

/// A document that supplies every field costs the same allocations whether or
/// not the fields declare defaults, and a supplied borrowed field stays
/// borrowed. The defaults here allocate, so an evaluated default would show.
#[test]
fn a_supplied_field_pays_nothing_for_its_default() -> Read<()> {
    const FULL: &str = r#"{"family":"Iosevka","size":12,"fallback":["serif"]}"#;
    // The first read of each type pays for one-time setup outside the windows.
    drop((json::<Required<'_>>(FULL)?, json::<Defaulted<'_>>(FULL)?));

    let window = CurrentThreadWindow::open();
    let required = json::<Required<'_>>(FULL)?;
    let without = window.close();
    let window = CurrentThreadWindow::open();
    let defaulted = json::<Defaulted<'_>>(FULL)?;
    let with = window.close();
    assert_eq!(with, without);
    assert!(matches!(defaulted.family, Cow::Borrowed("Iosevka")));
    assert_eq!(defaulted.fallback, required.fallback);

    let window = CurrentThreadWindow::open();
    let absent = json::<Defaulted<'_>>(r#"{"size":12}"#)?;
    let filled = window.close();
    assert_eq!(absent.fallback, fallback_fonts());
    assert!(filled.allocations > 0, "{filled:?}");
    Ok(())
}
