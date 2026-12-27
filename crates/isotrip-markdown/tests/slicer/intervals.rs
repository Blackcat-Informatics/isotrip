// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use isotrip_markdown::{Span, SpanRelation, span_relation};
use std::collections::BTreeSet;

// --- the interval relations ----------------------------------------------

#[test]
fn the_thirteen_allen_relations_name_every_way_two_spans_can_lie() {
    let a = Span::new(4, 8);
    let table = [
        (Span::new(10, 12), SpanRelation::Before),
        (Span::new(8, 12), SpanRelation::Meets),
        (Span::new(6, 12), SpanRelation::Overlaps),
        (Span::new(4, 12), SpanRelation::Starts),
        (Span::new(2, 12), SpanRelation::During),
        (Span::new(2, 8), SpanRelation::Finishes),
        (Span::new(4, 8), SpanRelation::Equals),
        (Span::new(6, 8), SpanRelation::FinishedBy),
        (Span::new(5, 7), SpanRelation::Contains),
        (Span::new(4, 6), SpanRelation::StartedBy),
        (Span::new(2, 6), SpanRelation::OverlappedBy),
        (Span::new(2, 4), SpanRelation::MetBy),
        (Span::new(0, 2), SpanRelation::After),
    ];
    let mut seen = BTreeSet::new();
    for (b, expected) in table {
        assert_eq!(span_relation(a, b), expected, "{a:?} against {b:?}");
        assert_eq!(a.relation(b), expected);
        assert_eq!(b.relation(a), expected.inverse(), "and back again");
        assert_eq!(
            expected.is_containment(),
            a.contains_span(b),
            "containment is the four relations that hold b inside a"
        );
        assert_eq!(
            a.intersects(b),
            !matches!(
                expected,
                SpanRelation::Before
                    | SpanRelation::Meets
                    | SpanRelation::MetBy
                    | SpanRelation::After
            ),
            "touching is not overlapping"
        );
        seen.insert(format!("{expected:?}"));
    }
    assert_eq!(seen.len(), 13, "every relation is exercised");
    // The degenerate span is a caller's own, and it is answered as a
    // point rather than refused.
    assert!(Span::new(3, 3).is_empty());
    assert_eq!(Span::new(3, 3).len(), 0);
    assert_eq!(
        span_relation(Span::new(3, 3), Span::new(3, 8)),
        SpanRelation::Meets
    );
    assert!(!Span::new(3, 3).intersects(Span::new(0, 8)));
}
