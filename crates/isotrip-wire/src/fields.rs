// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Binary §3 and Profile U §U.3 fields.

use crate::{Cancellation, Code, Error, Limits};
use isotrip_core::Budget;

/// An exact borrowed byte range. Discard the decoder after any error.
/// Charge the full range at admission and one item per fixed read or U octet.
#[derive(Debug)]
pub struct Decoder<'data, 'stop> {
    rest: &'data [u8],
    offset: usize,
    budget: Budget<'stop>,
}

impl<'data, 'stop> Decoder<'data, 'stop> {
    /// Start a bounded range at an absolute wire position.
    ///
    /// # Errors
    /// Rejects offset overflow, excessive range length or cancellation.
    pub fn new(
        data: &'data [u8],
        base: usize,
        limits: Limits,
        stop: &'stop Cancellation,
    ) -> Result<Self, Error> {
        base.checked_add(data.len())
            .ok_or_else(|| Code::Length.at(base))?;
        let mut budget = limits.start(stop);
        budget
            .charge(0, data.len())
            .map_err(|e| Error::interrupt(e, base))?;
        Ok(Self {
            rest: data,
            offset: base,
            budget,
        })
    }

    /// Position of the next byte.
    #[must_use]
    pub const fn offset(&self) -> usize {
        self.offset
    }

    /// Unconsumed bytes in the admitted range.
    #[must_use]
    pub const fn remaining(&self) -> &'data [u8] {
        self.rest
    }

    /// Borrow exactly `length` bytes.
    ///
    /// # Errors
    /// Returns a limit or cancellation error, or `E_EOF` at the range end.
    pub fn take(&mut self, length: usize) -> Result<&'data [u8], Error> {
        self.budget
            .charge(1, 0)
            .map_err(|e| Error::interrupt(e, self.offset))?;
        let (value, rest) = self
            .rest
            .split_at_checked(length)
            .ok_or_else(|| Code::Eof.at(self.offset + self.rest.len()))?;
        self.rest = rest;
        // The constructor checked the end of the entire range.
        self.offset += length;
        Ok(value)
    }

    pub(super) fn charge(&mut self, items: usize) -> Result<(), Error> {
        self.budget
            .charge(items, 0)
            .map_err(|e| Error::interrupt(e, self.offset))
    }

    pub(super) const fn unspent(&self) -> Limits {
        self.budget.remaining()
    }

    /// Read an octet.
    ///
    /// # Errors
    /// Returns the failures of [`Self::take`].
    pub fn octet(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }

    /// Read a shortest unsigned base-128 integer.
    ///
    /// # Errors
    /// Returns `E_VARINT` at the first impossible byte, or a read failure.
    pub fn u(&mut self) -> Result<u64, Error> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let at = self.offset;
            let byte = self.octet()?;
            if (shift == 63 && byte != 1) || (shift != 0 && byte == 0) {
                return Err(Code::Varint.at(at));
            }
            value |= u64::from(byte & 127) << shift;
            if byte < 128 {
                return Ok(value);
            }
        }
        Err(Code::Varint.at(self.offset))
    }

    pub(super) fn length(&mut self, max: usize) -> Result<usize, Error> {
        let at = self.offset;
        usize::try_from(self.u()?)
            .ok()
            .filter(|&n| n <= max)
            .ok_or_else(|| Code::Limit.at(at))
    }

    /// Read eight little-endian octets.
    ///
    /// # Errors
    /// Returns a read failure if the fixed field cannot be consumed.
    pub fn l64(&mut self) -> Result<u64, Error> {
        let bytes = self
            .take(8)?
            .try_into()
            .map_err(|_size| Code::Length.at(self.offset))?;
        Ok(u64::from_le_bytes(bytes))
    }

    /// Read a length-prefixed byte string with an inclusive content ceiling.
    ///
    /// # Errors
    /// Returns a read or integer error, or `E_LIMIT` for excessive length.
    pub fn b(&mut self, max: usize) -> Result<&'data [u8], Error> {
        let length = self.length(max)?;
        self.take(length)
    }

    /// Read strict UTF-8, retaining the BOM and exact scalar sequence.
    ///
    /// # Errors
    /// Returns the failures of [`Self::b`] or `E_UTF8` at the first invalid sequence.
    pub fn t(&mut self, max: usize) -> Result<&'data str, Error> {
        let bytes = self.b(max)?;
        str::from_utf8(bytes)
            .map_err(|e| Code::Utf8.at(self.offset - bytes.len() + e.valid_up_to()))
    }

    /// Require exact consumption.
    ///
    /// # Errors
    /// Returns `E_TRAILING` at the first surplus byte or `E_CANCEL`.
    pub fn finish(mut self) -> Result<(), Error> {
        self.budget
            .charge(0, 0)
            .map_err(|e| Error::interrupt(e, self.offset))?;
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(Code::Trailing.at(self.offset))
        }
    }
}

/// Private staging buffer until [`Self::finish`]. Any failed write invalidates
/// the operation. Count each fixed write and U as one item, plus encoded bytes.
#[derive(Debug)]
pub struct Encoder<'stop> {
    pub(super) bytes: Vec<u8>,
    budget: Budget<'stop>,
    failed: Option<Code>,
}

impl<'stop> Encoder<'stop> {
    /// Start an empty bounded output.
    #[must_use]
    pub const fn new(limits: Limits, stop: &'stop Cancellation) -> Self {
        Self {
            bytes: Vec::new(),
            budget: limits.start(stop),
            failed: None,
        }
    }

    pub(super) fn checkpoint(&mut self) -> Result<(), Error> {
        self.budget
            .charge(0, 0)
            .map_err(|e| Error::interrupt(e, self.bytes.len()))
    }

    /// Append an exact slice, including a single octet as a one-byte slice.
    ///
    /// # Errors
    /// Refuses cancellation, exhausted item or byte budgets and allocation failure.
    pub fn put(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let at = self.bytes.len();
        if let Some(code) = self.failed {
            return Err(code.at(at));
        }
        let result = self
            .budget
            .charge(1, bytes.len())
            .map_err(|e| Error::interrupt(e, at))
            .and_then(|()| {
                self.bytes
                    .try_reserve(bytes.len())
                    .map_err(|_capacity| Code::Limit.at(at))
            });
        if let Err(error) = result {
            self.failed = Some(error.code);
            return Err(error);
        }
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    /// Append a shortest unsigned integer.
    ///
    /// # Errors
    /// Returns the failures of [`Self::put`].
    pub fn u(&mut self, mut value: u64) -> Result<(), Error> {
        let mut bytes = [0; 10];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = value.to_le_bytes()[0] & 127;
            value >>= 7;
            if value == 0 {
                return self.put(&bytes[..=index]);
            }
            *byte |= 128;
        }
        Err(Code::Varint.at(self.bytes.len()))
    }

    /// Append a fixed little-endian integer.
    ///
    /// # Errors
    /// Returns the failures of [`Self::put`].
    pub fn l64(&mut self, value: u64) -> Result<(), Error> {
        self.put(&value.to_le_bytes())
    }

    /// Append a length-prefixed byte string.
    ///
    /// # Errors
    /// Returns the failures of [`Self::put`] for either prefix or content.
    pub fn b(&mut self, value: &[u8]) -> Result<(), Error> {
        self.u(value.len() as u64)?;
        self.put(value)
    }

    /// Append strict UTF-8 with its byte length.
    ///
    /// # Errors
    /// Returns the failures of [`Self::b`].
    pub fn t(&mut self, text: &str) -> Result<(), Error> {
        self.b(text.as_bytes())
    }

    /// Publish all staged bytes.
    ///
    /// # Errors
    /// Returns an earlier write failure or cancellation, even for empty output.
    pub fn finish(mut self) -> Result<Vec<u8>, Error> {
        if let Some(code) = self.failed {
            return Err(code.at(self.bytes.len()));
        }
        self.budget
            .charge(0, 0)
            .map_err(|e| Error::interrupt(e, self.bytes.len()))?;
        Ok(self.bytes)
    }
}
