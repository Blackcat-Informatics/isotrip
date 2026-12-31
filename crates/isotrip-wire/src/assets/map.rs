// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Manifest validation, exact part concatenation and verified global indices.

use super::{
    AssetLimits, Body, Code, Decoder, Error, Source, append, checkpoint, cursor, debit, storage,
    verify,
};
use isotrip_format::AssetContent;
use std::ops::Range;

/// A global position translated to one part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    /// Zero-based record number of the containing PART or TABLEPART.
    pub record: usize,
    /// Zero-based byte, row or line within the reconstructed part.
    pub local: usize,
}

#[derive(Debug, Default, Clone, Copy)]
struct End {
    bytes: usize,
    items: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Raw,
    Csv(usize),
    Lines,
}

/// A complete MAP index. All byte positions refer to reconstructed source,
/// including when the corresponding record stores a table.
#[derive(Debug)]
pub struct MapIndex {
    /// One-based asset key.
    pub key: u64,
    first: usize,
    layout: Layout,
    ends: Vec<End>,
}

impl MapIndex {
    pub(super) fn len(&self) -> usize {
        self.ends.len()
    }

    pub(super) fn csv_width(&self) -> Option<usize> {
        match self.layout {
            Layout::Csv(width) => Some(width),
            _ => None,
        }
    }

    fn find(&self, n: usize, field: fn(&End) -> usize) -> Option<Location> {
        let pos = self.ends.partition_point(|end| field(end) <= n);
        self.ends.get(pos)?;
        let start = if pos == 0 {
            0
        } else {
            field(&self.ends[pos - 1])
        };
        Some(Location {
            record: self.first + pos,
            local: n - start,
        })
    }

    /// Locate one source byte, or return none outside the source.
    #[must_use]
    pub fn byte(&self, n: usize) -> Option<Location> {
        self.find(n, |end| end.bytes)
    }

    /// Return the intersecting record numbers for a half-open source span.
    /// Empty spans select no records. Out-of-bounds or reversed spans fail.
    #[must_use]
    pub fn span(&self, range: Range<usize>) -> Option<Range<usize>> {
        if range.start > range.end || range.end > self.ends.last()?.bytes {
            return None;
        }
        let start = self.first + self.ends.partition_point(|end| end.bytes <= range.start);
        let end = if range.is_empty() {
            start
        } else {
            self.byte(range.end - 1)?.record + 1
        };
        Some(start..end)
    }

    /// Locate a zero-based CSV row in layout 01. Otherwise return none.
    #[must_use]
    pub fn row(&self, n: usize) -> Option<Location> {
        self.cell(n, 0)
    }

    /// Locate the row of a cell after checking the zero-based column.
    /// Return none for another layout or an out-of-bounds position.
    #[must_use]
    pub fn cell(&self, row: usize, column: usize) -> Option<Location> {
        match self.layout {
            Layout::Csv(width) if column < width => self.find(row, |end| end.items),
            _ => None,
        }
    }

    /// Locate a zero-based line in layout 02. Otherwise return none.
    #[must_use]
    pub fn line(&self, n: usize) -> Option<Location> {
        match self.layout {
            Layout::Lines => self.find(n, |end| end.items),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct TablePart {
    pub(super) size: usize,
    pub(super) rows: usize,
    pub(super) width: usize,
}

impl AssetLimits {
    pub(super) fn mapped(
        &mut self,
        mut input: Decoder<'_, '_>,
        bodies: &[Body<'_>],
        content: AssetContent,
        record: usize,
        source: &mut Vec<u8>,
        admission: Source<'_>,
    ) -> Result<MapIndex, Error> {
        let stop = admission.stop;
        let at = input.offset();
        let tag = input.octet()?;
        let length_at = input.offset();
        let length = input.length(self.assets.bytes)?;
        if length == 0 {
            return Err(Code::Map.at(length_at));
        }
        let digest_at = input.offset();
        let digest = input.take(32)?;
        let width_at = input.offset();
        let width = input.u()?;
        let raw = content != AssetContent::Typed;
        let layout = match (tag, content, width) {
            (0, _, 0) if raw => Layout::Raw,
            (1, AssetContent::Rows, 1..) => {
                Layout::Csv(usize::try_from(width).map_err(|_width| Code::Limit.at(at))?)
            }
            (2, AssetContent::Lines, 0) => Layout::Lines,
            (0, _, _) if raw => return Err(Code::Map.at(width_at)),
            (1, AssetContent::Rows, _) | (2, AssetContent::Lines, _) => {
                return Err(Code::Map.at(width_at));
            }
            _ => return Err(Code::Map.at(at)),
        };
        let count_at = input.offset();
        let count = input.length(self.parts)?;
        if count == 0 {
            return Err(Code::Map.at(count_at));
        }
        let parts = bodies.get(1..=count).ok_or_else(|| Code::Order.at(at))?;
        debit(&mut self.parts, count, at)?;
        debit(&mut self.assets.bytes, length, at)?;
        debit(&mut self.scratch, size_of::<MapIndex>(), at)?;
        debit(&mut self.scratch, storage::<End>(count, at)?, at)?;
        let mut index = MapIndex {
            key: bodies[0].key,
            first: record + 1,
            layout,
            ends: Vec::new(),
        };
        let mut total = End::default();
        for _ in 0..count {
            let size_at = input.offset();
            let size = input.length(usize::MAX)?;
            if size == 0 || size > length - total.bytes {
                return Err(Code::Map.at(size_at));
            }
            let items_at = input.offset();
            let items = input.length(usize::MAX)?;
            if (layout == Layout::Raw) != (items == 0) || items > size {
                return Err(Code::Map.at(items_at));
            }
            // Each part contributes at most one item per source byte.
            total.bytes += size;
            total.items += items;
            super::push(&mut index.ends, total, at)?;
        }
        input.finish()?;
        if total.bytes != length {
            return Err(Code::Map.at(length_at));
        }
        if let Layout::Csv(width) = layout {
            let cells = width
                .checked_mul(total.items)
                .ok_or_else(|| Code::Limit.at(at))?;
            debit(&mut self.cells, cells, at)?;
        }
        source
            .try_reserve_exact(length)
            .map_err(|_reserve| Code::Limit.at(at))?;
        for (i, body) in parts.iter().enumerate() {
            self.part(&index, i, *body, source, admission)
                .map_err(|error| error.in_record(index.first + i))?;
        }
        verify(source, digest, digest_at, stop)?;
        Ok(index)
    }

    fn part(
        &mut self,
        index: &MapIndex,
        i: usize,
        body: Body<'_>,
        source: &mut Vec<u8>,
        admission: Source<'_>,
    ) -> Result<(), Error> {
        let stop = admission.stop;
        let at = body.offset;
        checkpoint(stop, at)?;
        let start = source.len();
        let end = index.ends[i];
        let size = end.bytes - start;
        let items = end.items - if i == 0 { 0 } else { index.ends[i - 1].items };
        if body.key != index.key {
            return Err(Code::Order.at(at));
        }
        match (body.kind, index.layout) {
            (0x32, _) => {
                if body.bytes.len() != size {
                    return Err(Code::Map.at(at));
                }
                append(source, body.bytes, at)?;
            }
            (0x34, Layout::Csv(width)) => {
                self.table(
                    cursor(body.bytes, at, stop)?,
                    Some(TablePart {
                        size,
                        rows: items,
                        width,
                    }),
                    source,
                    admission,
                )?;
            }
            (0x34, _) => return Err(Code::Map.at(at)),
            _ => return Err(Code::Order.at(at)),
        }
        if index.layout != Layout::Raw {
            boundaries(
                &source[start..],
                index.layout,
                items,
                i + 1 == index.len(),
                at,
                admission,
                self.scratch,
            )?;
        }
        Ok(())
    }
}

fn boundaries(
    bytes: &[u8],
    layout: Layout,
    items: usize,
    last: bool,
    at: usize,
    admission: Source<'_>,
    scratch: usize,
) -> Result<(), Error> {
    let stop = admission.stop;
    if !last && !bytes.ends_with(b"\n") {
        return Err(Code::Map.at(at));
    }
    if let Layout::Csv(width) = layout {
        // The complete source admits its initial mark once. A continuation
        // can begin with that same scalar as ordinary cell content.
        let summary = admission.binding(scratch, at)?.visit(
            bytes,
            true,
            stop,
            |problem| match problem {
                isotrip_matrix::Problem::Syntax(offset) if last || offset < bytes.len() => {
                    Code::Profile.at(at + offset)
                }
                _ => admission.refused(problem.code(), at, Code::Map),
            },
            |_| Ok(()),
        )?;
        if (summary.records, summary.width) != (items, Some(width)) {
            return Err(Code::Map.at(at));
        }
    } else {
        let mut count = 0;
        for _ in bytes.split_inclusive(|&b| b == b'\n') {
            checkpoint(stop, at)?;
            count += 1;
        }
        if count != items {
            return Err(Code::Map.at(at));
        }
    }
    Ok(())
}
