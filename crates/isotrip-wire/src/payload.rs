// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Compression and package authority for a complete physical envelope.

use crate::{
    Cancellation, Code, Envelope, Error, FrameLimits, Mode, Record, checkpoint, debit, decode,
    definition::Bodies, frame::cursor, hash,
};
use isotrip_format::Feature;
use purrdf_zstd::decoding::{
    BlockDecodingStrategy, ContentChecksum, Dictionary, DictionaryHandle, FrameDecoder,
    errors::FrameDecoderError, read_frame_header_info,
};
use std::{borrow::Cow, collections::BTreeMap};

/// Approved exact packages indexed by the full domain-separated digest.
/// A new empty store requests self-contained processing.
pub type PriorStore = BTreeMap<[u8; 32], Vec<u8>>;

/// Verified package identity and raw term prelude. Validate the restricted
/// Dictionary at the start of the current table before processing its data.
#[derive(Debug)]
pub struct Prior<'a> {
    /// Full identifier of the package bytes, excluding the selector.
    pub id: [u8; 32],
    /// True when the caller's store supplied the package.
    pub external: bool,
    /// Complete remaining dictionary bytes, including the entry count.
    pub terms: &'a [u8],
}

/// A physically verified record, before payload grammar or unit validation.
#[derive(Debug)]
pub struct Payload<'a> {
    /// Kind, key, codec, raw length and original stored payload.
    pub record: Record<'a>,
    /// Wire position of the first stored payload byte.
    pub offset: usize,
    /// Uncompressed bytes. A PRIOR retains its original selector and contents.
    pub bytes: Cow<'a, [u8]>,
    /// Resolved package, present only on PRIOR.
    pub prior: Option<Prior<'a>>,
}

/// Complete decompressed inputs to the mode-specific grammar.
#[derive(Debug)]
pub enum Payloads<'a> {
    /// Directory order.
    Archive(Vec<Payload<'a>>),
    /// Chain order, including END.
    Stream(Vec<Payload<'a>>),
    /// Compact body without framing, selector or compression length.
    Compact {
        /// Original selector, absent for the zero-length payload.
        selector: Option<u8>,
        /// First body byte, or first compressed frame byte.
        offset: usize,
        /// Decompressed Rows or BATCH bytes, empty for no selector.
        bytes: Cow<'a, [u8]>,
    },
}

/// Verify framing and decompress every payload with an explicit package store.
/// The optional pin has the same meaning as in [`decode`]. Raw lengths include
/// each externally resolved package in addition to record data. No body
/// grammar or logical unit verdict follows from this operation.
///
/// # Errors
/// Returns framing, dependency, compression, size, allocation or cancellation
/// failures without exposing a partial result.
pub fn unpack<'a>(
    wire: &'a [u8],
    mode: Mode,
    expected: Option<[u8; 32]>,
    store: &'a PriorStore,
    limits: FrameLimits,
    stop: &Cancellation,
) -> Result<Payloads<'a>, Error> {
    unpack_with(wire, mode, expected, store, limits, Bodies::Direct, stop)
}

pub(super) fn unpack_with<'a>(
    wire: &'a [u8],
    mode: Mode,
    expected: Option<[u8; 32]>,
    store: &'a PriorStore,
    limits: FrameLimits,
    operations: Bodies<'_>,
    stop: &Cancellation,
) -> Result<Payloads<'a>, Error> {
    let envelope = decode(wire, mode, expected, limits, stop)?;
    let mut state = Expansion {
        operations,
        store,
        limits,
        stop,
        history: &[],
        remaining: limits.raw_total,
        scratch: limits.scratch,
        decoder: verifying(),
        dictionary: None,
    };
    let result = match envelope {
        Envelope::Compact(data) => state.compact(data, wire.len() - 32 - data.len())?,
        Envelope::Archive(records) => Payloads::Archive(state.records(wire, records, true)?),
        Envelope::Stream(records) => Payloads::Stream(state.records(wire, records, false)?),
    };
    checkpoint(stop, wire.len())?;
    Ok(result)
}

struct Expansion<'a, 's> {
    operations: Bodies<'s>,
    store: &'a PriorStore,
    limits: FrameLimits,
    stop: &'s Cancellation,
    history: &'a [u8],
    remaining: usize,
    scratch: usize,
    /// Reused between records. Its retained buffers never exceed the scratch
    /// available to the record being expanded.
    decoder: FrameDecoder,
    /// Parsed `history`, present only between consecutive records that use it.
    dictionary: Option<DictionaryHandle>,
}

fn verifying() -> FrameDecoder {
    let mut decoder = FrameDecoder::new();
    decoder.set_content_checksum(ContentChecksum::Verify);
    decoder
}

fn failure(error: &FrameDecoderError, at: usize) -> Error {
    match error {
        FrameDecoderError::WindowSizeTooBig { .. }
        | FrameDecoderError::OutputAllocationFailed { .. } => Code::Limit.at(at),
        FrameDecoderError::FrameContentSizeMismatch { .. } | FrameDecoderError::TargetTooSmall => {
            Code::Length.at(at)
        }
        _ => Code::Codec.at(at),
    }
}

impl<'a> Expansion<'a, '_> {
    fn compact(&mut self, data: &'a [u8], at: usize) -> Result<Payloads<'a>, Error> {
        let mut inner = cursor(data, at, self.stop)?;
        let selector = if data.is_empty() {
            None
        } else {
            Some(inner.octet()?)
        };
        let bytes = if matches!(selector, Some(2 | 3)) {
            let n = inner.length(crate::COMPACT_LIMIT)?;
            Cow::Owned(self.inflate(inner.remaining(), n, &[], inner.offset())?)
        } else {
            Cow::Borrowed(inner.remaining())
        };
        Ok(Payloads::Compact {
            selector,
            offset: inner.offset(),
            bytes,
        })
    }

    fn records(
        &mut self,
        wire: &[u8],
        records: Vec<Record<'a>>,
        archive: bool,
    ) -> Result<Vec<Payload<'a>>, Error> {
        let slots = records
            .len()
            .checked_mul(size_of::<Record<'_>>() + size_of::<Payload<'_>>())
            .ok_or_else(|| Code::Limit.at(8))?;
        debit(&mut self.scratch, slots, 8)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(records.len())
            .map_err(|_reserve| Code::Limit.at(8))?;
        let mut prior_allowed = archive;
        for (index, record) in records.into_iter().enumerate() {
            // The envelope decoder borrows every stored range from this wire.
            let at = record.stored.as_ptr().addr() - wire.as_ptr().addr();
            let payload = self
                .expand(record, at, prior_allowed)
                .map_err(|e| e.in_record(index))?;
            prior_allowed = record.kind == 0x20;
            output.push(payload);
        }
        Ok(output)
    }

    fn expand(
        &mut self,
        record: Record<'a>,
        offset: usize,
        prior_allowed: bool,
    ) -> Result<Payload<'a>, Error> {
        checkpoint(self.stop, offset)?;
        debit(&mut self.remaining, record.raw_length, offset)?;
        match record.kind {
            0x31 => self.operations.require(Feature::MappedAsset, offset)?,
            0x33 | 0x34 => self.operations.require(Feature::ColumnAsset, offset)?,
            _ => {}
        }
        let prior = match record.kind {
            0x20 => {
                self.rebase(&[]);
                None
            }
            0x0f if prior_allowed => Some(self.resolve(record.stored, offset)?),
            0x0f => return Err(Code::Order.at(offset)),
            _ => None,
        };
        let bytes = match record.codec {
            0 => Cow::Borrowed(record.stored),
            2 if self.history.is_empty() => return Err(Code::Prior.at(offset)),
            codec => {
                let dict = if codec == 2 { self.history } else { &[] };
                Cow::Owned(self.inflate(record.stored, record.raw_length, dict, offset)?)
            }
        };
        Ok(Payload {
            record,
            offset,
            bytes,
            prior,
        })
    }

    fn resolve(&mut self, body: &'a [u8], at: usize) -> Result<Prior<'a>, Error> {
        let (selector, rest) = body.split_first().ok_or_else(|| Code::Prior.at(at))?;
        let (package, expected) = match selector {
            0 => (rest, None),
            1 => {
                let id: [u8; 32] = rest.try_into().map_err(|_length| Code::Prior.at(at))?;
                let data = self.store.get(&id).ok_or_else(|| Code::Prior.at(at))?;
                if data.len() > self.limits.raw_record {
                    return Err(Code::Limit.at(at));
                }
                debit(&mut self.remaining, data.len(), at)?;
                (data.as_slice(), Some(id))
            }
            _ => return Err(Code::Prior.at(at)),
        };
        let id = hash(&[b"ISOT-P1", package], self.stop).map_err(|e| e.code.at(at))?;
        if expected.is_some_and(|pin| pin != id) {
            return Err(Code::Prior.at(at));
        }
        let external = expected.is_some();
        let locate = |e: Error| if external { e.code.at(at) } else { e };
        let base = if external { 0 } else { at + 1 };
        let mut input = cursor(package, base, self.stop).map_err(locate)?;
        let size = input.u().map_err(locate)?;
        if size != 0 && !(8..=131_072).contains(&size) {
            return Err(locate(Code::Prior.at(base)));
        }
        let n = usize::try_from(size).map_err(|_width| Code::Limit.at(at))?;
        let start = input.offset();
        let history = input.take(n).map_err(locate)?;
        if history.starts_with(&[0x37, 0xa4, 0x30, 0xec]) {
            return Err(locate(Code::Prior.at(start)));
        }
        if input.remaining().is_empty() {
            return Err(locate(Code::Prior.at(input.offset())));
        }
        self.rebase(history);
        Ok(Prior {
            id,
            external,
            terms: input.remaining(),
        })
    }

    /// Select the history for later records and release its parsed form. The
    /// decoder holding that form goes with it, so neither outlives its charge.
    fn rebase(&mut self, history: &'a [u8]) {
        if self.dictionary.take().is_some() {
            self.decoder = verifying();
        }
        self.history = history;
    }

    fn inflate(
        &mut self,
        frame: &[u8],
        length: usize,
        history: &[u8],
        at: usize,
    ) -> Result<Vec<u8>, Error> {
        self.operations.require(Feature::CompressedBody, at)?;
        debit(&mut self.scratch, length, at)?;
        let info = read_frame_header_info(frame, false).map_err(|_header| Code::Codec.at(at))?;
        let window = usize::try_from(info.window_size).map_err(|_width| Code::Limit.at(at))?;
        // The pinned decoder admits windows up to 128 MiB.
        if window > (128 << 20) {
            return Err(Code::Limit.at(at));
        }
        let mut available = self.scratch;
        debit(&mut available, history.len(), at)?;
        // Budget the old and doubled windows together, plus block, entropy
        // and transfer buffers. Poll and drain at every block boundary.
        let workspace = window
            .checked_mul(3)
            .and_then(|n| n.checked_add(2 << 20))
            .ok_or_else(|| Code::Limit.at(at))?;
        if available < workspace {
            return Err(Code::Limit.at(at));
        }
        if history.is_empty() && self.dictionary.take().is_some() {
            self.decoder = verifying();
        }
        // Buffers kept from an earlier record can exceed this allowance where
        // a new decoder stays within it. They are released before the output
        // is reserved, and only a new decoder may refuse.
        let mut kept = self.decoder.workspace_size();
        if kept > available {
            self.decoder = verifying();
            kept = 0;
        }
        let mut output = Vec::new();
        output
            .try_reserve_exact(length)
            .map_err(|_reserve| Code::Limit.at(at))?;
        if kept != 0 {
            match self.blocks(frame, &mut output, length, history, available, at) {
                Err(error) if error.code == Code::Limit => {
                    self.dictionary = None;
                    self.decoder = verifying();
                    output.clear();
                }
                result => return result.map(|()| output),
            }
        }
        self.blocks(frame, &mut output, length, history, available, at)?;
        Ok(output)
    }

    /// Decode one frame into the reserved output with the current decoder.
    fn blocks(
        &mut self,
        mut frame: &[u8],
        output: &mut Vec<u8>,
        length: usize,
        history: &[u8],
        available: usize,
        at: usize,
    ) -> Result<(), Error> {
        if history.is_empty() {
            self.decoder.init(&mut frame)
        } else {
            let dict = self.parsed(history, at)?;
            self.decoder.init_with_dict_handle(&mut frame, &dict)
        }
        .map_err(|error| failure(&error, at))?;
        loop {
            checkpoint(self.stop, at)?;
            let last = self
                .decoder
                .decode_blocks(&mut frame, BlockDecodingStrategy::UptoBlocks(1))
                .map_err(|error| failure(&error, at))?;
            if self.decoder.workspace_size() > available {
                return Err(Code::Limit.at(at));
            }
            // The reserved capacity bounds every drained block.
            if self.decoder.can_collect() > length - output.len() {
                return Err(Code::Length.at(at));
            }
            self.decoder
                .collect_to_writer(&mut *output)
                .map_err(|_drain| Code::Codec.at(at))?;
            if last {
                break;
            }
        }
        if output.len() != length || !frame.is_empty() {
            return Err(Code::Length.at(at));
        }
        self.decoder
            .verify_content_checksum()
            .map_err(|error| failure(&error, at))
    }

    /// Parse the active history once for the consecutive records that use it.
    fn parsed(&mut self, history: &[u8], at: usize) -> Result<DictionaryHandle, Error> {
        if let Some(dict) = &self.dictionary {
            return Ok(dict.clone());
        }
        let mut raw = Vec::new();
        raw.try_reserve_exact(history.len())
            .map_err(|_reserve| Code::Limit.at(at))?;
        raw.extend_from_slice(history);
        // Internal handle only. The wire forbids a dictionary ID field.
        let dict = Dictionary::from_raw_content(1, raw)
            .map_err(|_dict| Code::Prior.at(at))?
            .into_handle();
        self.dictionary = Some(dict.clone());
        Ok(dict)
    }
}
