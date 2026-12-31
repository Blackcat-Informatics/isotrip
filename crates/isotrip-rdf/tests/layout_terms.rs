// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! RDF terms of fixed state layout fields: the admitted domain round-trips
//! as canonical terms, a noncanonical lexical form is kept by value or
//! declined under exact term spelling, and terms outside the layout's domain
//! are refused before any byte changes. The written image is published as a
//! hex golden under `tests/golden/`.

#[path = "support/typed_literal.rs"]
mod typed_literal;

use typed_literal::literal;

use purrdf_testkit::text::hex_dump;

use isotrip_format::{FieldTerm, TermForm, TermSpelling};
use isotrip_rdf::resource::{LayoutBinding, LayoutTermError, ValueError};
use isotrip_value::layout::{
    DictionarySpec, EntrySpec, FieldSpec, InstanceId, KindSpec, Layout, LayoutSpec, PhysicalSpec,
    PlacementSpec, SchemaSpec, SharedLayout, StateImage, TableSpec,
};
use purrdf_core::TermValue;
use purrdf_xsd::XsdDatatype;
use {isotrip_model as _, purrdf_hash as _, purrdf_iri as _, purrdf_lex as _, purrdf_rdf as _};

/// The candidate ceiling of the overlap proof that these layouts need.
const CANDIDATES: u64 = 1 << 22;

const EX: &str = "http://example.org/";

fn place(field: u32, bit_offset: u64) -> PlacementSpec {
    PlacementSpec {
        field,
        bit_offset,
        stride_bits: 0,
        big_endian: false,
    }
}

#[expect(
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "the fixture states every field of one layout and stops its test on an invalid one"
)]
fn layout() -> SharedLayout {
    let spec = LayoutSpec {
        schema: SchemaSpec {
            fields: vec![
                FieldSpec::new(
                    1,
                    "temperature".to_owned(),
                    KindSpec::Signed { bits: 16 },
                    Some(4),
                ),
                FieldSpec::new(
                    2,
                    "exposure".to_owned(),
                    KindSpec::Unsigned { bits: 16 },
                    Some(4),
                ),
                FieldSpec::new(
                    3,
                    "temperature-present".to_owned(),
                    KindSpec::Presence { of: 1 },
                    Some(4),
                ),
                FieldSpec::new(
                    4,
                    "level".to_owned(),
                    KindSpec::Enum {
                        bits: 2,
                        dictionary: 1,
                    },
                    None,
                ),
                FieldSpec::new(
                    5,
                    "label".to_owned(),
                    KindSpec::Reference { bits: 2, table: 1 },
                    None,
                ),
                FieldSpec::new(
                    6,
                    "load".to_owned(),
                    KindSpec::Scaled {
                        bits: 12,
                        signed: true,
                        exponent: -1,
                        unit: "http://example.org/unit/percent".to_owned(),
                    },
                    None,
                ),
                FieldSpec::new(7, "flag".to_owned(), KindSpec::Boolean, None),
                FieldSpec::new(8, "tag".to_owned(), KindSpec::Bytes { length: 2 }, None),
                FieldSpec::new(9, "total".to_owned(), KindSpec::Unsigned { bits: 64 }, None),
                FieldSpec::new(10, "count".to_owned(), KindSpec::Signed { bits: 32 }, None),
            ],
            records: vec![],
            dictionaries: vec![DictionarySpec {
                id: 1,
                name: "level".to_owned(),
                entries: ["low", "high"]
                    .iter()
                    .zip(0..)
                    .map(|(name, code)| EntrySpec {
                        code,
                        name: format!("{EX}level/{name}"),
                    })
                    .collect(),
            }],
            tables: vec![TableSpec {
                id: 1,
                name: "labels".to_owned(),
                values: vec![b"alpha".to_vec(), b"beta".to_vec()],
            }],
        },
        physical: PhysicalSpec {
            size: 40,
            placements: vec![
                PlacementSpec {
                    field: 1,
                    bit_offset: 0,
                    stride_bits: 32,
                    big_endian: false,
                },
                PlacementSpec {
                    field: 2,
                    bit_offset: 16,
                    stride_bits: 32,
                    big_endian: false,
                },
                place(3, 128),
                place(4, 132),
                place(5, 134),
                place(6, 136),
                place(7, 148),
                place(8, 152),
                place(9, 168),
                place(10, 232),
            ],
            reserved: vec![],
        },
    };
    Layout::compile_shared(spec, CANDIDATES).expect("the declaration compiles")
}

/// A literal of `datatype`, or a reference to a dictionary entry.
fn term(field: u32, datatype: Option<XsdDatatype>) -> FieldTerm {
    let form = datatype.map_or(TermForm::Reference, |datatype| TermForm::Literal {
        datatype: datatype.iri().to_owned(),
    });
    FieldTerm { field, form }
}

fn terms() -> Vec<FieldTerm> {
    use XsdDatatype as D;
    [
        (1, Some(D::Short)),
        (2, Some(D::UnsignedShort)),
        (4, None),
        (5, Some(D::String)),
        (6, Some(D::Decimal)),
        (7, Some(D::Boolean)),
        (8, Some(D::HexBinary)),
        (9, Some(D::UnsignedLong)),
        (10, Some(D::Int)),
    ]
    .map(|(field, datatype)| term(field, datatype))
    .to_vec()
}

/// The identifier of a field of [`layout`].
#[expect(clippy::expect_used, reason = "a test names only declared fields")]
fn id(name: &str) -> u32 {
    let names = [
        "temperature",
        "exposure",
        "temperature-present",
        "level",
        "label",
        "load",
        "flag",
        "tag",
        "total",
        "count",
    ];
    let position = names.iter().position(|n| *n == name).expect("a field name");
    u32::try_from(position).expect("a small position") + 1
}

#[expect(clippy::expect_used, reason = "the fixture binds its own terms")]
fn bind(layout: &SharedLayout, spelling: TermSpelling) -> LayoutBinding<'_> {
    LayoutBinding::new(&terms(), spelling, layout).expect("bindable")
}

/// Every admitted kind round-trips as its canonical term under the declared
/// mapping, including the largest unsigned 64-bit value, a scaled decimal, an
/// enum IRI, a table text, and a present zero distinct from an absent value.
#[test]
fn the_admitted_rdf_domain_round_trips() {
    let layout = layout();
    let exact = bind(&layout, TermSpelling::Exact);
    let mut image =
        StateImage::new(SharedLayout::clone(&layout), InstanceId([7; 16])).expect("allocated");
    let terms = [
        ("temperature", 0, literal("-40", XsdDatatype::Short)),
        ("temperature", 1, literal("0", XsdDatatype::Short)),
        ("exposure", 0, literal("65535", XsdDatatype::UnsignedShort)),
        ("exposure", 1, literal("0", XsdDatatype::UnsignedShort)),
        ("level", 0, TermValue::Iri(format!("{EX}level/high"))),
        ("label", 0, literal("beta", XsdDatatype::String)),
        ("load", 0, literal("-12.3", XsdDatatype::Decimal)),
        ("flag", 0, literal("true", XsdDatatype::Boolean)),
        ("tag", 0, literal("00FF", XsdDatatype::HexBinary)),
        (
            "total",
            0,
            literal("18446744073709551615", XsdDatatype::UnsignedLong),
        ),
        ("count", 0, literal("-2147483648", XsdDatatype::Int)),
    ];
    for (name, index, term) in &terms {
        exact
            .write(&mut image, id(name), *index, Some(term))
            .expect("an admitted canonical term");
    }
    let present = literal("-12", XsdDatatype::Short);
    exact
        .write(&mut image, id("temperature"), 2, Some(&present))
        .expect("a present governed element");
    assert_eq!(
        exact.read(&image, id("temperature"), 2).expect("readable"),
        Some(present)
    );
    exact
        .write(&mut image, id("temperature"), 2, None)
        .expect("a governed field can be absent");
    for (name, index, term) in &terms {
        assert_eq!(
            exact
                .read(&image, id(name), *index)
                .expect("readable")
                .as_ref(),
            Some(term)
        );
    }
    assert_eq!(
        exact.read(&image, id("temperature"), 2).expect("readable"),
        None
    );
    assert_eq!(image.as_bytes()[21..29], [0xff; 8]);
    purrdf_testkit::assert_golden!("layout_terms_40.hex", &hex_dump(image.as_bytes()));
}

/// `"+02"^^xsd:int` is declined when exact term spelling is required and
/// leaves the image unchanged; stored by value it reads back as `"2"`. The
/// canonical neighbour is accepted under exact spelling.
#[test]
fn a_noncanonical_lexical_form_is_kept_by_value_or_declined() {
    let layout = layout();
    let exact = bind(&layout, TermSpelling::Exact);
    let by_value = bind(&layout, TermSpelling::Value);
    let mut image =
        StateImage::new(SharedLayout::clone(&layout), InstanceId([7; 16])).expect("allocated");
    let before = image.as_bytes().to_vec();
    let plus = literal("+02", XsdDatatype::Int);
    let declined = exact.write(&mut image, id("count"), 0, Some(&plus));
    assert!(matches!(
        declined,
        Err(LayoutTermError::Value {
            field: 10,
            cause: ValueError::LexicalIdentity
        })
    ));
    assert_eq!(image.as_bytes(), before.as_slice());
    by_value
        .write(&mut image, id("count"), 0, Some(&plus))
        .expect("the value of a lexical form in the lexical space");
    assert_eq!(
        exact.read(&image, id("count"), 0).expect("readable"),
        Some(literal("2", XsdDatatype::Int))
    );
    exact
        .write(
            &mut image,
            id("count"),
            0,
            Some(&literal("2", XsdDatatype::Int)),
        )
        .expect("the canonical neighbour");
    let lower = literal("00ff", XsdDatatype::HexBinary);
    assert!(exact.write(&mut image, id("tag"), 0, Some(&lower)).is_err());
    by_value
        .write(&mut image, id("tag"), 0, Some(&lower))
        .expect("by value");
    assert_eq!(
        exact.read(&image, id("tag"), 0).expect("readable"),
        Some(literal("00FF", XsdDatatype::HexBinary))
    );
}

#[test]
fn a_negative_zero_unsigned_is_zero_by_value_and_refused_exactly() {
    let layout = layout();
    let exact = bind(&layout, TermSpelling::Exact);
    let by_value = bind(&layout, TermSpelling::Value);
    let mut image =
        StateImage::new(SharedLayout::clone(&layout), InstanceId([7; 16])).expect("allocated");
    exact
        .write(
            &mut image,
            id("exposure"),
            0,
            Some(&literal("46", XsdDatatype::UnsignedShort)),
        )
        .expect("a nonzero exposure");
    let before = image.as_bytes().to_vec();
    let negative_zero = literal("-0", XsdDatatype::UnsignedShort);
    let declined = exact.write(&mut image, id("exposure"), 0, Some(&negative_zero));
    assert!(matches!(
        declined,
        Err(LayoutTermError::Value {
            field: 2,
            cause: ValueError::LexicalIdentity
        })
    ));
    assert_eq!(image.as_bytes(), before.as_slice());
    by_value
        .write(&mut image, id("exposure"), 0, Some(&negative_zero))
        .expect("negative zero is zero by value");
    assert_eq!(
        exact.read(&image, id("exposure"), 0).expect("readable"),
        Some(literal("0", XsdDatatype::UnsignedShort))
    );
}

/// Terms outside the layout's domain are refused without changing a byte,
/// and their neighbours inside it are accepted.
#[test]
fn terms_outside_the_domain_are_refused() {
    let layout = layout();
    let exact = bind(&layout, TermSpelling::Exact);
    let by_value = bind(&layout, TermSpelling::Value);
    let mut image =
        StateImage::new(SharedLayout::clone(&layout), InstanceId([7; 16])).expect("allocated");
    let cases = [
        (
            "load",
            literal("1.25", XsdDatatype::Decimal),
            literal("1.2", XsdDatatype::Decimal),
        ),
        (
            "load",
            literal("204.8", XsdDatatype::Decimal),
            literal("204.7", XsdDatatype::Decimal),
        ),
        (
            "level",
            TermValue::Iri(format!("{EX}level/medium")),
            TermValue::Iri(format!("{EX}level/low")),
        ),
        (
            "label",
            literal("gamma", XsdDatatype::String),
            literal("alpha", XsdDatatype::String),
        ),
        (
            "exposure",
            literal("1", XsdDatatype::Short),
            literal("1", XsdDatatype::UnsignedShort),
        ),
        (
            "tag",
            literal("00", XsdDatatype::HexBinary),
            literal("0001", XsdDatatype::HexBinary),
        ),
    ];
    for (name, refused, admitted) in cases {
        let before = image.as_bytes().to_vec();
        assert!(
            by_value
                .write(&mut image, id(name), 0, Some(&refused))
                .is_err(),
            "{name} admitted {refused:?}"
        );
        assert_eq!(image.as_bytes(), before.as_slice());
        exact
            .write(&mut image, id(name), 0, Some(&admitted))
            .expect("the neighbouring term");
    }
}

/// A term is refused for a floating-point datatype, an integer datatype that
/// cannot hold every stored value, a name that is no datatype, a form that the
/// kind does not have and a presence map. The neighbouring declarations bind.
#[test]
fn bindings_outside_the_domain_are_refused() {
    let layout = layout();
    let unknown = FieldTerm {
        field: 2,
        form: TermForm::Literal {
            datatype: EX.to_owned(),
        },
    };
    for refused in [
        term(6, Some(XsdDatatype::Double)),
        term(2, Some(XsdDatatype::UnsignedByte)),
        term(2, None),
        term(3, Some(XsdDatatype::Boolean)),
        unknown,
    ] {
        let error = LayoutBinding::new(&[refused], TermSpelling::Exact, &layout)
            .expect_err("outside the layout domain");
        assert!(
            matches!(error, LayoutTermError::Binding { .. }),
            "{error:?}"
        );
    }
    LayoutBinding::new(&terms(), TermSpelling::Exact, &layout).expect("the neighbouring terms");
}

/// A scaled field with one unsigned 64-bit count and a reference table, for
/// the scale and table-value boundaries.
#[expect(
    clippy::expect_used,
    reason = "a test helper stops its test at the first unexpected result"
)]
fn scaled_layout(table_value: &[u8]) -> SharedLayout {
    let scaled = |id: u32, name: &str, bits: u8, exponent: i8| {
        FieldSpec::new(
            id,
            name.to_owned(),
            KindSpec::Scaled {
                bits,
                signed: false,
                exponent,
                unit: "http://example.org/unit/count".to_owned(),
            },
            None,
        )
    };
    let spec = LayoutSpec {
        schema: SchemaSpec {
            fields: vec![
                scaled(1, "big", 64, 20),
                scaled(2, "small", 8, -39),
                FieldSpec::new(
                    3,
                    "label".to_owned(),
                    KindSpec::Reference { bits: 1, table: 1 },
                    None,
                ),
            ],
            records: vec![],
            dictionaries: vec![],
            tables: vec![TableSpec {
                id: 1,
                name: "labels".to_owned(),
                values: vec![table_value.to_vec()],
            }],
        },
        physical: PhysicalSpec {
            size: 10,
            placements: vec![place(1, 0), place(2, 64), place(3, 72)],
            reserved: vec![],
        },
    };
    Layout::compile_shared(spec, CANDIDATES).expect("the declaration compiles")
}

fn scaled_terms() -> [FieldTerm; 3] {
    [
        (1, XsdDatatype::Decimal),
        (2, XsdDatatype::Decimal),
        (3, XsdDatatype::String),
    ]
    .map(|(field, datatype)| term(field, Some(datatype)))
}

/// The decimal scale is applied before the count narrows: the largest 64-bit
/// count at exponent 20 and a zero at exponent -39 both write and read back,
/// and a reference table entry that is not XML-character text is refused
/// where an ordinary entry is bound.
#[test]
fn a_scale_is_applied_before_the_count_narrows() {
    let layout = scaled_layout(b"alpha");
    let binding =
        LayoutBinding::new(&scaled_terms(), TermSpelling::Exact, &layout).expect("bindable");
    let mut image =
        StateImage::new(SharedLayout::clone(&layout), InstanceId([3; 16])).expect("allocated");
    for (field, text) in [(1, "1844674407370955161500000000000000000000"), (2, "0")] {
        let term = literal(text, XsdDatatype::Decimal);
        binding
            .write(&mut image, field, 0, Some(&term))
            .expect("a whole count at the field's scale");
        assert_eq!(
            binding.read(&image, field, 0).expect("readable"),
            Some(term)
        );
    }
    let fractional = literal("1.5", XsdDatatype::Decimal);
    assert!(
        binding.write(&mut image, 1, 0, Some(&fractional)).is_err(),
        "a count below one unit is not whole"
    );
    let refused = scaled_layout(&[0]);
    let error = LayoutBinding::new(&scaled_terms(), TermSpelling::Exact, &refused)
        .expect_err("a NUL entry is not an xsd:string");
    assert!(
        matches!(error, LayoutTermError::Binding { .. }),
        "{error:?}"
    );
}

/// A decimal field with exponent -1 admits only the canonical spelling under
/// exact spelling: `-0`, a trailing zero and a plus sign are refused there and
/// accepted by value, and every read is the canonical spelling of the count.
#[test]
fn a_decimal_spelling_is_canonical_under_exact_fidelity() {
    let layout = layout();
    let exact = bind(&layout, TermSpelling::Exact);
    let by_value = bind(&layout, TermSpelling::Value);
    let mut image =
        StateImage::new(SharedLayout::clone(&layout), InstanceId([5; 16])).expect("allocated");
    for spelling in ["-0", "1.50", "0.0"] {
        let term = literal(spelling, XsdDatatype::Decimal);
        assert!(
            matches!(
                exact.write(&mut image, id("load"), 0, Some(&term)),
                Err(LayoutTermError::Value {
                    field: 6,
                    cause: ValueError::LexicalIdentity
                })
            ),
            "{spelling} is not canonical"
        );
    }
    for (spelling, canonical) in [("-0", "0"), ("1.50", "1.5"), ("+1.5", "1.5"), ("-0.0", "0")] {
        by_value
            .write(
                &mut image,
                id("load"),
                0,
                Some(&literal(spelling, XsdDatatype::Decimal)),
            )
            .expect("admitted by value");
        assert_eq!(
            exact.read(&image, id("load"), 0).expect("readable"),
            Some(literal(canonical, XsdDatatype::Decimal)),
            "{spelling} reads canonically"
        );
    }
}
