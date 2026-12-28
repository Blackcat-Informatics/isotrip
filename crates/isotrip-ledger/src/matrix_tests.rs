// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The rendered loss matrix is a published contract. Its bytes stay fixed
//! whichever crate holds the registry.

use crate::loss_matrix_json;

#[test]
fn the_registered_matrix_renders_the_saved_bytes() {
    let saved = include_str!("../tests/loss-matrix.json");
    let rendered = loss_matrix_json();
    for (index, (now, then)) in rendered.lines().zip(saved.lines()).enumerate() {
        assert_eq!(
            now,
            then,
            "line {} differs from tests/loss-matrix.json",
            index + 1
        );
    }
    assert!(
        rendered == saved,
        "the rendering and tests/loss-matrix.json differ in length or line endings"
    );
}
