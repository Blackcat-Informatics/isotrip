// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check that a long heading raises the peak of working bytes of `authoring`
//! by no more than its allowance.
//!
//! For each of two body units the program reads two documents: one of
//! 987,125 bytes whose heading has 1 byte, and one of 1,048,564 bytes whose
//! heading has 60 KiB. The limit holds when both peaks are above zero and the
//! peak for the long heading is at most the peak for the short heading, plus
//! four times the length of the long heading, plus 64 KiB. A peak is what the
//! counting allocator records for the reading thread, so it does not depend
//! on the load of the host.
//!
//! The program prints one line with the peaks and the allowance of each unit,
//! and it ends with a failure when the limit does not hold. `make limits`
//! runs it.

#![expect(
    clippy::disallowed_methods,
    reason = "the probe owns the process streams and has no console"
)]

use isotrip_markdown::syntax::{
    AuthoringComment, AuthoringHeading, AuthoringLine, AuthoringLink, Block, ContentLine, Inline,
    Link,
};
use isotrip_markdown::{SyntaxLimits, authoring};
use std::error::Error;
use std::fmt::Write as _;
use std::io::Write as _;
use std::mem::size_of;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const DOCUMENT_BYTES: usize = 1024 * 1024;
const LONG_HEADING: usize = 60 * 1024;
const ALLOWANCE: usize = 64 * 1024;

fn document(heading_bytes: usize, unit: &str) -> String {
    let mut text = String::with_capacity(DOCUMENT_BYTES);
    text.push_str("## ");
    text.push_str(&"h".repeat(heading_bytes));
    text.push('\n');
    let units = (DOCUMENT_BYTES - LONG_HEADING - 8) / unit.len();
    for _ in 0..units {
        text.push_str(unit);
    }
    text
}

#[expect(
    clippy::similar_names,
    reason = "the bindings of one scenario keep short parallel names"
)]
fn allocation_limits(n: usize) -> SyntaxLimits {
    // Finite diagnostic grants derived from the native vector/input families;
    // they admit storage without preallocating the declared ceiling.
    let m = n + 2;
    let depth = 64usize;
    let word = size_of::<usize>();
    let models = size_of::<ContentLine>()
        + size_of::<Block>()
        + size_of::<Inline>()
        + size_of::<AuthoringLine<'_>>()
        + size_of::<AuthoringHeading<'_>>()
        + size_of::<AuthoringComment>()
        + 4 * size_of::<AuthoringLink<'_>>()
        + size_of::<Link<'_>>()
        + size_of::<bool>();
    let auxiliary_bytes = 3 * (m + 4) * models
        + 15 * ((m + 8) + 2 * word * (m + 4))
        + 3 * (m + 4) * (2 * word)
        + 3 * (depth + 4) * (10 * word)
        + 234 * m;
    let work = 16 * (m as u64) * (m as u64)
        + (((depth + 1) * (depth + 1) + depth + 1 + 512 + 3 * usize::BITS as usize) * m) as u64;
    SyntaxLimits {
        source_bytes: DOCUMENT_BYTES,
        auxiliary_bytes,
        work,
        containers: depth,
        nesting: m,
        link_part_bytes: 4096,
    }
}

/// Read one document, check what the model holds and return the peak of
/// working bytes of the read.
#[expect(
    clippy::string_slice,
    reason = "a slice that splits a character fails the probe"
)]
fn peak(
    source: &str,
    heading_bytes: usize,
    physical_lines: usize,
) -> Result<usize, Box<dyn Error>> {
    let limits = allocation_limits(source.len());
    let window = CurrentThreadWindow::open();
    let model = authoring(source, limits)?;
    let measured = window.close();
    std::hint::black_box(&model);
    assert_eq!(model.lines().len(), physical_lines);
    assert_eq!(model.headings().len(), 1);
    let heading = &model.headings()[0];
    assert_eq!(heading.level, 2);
    assert_eq!(heading.text.len(), heading_bytes);
    assert_eq!(model.spelling(heading.title), &source[3..3 + heading_bytes]);
    assert_eq!(model.spelling(model.lines()[0].newline), "\n");
    drop(model);
    Ok(usize::try_from(measured.peak_working_bytes)?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut admitted = true;
    let mut report = String::from("authoring_peak:");
    for unit in ["some prose text\n", "> [!PROPOSED change:x]\n> t\n"] {
        let long = document(LONG_HEADING, unit);
        let short = document(1, unit);
        assert_eq!(long.len(), 1_048_564);
        assert_eq!(short.len(), 987_125);
        let units = (DOCUMENT_BYTES - LONG_HEADING - 8) / unit.len();
        let physical_lines = 1 + units * unit.bytes().filter(|&byte| byte == b'\n').count();
        let short_peak = peak(&short, 1, physical_lines)?;
        let long_peak = peak(&long, LONG_HEADING, physical_lines)?;
        let allowed = short_peak + 4 * LONG_HEADING + ALLOWANCE;
        write!(
            report,
            " unit={unit:?} peak_long={long_peak} peak_short={short_peak} allowed={allowed};"
        )?;
        admitted &= short_peak > 0 && long_peak > 0 && long_peak <= allowed;
    }
    writeln!(std::io::stdout().lock(), "{report}")?;
    if admitted {
        Ok(())
    } else {
        Err("long heading exceeds the unchanged peak allowance".into())
    }
}
