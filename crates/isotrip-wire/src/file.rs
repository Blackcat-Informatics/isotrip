// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Complete standalone file operations. The transaction boundary includes
//! the last source binding and all generated graph ownership checks.

pub(crate) mod output;
#[cfg(test)]
mod tests;

use crate::{
    BodyLimits, Cancellation, Code, Error, FrameLimits, Mode, Payload, Payloads, PredicateIndex,
    PriorStore, RdfBody, RdfReader,
    assets::{self, AssetLimits, MapIndex},
    checkpoint, decode_rows,
    definition::Bodies,
    payload::unpack_with,
    rdf::prefix::{self, Explicit},
};
use isotrip_model::{LinesError, Unit, UnitError, UnitOptions};

/// Per-stage limits for one standalone file, including external schema pins.
#[derive(Clone, Copy, Debug)]
pub struct FileLimits<'a> {
    /// Aggregate logical workspace, including staging and writer verification.
    /// Check the configured ceilings together before processing any bytes.
    pub workspace: u64,
    /// Physical envelope, decompression and package budgets.
    pub frame: FrameLimits,
    /// Verification allowance for both writer input and reopened output.
    pub comparison: isotrip_model::ComparisonLimits,
    /// Cumulative dictionary, graph and assertion budgets.
    pub rdf: BodyLimits,
    /// Source, part and cell budgets.
    pub assets: AssetLimits,
    /// Cumulative unit and type bounds and required schema associations.
    pub unit: UnitOptions<'a>,
}

impl FileLimits<'_> {
    /// Combined reservation in logical bytes, excluding caller-owned inputs,
    /// allocator overhead, spare capacity and fixed stack buffers. The
    /// reservation includes both directions even for a single read.
    #[must_use]
    pub fn reservation(&self) -> u128 {
        let frame = self.frame;
        let rdf = self.rdf;
        let assets = self.assets;
        let input = self.unit.input;
        let compare = self.comparison;
        // Reserve descriptor, dependency, range and relation slots by physical
        // record. Page name tracking is bounded by declarations and occurrences.
        let tables = 384 * frame.wire.items as u128
            + 64 * (rdf.terms as u128 + rdf.graphs as u128 + rdf.rows as u128);
        let transport = frame.scratch as u128 + frame.wire.bytes as u128 + frame.raw_total as u128;
        let staging = rdf.memory as u128
            + rdf.fields.bytes as u128
            + assets.scratch as u128
            + assets.assets.bytes as u128;
        // Model charges cover term and event slots, media, lexical values and
        // source copies. Comparison has a separate input and canonical lines.
        let model = 256 * input.items as u128 + 4 * input.bytes as u128;
        let comparison = 128 * compare.input.items as u128
            + 2 * compare.input.bytes as u128
            + u128::from(compare.label_bytes);
        tables + transport + staging + model + comparison
    }

    fn reserve(&self) -> Result<(), Error> {
        if self.reservation() > u128::from(self.workspace) {
            return Err(Code::Limit.at(0));
        }
        Ok(())
    }
}

/// The admitted result of a complete standalone read. No field is provisional.
#[derive(Debug)]
pub struct Opened {
    /// Explicit and expanded views and exact source assets in key order.
    pub unit: Unit,
    /// Directory root, final chain value or Compact commitment.
    pub commitment: [u8; 32],
    /// Distinct required external prior package IDs in ascending order.
    pub dependencies: Vec<[u8; 32]>,
    /// Source locations from completely verified MAP records.
    pub maps: Vec<MapIndex>,
    /// Present only for separately requested predicate-1 validation.
    pub index: Option<PredicateIndex>,
}

/// Explicit selection for a single complete read.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    /// Required physical mode. No other mode is attempted.
    pub mode: Mode,
    /// Optional independently supplied root, chain or Compact pin.
    pub expected: Option<[u8; 32]>,
    /// Approved packages. Use an empty store for self-contained input.
    pub store: &'a PriorStore,
    /// Additionally require predicate-1. Only available for Archive.
    pub predicate: bool,
    /// Independent stage limits for the current operation.
    pub limits: FileLimits<'a>,
}

fn admission(source: UnitError, at: usize) -> Error {
    use isotrip_model::gpd::Error as Typed;
    let code = match &source {
        UnitError::Interrupted(e) | UnitError::Typed(Typed::Interrupted(e)) => {
            return Error::interrupt(*e, at);
        }
        UnitError::Ownership => Code::Ownership,
        UnitError::Typed(Typed::Schema(_)) => Code::Schema,
        UnitError::Typed(Typed::Bind(_)) => Code::Bind,
        UnitError::Typed(Typed::Type(_)) => Code::Type,
        UnitError::Utf8 { .. } | UnitError::Typed(Typed::Utf8(_)) => Code::Utf8,
        UnitError::Profile { .. }
        | UnitError::Tree { .. }
        | UnitError::Matrix { .. }
        | UnitError::Typed(Typed::Profile(_)) => Code::Profile,
        // The wire has no category of its own for a refusal of the operation
        // of lines. The source of the error keeps its kind.
        UnitError::Lines { source: lines, .. } => match lines {
            LinesError::Interrupted(e) => return Error::interrupt(*e, at),
            LinesError::Type(_)
            | LinesError::Excluded(_)
            | LinesError::Capability(_)
            | LinesError::Conflict(_) => Code::Profile,
        },
        UnitError::Allocation(_) | UnitError::Storage(_) | UnitError::Typed(Typed::Limit(_)) => {
            Code::Limit
        }
        UnitError::Invalid(_) | UnitError::Import(_) => Code::Term,
    };
    Error {
        source: Some(std::io::Error::other(source)),
        ..code.at(at)
    }
}

impl Reader<'_> {
    /// Buffer a finite transport. Short reads, including splits within a
    /// digest or scalar, do not end the unit. EOF must follow the last byte.
    ///
    /// # Errors
    /// Returns transport or scratch failures and all errors of [`Self::open`].
    pub fn receive(
        mut self,
        input: impl std::io::Read,
        stop: &Cancellation,
    ) -> Result<Opened, Error> {
        self.limits.reserve()?;
        let bytes = crate::read::buffer(input, self.mode, self.limits.frame, stop)?;
        self.limits.frame.scratch -= bytes.len();
        self.open(&bytes, stop)
    }

    /// Validate every physical and logical component before exposing a unit.
    ///
    /// # Errors
    /// Returns a binary §12 error on failed framing, dependencies, compression,
    /// grammar, layout, RDF or source admission, limits or cancellation.
    pub fn open(self, wire: &[u8], stop: &Cancellation) -> Result<Opened, Error> {
        self.open_with(wire, Bodies::Direct, stop)
    }

    pub(super) fn open_with(
        self,
        wire: &[u8],
        operations: Bodies<'_>,
        stop: &Cancellation,
    ) -> Result<Opened, Error> {
        self.limits.reserve()?;
        if self.predicate && self.mode != Mode::Archive {
            return Err(Code::Layout.at(6));
        }
        let bodies = unpack_with(
            wire,
            self.mode,
            self.expected,
            self.store,
            self.limits.frame,
            operations,
            stop,
        )?;
        // Framing guarantees the complete trailer and verifies the commitment.
        let end = wire.len() - if self.mode == Mode::Archive { 4 } else { 0 };
        let mut commitment = [0; 32];
        commitment.copy_from_slice(&wire[end - 32..end]);
        let limits = self.limits.rdf;
        let (explicit, records, first) = match &bodies {
            Payloads::Compact {
                selector,
                offset,
                bytes,
            } => {
                let data = (|| match selector {
                    None => RdfReader::new(limits, stop).finish(),
                    Some(0 | 2) => decode_rows(bytes, *offset, limits, stop),
                    Some(1 | 3) => RdfReader::new(limits, stop)
                        .append(RdfBody::Batch, bytes, *offset)?
                        .finish(),
                    Some(_) => Err(Code::Codec.at(*offset)),
                })()
                .map_err(|mut e| {
                    if matches!(selector, Some(2 | 3)) {
                        e.offset = *offset;
                    }
                    e
                })?;
                (Explicit { data, index: None }, &[][..], 0)
            }
            Payloads::Stream(records) => {
                let (last, records) = records.split_last().ok_or_else(|| Code::End.at(end))?;
                let first = asset_start(records);
                let boundary = records.get(first).unwrap_or(last).offset;
                (
                    prefix::stream(&records[..first], boundary, limits, stop)
                        .map_err(|e| wire_error(e, records))?,
                    records,
                    first,
                )
            }
            Payloads::Archive(records) => {
                let first = asset_start(records);
                let data = prefix::archive(
                    &records[..first],
                    limits,
                    self.predicate.then_some(commitment),
                    stop,
                )
                .map_err(|e| wire_error(e, records))?;
                (data, records.as_slice(), first)
            }
        };
        self.admit(explicit, records, first, commitment, end, stop)
    }

    fn admit(
        self,
        explicit: Explicit,
        records: &[Payload<'_>],
        first: usize,
        commitment: [u8; 32],
        end: usize,
        stop: &Cancellation,
    ) -> Result<Opened, Error> {
        let mut dependencies = Vec::new();
        for body in &records[..first] {
            if let Some(prior) = &body.prior
                && prior.external
            {
                dependencies
                    .try_reserve(1)
                    .map_err(|_capacity| Code::Limit.at(body.offset))?;
                dependencies.push(prior.id);
            }
        }
        dependencies.sort_unstable();
        dependencies.dedup();
        let mut suffix = Vec::new();
        let count = records.len() - first;
        if count > self.limits.assets.bodies.items {
            return Err(Code::Limit.at(end));
        }
        suffix
            .try_reserve_exact(count)
            .map_err(|_capacity| Code::Limit.at(end))?;
        for record in &records[first..] {
            checkpoint(stop, record.offset)?;
            suffix.push(assets::Body {
                kind: record.record.kind,
                key: record.record.key,
                offset: record.offset,
                bytes: &record.bytes,
            });
        }
        let decoded = assets::decode_with(
            &suffix,
            first,
            self.limits.assets,
            self.limits.unit.profiles,
            self.limits.unit.matrix,
            stop,
        )
        .map_err(|e| wire_error(e, records))?;
        let unit = Unit::attach(explicit.data, decoded.assets, self.limits.unit, stop).map_err(
            |error| {
                let key = match &error {
                    UnitError::Utf8 { key, .. }
                    | UnitError::Tree { key, .. }
                    | UnitError::Profile { key, .. }
                    | UnitError::Lines { key, .. }
                    | UnitError::Matrix { key, .. } => Some(*key),
                    _ => None,
                };
                if let Some(key) = key
                    && let Some((i, r)) = records
                        .iter()
                        .enumerate()
                        .skip(first)
                        .find(|(_, r)| r.record.key == key as u64)
                {
                    return admission(error, r.offset).in_record(i);
                }
                admission(error, end)
            },
        )?;
        checkpoint(stop, end)?;
        Ok(Opened {
            unit,
            commitment,
            dependencies,
            maps: decoded.maps,
            index: explicit.index,
        })
    }
}

fn asset_start(records: &[Payload<'_>]) -> usize {
    records
        .iter()
        .position(|p| matches!(p.record.kind, 0x30..=0x34))
        .unwrap_or(records.len())
}

fn wire_error(mut e: Error, records: &[Payload<'_>]) -> Error {
    if let Some(i) = e.record
        && let Some(r) = records.get(i)
        && e.offset >= r.offset
        && (r.record.codec != 0 || r.prior.as_ref().is_some_and(|prior| prior.external))
    {
        e.offset = r.offset;
    }
    e
}
