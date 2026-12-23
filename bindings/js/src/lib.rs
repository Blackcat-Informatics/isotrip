// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! WebAssembly calls retain the exact input and reply bytes.
#![forbid(unsafe_code)]

use wasm_bindgen::prelude::*;

/// A latched cooperative cancellation request.
#[wasm_bindgen]
#[derive(Default, Debug)]
pub struct Cancellation(isotrip::Cancellation);

#[wasm_bindgen]
impl Cancellation {
    /// Construct a fresh token for one or more operations.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation before the next synchronous call.
    pub fn cancel(&self) {
        self.0.cancel();
    }

    /// Whether any caller has requested cancellation.
    #[must_use]
    pub fn requested(&self) -> bool {
        self.0.requested()
    }

    /// Return the UTF-8 reply for a length-delimited command.
    #[must_use]
    pub fn execute(&self, command: &[u8]) -> Vec<u8> {
        isotrip::execute(command, &self.0)
    }
}
