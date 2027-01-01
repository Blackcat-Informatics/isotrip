// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The settings of the `Model` derive and the standard maps, written and read
//! through the JSON, TOML and YAML adapters.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::error::Error;
use std::fmt::Debug;

use isotrip_events::items::{ItemCodec, Presence};
use isotrip_tree::assignment::Assignment as Toml;
use isotrip_tree::stream::Stream as Yaml;
use isotrip_value::json::Json;
use isotrip_value::{
    Compound, ConversionError, Decode, Encode, Event, InputLimits, Model, ModelError,
    ModelErrorKind, ModelPath, PathSegment, ValueReader, ValueWriter, decode, encode,
};
use {
    isotrip_core as _, isotrip_format as _, purrdf_hash as _, purrdf_xsd as _,
    thin_rust_alloc_probe as _,
};

type Outcome<T> = Result<T, Box<dyn Error>>;

const ITEMS: ItemCodec<'static> = ItemCodec::new(
    purrdf_lex::cbor::Limits::DEFAULT.max_depth,
    1 << 26,
    Presence::Array,
);
const LIMITS: InputLimits = InputLimits { max_bytes: 4096 };

/// The three text formats, each as a writer and a reader of one value.
#[derive(Clone, Copy, Debug)]
enum Format {
    Json,
    Toml,
    Yaml,
}

const FORMATS: [Format; 3] = [Format::Json, Format::Toml, Format::Yaml];

#[test]
fn toml_infinity_requires_an_explicit_spelling() -> Outcome<()> {
    use isotrip_tree::assignment::{
        Bounds, Error as ParseError, Float, Integers, Kind, Retain, Scalar, parse_bytes,
    };
    let read = |input| parse_bytes(input, Bounds::standard(), Integers::Signed, Retain::Nodes);
    for text in ["x = 1e400", "x = -1e400"] {
        assert!(
            matches!(read(text.as_bytes()), Err(ParseError::Syntax { .. })),
            "{text}"
        );
    }
    let (_, (nodes, _, _)) = read(b"x = inf\ny = -inf\nz = 1.7976931348623157e308")?;
    let floats: Vec<_> = nodes
        .iter()
        .filter_map(|node| match &node.kind {
            Kind::Scalar(Scalar::Float(value)) => Some(*value),
            _ => None,
        })
        .collect();
    assert_eq!(
        floats,
        [
            Float::Infinity { negative: false },
            Float::Infinity { negative: true },
            Float::Finite(f64::MAX)
        ]
    );
    Ok(())
}

impl Format {
    fn write(self, value: &impl Encode) -> Outcome<String> {
        let mut out = Vec::new();
        match self {
            Self::Json => encode(&Json::default(), value, &mut out)?,
            Self::Toml => encode(&Toml::default(), value, &mut out)?,
            Self::Yaml => {
                Yaml::default().encode(value, &mut out)?;
            }
        }
        Ok(String::from_utf8(out)?)
    }

    fn read<'de, T: Decode<'de>>(self, text: &'de str) -> Outcome<T> {
        Ok(match self {
            Self::Json => decode(&Json::default(), text.as_bytes(), LIMITS)?,
            Self::Toml => decode(&Toml::default(), text.as_bytes(), LIMITS)?,
            Self::Yaml => Yaml::default().decode(text)?,
        })
    }
}

/// Write `value` in every format, read each text back and require the same
/// value. Returns the three texts in format order.
fn round_trip<T>(value: &T) -> Outcome<[String; 3]>
where
    T: Encode + for<'de> Decode<'de> + PartialEq + Debug,
{
    let mut texts = [String::new(), String::new(), String::new()];
    for (format, text) in FORMATS.into_iter().zip(&mut texts) {
        *text = format.write(value)?;
        assert_eq!(
            &format.read::<T>(text)?,
            value,
            "{format:?} reads back {text}"
        );
    }
    Ok(texts)
}

/// The words of a refusal to read `text`.
fn refusal<'de, T: Decode<'de> + Debug>(format: Format, text: &'de str) -> Outcome<String> {
    match format.read::<T>(text) {
        Ok(value) => Err(format!("{format:?} accepted {text} as {value:?}").into()),
        Err(error) => Ok(error.to_string()),
    }
}

/// The words of a refusal to write `value`.
fn write_refusal(format: Format, value: &impl Encode) -> Outcome<String> {
    match format.write(value) {
        Ok(text) => Err(format!("{format:?} accepted the value as {text}").into()),
        Err(error) => Ok(error.to_string()),
    }
}

#[derive(Debug, PartialEq, Model)]
struct Skipping {
    #[model(default, skip_if = Option::is_none)]
    note: Option<String>,
    #[model(default, skip_if = Vec::is_empty)]
    tags: Vec<String>,
    #[model(default = 14, skip_if_default)]
    size: u16,
    #[model(default = 0, skip_if = |count| *count == 0)]
    retries: u32,
}

/// A generic field that is left out when it equals the default of its type.
#[derive(Debug, PartialEq, Model)]
struct Held<T> {
    #[model(default, skip_if_default)]
    value: T,
}

/// A field whose predicate holds, or that equals its default, is left out of
/// the written text and reads back as its default, also when its type is a
/// type parameter.
#[test]
fn skip_if_leaves_fields_out_and_their_defaults_read_them_back() -> Outcome<()> {
    let quiet = Skipping {
        note: None,
        tags: Vec::new(),
        size: 14,
        retries: 0,
    };
    for (format, text) in FORMATS.iter().zip(round_trip(&quiet)?) {
        for name in ["note", "tags", "size", "retries"] {
            assert!(
                !text.contains(name),
                "{format:?} output holds {name}: {text}"
            );
        }
    }
    let full = Skipping {
        note: Some("n".to_owned()),
        tags: vec!["a".to_owned()],
        size: 20,
        retries: 2,
    };
    for (format, text) in FORMATS.iter().zip(round_trip(&full)?) {
        for name in ["note", "tags", "size", "retries"] {
            assert!(text.contains(name), "{format:?} left out {name}: {text}");
        }
    }
    assert_eq!(round_trip(&Held { value: 0_u32 })?[0], "{}");
    assert_eq!(round_trip(&Held { value: 7_u32 })?[0], r#"{"value":7}"#);
    Ok(())
}

mod kebab {
    use isotrip_value::Model;

    #[derive(Debug, PartialEq, Model)]
    #[model(rename_all = "kebab-case")]
    pub(super) struct Fields {
        pub(super) some_field: u8,
        #[model(rename = "Explicit")]
        pub(super) odd_field: u8,
        #[model(alias = "legacy_name")]
        pub(super) r#type: u8,
    }

    #[derive(Debug, PartialEq, Model)]
    #[model(rename_all = "kebab-case")]
    pub(super) enum Variants {
        SomeVariant,
        #[model(rename = "kept")]
        Other,
    }

    #[derive(Debug, PartialEq, Model)]
    pub(super) enum Payload {
        #[model(rename_all = "SCREAMING_SNAKE_CASE")]
        Point { x_pos: i32, y_pos: i32 },
    }

    #[derive(Debug, PartialEq, Model)]
    pub(super) struct Holder {
        pub(super) fields: Fields,
        pub(super) choice: Variants,
        pub(super) payload: Payload,
    }
}

/// `rename_all` renames fields, variants and the fields of a variant. An
/// explicit `rename` wins, a raw identifier loses its prefix, and an alias is
/// read as written.
#[test]
fn rename_all_names_fields_and_variants_by_one_rule() -> Outcome<()> {
    let value = kebab::Holder {
        fields: kebab::Fields {
            some_field: 1,
            odd_field: 2,
            r#type: 3,
        },
        choice: kebab::Variants::SomeVariant,
        payload: kebab::Payload::Point { x_pos: 4, y_pos: 5 },
    };
    for (format, text) in FORMATS.iter().zip(round_trip(&value)?) {
        for name in [
            "some-field",
            "Explicit",
            "type",
            "some-variant",
            "X_POS",
            "Y_POS",
        ] {
            assert!(text.contains(name), "{format:?} lacks {name}: {text}");
        }
        assert!(!text.contains("some_field"), "{format:?}: {text}");
    }
    let other = Format::Json.read::<kebab::Variants>(r#""kept""#)?;
    assert_eq!(other, kebab::Variants::Other);
    let aliased =
        Format::Json.read::<kebab::Fields>(r#"{"some-field":1,"Explicit":2,"legacy_name":3}"#)?;
    assert_eq!(aliased.r#type, 3);
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
struct Strict {
    host: String,
    #[model(alias = "number")]
    port: u16,
}

#[derive(Debug, PartialEq, Model)]
#[model(ignore_unknown_fields)]
struct Loose {
    host: String,
}

#[derive(Debug, PartialEq, Model)]
struct Detail {
    detail: u8,
}

#[derive(Debug, PartialEq, Model)]
struct StrictFlat {
    host: String,
    #[model(flatten)]
    inner: Detail,
}

#[derive(Debug, PartialEq, Model)]
#[model(ignore_unknown_fields)]
struct LooseFlat {
    host: String,
    #[model(flatten)]
    inner: Detail,
}

#[derive(Debug, PartialEq, Model)]
enum StrictShape {
    Circle { radius: u8 },
}

#[derive(Debug, PartialEq, Model)]
#[model(ignore_unknown_fields)]
enum LooseShape {
    Circle { radius: u8 },
}

/// A record refuses a field that it does not name, at the field's place, and
/// lists every name it accepts, also beside `flatten` and in a record
/// variant. Under `ignore_unknown_fields` it passes over such a field, nested
/// values included, in the same three places.
#[test]
fn unknown_fields_are_refused_by_name_or_ignored() -> Outcome<()> {
    round_trip(&Strict {
        host: "h".to_owned(),
        port: 80,
    })?;
    let refused = [
        r#"{"host":"h","port":80,"extra":1}"#,
        "host = \"h\"\nport = 80\nextra = 1\n",
        "host: h\nport: 80\nextra: 1\n",
    ];
    for (format, text) in FORMATS.into_iter().zip(refused) {
        let words = refusal::<Strict>(format, text)?;
        assert!(
            words.contains(r#"unknown field "extra", expected one of "host", "port", "number""#),
            "{format:?}: {words}"
        );
    }
    let Err(error) = decode::<Strict>(&Json::default(), br#"{"extra":1}"#, LIMITS) else {
        panic!("an unknown field was accepted");
    };
    assert_eq!(error.path()?, [PathSegment::Key("extra".to_owned())]);
    assert!(matches!(
        error.kind(),
        ModelErrorKind::UnknownField { name, known } if &**name == "extra" && **known == ["host", "port", "number"]
    ));
    let flat = StrictFlat {
        host: "h".to_owned(),
        inner: Detail { detail: 7 },
    };
    round_trip(&flat)?;
    let words = refusal::<StrictFlat>(Format::Json, r#"{"host":"h","detail":7,"extra":1}"#)?;
    assert!(
        words.contains(r#"expected one of "host", "detail""#),
        "{words}"
    );
    let words = refusal::<StrictShape>(Format::Yaml, "Circle: {radius: 1, extra: 2}\n")?;
    assert!(
        words.contains(r#"unknown field "extra", expected one of "radius""#),
        "{words}"
    );

    let loose = Loose {
        host: "h".to_owned(),
    };
    let ignored = [
        r#"{"extra":{"a":[1,{"b":2}]},"host":"h","more":null}"#,
        "host = \"h\"\n\n[extra]\na = [1, { b = 2 }]\n",
        "extra: {a: [1, {b: 2}]}\nhost: h\nmore: ~\n",
    ];
    for (format, text) in FORMATS.into_iter().zip(ignored) {
        assert_eq!(format.read::<Loose>(text)?, loose, "{format:?}");
    }
    let flat = LooseFlat {
        host: "h".to_owned(),
        inner: Detail { detail: 7 },
    };
    assert_eq!(
        Format::Json.read::<LooseFlat>(r#"{"host":"h","extra":[1],"detail":7}"#)?,
        flat
    );
    assert_eq!(
        Format::Yaml.read::<LooseShape>("Circle: {radius: 1, extra: {a: 2}}\n")?,
        LooseShape::Circle { radius: 1 }
    );
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
struct Ported {
    host: String,
    ports: BTreeMap<u32, String>,
}

/// CBOR for `{"x": 99([undefined, 2(h'01' followed by 16 zero bytes), {1: h'00'}]), "host": "h"}`:
/// an unknown tag, a simple value, a bignum above `u128` and an integer key.
const CBOR_UNREAD: [u8; 37] = [
    0xa2, 0x61, b'x', 0xd8, 0x63, 0x83, 0xf7, 0xc2, 0x51, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0xa1, 0x01, 0x41, 0x00, 0x64, b'h', b'o', b's', b't', 0x61, b'h',
];

/// Read CBOR `{"x": 6(6(...6(0)...)), "host": "h"}`, a run of `tags` tags in
/// a field that `Loose` ignores, under a bound on nesting that admits it.
fn read_tag_run(tags: usize) -> Outcome<Loose> {
    let mut run = vec![0xa2, 0x61, b'x'];
    run.resize(run.len() + tags, 0xc6);
    run.extend([0x00, 0x64, b'h', b'o', b's', b't', 0x61, b'h']);
    let deep = ItemCodec::new(tags + 2, 1 << 26, Presence::Array);
    let limits = InputLimits {
        max_bytes: run.len(),
    };
    Ok(decode(&deep, &run, limits)?)
}

/// An ignored field passes over any value that is well-formed in its format:
/// keys that are not text, numbers that no model type represents or that are
/// not finite, tags that no model reads, and the files that a newer type with
/// an integer-keyed map writes. The reader's bounds still apply, a malformed
/// value is still refused, and a field that a model reads refuses the YAML
/// values that it cannot read.
#[test]
fn ignored_fields_pass_over_any_well_formed_value() -> Outcome<()> {
    let loose = Loose {
        host: "h".to_owned(),
    };
    for (format, text) in [
        (Format::Yaml, "ports: {80: web}\nhost: h\n"),
        (
            Format::Yaml,
            "on: {true: web, null: none, 1.5: half}\nhost: h\n",
        ),
        (
            Format::Yaml,
            "x: 1e400\nbig: {123456789012345678901234567890123456789012345678901: a}\nhost: h\n",
        ),
        (Format::Yaml, "pairs:\n  ? [1, 2]\n  : pair\nhost: h\n"),
        (Format::Yaml, "x: .nan\ny: .inf\nz: -.inf\nhost: h\n"),
        (Format::Yaml, "x: !Ref name\ny: !!foo bar\nhost: h\n"),
        (Format::Yaml, "x: !Ref {a: 1}\ny: !Ref [1, 2]\nhost: h\n"),
        (
            Format::Yaml,
            "x: {.inf: a, -.inf: b, !Ref k: c, !Other k: d}\nhost: h\n",
        ),
        (Format::Json, r#"{"x":1e400,"host":"h"}"#),
        (
            Format::Json,
            r#"{"x":12345678901234567890123456789012345678901234567890,"host":"h"}"#,
        ),
        (
            Format::Toml,
            "host = \"h\"\nx = inf\nwhen = 1979-05-27T07:32:00Z\n",
        ),
    ] {
        assert_eq!(format.read::<Loose>(text)?, loose, "{format:?}: {text}");
    }
    let newer = Ported {
        host: "h".to_owned(),
        ports: BTreeMap::from([(80, "web".to_owned()), (443, "tls".to_owned())]),
    };
    let text = Format::Yaml.write(&newer)?;
    assert_eq!(Format::Yaml.read::<Loose>(&text)?, loose, "{text}");
    let mut bytes = Vec::new();
    encode(&ITEMS, &newer, &mut bytes)?;
    assert_eq!(decode::<Loose>(&ITEMS, &bytes, LIMITS)?, loose);
    assert_eq!(decode::<Loose>(&ITEMS, &CBOR_UNREAD, LIMITS)?, loose);
    assert_eq!(read_tag_run(1 << 16)?, loose);

    for (format, text) in [
        (Format::Json, r#"{"x":[1,],"host":"h"}"#),
        (Format::Yaml, "x: {1: a, 1: b}\nhost: h\n"),
        (Format::Yaml, "x: {.inf: a, .inf: b}\nhost: h\n"),
        (Format::Toml, "host = \"h\"\nx = 99999999999999999999\n"),
    ] {
        refusal::<Loose>(format, text)?;
    }
    // The same YAML values are refused in a field that a model reads.
    for text in ["value: .nan\n", "value: .inf\n", "value: -.inf\n"] {
        refusal::<Held<f64>>(Format::Yaml, text)?;
    }
    refusal::<Held<String>>(Format::Yaml, "value: !Ref name\n")?;
    refusal::<Held<String>>(Format::Yaml, "value: !!foo bar\n")?;
    refusal::<Held<BTreeMap<String, u8>>>(Format::Yaml, "value: !Ref {a: 1}\n")?;
    refusal::<Held<Vec<u8>>>(Format::Yaml, "value: !Ref [1, 2]\n")?;
    // The JSON reader holds at most 128 arrays and objects open: the record
    // and 127 arrays in an ignored field pass, and one array more is refused.
    let nested = |depth: usize| {
        format!(
            r#"{{"x":{}{},"host":"h"}}"#,
            "[".repeat(depth),
            "]".repeat(depth)
        )
    };
    assert_eq!(Format::Json.read::<Loose>(&nested(127))?, loose);
    refusal::<Loose>(Format::Json, &nested(128))?;
    Ok(())
}

/// A port read as a `u32` through `TryFrom` and written through a borrowed
/// conversion.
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

/// A label read as text through `From`, which may borrow the input, and
/// written as a view of its own text.
#[derive(Debug, PartialEq, Model)]
#[model(from = Cow<'a, str>, into = Cow<'_, str>)]
struct Label<'a> {
    text: Cow<'a, str>,
}

impl<'a> From<Cow<'a, str>> for Label<'a> {
    fn from(text: Cow<'a, str>) -> Self {
        Self { text }
    }
}

impl<'a> From<&'a Label<'_>> for Cow<'a, str> {
    fn from(label: &'a Label<'_>) -> Self {
        Cow::Borrowed(&label.text)
    }
}

#[derive(Debug, PartialEq, Model)]
struct Service<'a> {
    port: Port,
    label: Label<'a>,
}

/// Members of any model type, read as a sequence and written through a view
/// that borrows them.
#[derive(Debug, PartialEq, Model)]
#[model(from = Vec<T>, into = Members<'_, T>)]
struct Batch<T> {
    members: Box<[T]>,
}

impl<T> From<Vec<T>> for Batch<T> {
    fn from(members: Vec<T>) -> Self {
        Self {
            members: members.into_boxed_slice(),
        }
    }
}

/// A borrowed view of the members of a batch, written as a sequence.
struct Members<'a, T>(&'a [T]);

impl<'a, T> From<&'a Batch<T>> for Members<'a, T> {
    fn from(batch: &'a Batch<T>) -> Self {
        Self(&batch.members)
    }
}

impl<T: Encode> Encode for Members<'_, T> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        let members = Some(self.0.len());
        writer.write(
            path,
            Event::Begin {
                kind: Compound::Sequence,
                members,
            },
        )?;
        for (index, member) in self.0.iter().enumerate() {
            member.encode(&path.index(index), writer)?;
        }
        writer.write(path, Event::End)
    }
}

/// `try_from` keeps the refused value's own error as the cause, `from` keeps
/// borrowing from the input, and `into` writes the converted value, also
/// through a view with an elided lifetime on a generic declaration.
#[test]
fn conversions_read_and_write_through_another_type() -> Outcome<()> {
    let service = Service {
        port: Port(8080),
        label: Label {
            text: Cow::Borrowed("web"),
        },
    };
    let texts = [
        r#"{"port":8080,"label":"web"}"#,
        "port = 8080\nlabel = \"web\"\n",
        "port: 8080\nlabel: web\n",
    ];
    for (format, text) in FORMATS.into_iter().zip(texts) {
        let read = format.read::<Service<'_>>(text)?;
        assert_eq!(read, service, "{format:?}");
        let written = format.write(&read)?;
        assert_eq!(format.read::<Service<'_>>(&written)?, service, "{format:?}");
    }
    let read = Format::Json.read::<Service<'_>>(texts[0])?;
    assert!(
        matches!(read.label.text, Cow::Borrowed(_)),
        "the conversion copied the label"
    );
    assert_eq!(Format::Json.write(&Port(8080))?, "8080");

    let Err(error) = decode::<Port>(&Json::default(), b"70000", LIMITS) else {
        panic!("an out-of-range port was accepted");
    };
    let cause = error
        .source()
        .and_then(|source| source.downcast_ref::<ConversionError<String>>())
        .ok_or("the refusal keeps no conversion cause")?;
    assert_eq!(cause.cause, "port 70000 is out of range");
    for (format, text) in FORMATS.into_iter().zip([
        r#"{"port":70000,"label":"web"}"#,
        "port = 70000\nlabel = \"web\"\n",
        "port: 70000\nlabel: web\n",
    ]) {
        let words = refusal::<Service<'_>>(format, text)?;
        assert!(words.contains("u32 that the conversion accepts"), "{words}");
    }
    // A TOML document is a table, so a batch at the root is written in JSON
    // and YAML only.
    let batch = Batch::from(vec![3_u8, 1]);
    assert_eq!(Format::Json.write(&batch)?, "[3,1]");
    for format in [Format::Json, Format::Yaml] {
        let written = format.write(&batch)?;
        assert_eq!(format.read::<Batch<u8>>(&written)?, batch, "{format:?}");
    }
    Ok(())
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "encode_with passes the field by reference"
)]
fn as_minutes(
    seconds: &u32,
    path: &ModelPath<'_>,
    writer: &mut dyn ValueWriter,
) -> Result<(), ModelError> {
    u32::encode(&(seconds / 60), path, writer)
}

fn from_minutes(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'_>) -> Result<u32, ModelError> {
    u32::decode(path, reader).map(|minutes| minutes * 60)
}

#[derive(Debug, PartialEq, Model)]
struct Timeout {
    #[model(encode_with = as_minutes, decode_with = from_minutes)]
    seconds: u32,
}

#[derive(Debug, PartialEq, Model)]
struct WriteOnly {
    #[model(encode_with = as_minutes)]
    seconds: u32,
}

#[derive(Debug, PartialEq, Model)]
struct ReadOnly {
    #[model(decode_with = from_minutes)]
    seconds: u32,
}

/// `encode_with` and `decode_with` replace one direction each; the other
/// direction uses the field type.
#[test]
fn with_in_one_direction_leaves_the_other_to_the_field_type() -> Outcome<()> {
    round_trip(&Timeout { seconds: 300 })?;
    for format in FORMATS {
        let written = format.write(&WriteOnly { seconds: 300 })?;
        assert_eq!(
            format.read::<WriteOnly>(&written)?,
            WriteOnly { seconds: 5 }
        );
        let written = format.write(&ReadOnly { seconds: 300 })?;
        assert_eq!(
            format.read::<ReadOnly>(&written)?,
            ReadOnly { seconds: 18_000 }
        );
    }
    Ok(())
}

#[derive(Debug, PartialEq, Model)]
#[model(transparent)]
struct Identifier {
    value: String,
}

#[derive(Debug, PartialEq, Model)]
#[model(transparent)]
struct Cached {
    value: u32,
    #[model(skip, default = 9)]
    cache: u8,
}

#[derive(Debug, PartialEq, Model)]
struct Named {
    id: Identifier,
    count: Cached,
}

/// A transparent structure is written and read as its one field; a skipped
/// field beside it takes its default.
#[test]
fn transparent_writes_the_one_field_as_the_value() -> Outcome<()> {
    let value = Named {
        id: Identifier {
            value: "abc".to_owned(),
        },
        count: Cached { value: 3, cache: 9 },
    };
    let [json, toml, yaml] = round_trip(&value)?;
    assert_eq!(json, r#"{"id":"abc","count":3}"#);
    for text in [toml, yaml] {
        assert!(text.contains("abc"), "{text}");
        assert!(!text.contains("value") && !text.contains("cache"), "{text}");
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Model)]
enum Color {
    Red,
    Green,
}

#[derive(Debug, PartialEq, Model)]
struct Maps {
    ordered: BTreeMap<String, u32>,
    hashed: HashMap<String, u32>,
    colors: BTreeMap<Color, u8>,
    set: BTreeSet<String>,
    unordered: HashSet<u8>,
}

#[derive(Debug, PartialEq, Model)]
struct IntegerKeys {
    by_number: BTreeMap<u32, String>,
}

/// The standard maps and sets read and write in every format. A `HashMap` and
/// a `HashSet` are written in key order, unit variants serve as keys, and a
/// repeated set member is refused.
#[test]
fn standard_maps_write_in_key_order() -> Outcome<()> {
    let value = Maps {
        ordered: BTreeMap::from([("b".to_owned(), 2), ("a".to_owned(), 1)]),
        hashed: HashMap::from([
            ("delta".to_owned(), 4),
            ("alpha".to_owned(), 1),
            ("charlie".to_owned(), 3),
            ("bravo".to_owned(), 2),
        ]),
        colors: BTreeMap::from([(Color::Green, 2), (Color::Red, 1)]),
        set: BTreeSet::from(["y".to_owned(), "x".to_owned()]),
        unordered: HashSet::from([3, 1, 2]),
    };
    for (format, text) in FORMATS.iter().zip(round_trip(&value)?) {
        let positions = ["alpha", "bravo", "charlie", "delta"].map(|key| text.find(key));
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{format:?} output has the hashed keys out of order: {text}"
        );
    }
    assert_eq!(
        Format::Json.write(&value)?,
        r#"{"ordered":{"a":1,"b":2},"hashed":{"alpha":1,"bravo":2,"charlie":3,"delta":4},"colors":{"Red":1,"Green":2},"set":["x","y"],"unordered":[1,2,3]}"#
    );
    let words = refusal::<BTreeSet<String>>(Format::Json, r#"["x","x"]"#)?;
    assert!(words.contains("set member"), "{words}");
    let words = refusal::<HashSet<u8>>(Format::Yaml, "[1, 1]\n")?;
    assert!(words.contains("set member"), "{words}");
    Ok(())
}

/// A key of a newtype and of a transparent structure.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Model)]
struct Id(String);

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Model)]
#[model(transparent)]
struct Tag {
    name: String,
}

#[derive(Debug, PartialEq, Model)]
struct Keyed {
    by_id: HashMap<Id, u8>,
    by_tag: BTreeMap<Tag, u8>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Model)]
struct Number(u8);

#[derive(Debug, PartialEq, Model)]
struct NumberKeys {
    by_number: BTreeMap<Number, u8>,
}

/// A key of a newtype or transparent type is written and read as its field
/// in every format, and a format that cannot carry the field as a key
/// refuses it on both sides.
#[test]
fn newtype_and_transparent_keys_read_and_write_as_their_field() -> Outcome<()> {
    let keyed = Keyed {
        by_id: HashMap::from([(Id("a".to_owned()), 1)]),
        by_tag: BTreeMap::from([(
            Tag {
                name: "b".to_owned(),
            },
            2,
        )]),
    };
    let [json, toml, yaml] = round_trip(&keyed)?;
    assert_eq!(json, r#"{"by_id":{"a":1},"by_tag":{"b":2}}"#);
    for text in [toml, yaml] {
        assert!(!text.contains("name"), "{text}");
    }
    let numbers = NumberKeys {
        by_number: BTreeMap::from([(Number(7), 1)]),
    };
    let yaml = Format::Yaml.write(&numbers)?;
    assert_eq!(Format::Yaml.read::<NumberKeys>(&yaml)?, numbers);
    for (format, text) in [
        (Format::Json, r#"{"by_number":{"7":1}}"#),
        (Format::Toml, "[by_number]\n7 = 1\n"),
    ] {
        write_refusal(format, &numbers)?;
        refusal::<NumberKeys>(format, text)?;
    }
    Ok(())
}

/// A key read twice is refused, whether the format reader or the map finds it.
#[test]
fn repeated_map_keys_are_refused() -> Outcome<()> {
    refusal::<BTreeMap<String, u8>>(Format::Json, r#"{"a":1,"a":2}"#)?;
    refusal::<HashMap<String, u8>>(Format::Yaml, "{a: 1, a: 2}\n")?;
    refusal::<BTreeMap<String, u8>>(Format::Toml, "a = 1\na = 2\n")?;
    // CBOR for {"a": 1, "a": 2}, which the CBOR reader leaves to the map.
    let twice = [0xa2, 0x61, b'a', 0x01, 0x61, b'a', 0x02];
    for refused in [
        decode::<BTreeMap<String, u8>>(&ITEMS, &twice, LIMITS).err(),
        decode::<HashMap<String, u8>>(&ITEMS, &twice, LIMITS).err(),
    ] {
        let words = refused.ok_or("CBOR accepted a repeated key")?.to_string();
        assert!(words.contains("map key supplied once"), "{words}");
    }
    Ok(())
}

/// YAML carries integer keys. JSON and TOML hold text keys only and refuse an
/// integer key when writing and when reading.
#[test]
fn integer_keys_need_a_format_that_carries_them() -> Outcome<()> {
    let value = IntegerKeys {
        by_number: BTreeMap::from([(20, "b".to_owned()), (1, "a".to_owned())]),
    };
    let yaml = Format::Yaml.write(&value)?;
    assert_eq!(Format::Yaml.read::<IntegerKeys>(&yaml)?, value);
    let words = write_refusal(Format::Json, &value)?;
    assert!(words.contains("text JSON map key"), "{words}");
    let words = write_refusal(Format::Toml, &value)?;
    assert!(words.contains("text TOML map key"), "{words}");
    refusal::<IntegerKeys>(Format::Json, r#"{"by_number":{"1":"a"}}"#)?;
    refusal::<IntegerKeys>(Format::Toml, "[by_number]\n1 = \"a\"\n")?;
    Ok(())
}

#[test]
fn selected_bindings_preserve_borrowed_scalars_and_present_null_refusals() -> Outcome<()> {
    use isotrip_format::{Cancellation, Feature};
    use isotrip_tree::{Error as TreeError, documents};
    #[derive(Model)]
    struct Settings {
        flag: Option<()>,
    }

    let stop = Cancellation::default();
    let stream = documents::Binding::standalone(documents::streams().0.clone())?;
    let source = b"--- 'first'\n--- second\n";
    let values: Vec<Cow<'_, str>> = stream.decode_stream(source, &stop)?;
    assert!(matches!(
        values.as_slice(),
        [Cow::Borrowed("first"), Cow::Borrowed("second")]
    ));

    let err = stream
        .decode_stream::<u8>(b"---\n1\n---\n256\n", &stop)
        .expect_err("second integer exceeds u8");
    assert_eq!(err.code(), isotrip_format::Code::Type);
    let TreeError::TypedStream(error) = err else {
        return Err("missing stream location".into());
    };
    assert_eq!(error.document(), Some(2));
    assert_eq!(error.position().map(|p| p.offset), Some(10));

    let mut expanded = documents::streams().0.clone();
    let isotrip_format::DocumentRules::Stream(extent) = &mut expanded.rules else {
        return Err("missing stream extent".into());
    };
    extent.numeric_work = u32::MAX;
    extent.numeric_bytes = u32::MAX;
    let expanded = documents::Binding::standalone(expanded)?;
    for key in [
        isotrip_format::Quantity::Scratch,
        isotrip_format::Quantity::Work,
    ] {
        assert_eq!(expanded.limits()[key], u32::MAX as usize);
    }

    let mut controls = documents::assignments().clone();
    controls.exclusions.remove(&Feature::NullValue);
    let tables = documents::Binding::standalone(controls)?;
    let refused = tables
        .encode(&Settings { flag: Some(()) }, &stop)
        .expect_err("present null");
    assert!(matches!(
        refused,
        TreeError::Excluded(_, Feature::PresentNull)
    ));
    Ok(())
}

/// Protects the exact unsigned range of a TOML setting: a value survives a
/// write and a read, and the first integer beyond the range is refused at its
/// place. The codec without the selection keeps the signed range.
#[test]
fn toml_settings_select_the_unsigned_integer_range() -> Outcome<()> {
    use isotrip_tree::assignment::{Error as ParseError, Integers};
    let wide = Toml::default().integers(Integers::Unsigned);
    for number in [i64::MAX.cast_unsigned(), 1 << 63, u64::MAX] {
        let mut out = Vec::new();
        encode(&wide, &Held { value: number }, &mut out)?;
        assert_eq!(
            String::from_utf8(out.clone())?.trim(),
            format!("\"value\" = {number}")
        );
        assert_eq!(decode::<Held<u64>>(&wide, &out, LIMITS)?.value, number);
    }
    assert_eq!(
        decode::<Held<u64>>(&wide, b"value = 0xffff_ffff_ffff_ffff", LIMITS)?.value,
        u64::MAX
    );
    assert_eq!(
        decode::<Held<i64>>(&wide, b"value = -9223372036854775808", LIMITS)?.value,
        i64::MIN
    );
    decode::<Held<i64>>(&wide, b"value = 9223372036854775808", LIMITS).expect_err("signed field");
    encode(
        &wide,
        &Held {
            value: u128::from(u64::MAX) + 1,
        },
        &mut Vec::new(),
    )
    .expect_err("no wider spelling");

    let refused = |codec: &Toml, source: &[u8]| -> Outcome<(usize, usize, Integers)> {
        let error = decode::<Held<u64>>(codec, source, LIMITS).expect_err("integer range");
        match error
            .source()
            .and_then(|cause| cause.downcast_ref::<ParseError>())
        {
            Some(ParseError::IntegerRange { location, integers }) => {
                Ok((location.line, location.column, *integers))
            }
            other => Err(format!("no integer range: {other:?}").into()),
        }
    };
    let beyond = b"# limit\nvalue = 18446744073709551616\n";
    assert_eq!(refused(&wide, beyond)?, (2, 9, Integers::Unsigned));
    assert_eq!(
        refused(&wide, b"value = -9223372036854775809")?,
        (1, 9, Integers::Unsigned)
    );
    let signed = Toml::default();
    assert_eq!(
        refused(&signed, b"value = 9223372036854775808")?,
        (1, 9, Integers::Signed)
    );
    write_refusal(Format::Toml, &Held { value: 1_u64 << 63 })?;
    Ok(())
}

/// Protects the choice of the range by the definition: the installed one
/// excludes it, one without the exclusion admits it in every direction, and a
/// receiver without the operation lacks the capability.
#[test]
fn a_document_definition_admits_or_excludes_wide_integers() -> Outcome<()> {
    use isotrip_format::{Algorithm, Cancellation, Code, Feature, Registry};
    use isotrip_tree::{
        Error as TreeError, Form,
        documents::{self, Binding, ceilings},
    };
    let stop = Cancellation::default();
    let source = b"value = 18446744073709551615\n";
    let setting = Held { value: u64::MAX };
    let change: Form = purrdf_lex::json::read(
        r#"{"change":"set","at":{"path":[{"key":"value"}]},"value":{"integer":"9223372036854775808"}}"#,
    )?;

    let installed = Binding::standalone(documents::assignments().clone())?;
    for error in [
        installed
            .decode::<Held<u64>>(source, &stop)
            .expect_err("excluded read"),
        installed
            .encode(&setting, &stop)
            .expect_err("excluded write"),
        installed
            .edit(b"value = 1\n", std::slice::from_ref(&change), &stop)
            .expect_err("excluded edit"),
    ] {
        assert!(
            matches!(error, TreeError::Excluded(_, Feature::WideInteger)),
            "{error}"
        );
    }

    let mut controls = documents::assignments().clone();
    controls.exclusions.remove(&Feature::WideInteger);
    let wide = Binding::standalone(controls)?;
    let written = wide.encode(&setting, &stop)?;
    assert_eq!(wide.decode::<Held<u64>>(&written, &stop)?, setting);
    assert_eq!(wide.rewrite(source, false, &stop)?, written);
    assert_eq!(
        wide.edit(source, std::slice::from_ref(&change), &stop)?,
        b"value = 9223372036854775808\n"
    );
    let beyond = wide
        .decode::<Held<u64>>(b"value = 18446744073709551616", &stop)
        .expect_err("beyond the unsigned range");
    assert!(matches!(beyond, TreeError::Assignment(_)), "{beyond}");

    let narrow = Registry::new([Algorithm::TableAssignments, Algorithm::ReplaceScalar]);
    let plan = wide.plan(isotrip_format::Direction::Read)?;
    let lacking = Binding::compile(&narrow, wide.alias().clone(), plan.definition(), ceilings())?;
    for error in [
        lacking
            .decode::<Held<u64>>(source, &stop)
            .expect_err("missing operation"),
        lacking
            .encode(&setting, &stop)
            .expect_err("missing operation"),
    ] {
        assert_eq!(error.code(), Code::Capability);
    }
    Ok(())
}

mod events {
    use super::{ItemCodec, Loose, Model, ModelErrorKind, Outcome, encode};
    use isotrip_format::{
        Alias, Amounts, Cancellation, Code, EventRules, Feature, FormatSpec, MemberLayout,
        Presence, Quantity, Storage, definition,
    };
    use isotrip_tree::events::Binding;

    fn compile(alias: Alias, spec: FormatSpec) -> Result<Binding, Code> {
        Binding::compile(
            &isotrip_tree::registry(),
            alias,
            spec.into(),
            Amounts::PORTABLE,
        )
    }

    /// REGRESSION: the decoder of a type obeys the digit ceiling of the binding,
    /// and the refusal names a limit, not a fault of the value.
    #[test]
    fn a_type_beyond_the_digits_of_a_binding_is_a_limit() -> Outcome<()> {
        use isotrip_format::{Domain, Integer, Kind};
        let stop = Cancellation::default();
        let alias = Alias::lookup("cbor")?;
        let spec = definition(&alias).ok_or("missing item definition")?;
        let bound = Integer::from_i128(99_999);
        let (kind, _) = Kind::of(Domain::Range(Integer::ZERO, bound));
        let data = compile(alias.clone(), spec.clone())?.encode(&kind, &stop)?;
        let read = |digits| {
            let mut limits = Amounts::PORTABLE;
            limits.set(Quantity::Digits, digits);
            Binding::compile(
                &isotrip_tree::registry(),
                alias.clone(),
                spec.clone().into(),
                limits,
            )?
            .decode::<Kind>(&data, &stop)
        };
        assert_eq!(read(5)?, kind);
        assert!(matches!(
            read(4),
            Err(isotrip_tree::Error::Contract(Code::Limit))
        ));
        Ok(())
    }

    #[test]
    fn registered_events_enforce_presence_and_skipped_values() -> Outcome<()> {
        #[derive(Model, Debug, PartialEq)]
        struct Message<T> {
            label: String,
            state: Option<T>,
        }
        let stop = Cancellation::default();
        let alias = Alias::lookup("cbor")?;
        let mut spec = definition(&alias).ok_or("missing item definition")?;
        let binding = compile(alias.clone(), spec.clone())?;
        for state in [None, Some(None), Some(Some(()))] {
            let message = Message {
                label: "a".into(),
                state,
            };
            let data = binding.encode(&message, &stop)?;
            let fresh = binding.rewrite(&data, &stop)?;
            assert_eq!(
                binding.decode::<Message<Option<()>>>(&fresh, &stop)?,
                message
            );
        }
        spec.revision = "2".into();
        let Storage::Events(binding) = &mut spec.storage else {
            return Err("expected event mapping".into());
        };
        binding.rules = EventRules::Items(Presence::Required);
        binding.exclusions.insert(Feature::ByteString);
        let strict = compile(alias, spec)?;
        for error in [
            strict
                .encode(&Some(1_u8), &stop)
                .expect_err("option excluded"),
            strict
                .decode::<Option<u8>>(&[0x81, 1], &stop)
                .expect_err("option excluded"),
        ] {
            assert!(
                matches!(error, isotrip_tree::Error::Excluded(pin, Feature::OptionalValue)
            if pin.as_ref() == strict.plan(isotrip_format::Direction::Read)?.pin())
            );
        }
        let skipped = b"\xa2\x64host\x61h\x61x\x41a";
        assert_eq!(
            strict
                .decode::<Loose>(skipped, &stop)
                .expect_err("excluded skipped field")
                .code(),
            Code::Excluded
        );
        stop.cancel();
        assert_eq!(
            strict
                .rewrite(skipped, &stop)
                .expect_err("cancelled")
                .code(),
            Code::Cancel
        );
        Ok(())
    }

    #[test]
    fn named_members_take_their_layout_and_exclusions_from_the_definition() -> Outcome<()> {
        #[derive(Model, Debug, PartialEq)]
        struct Row {
            code: String,
            at: Option<u32>,
        }
        let stop = Cancellation::default();
        let alias = Alias::lookup("loss-matrix")?;
        let mut spec = definition(&alias).ok_or("missing member definition")?;
        let rows = vec![Row {
            code: "a".into(),
            at: None,
        }];
        let compact = br#"[{"code":"a","at":null}]"#;
        let lines = b"[\n  {\n    \"code\": \"a\",\n    \"at\": null\n  }\n]\n";
        let binding = compile(alias.clone(), spec.clone())?;
        assert_eq!(binding.encode(&rows, &stop)?, lines);
        assert_eq!(binding.rewrite(compact, &stop)?, lines);
        assert_eq!(binding.decode::<Vec<Row>>(lines, &stop)?, rows);
        let deep = "[".repeat(200) + &"]".repeat(200);
        for (error, code) in [
            (
                binding.encode(&isotrip_value::Bytes(vec![1]), &stop),
                Code::Excluded,
            ),
            (binding.rewrite(br#"{"a":1,"a":2}"#, &stop), Code::Type),
            (binding.rewrite(deep.as_bytes(), &stop), Code::Limit),
        ] {
            assert_eq!(error.expect_err("a refused value").code(), code);
        }
        spec.revision = "2".into();
        let layout = |spec: &mut FormatSpec, layout| {
            let Storage::Events(binding) = &mut spec.storage else {
                return Err("expected event mapping");
            };
            binding.rules = EventRules::Members(layout);
            Ok(())
        };
        layout(&mut spec, MemberLayout::Compact)?;
        let binding = compile(alias.clone(), spec.clone())?;
        assert_eq!(binding.rewrite(lines, &stop)?, compact);
        let indented = b"[\n {\n  \"code\": \"a\",\n  \"at\": null\n }\n]\n";
        layout(&mut spec, MemberLayout::Indented { indent: 1 })?;
        let binding = compile(alias.clone(), spec.clone())?;
        assert_eq!(binding.rewrite(compact, &stop)?, indented);
        assert_eq!(binding.rewrite(b"[ ]", &stop)?, b"[]\n");
        let none = MemberLayout::Lines {
            indent: 2,
            levels: 0,
        };
        layout(&mut spec, none)?;
        assert!(matches!(compile(alias, spec), Err(Code::Schema)));
        Ok(())
    }

    #[test]
    fn cancelled_records_leave_the_transport_untouched() -> Outcome<()> {
        let alias = Alias::lookup("record-lines")?;
        let spec = definition(&alias).ok_or("missing stream definition")?;
        let binding = compile(alias, spec)?;
        let wire = &b"1\n2\n"[..];
        let (mut records, mut source) = (binding.records()?, wire);
        let cancelled = Cancellation::default();
        cancelled.cancel();
        let refusal = records.read::<u8>(&mut source, &cancelled);
        assert_eq!(refusal.expect_err("cancelled").code(), Code::Cancel);
        assert_eq!(source, wire);
        {
            let next = std::pin::pin!(records.read_async::<u8>(
                async |_: &mut [u8]| panic!("cancelled transport read"),
                &cancelled
            ));
            let mut context = std::task::Context::from_waker(std::task::Waker::noop());
            let std::task::Poll::Ready(Err(error)) = next.poll(&mut context) else {
                return Err("a cancelled async read".into());
            };
            assert_eq!(error.code(), Code::Cancel);
        }
        assert_eq!(
            binding
                .rewrite(&[], &cancelled)
                .expect_err("cancelled")
                .code(),
            Code::Cancel
        );
        Ok(())
    }

    #[test]
    fn a_stream_definition_frames_each_record_and_bounds_it() -> Outcome<()> {
        #[derive(Model, Debug, PartialEq)]
        struct Row<'a> {
            code: &'a str,
        }
        let stop = Cancellation::default();
        let rows = [Row { code: "a" }, Row { code: "b" }];
        for (name, wire) in [
            ("record-lines", &b"{\"code\":\"a\"}\n{\"code\":\"b\"}\n"[..]),
            (
                "record-frames",
                b"\x08\0\0\0\0\0\0\0\xa1\x64code\x61a\x08\0\0\0\0\0\0\0\xa1\x64code\x61b",
            ),
        ] {
            let alias = Alias::lookup(name)?;
            let mut spec = definition(&alias).ok_or("missing stream definition")?;
            let binding = compile(alias.clone(), spec.clone())?;
            let (mut writer, mut product) = (binding.record_writer()?, Vec::new());
            for row in &rows {
                writer.stage(row, &stop)?;
                writer.drain(&mut product)?;
            }
            assert_eq!(product, wire);
            assert_eq!(binding.rewrite(wire, &stop)?, wire);
            let (mut records, mut source) = (binding.records()?, wire);
            assert_eq!(
                records.read::<Row<'_>>(&mut source, &stop)?.as_ref(),
                Some(&rows[0])
            );
            {
                let next = std::pin::pin!(records.read_async::<Row<'_>>(
                    async |out: &mut [u8]| std::io::Read::read(&mut source, out),
                    &stop
                ));
                let mut context = std::task::Context::from_waker(std::task::Waker::noop());
                let std::task::Poll::Ready(row) = next.poll(&mut context) else {
                    return Err("a suspended transport".into());
                };
                assert_eq!(row?.as_ref(), Some(&rows[1]));
            }
            assert_eq!(records.read::<Row<'_>>(&mut source, &stop)?, None);
            // One root is not a stream.
            for refused in [
                binding.encode(&rows[0], &stop).map(drop),
                binding.decode::<Row<'_>>(wire, &stop).map(drop),
            ] {
                assert_eq!(refused.expect_err("a stream").code(), Code::Bind);
            }
            let mut limits = Amounts::PORTABLE;
            limits.set_named("Input", "7")?;
            let narrow = Binding::compile(
                &isotrip_tree::registry(),
                alias.clone(),
                spec.clone().into(),
                limits,
            )?;
            let refused = narrow
                .records()?
                .read::<Row<'_>>(&mut &wire[..], &stop)
                .expect_err("a record over the ceiling");
            assert_eq!(refused.code(), Code::Limit);
            if name == "record-frames" {
                let refused = binding.rewrite(&wire[..wire.len() - 1], &stop);
                assert_eq!(refused.expect_err("a short frame").code(), Code::Type);
            } else {
                let Storage::Events(rules) = &mut spec.storage else {
                    return Err("expected event mapping".into());
                };
                rules.rules = EventRules::Members(MemberLayout::Indented { indent: 1 });
                assert!(matches!(compile(alias, spec), Err(Code::Schema)));
            }
        }
        let single = compile(
            Alias::lookup("loss-matrix")?,
            definition(&Alias::lookup("loss-matrix")?).ok_or("missing definition")?,
        )?;
        assert_eq!(single.records().expect_err("one root").code(), Code::Bind);
        Ok(())
    }

    #[test]
    fn expanded_name_layout_checks_all_references_and_preserves_order() -> Outcome<()> {
        use isotrip_events::elements::{Content, Element, Item};
        #[derive(Model, Debug, PartialEq)]
        enum Part {
            Text(String),
            Entry(u32),
        }
        #[derive(Model, Debug, PartialEq)]
        struct Document {
            #[model(default, skip_if = Option::is_none)]
            id: Option<u32>,
            body: Vec<Part>,
        }
        let alias = Alias::lookup("xml")?;
        let mut spec = definition(&alias).ok_or("missing element definition")?;
        let binding = compile(alias.clone(), spec.clone())?;
        let stop = Cancellation::default();
        let data = b"<document>before<item>34</item>after</document>";
        let doc = binding.decode::<Document>(data, &stop)?;
        assert_eq!(
            doc,
            Document {
                id: None,
                body: vec![
                    Part::Text("before".into()),
                    Part::Entry(34),
                    Part::Text("after".into())
                ]
            }
        );
        assert_eq!(binding.encode(&doc, &stop)?, data);
        let doctype = b"<!DOCTYPE document><document/>";
        assert_eq!(
            binding
                .rewrite(doctype, &stop)
                .expect_err("doctype excluded")
                .code(),
            Code::Excluded
        );
        let Storage::Events(rules) = &mut spec.storage else {
            return Err("missing event binding".into());
        };
        let EventRules::Elements(layout) = &mut rules.rules else {
            return Err("missing layout".into());
        };
        let Some(Element::Record {
            content: Content::Ordered { items, .. },
            ..
        }) = layout.first_mut()
        else {
            return Err("missing content".into());
        };
        items.push(Item::Child {
            variant: "Missing".into(),
            element: u32::MAX,
        });
        assert_eq!(
            compile(alias, spec).expect_err("unresolved child"),
            Code::Schema
        );
        Ok(())
    }

    #[test]
    fn event_limits_precede_native_scans_and_bound_writer_storage() -> Outcome<()> {
        let stop = Cancellation::default();
        let limited = |name: &str, quantity, allowance| -> Outcome<Binding> {
            let alias = Alias::lookup(name)?;
            let spec = definition(&alias).ok_or("missing declaration")?;
            let mut limits = Amounts::PORTABLE;
            limits.set(quantity, allowance);
            Ok(Binding::compile(
                &isotrip_tree::registry(),
                alias,
                spec.into(),
                limits,
            )?)
        };
        for name in ["xml", "cbor"] {
            let reader = limited(name, Quantity::Work, 0)?;
            assert_eq!(
                reader
                    .rewrite(&[0xff], &stop)
                    .expect_err("work before syntax")
                    .code(),
                Code::Limit
            );
        }
        let small = limited("cbor", Quantity::Scratch, 1)?;
        assert_eq!(
            small
                .rewrite(&[0x81], &stop)
                .expect_err("index before syntax")
                .code(),
            Code::Limit
        );
        let codec = ItemCodec::new(4, 64, Presence::Array);
        let mut output = Vec::new();
        let error = encode(&codec, &[1_u8, 2, 3], &mut output).expect_err("writer staging");
        assert!(matches!(error.kind(), ModelErrorKind::Storage(_)));
        assert_eq!(output, [] as [u8; 0]);
        Ok(())
    }

    #[test]
    fn item_scalar_admission_preserves_bytes_and_borrowed_text() -> Outcome<()> {
        let alias = Alias::lookup("cbor")?;
        let spec = definition(&alias).ok_or("missing item definition")?;
        let binding = compile(alias, spec)?;
        let stop = Cancellation::default();
        let binary = isotrip_value::Bytes(vec![b'a']);
        assert_eq!(binding.encode(&binary, &stop)?, b"\x41a");
        assert_eq!(binding.rewrite(b"\x41a", &stop)?, b"\x41a");
        assert_eq!(
            binding.decode::<isotrip_value::Bytes>(b"\x41a", &stop)?,
            binary
        );
        assert_eq!(
            binding
                .decode::<Option<u8>>(&[0x82, 1, 2], &stop)
                .expect_err("invalid option arity")
                .code(),
            Code::Type
        );
        let input = b"\x63cat";
        assert_eq!(
            binding
                .decode::<isotrip_tree::assignment::LocalDate>(input, &stop)
                .expect_err("date excluded")
                .code(),
            Code::Excluded
        );
        assert_eq!(
            binding.decode::<&str>(input, &stop)?.as_ptr(),
            input[1..].as_ptr()
        );
        for source in [&[0xc4, 1][..], &[0xf7][..]] {
            assert_eq!(
                binding
                    .rewrite(source, &stop)
                    .expect_err("excluded representation")
                    .code(),
                Code::Excluded
            );
        }
        Ok(())
    }

    #[test]
    fn element_scalar_exclusions_precede_missing_operations() -> Outcome<()> {
        let stop = Cancellation::default();
        let alias = Alias::lookup("xml")?;
        let mut scalar = definition(&alias).ok_or("missing element definition")?;
        let Storage::Events(rules) = &mut scalar.storage else {
            return Err("missing scalar binding".into());
        };
        let EventRules::Elements(layout) = &mut rules.rules else {
            return Err("missing scalar layout".into());
        };
        layout.remove(0);
        let leaf = compile(alias.clone(), scalar.clone())?;
        let value = b"<item>x</item>";
        assert_eq!(
            leaf.decode::<isotrip_value::Bytes>(value, &stop)
                .expect_err("bytes excluded")
                .code(),
            Code::Excluded
        );
        assert_eq!(
            leaf.decode::<isotrip_tree::assignment::LocalDate>(value, &stop)
                .expect_err("date excluded")
                .code(),
            Code::Excluded
        );
        let Storage::Events(rules) = &mut scalar.storage else {
            return Err("missing exclusions".into());
        };
        rules
            .exclusions
            .remove(&isotrip_format::Feature::ByteString);
        assert_eq!(
            compile(alias, scalar)?
                .decode::<isotrip_value::Bytes>(value, &stop)
                .expect_err("no byte operation")
                .code(),
            Code::Capability
        );
        Ok(())
    }
}
