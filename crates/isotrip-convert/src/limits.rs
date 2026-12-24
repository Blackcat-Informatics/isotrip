// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use isotrip_model::{ComparisonLimits, Limits};
use isotrip_rdf::RdfLimits;
use isotrip_wire::{BodyLimits, FileLimits, FrameLimits, assets::AssetLimits};

/// Admit encoded bytes before retaining them, including repeated field names.
pub(super) struct Output {
    pub(super) result: std::io::Result<Vec<u8>>,
    limit: usize,
}

impl Output {
    pub(super) const fn new(limit: usize) -> Self {
        Self {
            result: Ok(Vec::new()),
            limit,
        }
    }

    // FieldWriter accepts an infallible destination. Discard the prefix on
    // the first refusal and return that failure even after further writes.
    fn append(&mut self, chunk: &[u8]) {
        if self.result.is_ok()
            && let Err(error) = isotrip_value::Sink::write_some(self, chunk)
        {
            self.result = Err(error);
        }
    }
}

impl isotrip_value::Sink for Output {
    fn write_some(&mut self, chunk: &[u8]) -> std::io::Result<usize> {
        let bytes = self
            .result
            .as_mut()
            .map_err(|error| std::io::Error::from(error.kind()))?;
        if chunk.len() > self.limit.saturating_sub(bytes.len()) {
            return Err(std::io::Error::other("portable byte limit exceeded"));
        }
        bytes
            .try_reserve(chunk.len())
            .map_err(std::io::Error::other)?;
        bytes.extend_from_slice(chunk);
        Ok(chunk.len())
    }
}

/// Count the bytes of an encoding without retaining them.
pub(super) struct Extent(pub(super) usize);

impl isotrip_value::Sink for Extent {
    fn write_some(&mut self, chunk: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(chunk.len());
        Ok(chunk.len())
    }
}

impl purrdf_core::sink::TextOut for Output {
    fn push_str(&mut self, text: &str) {
        self.append(text.as_bytes());
    }

    fn push(&mut self, ch: char) {
        self.append(ch.encode_utf8(&mut [0; 4]).as_bytes());
    }

    fn failed(&self) -> bool {
        self.result.is_err()
    }
}

impl std::fmt::Write for Output {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.append(text.as_bytes());
        if self.result.is_err() {
            Err(std::fmt::Error)
        } else {
            Ok(())
        }
    }
}

/// Shared portable admission policy for native, file and compound conversions.
#[must_use]
pub fn portable_limits() -> (Limits, RdfLimits, FileLimits<'static>) {
    let limits = Limits {
        items: 250_000,
        bytes: 8 << 20,
    };
    let model = Limits {
        items: 1_000_000,
        bytes: 32 << 20,
    };
    let comparison = ComparisonLimits {
        input: model,
        label_bytes: 32 << 20,
        credit: 50_000_000,
    };
    let rdf = RdfLimits {
        input: limits.bytes,
        output: limits.bytes,
        parser_memory: 64 << 20,
        parser_work: 50_000_000,
        model,
        comparison,
    };
    let file = FileLimits {
        workspace: 1 << 30,
        frame: FrameLimits {
            wire: limits,
            raw_record: 8 << 20,
            raw_total: 16 << 20,
            scratch: 32 << 20,
            directory: 4 << 20,
            window: 8 << 20,
        },
        rdf: BodyLimits {
            fields: model,
            expanded: model,
            terms: 100_000,
            depth: 64,
            vector: 100_000,
            rows: 100_000,
            graphs: 10_000,
            memory: 64 << 20,
        },
        assets: AssetLimits {
            bodies: model,
            assets: limits,
            parts: 10_000,
            cells: 100_000,
            scratch: 32 << 20,
        },
        unit: model.into(),
        comparison,
    };
    (limits, rdf, file)
}
