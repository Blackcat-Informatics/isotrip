// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A type that derives `Model` and names `resource = ::isotrip_rdf::resource`
//! is a typed resource of this crate: its derived implementation compiles
//! against the module, and the value it writes reads back unchanged.

use isotrip_rdf::resource::{
    Cardinality, Field, Mapping, NativeTerm, ResourceRef, StatementLayer, ValueKind, read_resource,
    write_resource,
};
use purrdf_core::{GraphSelector, RdfTextDirection, TermValue};
use purrdf_iri::vocab::rdf;
use purrdf_xsd::XsdDatatype;
use {isotrip_model as _, purrdf_hash as _, purrdf_lex as _, purrdf_rdf as _, purrdf_testkit as _};

const CLASS: &str = "https://example.org/Entry";
const GRAPH: &str = "https://example.org/directory";

#[derive(Debug, PartialEq, ::isotrip_value::Model)]
#[model(crate = ::isotrip_value, resource = ::isotrip_rdf::resource)]
struct Entry {
    label: String,
    rank: Option<i32>,
    note: NativeTerm,
}

/// INVARIANT: the derived resource implementation names only items of
/// `::isotrip_rdf::resource`, and it writes and reads a scalar, an optional
/// and a native field without change.
#[test]
fn a_derived_record_round_trips_through_the_module() {
    let fields = [
        Field::literal::<String>(
            "label",
            "https://example.org/label",
            Cardinality::Scalar,
            XsdDatatype::String,
        ),
        Field::literal::<i32>(
            "rank",
            "https://example.org/rank",
            Cardinality::Optional,
            XsdDatatype::Integer,
        ),
        Field {
            name: "note",
            predicate: "https://example.org/note",
            cardinality: Cardinality::Scalar,
            value: ValueKind::Native,
        },
    ];
    let mapping = Mapping::new(CLASS, &fields).expect("the mapping is valid");
    let at = ResourceRef::<Entry>::new(
        TermValue::iri("https://example.org/a"),
        GraphSelector::Named(TermValue::iri(GRAPH)),
    )
    .expect("the identity is valid");
    let entry = Entry {
        label: "hello".to_owned(),
        rank: Some(7),
        note: NativeTerm(TermValue::Literal {
            lexical_form: "مرحبا".to_owned(),
            datatype: rdf::DIR_LANG_STRING.to_owned(),
            language: Some("ar".to_owned()),
            direction: Some(RdfTextDirection::Rtl),
        }),
    };
    let dataset = write_resource(&mapping, &at, &entry, &StatementLayer::default(), |_, _| {
        unreachable!("the mapping has no list field")
    })
    .expect("the entry is written");
    let read = read_resource(&dataset, &mapping, &at)
        .expect("the dataset is readable")
        .expect("the entry is present");
    assert_eq!(read.value, entry);
}
