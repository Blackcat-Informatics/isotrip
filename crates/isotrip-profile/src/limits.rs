// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Inclusive logical ceilings. Each independent operation starts at zero.

use super::{Amounts, Quantity};
use super::{Arc, Cancellation, Code, Error, Location, Phase, Pin, Result};
use purrdf_lex::{
    allocation::{Admission, Ceiling, Memory, StorageError},
    json,
    json_escape::JsonEscapeErrorKind,
};
use thin_rust_sha2::Sha256;

/// Octets of input that one SHA-256 update takes, so that a cancellation is seen between them.
const HASH_CHUNK: usize = 64 * 1024;

#[derive(Debug)]
pub(super) struct Meter<'s> {
    pub(super) limits: Amounts,
    /// Charges so far. `Scratch` holds what later work still keeps.
    pub(super) used: Amounts,
    /// The most scratch bytes held at once by a step that released them.
    spike: usize,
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
            used: Amounts::ZERO,
            spike: 0,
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
        self.used.set(key, self.used[key].max(n));
        Ok(())
    }

    /// Admit `live` scratch bytes that the current step holds and then releases.
    pub(super) fn touch(&mut self, live: usize) -> Result<()> {
        if live > self.limits[Quantity::Scratch] {
            return Err(self.limit(Quantity::Scratch));
        }
        self.spike = self.spike.max(live);
        Ok(())
    }

    /// The recorded costs, with the highest number of scratch bytes held at once.
    pub(super) fn charges(&self) -> Amounts {
        let mut charges = self.used;
        charges.set(
            Quantity::Scratch,
            charges[Quantity::Scratch].max(self.spike),
        );
        charges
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
        for chunk in bytes.chunks(HASH_CHUNK) {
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
        self.charge_json(&value, ceiling.peak)?;
        Ok(value)
    }

    /// Charge a parsed document in document order. The heap holds one child
    /// iterator for each open container, so that the space grows with the
    /// depth that the caller admits and no nesting spends the stack. The open
    /// iterators are `Scratch` beside the `parsed` bytes of the document.
    fn charge_json(&mut self, value: &json::Value, parsed: usize) -> Result<()> {
        const HANDLE: usize = 2 * size_of::<usize>();
        let mut held = 0_usize;
        // Each entry yields the members of one open container not yet charged.
        let mut open: Vec<Box<dyn Iterator<Item = (Option<&String>, _)>>> = Vec::new();
        let mut next: Option<(Option<&String>, _)> = Some((None, value));
        while let Some((key, value)) = next {
            if let Some(key) = key {
                self.add(Quantity::Text, key.len())?;
            }
            self.add(Quantity::Values, 1)?;
            match value {
                json::Value::Array(items) => {
                    self.peak(Quantity::Depth, open.len() + 1)?;
                    let members = items.iter().map(|item| (None, item));
                    held = held.saturating_add(HANDLE + size_of_val(&members));
                    self.peak(Quantity::Scratch, parsed.saturating_add(held))?;
                    open.push(Box::new(members));
                }
                json::Value::Object(object) => {
                    self.peak(Quantity::Depth, open.len() + 1)?;
                    let members = object.iter().map(|(key, child)| (Some(key), child));
                    held = held.saturating_add(HANDLE + size_of_val(&members));
                    self.peak(Quantity::Scratch, parsed.saturating_add(held))?;
                    open.push(Box::new(members));
                }
                json::Value::String(s) => self.add(Quantity::Text, s.len())?,
                _ => {}
            }
            next = loop {
                let Some(children) = open.last_mut() else {
                    break None;
                };
                if let Some(child) = children.next() {
                    break Some(child);
                }
                held -= HANDLE + size_of_val(&**children);
                open.pop();
            };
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
