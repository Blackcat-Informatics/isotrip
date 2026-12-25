// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The identity checks that a native term passes before a document carries
//! it. Each refusal of a blank label or of a literal keeps its text, and the
//! neighbouring valid term is accepted.

use std::error::Error;

use isotrip_rdf::resource::NativeTerm;
use isotrip_value::{check_encoding, json::Json};
use purrdf_core::{BlankScope, RdfTextDirection, TermValue};
use purrdf_iri::vocab::rdf;
use purrdf_xsd::XsdDatatype;
use {isotrip_model as _, purrdf_hash as _, purrdf_lex as _, purrdf_rdf as _, purrdf_testkit as _};

fn blank(label: &str) -> NativeTerm {
    NativeTerm(TermValue::Blank {
        label: label.to_owned(),
        scope: BlankScope(0),
    })
}

fn literal(
    datatype: &str,
    language: Option<&str>,
    direction: Option<RdfTextDirection>,
) -> NativeTerm {
    NativeTerm(TermValue::Literal {
        lexical_form: "text".to_owned(),
        datatype: datatype.to_owned(),
        language: language.map(str::to_owned),
        direction,
    })
}

/// The text of the cause that refuses `term`, or `None` for an accepted term.
/// A refusal without a cause yields text that matches no expected refusal.
fn refusal(term: &NativeTerm) -> Option<String> {
    let error = check_encoding(&Json::default(), term).err()?;
    Some(
        error
            .source()
            .map_or_else(|| format!("no cause under {error}"), ToString::to_string),
    )
}

/// INVARIANT: a blank label holds no control character.
#[test]
fn a_blank_label_with_a_control_character_is_refused() {
    assert_eq!(
        refusal(&blank("a\u{7}b")).as_deref(),
        Some("projection term error: blank-node label must be non-empty and control-free")
    );
    assert_eq!(refusal(&blank("ab")), None);
}

/// INVARIANT: a literal names an absolute datatype, a direction only beside
/// a language tag, a lowercase tag of the bounded concrete-syntax profile,
/// and a language-string datatype only beside a tag. Each refusal states
/// its rule in the text that `purrdf-rdf` gives it.
#[test]
fn each_rule_of_literal_identity_refuses_with_its_own_text() {
    let string = XsdDatatype::String.iri();
    let refused = [
        (
            literal("relative", None, None),
            "projection term error: literal datatype must be an absolute IRI: \
             iri-non-absolute-base: `relative` is a relative IRI reference.",
        ),
        (
            literal(string, None, Some(RdfTextDirection::Rtl)),
            "projection term error: an RDF 1.2 literal direction requires a language tag",
        ),
        (
            literal(rdf::LANG_STRING, Some("en_us"), None),
            "projection term error: invalid language tag \"en_us\": ",
        ),
        (
            literal(rdf::LANG_STRING, Some("en-US"), None),
            "projection term error: language tag must use lowercase canonical form",
        ),
        (
            literal(rdf::LANG_STRING, None, None),
            "projection term error: language string datatypes require a language tag",
        ),
        (
            literal(rdf::DIR_LANG_STRING, None, None),
            "projection term error: language string datatypes require a language tag",
        ),
    ];
    for (term, expected) in refused {
        let text = refusal(&term).unwrap_or_else(|| panic!("{term:?} is accepted"));
        assert!(
            text.starts_with(expected),
            "{term:?} is refused with {text}"
        );
    }
    for accepted in [
        literal(string, None, None),
        literal(rdf::LANG_STRING, Some("en-us"), None),
        literal(
            rdf::DIR_LANG_STRING,
            Some("ar"),
            Some(RdfTextDirection::Rtl),
        ),
    ] {
        assert_eq!(refusal(&accepted), None, "{accepted:?} is refused");
    }
}
