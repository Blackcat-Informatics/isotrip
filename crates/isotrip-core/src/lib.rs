// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Cooperative cancellation and logical input accounting for isotrip operations.

use std::sync::atomic::{AtomicBool, Ordering};

/// A latched stop request. Start a new operation with a fresh token.
#[derive(Debug, Default)]
pub struct Cancellation(AtomicBool);

impl Cancellation {
    /// A token without a request.
    #[must_use]
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    /// Request cancellation at the next checkpoint.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Return whether cancellation has been requested.
    #[must_use]
    #[inline]
    pub fn requested(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Check for cancellation without consuming input.
    ///
    /// # Errors
    /// Returns [`Interrupt::Cancelled`] once the token is set.
    #[inline]
    pub fn check(&self) -> Result<(), Interrupt> {
        if self.requested() {
            Err(Interrupt::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// A stopped operation produces no verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interrupt {
    /// The caller requested cancellation.
    Cancelled,
    /// The operation would visit too many items.
    Items,
    /// The operation would consume too many bytes.
    Bytes,
}

impl std::fmt::Display for Interrupt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("operation cancelled"),
            Self::Items => f.write_str("input item limit exceeded"),
            Self::Bytes => f.write_str("input byte limit exceeded"),
        }
    }
}

impl std::error::Error for Interrupt {}

/// Inclusive logical limits shared across all inputs of one operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Maximum item visits, including repeated occurrences.
    pub items: usize,
    /// Maximum input bytes charged across those visits.
    pub bytes: usize,
}

impl Limits {
    /// Start accounting with the given stop request.
    #[must_use]
    pub const fn start(self, stop: &Cancellation) -> Budget<'_> {
        Budget {
            remaining: self,
            stop,
        }
    }
}

/// The unspent portion of one operation's input limits.
#[derive(Debug)]
pub struct Budget<'a> {
    remaining: Limits,
    stop: &'a Cancellation,
}

impl Budget<'_> {
    /// Return the unspent allowance for the next stage of this operation.
    #[must_use]
    pub const fn remaining(&self) -> Limits {
        self.remaining
    }

    /// Admit a portion of work before processing it. A refusal spends nothing.
    ///
    /// # Errors
    /// Returns the first of cancellation, item exhaustion or byte exhaustion.
    #[inline]
    pub fn charge(&mut self, items: usize, bytes: usize) -> Result<(), Interrupt> {
        self.stop.check()?;
        self.remaining = Limits {
            items: self
                .remaining
                .items
                .checked_sub(items)
                .ok_or(Interrupt::Items)?,
            bytes: self
                .remaining
                .bytes
                .checked_sub(bytes)
                .ok_or(Interrupt::Bytes)?,
        };
        Ok(())
    }
}
