// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The split law: an oversize unit into pieces, each within the bound.
//!
//! Dialect-independent. Nothing here knows what a heading or a verse
//! is; it is handed a byte range that some dialect reader called one
//! unit, and it answers with the pieces that range becomes. The one
//! dialect fact it relies on is that the range never spans a heading,
//! which is a property of the range it is given, not of this code.

/// Split a range of UTF-8 text at newlines or scalar boundaries.
/// Each continuation reaches back by the requested overlap where possible.
/// # Panics
/// The start and end must delimit a range in the source on character
/// boundaries. The maximum must fit the widest UTF-8 scalar and exceed the overlap.
pub fn split_spans(
    text: &str,
    start: usize,
    end: usize,
    max_bytes: usize,
    overlap: usize,
) -> impl Iterator<Item = (usize, usize)> {
    assert!(max_bytes >= char::MAX.len_utf8() && overlap < max_bytes);
    assert!(text.get(start..end).is_some());
    let bytes = text.as_bytes();
    let mut ps = start;
    std::iter::from_fn(move || {
        if ps >= end {
            return None;
        }
        let from = ps;
        if end - ps <= max_bytes {
            ps = end;
            return Some((from, end));
        }
        let bound = ps + max_bytes;
        let cut = match bytes[ps..=bound].iter().rposition(|b| *b == b'\n') {
            Some(i) if i > 0 => ps + i,
            _ => text
                .floor_char_boundary(bound)
                .max(text.ceil_char_boundary(ps + 1)),
        };
        debug_assert!(
            cut <= bound,
            "a cut is never past the bound: the widest scalar is four bytes and the bound is at least four"
        );
        let resume = if bytes[cut] == b'\n' { cut + 1 } else { cut };
        ps = overlap_start(text, ps, cut, overlap).unwrap_or(resume);
        Some((from, cut))
    })
}

/// The continuation start: `cut - overlap` snapped backward to the
/// byte after a newline (else a scalar boundary), if that is still
/// inside the piece; otherwise none, and the caller resumes at the cut.
fn overlap_start(text: &str, ps: usize, cut: usize, overlap: usize) -> Option<usize> {
    if overlap == 0 {
        return None;
    }
    let candidate = cut.checked_sub(overlap)?;
    if candidate <= ps {
        return None;
    }
    let snapped = text.as_bytes()[ps..candidate]
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or_else(|| text.floor_char_boundary(candidate), |i| ps + i + 1);
    (snapped > ps).then_some(snapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_split_never_cuts_inside_a_scalar_and_always_progresses() {
        let text = "\u{2042}".repeat(10);
        let pieces: Vec<_> = split_spans(&text, 0, text.len(), 4, 0).collect();
        assert!(pieces.iter().all(|&(s, e)| text.is_char_boundary(s)
            && text.is_char_boundary(e)
            && e > s
            && e - s <= 4));
        assert_eq!(pieces.last(), Some(&(27, 30)));
    }
}
