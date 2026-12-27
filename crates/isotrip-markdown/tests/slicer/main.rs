// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Vectors for the structural slicer: determinism, structure, the split
//! law, the concordance, identity, and the goldens a declared profile
//! reproduces byte for byte.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a helper outside a test function fails its test"
)]
#![expect(
    clippy::cast_possible_truncation,
    reason = "each offset and count of the test documents fits the narrower type"
)]
#![expect(
    clippy::string_slice,
    reason = "a slice that splits a character fails its test"
)]
#![expect(clippy::too_many_lines, reason = "one test states the whole scenario")]

#[path = "../support/mod.rs"]
mod support;

mod anchor_lift;
mod anchorless_rows;
mod common;
mod concordance;
mod dialect_grammar;
mod forbidden_sets;
mod heading_stack;
mod intervals;
mod leading_indent;
mod namespace;
mod preimage;
mod purremb;
mod readme;
mod specification;
mod stand_off;
mod structure;
