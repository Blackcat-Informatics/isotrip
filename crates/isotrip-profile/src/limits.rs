// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Inclusive logical ceilings. Each independent operation starts at zero.

use super::{Arc, Cancellation, Code, Error, Location, Phase, Pin, Result};
use purrdf_hash::sha2::Sha256;
use purrdf_lex::{
    allocation::{Admission, Ceiling, Memory, StorageError},
    json,
    json_escape::JsonEscapeErrorKind,
};
use std::ops::{Index, IndexMut};

/// Separately charged quantities. Peaks are maxima and other counts are sums.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Quantity {
    /// Distinct declaration bytes.
    DeclarationBytes,
    /// Number of distinct authorized pins.
    Pins,
    /// Import edges, counting repetitions.
    Edges,
    /// Longest import path in edges.
    Path,
    /// Maximum JSON container nesting.
    Depth,
    /// Parsed JSON values including containers.
    Values,
    /// Decoded text bytes including declaration member names.
    Text,
    /// Declared field occurrences before composition.
    Fields,
    /// Check declarations before composition.
    Checks,
    /// Fact declarations before composition.
    Facts,
    /// Serialized source bytes.
    Input,
    /// Physical output of decompression.
    Decoded,
    /// Serialized output bytes charged by the physical writer.
    Product,
    /// Logical row count.
    Rows,
    /// Cell count including nulls and list items.
    Cells,
    /// Active validation checks.
    Evaluations,
    /// Active fact evaluations before RDF set union.
    Assertions,
    /// Rule target lookups.
    Lookups,
    /// Exact coefficient sums.
    Additions,
    /// Distinct quads in a projection.
    Quads,
    /// Maximum digit count per number.
    Digits,
    /// Local scratch admission in bytes.
    Scratch,
    /// Additional work for composition, guards and inverse indexing.
    Work,
}

/// Counts indexed by [`Quantity`]. Supply limits with [`Self::default`]
/// and adjust individual entries before compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amounts([usize; Quantity::Work as usize + 1]);

impl Default for Amounts {
    fn default() -> Self {
        use Quantity::{Checks, Depth, Digits, Edges, Facts, Fields, Path, Pins, Scratch, Work};
        let mut limits = Self([1 << 20; Quantity::Work as usize + 1]);
        for (key, n) in [
            (Pins, 256),
            (Path, 64),
            (Edges, 4096),
            (Depth, 32),
            (Fields, 4096),
            (Checks, 4096),
            (Facts, 4096),
            (Digits, 64),
            (Scratch, 64 << 20),
            (Work, 16 << 20),
        ] {
            limits[key] = n;
        }
        limits
    }
}

impl Index<Quantity> for Amounts {
    type Output = usize;

    fn index(&self, key: Quantity) -> &usize {
        &self.0[key as usize]
    }
}

impl IndexMut<Quantity> for Amounts {
    fn index_mut(&mut self, key: Quantity) -> &mut usize {
        &mut self.0[key as usize]
    }
}

#[derive(Debug)]
pub(super) struct Meter<'s> {
    pub(super) limits: Amounts,
    pub(super) used: Amounts,
    pub(super) stop: &'s Cancellation,
    pub(super) phase: Phase,
    pub(super) at: Location,
    pub(super) pin: Arc<Pin>,
}

pub(super) struct Scratch {
    ceiling: Ceiling,
    pub(super) peak: usize,
}

/// Decimal digits of one magnitude, without a sign.
pub(super) const fn digit_count(magnitude: u64) -> usize {
    match magnitude.checked_ilog10() {
        Some(exponent) => exponent as usize + 1,
        None => 1,
    }
}

impl Admission for Scratch {
    fn resize(&mut self, live: usize) -> std::result::Result<(), StorageError> {
        self.ceiling.resize(live)?;
        self.peak = self.peak.max(live);
        Ok(())
    }
}

impl<'s> Meter<'s> {
    pub(super) fn scratch(&self) -> Scratch {
        Scratch {
            ceiling: Ceiling(self.limits[Quantity::Scratch]),
            peak: self.used[Quantity::Scratch],
        }
    }

    pub(super) fn new(
        pin: &Pin,
        phase: Phase,
        limits: Amounts,
        stop: &'s Cancellation,
    ) -> Result<Self> {
        let meter = Self {
            limits,
            used: Amounts([0; Quantity::Work as usize + 1]),
            stop,
            phase,
            at: Location::default(),
            pin: Arc::new(pin.clone()),
        };
        meter.poll()?;
        Ok(meter)
    }

    pub(super) fn locate(&mut self, pin: &Pin, pointer: &str) {
        if *self.pin != *pin {
            self.pin = Arc::new(pin.clone());
        }
        self.at = Location {
            pointer: Some(pointer.into()),
            ..Location::default()
        };
    }

    pub(super) fn error(&self, code: Code, reason: &'static str) -> Error {
        Error {
            code,
            phase: self.phase,
            pin: Arc::clone(&self.pin),
            location: Box::new(self.at.clone()),
            reason,
            source: None,
        }
    }

    pub(super) fn limit(&self, key: Quantity) -> Error {
        let mut error = self.error(Code::Limit, "operation ceiling");
        error.location.limit = Some(key);
        error
    }

    pub(super) fn schema(&self, reason: &'static str) -> Error {
        self.error(Code::Schema, reason)
    }

    pub(super) fn poll(&self) -> Result<()> {
        self.stop
            .check()
            .map_err(|e| self.error(Code::Cancel, "cancelled").caused(e))
    }

    pub(super) fn add(&mut self, key: Quantity, n: usize) -> Result<()> {
        self.peak(
            key,
            self.used[key]
                .checked_add(n)
                .ok_or_else(|| self.limit(key))?,
        )
    }

    pub(super) fn peak(&mut self, key: Quantity, n: usize) -> Result<()> {
        if n > self.limits[key] {
            return Err(self.limit(key));
        }
        self.used[key] = self.used[key].max(n);
        Ok(())
    }

    pub(super) fn reserve(&mut self, count: usize, size: usize) -> Result<()> {
        self.add(
            Quantity::Scratch,
            count
                .checked_mul(size)
                .ok_or_else(|| self.limit(Quantity::Scratch))?,
        )
    }

    pub(super) fn digits(&mut self, n: &str) -> Result<()> {
        self.peak(
            Quantity::Digits,
            n.bytes().filter(u8::is_ascii_digit).count(),
        )
    }

    pub(super) fn number(&mut self, magnitude: u64) -> Result<()> {
        self.peak(Quantity::Digits, digit_count(magnitude))
    }

    pub(super) fn verify(&self, bytes: &[u8], digest: &[u8; 32]) -> Result<()> {
        let mut hash = Sha256::new();
        for chunk in bytes.chunks(65536) {
            self.poll()?;
            hash.update(chunk);
        }
        if hash.finalize() != *digest {
            return Err(self.error(Code::Bind, "digest mismatch"));
        }
        Ok(())
    }

    pub(super) fn json(&mut self, bytes: &[u8], code: Code) -> Result<json::Value> {
        let text =
            str::from_utf8(bytes).map_err(|e| self.error(code, "invalid UTF-8").caused(e))?;
        let max_depth = self.limits[Quantity::Depth];
        let limits = json::Limits {
            max_depth,
            max_values: (self.limits[Quantity::Values] - self.used[Quantity::Values]) as u64,
            max_string_bytes: self.limits[Quantity::Text] - self.used[Quantity::Text],
            unique_members: true,
        };
        let mut ceiling = self.scratch();
        let mut memory = Memory::resume(&mut ceiling, self.used[Quantity::Scratch]);
        let mut progress = Observer(self.stop);
        let mut reader = json::Reader::new_observed(text, limits, &mut progress);
        let value = reader
            .read_value_with_memory(&mut memory)
            .and_then(|value| {
                reader.finish_with_memory(&mut memory)?;
                Ok(value)
            })
            .map_err(|e| {
                let err = match e.kind() {
                    json::ErrorKind::Depth { .. } => self.limit(Quantity::Depth),
                    json::ErrorKind::Values { .. } => self.limit(Quantity::Values),
                    json::ErrorKind::StringBytes { .. } => self.limit(Quantity::Text),
                    json::ErrorKind::Storage(_)
                    | json::ErrorKind::Escape(JsonEscapeErrorKind::Storage(_)) => {
                        self.limit(Quantity::Scratch)
                    }
                    json::ErrorKind::Interrupted => self.error(Code::Cancel, "interrupted JSON"),
                    _ => self.error(code, "invalid JSON"),
                };
                err.caused(e)
            })?;
        self.peak(Quantity::Scratch, ceiling.peak)?;
        self.charge_json(&value, 1)?;
        Ok(value)
    }

    fn charge_json(&mut self, value: &json::Value, depth: usize) -> Result<()> {
        self.add(Quantity::Values, 1)?;
        match value {
            json::Value::Array(items) => {
                self.peak(Quantity::Depth, depth)?;
                for item in items {
                    self.charge_json(item, depth + 1)?;
                }
            }
            json::Value::Object(object) => {
                self.peak(Quantity::Depth, depth)?;
                for (key, child) in object.iter() {
                    self.add(Quantity::Text, key.len())?;
                    self.charge_json(child, depth + 1)?;
                }
            }
            json::Value::String(s) => self.add(Quantity::Text, s.len())?,
            _ => {}
        }
        Ok(())
    }
}

struct Observer<'s>(&'s Cancellation);

impl json::ReadObserver for Observer<'_> {
    fn advance(&mut self, _bytes: usize) -> bool {
        !self.0.requested()
    }
}
