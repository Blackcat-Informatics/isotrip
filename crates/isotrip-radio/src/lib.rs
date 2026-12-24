// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Edition 0.3 `radio-field-codec-1`, both directions, without allocation.
//!
//! Supply a trusted slot and maxima in declaration order. The caller owns
//! schema and context validation, link admission, integrity and replay policy.

#![no_std]

use core::fmt;

/// Maximum offsets per packet.
pub const MAX_FIELDS: usize = 32;
/// Maximum application octets, including the slot and sequence.
pub const MAX_BYTES: usize = 2 + 4 * MAX_FIELDS;

/// A refused schema, offset vector or packet. No output changes on error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Invalid slot, field count or offset count.
    Schema,
    /// The destination lacks room for the complete result.
    Limit,
    /// First missing or surplus byte of a datagram with the wrong length.
    Length(usize),
    /// A reserved header bit is set.
    Flags,
    /// The selected slot differs from the packet slot.
    Context,
    /// Position of the final octet with nonzero unused high bits.
    Padding(usize),
    /// Offset above the inclusive maximum.
    Type {
        /// Zero-based field in declaration order.
        field: usize,
        /// First packet byte of the field, or absent for an encoding error.
        byte: Option<usize>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Schema => f.write_str("E_SCHEMA"),
            Self::Limit => f.write_str("E_LIMIT"),
            Self::Length(at) => write!(f, "E_LENGTH at byte {at}"),
            Self::Flags => f.write_str("E_FLAGS at byte 0"),
            Self::Context => f.write_str("E_CONTEXT at byte 0"),
            Self::Padding(at) => write!(f, "E_PADDING at byte {at}"),
            Self::Type { field, byte: None } => write!(f, "E_TYPE at field {field}"),
            Self::Type {
                field,
                byte: Some(at),
            } => write!(f, "E_TYPE at field {field}, byte {at}"),
        }
    }
}

impl core::error::Error for Error {}

/// A packet layout fixed by a six-bit slot and one inclusive maximum per field.
#[derive(Debug)]
pub struct Layout<'a> {
    slot: u8,
    maxima: &'a [u32],
    bits: usize,
}

fn width(maximum: u32) -> usize {
    maximum.bit_width() as usize
}

impl<'a> Layout<'a> {
    /// Select a provisioned offset layout. A zero maximum consumes no payload bits.
    ///
    /// # Errors
    /// Returns [`Error::Schema`] for a slot above 63 or a field count outside 1–32.
    pub fn new(slot: u8, maxima: &'a [u32]) -> Result<Self, Error> {
        if slot > 63 || !(1..=MAX_FIELDS).contains(&maxima.len()) {
            return Err(Error::Schema);
        }
        let bits = maxima.iter().copied().map(width).sum();
        Ok(Self { slot, maxima, bits })
    }

    /// Exact datagram size, including both header octets. Check against the
    /// available application payload before admitting the layout.
    #[must_use]
    pub const fn packet_len(&self) -> usize {
        2 + self.bits.div_ceil(8)
    }

    /// Encode every offset in declaration order with the supplied sequence.
    /// Return the number of packet bytes written. Leave any excess space intact.
    ///
    /// # Errors
    /// A wrong count, insufficient space or out-of-range offset returns
    /// [`Error::Schema`], [`Error::Limit`] or [`Error::Type`] without writing.
    pub fn encode(&self, sequence: u8, offsets: &[u32], output: &mut [u8]) -> Result<usize, Error> {
        if offsets.len() != self.maxima.len() {
            return Err(Error::Schema);
        }
        let packet = output.get_mut(..self.packet_len()).ok_or(Error::Limit)?;
        if let Some(index) = offsets
            .iter()
            .zip(self.maxima)
            .position(|(value, max)| value > max)
        {
            return Err(Error::Type {
                field: index,
                byte: None,
            });
        }
        packet[0] = self.slot;
        packet[1] = sequence;
        // At most seven pending bits precede each field of at most 32 bits.
        // Every offset fits its width, so each payload octet is assigned once.
        // Seven closing zero bits complete a partial final octet as padding.
        let fields = offsets.iter().zip(self.maxima);
        let fields = fields.map(|(&value, &maximum)| (value, width(maximum)));
        let mut pending = 0_u64;
        let mut used = 0;
        let mut octets = packet[2..].iter_mut();
        for (value, bits) in fields.chain(core::iter::once((0, 7))) {
            pending |= u64::from(value) << used;
            used += bits;
            while used >= 8 {
                if let Some(octet) = octets.next() {
                    *octet = pending.to_le_bytes()[0];
                }
                pending >>= 8;
                used -= 8;
            }
        }
        Ok(packet.len())
    }

    /// Decode one complete admitted datagram and return its sequence octet.
    /// Replace one offset per field, leaving excess entries intact.
    ///
    /// # Errors
    /// Rejects incorrect length, insufficient output space, reserved flags,
    /// wrong slot, nonzero padding or a spare field code. The entire output
    /// remains unchanged on refusal.
    pub fn decode(&self, packet: &[u8], output: &mut [u32]) -> Result<u8, Error> {
        if packet.len() != self.packet_len() {
            return Err(Error::Length(packet.len().min(self.packet_len())));
        }
        let offsets = output.get_mut(..self.maxima.len()).ok_or(Error::Limit)?;
        if packet[0] & 0xc0 != 0 {
            return Err(Error::Flags);
        }
        if packet[0] != self.slot {
            return Err(Error::Context);
        }
        let payload = &packet[2..];
        let used = self.bits % 8;
        if used != 0 && payload[self.bits / 8] >> used != 0 {
            return Err(Error::Padding(packet.len() - 1));
        }
        let mut values = [0; MAX_FIELDS];
        let mut bit = 0;
        // Refill to at most 39 pending bits, then take one whole field.
        let mut pending = 0_u64;
        let mut held = 0;
        let mut octets = payload.iter();
        for (index, &maximum) in self.maxima.iter().enumerate() {
            let start = 2 + bit / 8;
            let bits = width(maximum);
            while held < bits {
                pending |= u64::from(octets.next().copied().unwrap_or(0)) << held;
                held += 8;
            }
            let [a, b, c, d, ..] = (pending & ((1 << bits) - 1)).to_le_bytes();
            let value = u32::from_le_bytes([a, b, c, d]);
            pending >>= bits;
            held -= bits;
            bit += bits;
            if value > maximum {
                return Err(Error::Type {
                    field: index,
                    byte: Some(start),
                });
            }
            values[index] = value;
        }
        offsets.copy_from_slice(&values[..offsets.len()]);
        Ok(packet[1])
    }
}
