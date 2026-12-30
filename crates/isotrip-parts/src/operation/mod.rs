// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ordered header and body occurrences over a borrowed source.
mod error;
mod model;
mod parse;
pub(super) mod transfer;

pub use error::{Base64Refusal, TransferFailure};
pub use model::*;
pub(super) use parse::scan;
use std::ops::Range;

pub(super) trait Rules {
    fn line(&mut self, range: Range<usize>) -> Result<(), Error>;
    fn enter(&mut self, size: usize) -> Result<(), Error>;
    fn decoded(&mut self, size: usize) -> Result<(), Error>;
    fn child(&mut self, depth: usize) -> Result<(), Error>;
    fn declared(&self, token: Option<&[u8]>) -> Result<Option<TransferEncoding>, Error>;
    fn implicit(&self) -> Result<TransferEncoding, Error>;
}

#[derive(Debug)]
pub(super) enum Error {
    Limit(&'static str, u64, u64),
    Cancel,
    Missing,
    Excluded,
}

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub source_bytes: Option<u64>,
    pub headers: Option<u64>,
    pub parts: Option<u64>,
    pub depth: Option<u64>,
    pub line_bytes: Option<u64>,
}

impl Limits {
    fn check(maximum: Option<u64>, actual: u64, resource: &'static str) -> Result<(), Error> {
        if let Some(limit) = maximum.filter(|&v| actual > v) {
            Err(Error::Limit(resource, limit, actual))
        } else {
            Ok(())
        }
    }
}

/// An admitted source and all its structural observations, in source order.
#[derive(Debug)]
pub struct Document<'a> {
    pub(super) source: &'a [u8],
    pub(super) parts: Vec<Part>,
    pub(super) headers: Vec<Header>,
    pub(super) framing: Vec<Structure>,
    pub(super) problems: Vec<Problem>,
}
