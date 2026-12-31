// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Shared physical admission rules for reading and writing.

use crate::{Cancellation, Code, Decoder, Error, Limits};
use isotrip_core::Budget;
use purrdf_zstd::decoding::{FrameContentSize, find_frame_compressed_size, read_frame_header_info};

/// ISOT wire revision 00 02 file modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    /// Directory and trailer.
    Archive = 0,
    /// Chained records, including END.
    Stream = 1,
    /// One length-delimited payload.
    Compact = 2,
}

impl Mode {
    /// Whether the envelope can contain source assets.
    #[must_use]
    pub const fn carries_assets(self) -> bool {
        !matches!(self, Self::Compact)
    }

    /// Identify the exact edition and file mode before full verification.
    #[must_use]
    pub fn from_header(bytes: &[u8]) -> Option<Self> {
        [Self::Archive, Self::Stream, Self::Compact]
            .into_iter()
            .find(|m| bytes.starts_with(&m.header()))
    }

    pub(super) const fn header(self) -> [u8; 8] {
        [b'I', b'S', b'O', b'T', 0, 2, self as u8, 0]
    }
}

/// A physical R. Stored bytes remain encoded. Payload interpretation,
/// active prior validation and decompression belong to the body processor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    /// Kind octet from §4.
    pub kind: u8,
    /// Physical record key.
    pub key: u64,
    /// Raw, independent Zstandard or prior-dependent Zstandard.
    pub codec: u8,
    /// Declared uncompressed octets.
    pub raw_length: usize,
    /// Stored payload excluding the B prefix.
    pub stored: &'a [u8],
}

/// Physical framing only. A matching commitment conveys no semantic verdict.
#[derive(Debug, PartialEq, Eq)]
pub enum Envelope<'a> {
    /// Records in directory order.
    Archive(Vec<Record<'a>>),
    /// Records including the mandatory final END.
    Stream(Vec<Record<'a>>),
    /// Payload including its selector, or empty.
    Compact(&'a [u8]),
}

/// Inclusive physical budgets per standalone envelope, in bytes except
/// for the record count. Caller-owned input and fixed stack state are excluded.
#[derive(Debug, Clone, Copy)]
pub struct FrameLimits {
    /// Record count and complete wire length, including integrity bytes.
    pub wire: Limits,
    /// Declared expansion per record or Compact body.
    pub raw_record: usize,
    /// Cumulative declared expansion, retained across RESET.
    pub raw_total: usize,
    /// Maximum declared Zstandard window.
    pub window: usize,
    /// Maximum Archive directory length.
    pub directory: usize,
    /// Logical scratch bytes for record descriptors, buffered transport
    /// input and temporary directory data. Wire output is charged to `wire`.
    /// [`crate::unpack`] also counts the payload descriptors, retained
    /// decompressed bytes, active history copy and three windows plus
    /// 2 MiB for the decoder (maximum window 128 MiB).
    pub scratch: usize,
}

pub(super) fn cursor<'a, 's>(
    data: &'a [u8],
    base: usize,
    stop: &'s Cancellation,
) -> Result<Decoder<'a, 's>, Error> {
    // Every framing field consumes at least one byte except an empty B
    // whose prefix still costs one byte.
    Decoder::new(
        data,
        base,
        Limits {
            bytes: data.len(),
            items: data.len().saturating_mul(2).saturating_add(1),
        },
        stop,
    )
}

pub(super) struct Admission<'a> {
    pub(super) limits: FrameLimits,
    raw: Budget<'a>,
    pub(super) stop: &'a Cancellation,
}

impl<'a> Admission<'a> {
    pub(super) fn new(limits: FrameLimits, stop: &'a Cancellation) -> Self {
        Self {
            limits,
            raw: Limits {
                items: limits.wire.items,
                bytes: limits.raw_total,
            }
            .start(stop),
            stop,
        }
    }

    pub(super) fn key_rule(mode: Mode, kind: u8, at: usize) -> Result<bool, Error> {
        // True requires a positive key. False requires zero.
        match (mode, kind) {
            (_, 0x0f) | (Mode::Archive, 0x10 | 0x11) | (Mode::Stream, 0x21 | 0x7f) => Ok(false),
            (Mode::Archive, 0x12..=0x14) | (Mode::Stream, 0x20) | (_, 0x30..=0x34) => Ok(true),
            _ => Err(Code::Order.at(at)),
        }
    }

    pub(super) fn codec(kind: u8, codec: u8, at: usize) -> Result<(), Error> {
        let max_codec = match kind {
            0x0f | 0x20 | 0x31 | 0x7f => 0,
            0x14 | 0x32 | 0x34 => 1,
            _ => 2,
        };
        if codec > max_codec {
            return Err(Code::Codec.at(at));
        }
        Ok(())
    }

    pub(super) fn admit(&mut self, kind: u8, raw_length: usize, at: usize) -> Result<(), Error> {
        if matches!(kind, 0x20 | 0x7f) && raw_length != 0 {
            return Err(Code::Length.at(at));
        }
        self.raw
            .charge(1, raw_length)
            .map_err(|e| Error::interrupt(e, at))
    }

    pub(super) fn compact(&mut self, data: &[u8], at: usize) -> Result<(), Error> {
        if data.len() > super::COMPACT_LIMIT {
            return Err(Code::Limit.at(at));
        }
        let Some((&selector, bytes)) = data.split_first() else {
            return Ok(());
        };
        let mut inner = cursor(bytes, at + 1, self.stop)?;
        let length = match selector {
            0 | 1 => bytes.len(),
            2 | 3 => inner.length(super::COMPACT_LIMIT)?,
            _ => return Err(Code::Codec.at(at)),
        };
        self.raw
            .charge(0, length)
            .map_err(|e| Error::interrupt(e, at))?;
        self.body(selector / 2, length, inner.remaining(), inner.offset())
    }

    pub(super) fn body(
        &self,
        codec: u8,
        length: usize,
        bytes: &[u8],
        at: usize,
    ) -> Result<(), Error> {
        if length > self.limits.raw_record {
            return Err(Code::Limit.at(at));
        }
        if codec == 0 {
            return if bytes.len() == length {
                Ok(())
            } else {
                Err(Code::Length.at(at))
            };
        }
        // Require standard magic and zero unused, reserved and dictionary ID bits.
        if !bytes.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
            || bytes.get(4).is_none_or(|flags| flags & 0x1b != 0)
        {
            return Err(Code::Codec.at(at));
        }
        let info = read_frame_header_info(bytes, false).map_err(|_header| Code::Codec.at(at))?;
        if info.window_size > self.limits.window as u64 {
            return Err(Code::Limit.at(at));
        }
        match info.content_size {
            FrameContentSize::Unknown => return Err(Code::Codec.at(at)),
            FrameContentSize::Known(n) if n != length as u64 => return Err(Code::Length.at(at)),
            FrameContentSize::Known(_) => {}
        }
        if find_frame_compressed_size(bytes).ok() != Some(bytes.len()) {
            return Err(Code::Codec.at(at));
        }
        Ok(())
    }
}
