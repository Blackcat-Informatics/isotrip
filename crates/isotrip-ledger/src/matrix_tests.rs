// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The rendered loss matrix is a published contract. Its bytes stay fixed
//! whichever crate holds the registry.

use crate::{LedgerDocument, LossLedger, LossMatrix, loss_matrix};
use isotrip_format::Cancellation;
use isotrip_value::Encode;

/// The bytes that the installed definition `id` gives `document`.
fn written(id: &str, document: &impl Encode) -> String {
    let binding = isotrip_tree::events::installed(id).expect("an installed definition");
    let bytes = binding
        .encode(document, &Cancellation::default())
        .expect("a document within the definition");
    String::from_utf8(bytes).expect("UTF-8")
}

pub(crate) fn matrix_json(matrix: &LossMatrix<'_>) -> String {
    written(LossMatrix::DEFINITION, matrix)
}

pub(crate) fn ledger_json(ledger: &LossLedger) -> String {
    written(LedgerDocument::DEFINITION, &ledger.document())
}

#[test]
fn the_registered_matrix_renders_the_saved_bytes() {
    let saved = include_str!("../tests/loss-matrix.json");
    let rendered = matrix_json(&loss_matrix());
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

#[test]
fn an_installed_definition_admits_its_declared_text() {
    // More text than the portable account of a receiver holds.
    let document = vec!["x".repeat(1 << 20), "y".to_owned()];
    let rendered = written(LossMatrix::DEFINITION, &document);
    assert!(rendered.len() > 1 << 20);
}
