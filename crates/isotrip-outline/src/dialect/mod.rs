// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Section and unit ranges over an admitted block scan.
//!
//! All offsets refer to the original bytes. Each section starts at its
//! opening line. A unit never spans a section boundary. Sections appear in
//! source order, with parents before children. The reader tracks the active
//! stack to assign each unit its lineage and to recognize concordance rows.
//! A consumer closes sections at the next heading of equal or lesser depth.
//! Defective rows keep their source locations for diagnostics.

pub mod markdown;

use std::sync::Arc;

use crate::span::RowDefect;

/// What a dialect reader hands the law: the structure it recognized,
/// stated in byte spans over the document it read.
#[derive(Clone, Debug, Default)]
pub struct Reading {
    /// The document's title: the first non-movement heading, if any.
    pub title: Option<String>,
    /// Sections in document order; the index is the ordinal.
    pub sections: Vec<RawSection>,
    /// Units in document order, before the oversize split.
    pub units: Vec<RawUnit>,
    /// Concordance rows the reader could read.
    pub rows: Vec<RawRow>,
    /// Concordance rows the reader could not read, each naming why.
    pub defective_rows: Vec<DefectiveRow>,
}

/// A section as the reader saw it: an opening line and what that line
/// said. Where the section ends is the law's answer, not the reader's.
#[derive(Clone, Debug)]
pub struct RawSection {
    /// First byte of the opening line.
    pub start: usize,
    /// One past the last byte of the opening line (no newline).
    pub line_end: usize,
    /// Depth in the heading tree, from 1.
    pub level: u32,
    /// The heading text as the dialect reads it.
    pub heading: String,
    /// Whether the opening line was a movement marker rather than a
    /// heading.
    pub movement: bool,
}

/// A unit as the reader saw it, before the oversize split.
#[derive(Clone, Debug)]
pub struct RawUnit {
    /// First byte of the unit.
    pub start: usize,
    /// One past the unit's last byte.
    pub end: usize,
    /// The innermost section in force at the unit's start.
    pub section: Option<usize>,
    /// The verse number, when the unit opened with one.
    pub verse: Option<u64>,
    /// The heading stack in force at the unit's start, outermost first.
    ///
    /// Shared rather than copied. The stack changes only when a section
    /// opens, so a reader builds it once per section and hands every
    /// unit under that section — and, after the split, every piece of
    /// every such unit — a handle to the same strings.
    pub lineage: Arc<[String]>,
}

/// One concordance row the reader could read: the verses it covers, the
/// canon sources, the anchors, and the row's own byte span.
#[derive(Clone, Debug)]
pub struct RawRow {
    /// First verse of the row's range.
    pub first: u64,
    /// Last verse of the row's range.
    pub last: u64,
    /// The backticked source paths of the row, in order.
    pub sources: Vec<String>,
    /// The backticked anchors of the row, in order.
    pub anchors: Vec<String>,
    /// First byte of the row's line.
    pub start: usize,
    /// One past the last byte of the row's line (no newline).
    pub end: usize,
}

/// One concordance row the reader could not read, and why.
#[derive(Clone, Debug)]
pub struct DefectiveRow {
    /// First byte of the row's line.
    pub start: usize,
    /// One past the last byte of the row's line (no newline).
    pub end: usize,
    /// What the reader could not make of it.
    pub defect: RowDefect,
}
