// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Structures recorded with `serde` and `serde_json`. The recorder serializes
//! one value of each structure and prints the JSON text. The model derive
//! mirrors each structure with `#[model(...)]` settings in
//! `tests/serde_comparison.rs`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

fn fourteen() -> u16 {
    14
}

fn is_fourteen(size: &u16) -> bool {
    *size == 14
}

#[derive(Serialize, Deserialize)]
pub struct Skipping {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default = "fourteen", skip_serializing_if = "is_fourteen")]
    pub size: u16,
}

pub mod rename_lowercase {
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub struct Fields {
        pub some_field: u8,
        pub other: u8,
        #[serde(rename = "Explicit")]
        pub odd_field: u8,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum Variants {
        SomeVariant,
        Other,
    }

    #[derive(Serialize, Deserialize)]
    pub enum Payload {
        #[serde(rename_all = "lowercase")]
        Point { x_pos: i32, y_pos: i32 },
    }
}

pub mod rename_uppercase {
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "UPPERCASE")]
    pub struct Fields {
        pub some_field: u8,
        pub other: u8,
        #[serde(rename = "Explicit")]
        pub odd_field: u8,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "UPPERCASE")]
    pub enum Variants {
        SomeVariant,
        Other,
    }

    #[derive(Serialize, Deserialize)]
    pub enum Payload {
        #[serde(rename_all = "UPPERCASE")]
        Point { x_pos: i32, y_pos: i32 },
    }
}

pub mod rename_pascal {
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct Fields {
        pub some_field: u8,
        pub other: u8,
        #[serde(rename = "Explicit")]
        pub odd_field: u8,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub enum Variants {
        SomeVariant,
        Other,
    }

    #[derive(Serialize, Deserialize)]
    pub enum Payload {
        #[serde(rename_all = "PascalCase")]
        Point { x_pos: i32, y_pos: i32 },
    }
}

pub mod rename_camel {
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Fields {
        pub some_field: u8,
        pub other: u8,
        #[serde(rename = "Explicit")]
        pub odd_field: u8,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub enum Variants {
        SomeVariant,
        Other,
    }

    #[derive(Serialize, Deserialize)]
    pub enum Payload {
        #[serde(rename_all = "camelCase")]
        Point { x_pos: i32, y_pos: i32 },
    }
}

pub mod rename_snake {
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub struct Fields {
        pub some_field: u8,
        pub other: u8,
        #[serde(rename = "Explicit")]
        pub odd_field: u8,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Variants {
        SomeVariant,
        Other,
    }

    #[derive(Serialize, Deserialize)]
    pub enum Payload {
        #[serde(rename_all = "snake_case")]
        Point { x_pos: i32, y_pos: i32 },
    }
}

pub mod rename_screaming_snake {
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
    pub struct Fields {
        pub some_field: u8,
        pub other: u8,
        #[serde(rename = "Explicit")]
        pub odd_field: u8,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
    pub enum Variants {
        SomeVariant,
        Other,
    }

    #[derive(Serialize, Deserialize)]
    pub enum Payload {
        #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
        Point { x_pos: i32, y_pos: i32 },
    }
}

pub mod rename_kebab {
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "kebab-case")]
    pub struct Fields {
        pub some_field: u8,
        pub other: u8,
        #[serde(rename = "Explicit")]
        pub odd_field: u8,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "kebab-case")]
    pub enum Variants {
        SomeVariant,
        Other,
    }

    #[derive(Serialize, Deserialize)]
    pub enum Payload {
        #[serde(rename_all = "kebab-case")]
        Point { x_pos: i32, y_pos: i32 },
    }
}

pub mod rename_screaming_kebab {
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "SCREAMING-KEBAB-CASE")]
    pub struct Fields {
        pub some_field: u8,
        pub other: u8,
        #[serde(rename = "Explicit")]
        pub odd_field: u8,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "SCREAMING-KEBAB-CASE")]
    pub enum Variants {
        SomeVariant,
        Other,
    }

    #[derive(Serialize, Deserialize)]
    pub enum Payload {
        #[serde(rename_all = "SCREAMING-KEBAB-CASE")]
        Point { x_pos: i32, y_pos: i32 },
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strict {
    pub host: String,
    pub port: u16,
}

#[derive(Serialize, Deserialize)]
pub struct Inner {
    pub detail: u8,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrictFlat {
    pub host: String,
    #[serde(flatten)]
    pub inner: Inner,
}

#[derive(Serialize, Deserialize)]
pub struct Loose {
    pub host: String,
}

// `into` converts a clone of the value.
#[derive(Clone, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct Port(pub u16);

impl TryFrom<u32> for Port {
    type Error = String;

    fn try_from(value: u32) -> Result<Self, String> {
        u16::try_from(value)
            .map(Self)
            .map_err(|_| format!("port {value} is out of range"))
    }
}

impl From<Port> for u32 {
    fn from(port: Port) -> Self {
        u32::from(port.0)
    }
}

// `into` converts a clone of the value.
#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub struct Label(pub String);

impl From<String> for Label {
    fn from(text: String) -> Self {
        Self(text.to_lowercase())
    }
}

impl From<Label> for String {
    fn from(label: Label) -> Self {
        label.0
    }
}

fn kilometers<S: serde::Serializer>(meters: &u32, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_u32(meters / 1000)
}

fn meters<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    u32::deserialize(deserializer).map(|kilometers| kilometers * 1000)
}

#[derive(Serialize, Deserialize)]
pub struct Distance {
    #[serde(serialize_with = "kilometers", deserialize_with = "meters")]
    pub length: u32,
}

#[derive(Serialize, Deserialize)]
pub struct WriteOnly {
    #[serde(serialize_with = "kilometers")]
    pub length: u32,
}

#[derive(Serialize, Deserialize)]
pub struct ReadOnly {
    #[serde(deserialize_with = "meters")]
    pub length: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub struct Identifier {
    pub value: String,
}

#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub struct Counter(pub u32);

#[derive(Serialize, Deserialize)]
pub struct StringMaps {
    pub ordered: BTreeMap<String, u32>,
    pub hashed: HashMap<String, u32>,
    pub set: BTreeSet<String>,
}

#[derive(Serialize, Deserialize)]
pub struct IntegerKeys {
    pub by_number: BTreeMap<u32, String>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum Color {
    Red,
    Green,
}

#[derive(Serialize, Deserialize)]
pub struct EnumKeys {
    pub by_color: BTreeMap<Color, u8>,
}

#[derive(Serialize, Deserialize)]
pub struct Flat {
    pub first: u8,
    #[serde(flatten)]
    pub inner: Inner,
}

#[derive(Serialize, Deserialize)]
pub struct Aliased {
    #[serde(rename = "name", alias = "label")]
    pub title: String,
}

#[derive(Serialize, Deserialize)]
pub struct Skipped {
    pub kept: u8,
    #[serde(skip)]
    pub cache: u8,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Internal {
    Circle { radius: u8 },
    Empty,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum Adjacent {
    Circle { radius: u8 },
    Wrapped(u8),
    Empty,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum Plain {
    Number(u8),
    Text(String),
}

#[derive(Serialize, Deserialize)]
pub enum External {
    Circle { radius: u8 },
    Wrapped(u8),
    Pair(u8, u8),
    Empty,
}

#[derive(Serialize, Deserialize)]
pub struct Borrowing<'a> {
    #[serde(borrow)]
    pub name: std::borrow::Cow<'a, str>,
}

#[derive(Serialize, Deserialize)]
pub struct Noted {
    pub host: String,
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Counts {
    pub counts: BTreeMap<String, u32>,
}

// The characters whose spelling a JSON writer chooses: the controls U+0000 to
// U+001F, the quotation mark, the reverse solidus, the solidus, U+007F,
// U+0080, U+2028, U+2029 and U+1F600, which lies outside the Basic
// Multilingual Plane. A `tt` fragment keeps the literal a literal in the
// attribute.
macro_rules! unusual {
    ($text:tt) => {
        pub const UNUSUAL: &str = $text;

        #[derive(Serialize, Deserialize)]
        pub struct UnusualName {
            #[serde(rename = $text)]
            pub value: u8,
        }
    };
}

unusual!(
    "\u{0}\u{1}\u{2}\u{3}\u{4}\u{5}\u{6}\u{7}\u{8}\u{9}\u{a}\u{b}\u{c}\u{d}\u{e}\u{f}\
     \u{10}\u{11}\u{12}\u{13}\u{14}\u{15}\u{16}\u{17}\u{18}\u{19}\u{1a}\u{1b}\u{1c}\u{1d}\u{1e}\u{1f}\
     \"\\/\u{7f}\u{80}\u{2028}\u{2029}\u{1f600}"
);
