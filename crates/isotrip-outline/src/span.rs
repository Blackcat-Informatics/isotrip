// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Byte offsets, ordering and containment of source spans.

use std::cmp::Ordering;

/// A byte range of the source: `start` inclusive, `end` exclusive.
///
/// Every span in the model is a range of the document's **own** bytes,
/// as handed to the reader — no trimming, no
/// normalization, nothing prepended — so `&source[span]` is always
/// exactly what the span annotates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    /// First byte of the range.
    pub start: u64,
    /// One past the last byte of the range.
    pub end: u64,
}

impl Span {
    /// A span from its two offsets.
    #[must_use]
    pub const fn new(start: u64, end: u64) -> Self {
        Self { start, end }
    }

    /// The span as a range of `usize` offsets, for slicing the source it
    /// annotates: `&source[span.range()]`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Source offsets originate in a resident string and fit usize."
    )]
    #[must_use]
    pub const fn range(&self) -> std::ops::Range<usize> {
        self.start as usize..self.end as usize
    }

    /// How many bytes the span covers.
    #[must_use]
    pub const fn len(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    /// Whether the span covers no byte at all.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    /// Whether a byte offset falls inside the span.
    #[must_use]
    pub const fn contains(&self, byte: u64) -> bool {
        self.start <= byte && byte < self.end
    }

    /// Whether another span lies wholly inside this one. This is the
    /// containment order of the lattice: reflexive, transitive, and
    /// antisymmetric, and a partial order because two spans that merely
    /// overlap are unrelated under it.
    #[must_use]
    pub const fn contains_span(&self, other: Self) -> bool {
        self.start <= other.start && other.end <= self.end
    }

    /// Whether the two spans share at least one byte.
    ///
    /// An empty span shares none with anything, itself included — it
    /// holds no byte to share. That is why the emptiness test is here
    /// and not left to the endpoint comparisons: `[3,3)` sits *inside*
    /// `[0,8)` by every comparison and still touches nothing of it.
    #[must_use]
    pub const fn intersects(&self, other: Self) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        self.start < other.end && other.start < self.end
    }

    /// The Allen interval relation of this span to another. See
    /// [`span_relation`].
    #[must_use]
    pub fn relation(&self, other: Self) -> SpanRelation {
        span_relation(*self, other)
    }
}

/// The thirteen ways two byte spans can lie against each other: Allen's
/// interval relations, with the six inverses named as their own
/// variants.
///
/// The relation is total and exclusive — any two spans stand in exactly
/// one of these — which is what makes it usable as a match arm rather
/// than a pile of boolean tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpanRelation {
    /// `a` ends before `b` starts, with a gap between them.
    Before,
    /// `a` ends exactly where `b` starts.
    Meets,
    /// `a` starts first, and they share bytes, and `b` outlasts `a`.
    Overlaps,
    /// `a` and `b` start together and `a` ends first.
    Starts,
    /// `a` lies strictly inside `b`, sharing neither endpoint.
    During,
    /// `a` and `b` end together and `a` starts later.
    Finishes,
    /// `a` and `b` are the same span.
    Equals,
    /// The inverse of [`Self::Finishes`]: they end together and `a`
    /// starts first.
    FinishedBy,
    /// The inverse of [`Self::During`]: `b` lies strictly inside `a`.
    Contains,
    /// The inverse of [`Self::Starts`]: they start together and `b`
    /// ends first.
    StartedBy,
    /// The inverse of [`Self::Overlaps`]: `b` starts first, and they
    /// share bytes, and `a` outlasts `b`.
    OverlappedBy,
    /// The inverse of [`Self::Meets`]: `b` ends exactly where `a`
    /// starts.
    MetBy,
    /// The inverse of [`Self::Before`]: `b` ends before `a` starts,
    /// with a gap between them.
    After,
}

impl SpanRelation {
    /// The relation seen from the other span: `a.relation(b).inverse()`
    /// is `b.relation(a)`.
    #[must_use]
    pub const fn inverse(self) -> Self {
        match self {
            Self::Before => Self::After,
            Self::Meets => Self::MetBy,
            Self::Overlaps => Self::OverlappedBy,
            Self::Starts => Self::StartedBy,
            Self::During => Self::Contains,
            Self::Finishes => Self::FinishedBy,
            Self::Equals => Self::Equals,
            Self::FinishedBy => Self::Finishes,
            Self::Contains => Self::During,
            Self::StartedBy => Self::Starts,
            Self::OverlappedBy => Self::Overlaps,
            Self::MetBy => Self::Meets,
            Self::After => Self::Before,
        }
    }

    /// Whether the relation says the first span holds the second:
    /// [`Contains`](Self::Contains), [`StartedBy`](Self::StartedBy),
    /// [`FinishedBy`](Self::FinishedBy), or [`Equals`](Self::Equals) —
    /// the four relations the containment order of the lattice is made
    /// of, and exactly the ones for which
    /// [`Span::contains_span`] holds.
    #[must_use]
    pub const fn is_containment(self) -> bool {
        matches!(
            self,
            Self::Contains | Self::StartedBy | Self::FinishedBy | Self::Equals
        )
    }
}

/// The Allen interval relation of `a` to `b`, over half-open byte
/// spans.
///
/// Touching is not overlapping: a span ending exactly where the next
/// begins [`Meets`](SpanRelation::Meets) it, and the two share no byte.
/// That is the endpoint case a hand-written comparison gets wrong, and
/// it is the common one here — a section ends exactly where the next
/// section's heading line begins.
///
/// Every span the model states is non-empty, so the degenerate case is
/// a caller's own span: an empty one is answered as a point, and the
/// gap tests are asked first, so `[3,3)` against `[3,8)` is
/// [`Meets`](SpanRelation::Meets) rather than
/// [`Starts`](SpanRelation::Starts).
#[must_use]
pub fn span_relation(a: Span, b: Span) -> SpanRelation {
    if a.end < b.start {
        return SpanRelation::Before;
    }
    if a.end == b.start {
        return SpanRelation::Meets;
    }
    if b.end < a.start {
        return SpanRelation::After;
    }
    if b.end == a.start {
        return SpanRelation::MetBy;
    }
    match (a.start.cmp(&b.start), a.end.cmp(&b.end)) {
        (Ordering::Less, Ordering::Less) => SpanRelation::Overlaps,
        (Ordering::Less, Ordering::Equal) => SpanRelation::FinishedBy,
        (Ordering::Less, Ordering::Greater) => SpanRelation::Contains,
        (Ordering::Equal, Ordering::Less) => SpanRelation::Starts,
        (Ordering::Equal, Ordering::Equal) => SpanRelation::Equals,
        (Ordering::Equal, Ordering::Greater) => SpanRelation::StartedBy,
        (Ordering::Greater, Ordering::Less) => SpanRelation::During,
        (Ordering::Greater, Ordering::Equal) => SpanRelation::Finishes,
        (Ordering::Greater, Ordering::Greater) => SpanRelation::OverlappedBy,
    }
}

/// What a concordance row failed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RowDefect {
    /// The row states fewer than the three cells a concordance row is:
    /// the verse range, the canon sources, the anchors.
    TooFewCells {
        /// How many cells the row did state.
        found: usize,
    },
    /// The row states three cells or more, but its first cell is not a
    /// verse range (`4`, `2-5`, or `2–5` with an en dash, first at or
    /// under last, each a `u64`), so there is no verse to lift onto.
    UnreadableVerseRange,
}
