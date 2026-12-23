// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::sync::Arc;

use purrdf_core::{
    BlankScope, CanonicalizationControl, InMemoryPageProvider, PackBuilder, PackView, PagedDataset,
    PagedQueryLimits, RdfDataset, RdfDatasetBuilder, SearchPolicy, canonical_labelling::ViewError,
    vocab::rdf,
};
use purrdf_rdf::parse_dataset;

use super::{
    Cancellation, ComparisonError, ComparisonLimits, Interrupt, Limits, Side, datasets_equal,
};

const LIMITS: ComparisonLimits = ComparisonLimits {
    input: Limits {
        items: 1024,
        bytes: 16_384,
    },
    credit: 1_000_000,
    label_bytes: 65_536,
};

fn trig(text: &str) -> Arc<RdfDataset> {
    parse_dataset(text.as_bytes(), "application/trig", None).expect("valid TriG fixture")
}

#[test]
fn portable_profile_u_cases() {
    let cases = include_str!("../../../vectors/dataset/v1.tsv");
    let mut rows = cases.lines();
    assert_eq!(rows.next(), Some("case\tequal\tleft\tright"));
    assert!(rows.clone().next().is_some());
    for row in rows {
        let fields: Vec<_> = row.split('\t').collect();
        let [name, verdict, a, b] = fields.as_slice() else {
            panic!("bad fixture {row}")
        };
        let expected = verdict.parse::<bool>().expect("boolean verdict");
        let actual = datasets_equal(&trig(a), &trig(b), LIMITS, &Cancellation::default())
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(actual, expected, "{name}");
    }
}

#[test]
fn empty_graph_and_nested_blank_survive_a_pack_view() {
    let input = trig("_:a {} _:a <urn:p> <<( _:b <urn:q> _:a )>> .");
    let mut control = CanonicalizationControl::new(SearchPolicy::Finite(10_000), None);
    let bytes = PackBuilder::build_bytes(&input, &mut control).expect("pack");
    let view = PackView::from_bytes(&bytes).expect("open pack");
    let renamed = trig("_:b {} _:b <urn:p> <<( _:a <urn:q> _:b )>> .");
    assert!(datasets_equal(&view, &renamed, LIMITS, &Cancellation::default()).expect("compare"));
}

#[test]
fn failed_page_read_cannot_be_mistaken_for_an_empty_dataset() {
    let pages = PagedDataset::from_provider(Arc::new(InMemoryPageProvider::new(vec![trig(
        "<urn:s> <urn:p> <urn:o> .",
    )])))
    .expect("one page");
    let view = pages.query_view(PagedQueryLimits::new(0, 0));
    assert!(matches!(
        datasets_equal(&trig("{}"), &view, LIMITS, &Cancellation::default()),
        Err(ComparisonError::Read {
            side: Side::Right,
            ..
        })
    ));
}

#[derive(Clone, Copy)]
enum Roles {
    Ordinary,
    Overlay,
    Both,
}

fn assertions(roles: Roles, second: bool) -> Arc<RdfDataset> {
    let mut b = RdfDatasetBuilder::new();
    let graph = b.intern_iri("urn:g").expect("graph");
    let pred = b.intern_iri("urn:p").expect("predicate");
    let reifies = b.intern_iri(rdf::REIFIES).expect("reifies");
    let triple = b.intern_triple(graph, pred, graph).expect("triple");
    for scope in 1..=if second { 2 } else { 1 } {
        let r = b
            .intern_blank("r", BlankScope(scope))
            .expect("scoped blank");
        if matches!(roles, Roles::Ordinary | Roles::Both) {
            b.push_quad(r, reifies, triple, Some(graph))
                .expect("reifies row");
            b.push_quad(r, pred, graph, Some(graph))
                .expect("annotation row");
        }
        if matches!(roles, Roles::Overlay | Roles::Both) {
            b.push_reifier_in_graph(r, triple, Some(graph))
                .expect("reifier");
            b.push_annotation_in_graph(r, pred, graph, Some(graph))
                .expect("annotation");
        }
    }
    b.freeze().expect("dataset")
}

#[test]
fn roles_union_without_coalescing_blank_scopes() {
    let stop = Cancellation::default();
    let ordinary = assertions(Roles::Ordinary, true);
    for roles in [Roles::Overlay, Roles::Both] {
        assert!(
            datasets_equal(&ordinary, &assertions(roles, true), LIMITS, &stop).expect("same set")
        );
    }
    assert!(
        !datasets_equal(&ordinary, &assertions(Roles::Overlay, false), LIMITS, &stop)
            .expect("one reifier missing")
    );
}

#[test]
fn shared_input_limits_and_cancellation_preclude_a_verdict() {
    let data = trig("<urn:s> <urn:p> <urn:o> .");
    let stop = Cancellation::default();
    let compare = |items, bytes| {
        datasets_equal(
            &data,
            &data,
            ComparisonLimits {
                input: Limits { items, bytes },
                ..LIMITS
            },
            &stop,
        )
    };
    assert!(compare(8, 30).expect("inclusive limits"));
    assert!(matches!(
        compare(7, 30),
        Err(ComparisonError::Interrupted(Interrupt::Items))
    ));
    assert!(matches!(
        compare(8, 29),
        Err(ComparisonError::Interrupted(Interrupt::Bytes))
    ));
    stop.cancel();
    assert!(matches!(
        compare(8, 30),
        Err(ComparisonError::Interrupted(Interrupt::Cancelled))
    ));
}

#[test]
fn symmetric_graph_requires_search_credit() {
    // Paley graph of order 13 needs individualization after refinement.
    let mut b = RdfDatasetBuilder::new();
    let p = b.intern_iri("urn:p").expect("predicate");
    let vertices: Vec<_> = ('a'..='m')
        .map(|c| {
            b.intern_blank(&c.to_string(), BlankScope(1))
                .expect("vertex")
        })
        .collect();
    for (i, &s) in vertices.iter().enumerate() {
        for (j, &o) in vertices.iter().enumerate() {
            if matches!(i.abs_diff(j), 1 | 3 | 4 | 9 | 10 | 12) {
                b.push_quad(s, p, o, None).expect("edge");
            }
        }
    }
    let data = b.freeze().expect("graph");
    let result = datasets_equal(
        &data,
        &data,
        ComparisonLimits {
            credit: 0,
            ..LIMITS
        },
        &Cancellation::default(),
    );
    let Err(ComparisonError::Canonical(error)) = result else {
        panic!("expected a labelling refusal, got {result:?}");
    };
    assert!(matches!(*error, ViewError::Exhausted));
}
